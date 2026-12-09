// ScaleFX: edges of pixel art followed up to six pixels long and drawn at three times the
// size, only with colours that were there. Five passes, as the original's: 0 to 3 at the
// picture's size, 4 at three times it. Ours reads texels by number (clamped at the edges); the
// original's settings are fixed at their defaults (threshold 0.5, filter AA and corners on).
// A WGSL version of Sp00kyFox's ScaleFX (2016-2017), under its licence:
//
// Copyright (c) 2016 Sp00kyFox - ScaleFX@web.de
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

// `a` the pass's input, `b` an earlier one (pass 2: pass 0's metric; pass 4: the picture).
@group(0) @binding(0) var a: texture_2d<f32>;
@group(0) @binding(1) var b: texture_2d<f32>;

// The picture's texture holds sRGB-encoded colours read back as linear (an sRGB format): the
// metric wants them as stored.
const SRGB: bool = false;

const THRESHOLD: f32 = 0.5;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn ld(t: texture_2d<f32>, c: vec2<i32>, x: i32, y: i32) -> vec4<f32> {
    let m = vec2<i32>(textureDimensions(t)) - 1;
    return textureLoad(t, clamp(c + vec2<i32>(x, y), vec2<i32>(0), m), 0);
}

fn colour(c: vec2<i32>, x: i32, y: i32) -> vec3<f32> {
    let v = ld(a, c, x, y).rgb;
    if (SRGB) {
        return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3<f32>(0.0031308));
    }
    return v;
}

// Colour distance (compuphase's low-cost approximation, weighted by how red the pair is).
fn dist(p: vec3<f32>, q: vec3<f32>) -> f32 {
    let r = 0.5 * (p.r + q.r);
    let d = p - q;
    let w = vec3<f32>(2.0 + r, 4.0, 3.0 - r);
    return sqrt(dot(w * d, d)) / 3.0;
}

// Pass 0: E against its neighbours up-left, up, up-right and right.
@fragment fn p0(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(f.xy);
    let e = colour(c, 0, 0);
    return vec4<f32>(dist(e, colour(c, -1, -1)), dist(e, colour(c, 0, -1)), dist(e, colour(c, 1, -1)), dist(e, colour(c, 1, 0)));
}

// How strongly a corner is wanted: `d` across it, `p` and `q` along its two sides.
fn strength(d: f32, p: vec2<f32>, q: vec2<f32>) -> f32 {
    let diff = p.x - p.y;
    let w1 = max(THRESHOLD - d, 0.0) / THRESHOLD;
    let w2 = clamp((1.0 - d) + select(-diff, diff, min(p.x, q.x) + p.x > min(p.y, q.y) + p.y), 0.0, 1.0);
    return w1 * w2 * (p.x * p.y);
}

// Pass 1: the strength of each of E's four corners (up-left, up-right, down-right, down-left).
@fragment fn p1(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(f.xy);
    let ma = ld(a, c, -1, -1);
    let mb = ld(a, c, 0, -1);
    let md = ld(a, c, -1, 0);
    let me = ld(a, c, 0, 0);
    let mf = ld(a, c, 1, 0);
    let mg = ld(a, c, -1, 1);
    let mh = ld(a, c, 0, 1);
    let mi = ld(a, c, 1, 1);
    return vec4<f32>(
        strength(md.z, vec2<f32>(md.w, me.y), vec2<f32>(ma.w, md.y)),
        strength(mf.x, vec2<f32>(me.w, me.y), vec2<f32>(mb.w, mf.y)),
        strength(mh.z, vec2<f32>(me.w, mh.y), vec2<f32>(mh.w, mi.y)),
        strength(mh.x, vec2<f32>(md.w, mh.y), vec2<f32>(mg.w, mg.y)),
    );
}

fn lt(x: vec4<f32>, y: vec4<f32>) -> vec4<f32> { return select(vec4<f32>(0.0), vec4<f32>(1.0), x < y); }
fn gt(x: vec4<f32>, y: vec4<f32>) -> vec4<f32> { return select(vec4<f32>(0.0), vec4<f32>(1.0), x > y); }
fn le(x: vec4<f32>, y: vec4<f32>) -> vec4<f32> { return select(vec4<f32>(0.0), vec4<f32>(1.0), x <= y); }
fn gt1(x: f32, y: f32) -> f32 { return select(0.0, 1.0, x > y); }

// How much a corner dominates at a junction of four pixels.
fn dom(x: vec3<f32>, y: vec3<f32>, z: vec3<f32>, w: vec3<f32>) -> vec4<f32> {
    return 2.0 * vec4<f32>(x.y, y.y, z.y, w.y) - (vec4<f32>(x.x, y.x, z.x, w.x) + vec4<f32>(x.z, y.z, z.z, w.z));
}

// Needed (not enough) for a junction of square edges to be clear.
fn clear(crn: vec2<f32>, p: vec2<f32>, q: vec2<f32>) -> f32 {
    return select(0.0, 1.0, crn.x >= max(min(p.x, p.y), min(q.x, q.y)) && crn.y >= max(min(p.x, q.y), min(q.x, p.y)));
}

// Majority vote where a junction's dominance is unclear.
fn vote(j: vec4<f32>) -> vec4<f32> {
    let z = vec4<f32>(0.0);
    return min(gt(j, z) * (le(j.yzwx, z) * le(j.wxyz, z) + gt(j + j.zwxy, j.yzwx + j.wxyz)), vec4<f32>(1.0));
}

// Pass 2: ambiguous corners at junctions settled; edges and their way recorded. Out: four bits
// per corner (corner, horizontal edge, vertical edge, orientation) as (bits) / 15.
@fragment fn p2(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(f.xy);
    // metric (pass 0)
    let ma = ld(b, c, -1, -1);
    let mb = ld(b, c, 0, -1);
    let md = ld(b, c, -1, 0);
    let me = ld(b, c, 0, 0);
    let mf = ld(b, c, 1, 0);
    let mg = ld(b, c, -1, 1);
    let mh = ld(b, c, 0, 1);
    let mi = ld(b, c, 1, 1);
    // strength (pass 1)
    let sa = ld(a, c, -1, -1);
    let sb = ld(a, c, 0, -1);
    let sc = ld(a, c, 1, -1);
    let sd = ld(a, c, -1, 0);
    let se = ld(a, c, 0, 0);
    let sf = ld(a, c, 1, 0);
    let sg = ld(a, c, -1, 1);
    let sh = ld(a, c, 0, 1);
    let si = ld(a, c, 1, 1);
    // the four junctions round E: strength and dominance
    let jsx = vec4<f32>(sa.z, sb.w, se.x, sd.y);
    let jsy = vec4<f32>(sb.z, sc.w, sf.x, se.y);
    let jsz = vec4<f32>(se.z, sf.w, si.x, sh.y);
    let jsw = vec4<f32>(sd.z, se.w, sh.x, sg.y);
    let jx = vote(dom(sa.yzw, sb.zwx, se.wxy, sd.xyz));
    let jy = vote(dom(sb.yzw, sc.zwx, sf.wxy, se.xyz));
    let jz = vote(dom(se.yzw, sf.zwx, si.wxy, sh.xyz));
    let jw = vote(dom(sd.yzw, se.zwx, sh.wxy, sg.xyz));
    // strength put in without making new contradictions
    var res: vec4<f32>;
    res.x = min(jx.z + (1.0 - jx.y) * (1.0 - jx.w) * gt1(jsx.z, 0.0) * (jx.x + gt1(jsx.x + jsx.z, jsx.y + jsx.w)), 1.0);
    res.y = min(jy.w + (1.0 - jy.z) * (1.0 - jy.x) * gt1(jsy.w, 0.0) * (jy.y + gt1(jsy.y + jsy.w, jsy.x + jsy.z)), 1.0);
    res.z = min(jz.x + (1.0 - jz.w) * (1.0 - jz.y) * gt1(jsz.x, 0.0) * (jz.z + gt1(jsz.x + jsz.z, jsz.y + jsz.w)), 1.0);
    res.w = min(jw.y + (1.0 - jw.x) * (1.0 - jw.z) * gt1(jsw.y, 0.0) * (jw.w + gt1(jsw.y + jsw.w, jsw.x + jsw.z)), 1.0);
    // a single pixel, the end of a line
    res = min(res * (vec4<f32>(jx.z, jy.w, jz.x, jw.y) + (vec4<f32>(1.0) - res.wxyz * res.yzwx)), vec4<f32>(1.0));
    let clr = vec4<f32>(
        clear(vec2<f32>(md.z, me.x), vec2<f32>(md.w, me.y), vec2<f32>(ma.w, md.y)),
        clear(vec2<f32>(mf.x, me.z), vec2<f32>(me.w, me.y), vec2<f32>(mb.w, mf.y)),
        clear(vec2<f32>(mh.z, mi.x), vec2<f32>(me.w, mh.y), vec2<f32>(mh.w, mi.y)),
        clear(vec2<f32>(mh.x, mg.z), vec2<f32>(md.w, mh.y), vec2<f32>(mg.w, mg.y)),
    );
    let h = vec4<f32>(min(md.w, ma.w), min(me.w, mb.w), min(me.w, mh.w), min(md.w, mg.w));
    let v = vec4<f32>(min(me.y, md.y), min(me.y, mf.y), min(mh.y, mi.y), min(mh.y, mg.y));
    let orien = gt(h + vec4<f32>(md.w, me.w, me.w, md.w), v + vec4<f32>(me.y, me.y, mh.y, mh.y));
    let hori = lt(h, v) * clr;
    let vert = gt(h, v) * clr;
    return (res + 2.0 * hori + 4.0 * vert + 8.0 * orien) / 15.0;
}

fn bits(x: vec4<f32>, scale: f32, half: f32) -> vec4<bool> {
    return floor((x * scale + half) % vec4<f32>(2.0)) != vec4<f32>(0.0);
}
fn corn(x: vec4<f32>) -> vec4<bool> { return bits(x, 15.0, 0.5); }
fn hori(x: vec4<f32>) -> vec4<bool> { return bits(x, 7.5, 0.25); }
fn vert(x: vec4<f32>) -> vec4<bool> { return bits(x, 3.75, 0.125); }
fn ori(x: vec4<f32>) -> vec4<bool> { return bits(x, 1.875, 0.0625); }
fn pick(c: bool, t: f32, f: f32) -> f32 { return select(f, t, c); }

// Pass 3: which level of edge each corner and side of E is on, as the neighbour whose colour its
// third goes: 0 E, 1 left, 2 two left, 3 right, 4 two right, 5 up, 6 two up, 7 down, 8 two down.
// Out: (corner + 9 × side) / 80 per quarter (up-left, up-right, down-right, down-left; up, right,
// down, left).
@fragment fn p3(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(f.xy);
    let te = ld(a, c, 0, 0);
    let td = ld(a, c, -1, 0);
    let td0 = ld(a, c, -2, 0);
    let td1 = ld(a, c, -3, 0);
    let tf = ld(a, c, 1, 0);
    let tf0 = ld(a, c, 2, 0);
    let tf1 = ld(a, c, 3, 0);
    let tb = ld(a, c, 0, -1);
    let tb0 = ld(a, c, 0, -2);
    let tb1 = ld(a, c, 0, -3);
    let th = ld(a, c, 0, 1);
    let th0 = ld(a, c, 0, 2);
    let th1 = ld(a, c, 0, 3);
    let ec = corn(te);
    let eh = hori(te);
    let ev = vert(te);
    let eo = ori(te);
    let dc = corn(td);
    let dh = hori(td);
    let do_ = ori(td);
    let d0c = corn(td0);
    let d0h = hori(td0);
    let d1h = hori(td1);
    let fc = corn(tf);
    let fh = hori(tf);
    let fo = ori(tf);
    let f0c = corn(tf0);
    let f0h = hori(tf0);
    let f1h = hori(tf1);
    let bc = corn(tb);
    let bv = vert(tb);
    let bo = ori(tb);
    let b0c = corn(tb0);
    let b0v = vert(tb0);
    let b1v = vert(tb1);
    let hc = corn(th);
    let hv = vert(th);
    let ho = ori(th);
    let h0c = corn(th0);
    let h0v = vert(th0);
    let h1v = vert(th1);

    // level 1 corners (the corners setting on: any)
    let l1x = ec.x;
    let l1y = ec.y;
    let l1z = ec.z;
    let l1w = ec.w;
    // level 2 sides (left, right / up, down)
    let l2x = vec2<bool>(ec.x && eh.y && dc.z, ec.y && eh.x && fc.w);
    let l2y = vec2<bool>(ec.y && ev.z && bc.w, ec.z && ev.y && hc.x);
    let l2z = vec2<bool>(ec.w && eh.z && dc.y, ec.z && eh.w && fc.x);
    let l2w = vec2<bool>(ec.x && ev.w && bc.z, ec.w && ev.x && hc.y);
    // level 3 corners (horizontal, vertical)
    let l3x = vec2<bool>(l2x.y && dh.y && dh.x && fh.z, l2w.y && bv.w && bv.x && hv.z);
    let l3y = vec2<bool>(l2x.x && fh.x && fh.y && dh.w, l2y.y && bv.z && bv.y && hv.w);
    let l3z = vec2<bool>(l2z.x && fh.w && fh.z && dh.x, l2y.x && hv.y && hv.z && bv.x);
    let l3w = vec2<bool>(l2z.y && dh.z && dh.w && fh.y, l2w.x && hv.x && hv.w && bv.y);
    // level 4 corners
    let l4x = vec2<bool>(dc.x && dh.y && eh.x && eh.y && fh.x && fh.y && d0c.z && d0h.w,
                         bc.x && bv.w && ev.x && ev.w && hv.x && hv.w && b0c.z && b0v.y);
    let l4y = vec2<bool>(fc.y && fh.x && eh.y && eh.x && dh.y && dh.x && f0c.w && f0h.z,
                         bc.y && bv.z && ev.y && ev.z && hv.y && hv.z && b0c.w && b0v.x);
    let l4z = vec2<bool>(fc.z && fh.w && eh.z && eh.w && dh.z && dh.w && f0c.x && f0h.y,
                         hc.z && hv.y && ev.z && ev.y && bv.z && bv.y && h0c.x && h0v.w);
    let l4w = vec2<bool>(dc.w && dh.z && eh.w && eh.z && fh.w && fh.z && d0c.y && d0h.x,
                         hc.w && hv.x && ev.w && ev.x && bv.w && bv.x && h0c.y && h0v.z);
    // level 5 sides
    let l5x = vec2<bool>(l4x.x && f0h.x && f0h.y && d1h.z && d1h.w, l4y.x && d0h.y && d0h.x && f1h.w && f1h.z);
    let l5y = vec2<bool>(l4y.y && h0v.y && h0v.z && b1v.w && b1v.x, l4z.y && b0v.z && b0v.y && h1v.x && h1v.w);
    let l5z = vec2<bool>(l4w.x && f0h.w && f0h.z && d1h.y && d1h.x, l4z.x && d0h.z && d0h.w && f1h.x && f1h.y);
    let l5w = vec2<bool>(l4x.y && h0v.x && h0v.w && b1v.z && b1v.y, l4w.y && b0v.w && b0v.x && h1v.y && h1v.z);
    // level 6 corners
    let l6x = vec2<bool>(l5x.y && d1h.y && d1h.x, l5w.y && b1v.w && b1v.x);
    let l6y = vec2<bool>(l5x.x && f1h.x && f1h.y, l5y.y && b1v.z && b1v.y);
    let l6z = vec2<bool>(l5z.x && f1h.w && f1h.z, l5y.x && h1v.y && h1v.z);
    let l6w = vec2<bool>(l5z.y && d1h.z && d1h.w, l5w.x && h1v.x && h1v.w);

    var crn: vec4<f32>;
    crn.x = pick((l1x && eo.x) || (l3x.x && eo.y) || (l4x.x && do_.x) || (l6x.x && fo.y), 5.0,
            pick(l1x || (l3x.y && !eo.w) || (l4x.y && !bo.x) || (l6x.y && !ho.w), 1.0,
            pick(l3x.x, 3.0, pick(l3x.y, 7.0, pick(l4x.x, 2.0, pick(l4x.y, 6.0, pick(l6x.x, 4.0, pick(l6x.y, 8.0, 0.0))))))));
    crn.y = pick((l1y && eo.y) || (l3y.x && eo.x) || (l4y.x && fo.y) || (l6y.x && do_.x), 5.0,
            pick(l1y || (l3y.y && !eo.z) || (l4y.y && !bo.y) || (l6y.y && !ho.z), 3.0,
            pick(l3y.x, 1.0, pick(l3y.y, 7.0, pick(l4y.x, 4.0, pick(l4y.y, 6.0, pick(l6y.x, 2.0, pick(l6y.y, 8.0, 0.0))))))));
    crn.z = pick((l1z && eo.z) || (l3z.x && eo.w) || (l4z.x && fo.z) || (l6z.x && do_.w), 7.0,
            pick(l1z || (l3z.y && !eo.y) || (l4z.y && !ho.z) || (l6z.y && !bo.y), 3.0,
            pick(l3z.x, 1.0, pick(l3z.y, 5.0, pick(l4z.x, 4.0, pick(l4z.y, 8.0, pick(l6z.x, 2.0, pick(l6z.y, 6.0, 0.0))))))));
    crn.w = pick((l1w && eo.w) || (l3w.x && eo.z) || (l4w.x && do_.w) || (l6w.x && fo.z), 7.0,
            pick(l1w || (l3w.y && !eo.x) || (l4w.y && !ho.w) || (l6w.y && !bo.x), 1.0,
            pick(l3w.x, 3.0, pick(l3w.y, 5.0, pick(l4w.x, 2.0, pick(l4w.y, 8.0, pick(l6w.x, 4.0, pick(l6w.y, 6.0, 0.0))))))));

    var mid: vec4<f32>;
    mid.x = pick((l2x.x && eo.x) || (l2x.y && eo.y) || (l5x.x && do_.x) || (l5x.y && fo.y), 5.0,
            pick(l2x.x, 1.0, pick(l2x.y, 3.0, pick(l5x.x, 2.0, pick(l5x.y, 4.0,
            pick(ec.x && dc.z && ec.y && fc.w, pick(eo.x, pick(eo.y, 5.0, 3.0), 1.0), 0.0))))));
    mid.y = pick((l2y.x && !eo.y) || (l2y.y && !eo.z) || (l5y.x && !bo.y) || (l5y.y && !ho.z), 3.0,
            pick(l2y.x, 5.0, pick(l2y.y, 7.0, pick(l5y.x, 6.0, pick(l5y.y, 8.0,
            pick(ec.y && bc.w && ec.z && hc.x, pick(!eo.y, pick(!eo.z, 3.0, 7.0), 5.0), 0.0))))));
    mid.z = pick((l2z.x && eo.w) || (l2z.y && eo.z) || (l5z.x && do_.w) || (l5z.y && fo.z), 7.0,
            pick(l2z.x, 1.0, pick(l2z.y, 3.0, pick(l5z.x, 2.0, pick(l5z.y, 4.0,
            pick(ec.z && fc.x && ec.w && dc.y, pick(eo.z, pick(eo.w, 7.0, 1.0), 3.0), 0.0))))));
    mid.w = pick((l2w.x && !eo.x) || (l2w.y && !eo.w) || (l5w.x && !bo.x) || (l5w.y && !ho.w), 1.0,
            pick(l2w.x, 5.0, pick(l2w.y, 7.0, pick(l5w.x, 6.0, pick(l5w.y, 8.0,
            pick(ec.w && hc.y && ec.x && bc.z, pick(!eo.w, pick(!eo.x, 1.0, 5.0), 7.0), 0.0))))));
    return (crn + 9.0 * mid) / 80.0;
}

// Pass 4 (three times the size): each third of a pixel the colour of the neighbour pass 3 chose.
@fragment fn p4(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(f.xy);
    let c = p / 3;
    let s = p % 3;
    let t = ld(a, c, 0, 0);
    let crn = floor((t * 80.0 + 0.5) % vec4<f32>(9.0));
    let mid = floor((t * 8.888888 + 0.055555) % vec4<f32>(9.0));
    var sp: f32;
    if (s.y == 0) {
        sp = select(select(crn.y, mid.x, s.x == 1), crn.x, s.x == 0);
    } else if (s.y == 1) {
        sp = select(select(mid.y, 0.0, s.x == 1), mid.w, s.x == 0);
    } else {
        sp = select(select(crn.z, mid.z, s.x == 1), crn.w, s.x == 0);
    }
    var o = vec2<i32>(0, 0);
    switch (i32(sp)) {
        case 1: { o = vec2<i32>(-1, 0); }
        case 2: { o = vec2<i32>(-2, 0); }
        case 3: { o = vec2<i32>(1, 0); }
        case 4: { o = vec2<i32>(2, 0); }
        case 5: { o = vec2<i32>(0, -1); }
        case 6: { o = vec2<i32>(0, -2); }
        case 7: { o = vec2<i32>(0, 1); }
        case 8: { o = vec2<i32>(0, 2); }
        default: {}
    }
    return ld(b, c, o.x, o.y);
}
