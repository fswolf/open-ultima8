//! Pixel-art upscalers over RGBA buffers: `(rgba, w, h, factor) → rgba of (w·f) × (h·f)`.

pub type Upscaler = Box<dyn Fn(&[u8], u32, u32, u32) -> Vec<u8>>;

pub fn nearest(src: &[u8], w: u32, h: u32, f: u32) -> Vec<u8> {
    let (w2, h2) = (w * f, h * f);
    let mut out = vec![0u8; (w2 * h2 * 4) as usize];
    for y in 0..h2 {
        for x in 0..w2 {
            let s = (((y / f) * w + x / f) * 4) as usize;
            let d = ((y * w2 + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    out
}

/// xBRZ (native 2–6×; larger factors finish with nearest). Alpha is kept, so edges come out anti-aliased.
pub fn xbrz(src: &[u8], w: u32, h: u32, f: u32) -> Vec<u8> {
    let k = (2..=6).rev().find(|&k| f.is_multiple_of(k)).unwrap_or(1);
    let mut out = if k > 1 { xbrz::scale_rgba(src, w as usize, h as usize, k as usize) } else { src.to_vec() };
    if f / k > 1 {
        out = nearest(&out, w * k, h * k, f / k);
    }
    out
}

/// [`xbrz`] split into horizontal bands across CPU cores (bands overlap so seams match exactly).
pub fn xbrz_par(src: &[u8], w: u32, h: u32, f: u32) -> Vec<u8> {
    const PAD: u32 = 4;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(16) as u32;
    let band = h.div_ceil(threads).max(32);
    if threads < 2 || h <= band {
        return xbrz(src, w, h, f);
    }
    let row = (w * f * 4) as usize;
    let mut out = vec![0u8; row * (h * f) as usize];
    std::thread::scope(|sc| {
        for (i, dst) in out.chunks_mut(row * (band * f) as usize).enumerate() {
            let y0 = i as u32 * band;
            let y1 = (y0 + band).min(h);
            let (a, b) = (y0.saturating_sub(PAD), (y1 + PAD).min(h));
            let strip = &src[(a * w * 4) as usize..(b * w * 4) as usize];
            sc.spawn(move || {
                let up = xbrz(strip, w, b - a, f);
                let skip = ((y0 - a) * f) as usize * row;
                dst.copy_from_slice(&up[skip..skip + dst.len()]);
            });
        }
    });
    out
}

/// How sprites are made bigger: plain pixels, or smoothed by xBRZ or MMPX.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Smooth {
    #[default]
    None,
    Xbrz,
    Mmpx,
}

impl Smooth {
    pub fn up(self) -> fn(&[u8], u32, u32, u32) -> Vec<u8> {
        match self {
            Smooth::None => nearest,
            Smooth::Xbrz => xbrz,
            Smooth::Mmpx => mmpx,
        }
    }
}

/// MMPX (Morgan McGuire and Mara Gagiu, "MMPX Style-Preserving Pixel Art Magnification",
/// JCGT 2021): only colours already there, edges and slopes kept as drawn. It doubles; `f` a
/// power of two doubles again; an odd part is made at twice the size and halved, averaging (its
/// edges a touch soft, as xBRZ's are). Ours is a Rust version of their algorithm, under its
/// licence:
///
/// Copyright 2020 Morgan McGuire & Mara Gagiu.
///
/// Permission is hereby granted, free of charge, to any person obtaining a copy
/// of this software and associated documentation files (the "Software"), to deal
/// in the Software without restriction, including without limitation the rights
/// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
/// copies of the Software, and to permit persons to whom the Software is
/// furnished to do so, subject to the following conditions:
///
/// The above copyright notice and this permission notice shall be included in
/// all copies or substantial portions of the Software.
///
/// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
/// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
/// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
/// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
/// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
/// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
/// THE SOFTWARE.
pub fn mmpx(src: &[u8], w: u32, h: u32, f: u32) -> Vec<u8> {
    let mut px: Vec<u32> = src.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    // (All of see-through is one colour, whatever its RGB.)
    px.iter_mut().filter(|p| **p >> 24 == 0).for_each(|p| *p = 0);
    let (mut w2, mut h2) = (w, h);
    let (twos, odd) = (f.max(1).trailing_zeros(), f.max(1) >> f.max(1).trailing_zeros());
    for _ in 0..twos + (odd > 1) as u32 {
        px = mmpx2(&px, w2, h2);
        (w2, h2) = (w2 * 2, h2 * 2);
    }
    let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
    if odd == 1 {
        return bytes;
    }
    halve(&nearest(&bytes, w2, h2, odd), w2 * odd, h2 * odd)
}

/// Half the size, each 2×2 averaged (by its coverage: see-through pixels lend no colour).
fn halve(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (w2, h2) = (w / 2, h / 2);
    let mut out = vec![0u8; (w2 * h2 * 4) as usize];
    for y in 0..h2 {
        for x in 0..w2 {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let s = &src[(((2 * y + dy) * w + 2 * x + dx) * 4) as usize..][..4];
                (0..3).for_each(|c| sum[c] += s[c] as u32 * s[3] as u32);
                sum[3] += s[3] as u32;
            }
            let d = &mut out[((y * w2 + x) * 4) as usize..][..4];
            if sum[3] > 0 {
                (0..3).for_each(|c| d[c] = ((sum[c] + sum[3] / 2) / sum[3]) as u8);
                d[3] = ((sum[3] + 2) / 4) as u8;
            }
        }
    }
    out
}

/// MMPX's doubling of packed RGBA pixels (alpha in the top byte).
fn mmpx2(src: &[u32], w: u32, h: u32) -> Vec<u32> {
    let (w, h) = (w as i32, h as i32);
    // (Off the edge: the nearest pixel on it.)
    let at = |x: i32, y: i32| src[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    // Brightness for breaking ties, the see-through counting dark.
    let luma = |c: u32| {
        let [r, g, b, a] = c.to_le_bytes();
        (r as u32 + g as u32 + b as u32 + 1) * (256 - a as u32)
    };
    let all = |v: u32, of: &[u32]| of.iter().all(|&o| o == v);
    let none = |v: u32, of: &[u32]| of.iter().all(|&o| o != v);
    let any = |v: u32, of: &[u32]| of.contains(&v);
    let mut out = vec![0u32; (4 * w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            // A B C       P is two up, S two down, Q two left, R two right.
            // D E F
            // G H I
            let (a, b, c) = (at(x - 1, y - 1), at(x, y - 1), at(x + 1, y - 1));
            let (d, e, f) = (at(x - 1, y), at(x, y), at(x + 1, y));
            let (g, hh, i) = (at(x - 1, y + 1), at(x, y + 1), at(x + 1, y + 1));
            // The four new pixels: top left, top right, bottom left, bottom right.
            let (mut j, mut k, mut l, mut m) = (e, e, e, e);
            if !all(e, &[a, b, c, d, f, g, hh, i]) {
                let (p, s, q, r) = (at(x, y - 2), at(x, y + 2), at(x - 2, y), at(x + 2, y));
                let (bl, dl, el, fl, hl) = (luma(b), luma(d), luma(e), luma(f), luma(hh));
                // Slopes of 1:1: a corner takes the colour of the two edges meeting there.
                if d == b
                    && d != hh
                    && d != f
                    && (el >= dl || e == a)
                    && any(e, &[a, c, g])
                    && (el < dl || a != d || e != p || e != q)
                {
                    j = d;
                }
                if b == f
                    && b != d
                    && b != hh
                    && (el >= bl || e == c)
                    && any(e, &[a, c, i])
                    && (el < bl || c != b || e != p || e != r)
                {
                    k = b;
                }
                if hh == d
                    && hh != f
                    && hh != b
                    && (el >= hl || e == g)
                    && any(e, &[a, g, i])
                    && (el < hl || g != hh || e != s || e != q)
                {
                    l = hh;
                }
                if f == hh
                    && f != b
                    && f != d
                    && (el >= fl || e == i)
                    && any(e, &[c, g, i])
                    && (el < fl || i != hh || e != r || e != s)
                {
                    m = f;
                }
                // Where lines cross: a line through E's side carries on.
                if e != f && all(e, &[c, i, d, q]) && all(f, &[b, hh]) && f != at(x + 3, y) {
                    (k, m) = (f, f);
                }
                if e != d && all(e, &[a, g, f, r]) && all(d, &[b, hh]) && d != at(x - 3, y) {
                    (j, l) = (d, d);
                }
                if e != hh && all(e, &[g, i, b, p]) && all(hh, &[d, f]) && hh != at(x, y + 3) {
                    (l, m) = (hh, hh);
                }
                if e != b && all(e, &[a, c, hh, s]) && all(b, &[d, f]) && b != at(x, y - 3) {
                    (j, k) = (b, b);
                }
                if bl < el && all(e, &[g, hh, i, s]) && none(e, &[a, d, c, f]) {
                    (j, k) = (b, b);
                }
                if hl < el && all(e, &[a, b, c, p]) && none(e, &[d, g, i, f]) {
                    (l, m) = (hh, hh);
                }
                if fl < el && all(e, &[a, d, g, q]) && none(e, &[b, c, i, hh]) {
                    (k, m) = (f, f);
                }
                if dl < el && all(e, &[c, f, i, r]) && none(e, &[b, a, g, hh]) {
                    (j, l) = (d, d);
                }
                // Slopes of 2:1: a long edge's step takes its neighbour's half.
                if hh != b {
                    if hh != a && hh != e && hh != c {
                        if all(hh, &[g, f, r]) && none(hh, &[d, at(x + 2, y - 1)]) {
                            l = m;
                        }
                        if all(hh, &[i, d, q]) && none(hh, &[f, at(x - 2, y - 1)]) {
                            m = l;
                        }
                    }
                    if b != i && b != g && b != e {
                        if all(b, &[a, f, r]) && none(b, &[d, at(x + 2, y + 1)]) {
                            j = k;
                        }
                        if all(b, &[c, d, q]) && none(b, &[f, at(x - 2, y + 1)]) {
                            k = j;
                        }
                    }
                }
                if f != d {
                    if d != i && d != e && d != c {
                        if all(d, &[a, hh, s]) && none(d, &[b, at(x + 1, y + 2)]) {
                            j = l;
                        }
                        if all(d, &[g, b, p]) && none(d, &[hh, at(x + 1, y - 2)]) {
                            l = j;
                        }
                    }
                    if f != e && f != a && f != g {
                        if all(f, &[c, hh, s]) && none(f, &[b, at(x - 1, y + 2)]) {
                            k = m;
                        }
                        if all(f, &[i, b, p]) && none(f, &[hh, at(x - 1, y - 2)]) {
                            m = k;
                        }
                    }
                }
            }
            let o = (2 * y * 2 * w + 2 * x) as usize;
            out[o..o + 2].copy_from_slice(&[j, k]);
            out[o + 2 * w as usize..o + 2 * w as usize + 2].copy_from_slice(&[l, m]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture from rows of '#' (black) and '.' (white).
    fn pic(rows: &[&str]) -> (Vec<u8>, u32, u32) {
        let px = rows.iter().flat_map(|r| r.chars()).flat_map(|c| if c == '#' { [0, 0, 0, 255] } else { [255; 4] });
        (px.collect(), rows[0].len() as u32, rows.len() as u32)
    }

    /// MMPX: sizes as asked; only the colours there were (power of two); a 1:1 stair's corners
    /// filled in (a diagonal line, not steps).
    #[test]
    fn mmpx_keeps_colours_and_smooths_a_stair() {
        let (src, w, h) = pic(&["#...", ".#..", "..#.", "...#"]);
        for f in 1..=6 {
            assert_eq!(mmpx(&src, w, h, f).len(), (w * f * h * f * 4) as usize, "{f}x");
        }
        let out = mmpx(&src, w, h, 2);
        assert!(out.chunks(4).all(|p| p == [0, 0, 0, 255] || p == [255; 4]), "only black and white");
        // The steps filled in: the white pixel right of the first black one takes black in its
        // corner under it, joining the line.
        let px = |x: u32, y: u32| &out[((y * 8 + x) * 4) as usize..][..4];
        assert_eq!(px(2, 1), [0, 0, 0, 255], "the diagonal joined up");
        assert_eq!(px(3, 1), [255; 4]);
        let flat = vec![7u8; 4 * 16];
        assert_eq!(mmpx(&flat, 4, 4, 4), vec![7u8; 4 * 256], "a flat colour stays flat");
    }
}
