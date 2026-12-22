//! The isometric painter: a screen-space index over a [`World`], the per-frame depth sort of
//! what's on screen, drawing, and picking items under a point.
//!
//! The index follows the world incrementally through [`World::take_dirty`]; a new world (map
//! change) is detected by its serial and indexed from scratch.
use crate::{overlap, project, Canvas, SpriteCache};
use std::collections::HashMap;
use u8data::{map::Item, typeflag::flag, GameData};
use u8engine::world::{item_flag::FLIPPED, Entry, ObjId, Overlay, World};

/// Screen-space culling cell and sort-neighbourhood cell (game pixels).
const CELL: i32 = 128;
const SORT_CELL: i32 = 64;
const NO_RECT: [i32; 4] = [0; 4];

/// What to show.
#[derive(Clone, Copy, Debug)]
pub struct DrawOpts {
    pub roofs: bool,
    pub editor: bool,
    /// Cutaway: hide everything whose base is above this z (to see inside buildings).
    pub max_z: Option<i32>,
    /// Note the lights drawn (enhanced lighting: [`Painter::lights`]).
    pub lights: bool,
}

impl Default for DrawOpts {
    fn default() -> Self {
        Self { roofs: true, editor: false, max_z: None, lights: false }
    }
}

/// The Avatar flagged unseen (Fade from Sight, Flash): the original still draws him, as a
/// recolouring of what's behind him (CAMERA.C, DLITEM.C); anyone else so flagged isn't drawn.
fn unseen(world: &World, i: usize) -> bool {
    let e = world.entry(i);
    world.id(i) == u8engine::world::AVATAR && e.present() && e.it.flags & u8engine::world::item_flag::INVISIBLE != 0
}

fn cells(r: [i32; 4], c: i32) -> impl Iterator<Item = (i32, i32)> {
    let (x0, y0, x1, y1) =
        (r[0].div_euclid(c), r[1].div_euclid(c), (r[0] + r[2]).div_euclid(c), (r[1] + r[3]).div_euclid(c));
    (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
}

/// Screen rect [x, y, w, h] of an item's sprite; with `all_frames`, covering every frame (so
/// animation never escapes the sort's overlap test).
fn sprite_rect(gd: &GameData, it: &Item, all_frames: bool) -> Option<[i32; 4]> {
    let (sx, sy) = project(it.x, it.y, it.z);
    let shape = gd.shapes.get(it.shape);
    let flip = it.flags & FLIPPED != 0;
    let mut r = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    let frames: Box<dyn Iterator<Item = _>> =
        if all_frames { Box::new(shape.iter()) } else { Box::new(shape.get(it.frame as usize).into_iter()) };
    for f in frames.filter(|f| f.width > 0) {
        let l = f.left(flip);
        r = [r[0].min(l), r[1].min(-f.yoff), r[2].max(l + f.width as i32), r[3].max(f.height as i32 - f.yoff)];
    }
    (r[0] <= r[2]).then(|| [sx + r[0], sy + r[1], r[2] - r[0], r[3] - r[1]])
}

/// Is screen point (sx, sy) on an opaque pixel of the item's sprite?
fn hit(gd: &GameData, it: &Item, sx: i32, sy: i32) -> bool {
    let (px, py) = project(it.x, it.y, it.z);
    let flip = it.flags & FLIPPED != 0;
    gd.shapes.frame(it.shape, it.frame).is_some_and(|f| {
        let lx = sx - px - f.left(flip);
        f.hit(if flip { f.width as i32 - 1 - lx } else { lx }, sy - py + f.yoff)
    })
}

/// True if `a` must be painted before `b`. Port of ScummVM's SortItem::below.
/// What the sort knows of an item (ScummVM's SortItem): its box in the world (x, y, z the
/// near-bottom corner; x_left, y_far, z_top the far ones) and that box's outline on screen.
struct Sorted {
    x: i32,
    y: i32,
    z: i32,
    x_left: i32,
    y_far: i32,
    z_top: i32,
    /// Screen: the box's left and right extremes, its top (far) and bottom (near) corners.
    sx_left: i32,
    sx_right: i32,
    sx_top: i32,
    sy_top: i32,
    sx_bot: i32,
    sy_bot: i32,
    /// The original's box (DLASM.ASM DL_ItemNode::compare): x and y in quarters, z as it is;
    /// the sizes likewise (x and y swapped when mirrored; a z size of 0 counts 1 unless FIXED).
    q: [i32; 6],
    flat: bool,
    big_square: bool,
    over: bool,
    land: bool,
    roof: bool,
    draw: bool,
    solid: bool,
    occl: bool,
    trans: bool,
    anim: bool,
    shape: u32,
    frame: u32,
}

impl Sorted {
    fn of(gd: &GameData, e: &Entry) -> Self {
        let (x, y, z) = (e.it.x, e.it.y, e.it.z);
        let (x_left, y_far, z_top) = (e.x0, e.y0, e.z1);
        let t = &e.traits;
        let zd = match z_top - z {
            0 if !gd.typeflags.get(e.it.shape).has(flag::FIXED) => 1,
            d => d,
        };
        // (Each term divided on its own, as ScummVM does: its rounding is part of the result.)
        Sorted {
            x,
            y,
            z,
            x_left,
            y_far,
            z_top,
            sx_left: x_left / 4 - y / 4,
            sx_right: x / 4 - y_far / 4,
            sx_top: x_left / 4 - y_far / 4,
            sy_top: x_left / 8 + y_far / 8 - z_top,
            sx_bot: x / 4 - y / 4,
            sy_bot: x / 8 + y / 8 - z,
            q: [x >> 2, y >> 2, z, (x - x_left) / 4, (y - y_far) / 4, zd],
            flat: z_top == z,
            big_square: x - x_left == y - y_far && x - x_left >= 128,
            over: t.over,
            land: t.land,
            roof: t.roof,
            draw: t.draw,
            solid: t.solid,
            occl: t.occl,
            trans: t.trans,
            anim: t.anim,
            shape: e.it.shape,
            frame: e.it.frame,
        }
    }

    /// Do the two boxes' outlines on screen overlap (given that the sprites do)? ScummVM tests
    /// the far and near corners against the outlines' slanted sides.
    fn overlaps(&self, o: &Sorted) -> bool {
        let top = (self.sx_top - o.sx_bot, self.sy_top - o.sy_bot);
        let bot = (self.sx_bot - o.sx_top, self.sy_bot - o.sy_top);
        let clear = self.sx_right <= o.sx_left
            || self.sx_left >= o.sx_right
            || top.0 + top.1 * 2 >= 0
            || -top.0 + top.1 * 2 >= 0
            || bot.0 - bot.1 * 2 >= 0
            || -bot.0 - bot.1 * 2 >= 0;
        !clear
    }
}

/// The original's order for two things (DLASM.ASM DL_ItemNode::compare): Some(true) if `a` goes
/// over `b`, Some(false) under, None if it gives none. Apart unless the boxes' outlines overlap
/// along x - z, y - z and x - y (touching is apart); then clearly apart in x, in y, in z; then
/// the kind marked to go over; then the larger depth (x - xd) + (y - yd) + 2z.
fn original(a: &Sorted, b: &Sorted) -> Option<bool> {
    let ([ax, ay, az, axd, ayd, azd], [bx, by, bz, bxd, byd, bzd]) = (a.q, b.q);
    // (Each outline from its far end to its near end, along x - z, y - z, and x - y.)
    let apart = |(a0, a1): (i32, i32), (b0, b1): (i32, i32)| a0 >= b1 || a1 <= b0;
    if apart((ax - az - axd - azd, ax - az), (bx - bz - bxd - bzd, bx - bz))
        || apart((ay - az - ayd - azd, ay - az), (by - bz - byd - bzd, by - bz))
        || apart((ax - axd - ay, ax - ay + ayd), (bx - bxd - by, bx - by + byd))
    {
        return None;
    }
    for (p, pd, o, od) in [(ax, axd, bx, bxd), (ay, ayd, by, byd)] {
        if p - pd >= o {
            return Some(true);
        }
        if p <= o - od {
            return Some(false);
        }
    }
    if az >= bz + bzd && az + azd > bz {
        return Some(true);
    }
    if az + azd <= bz && az < bz + bzd {
        return Some(false);
    }
    if a.over != b.over {
        return Some(a.over);
    }
    let (da, db) = (ax - axd + ay - ayd + 2 * az, bx - bxd + by - byd + 2 * bz);
    (da != db).then_some(da > db)
}

/// Is `a` drawn before `b`? The original's order when it gives one both ways round (one over,
/// the other under); else (apart, or each over the other) ours: the outlines must overlap and
/// [`below`] decides.
fn before(a: &Sorted, b: &Sorted) -> bool {
    match (original(a, b), original(b, a)) {
        (Some(false), Some(true)) => true,
        (Some(true), Some(false)) => false,
        _ => b.overlaps(a) && below(a, b),
    }
}

/// Is `a` drawn before (behind) `b`, the two overlapping on screen? ScummVM's SortItem::below
/// for U8: clearly apart in z, y or x (boxes flat in y or x compared to the 32-unit footpad,
/// z with 8 units' slack), then flats, roofs and the rest by kind and position.
fn below(a: &Sorted, b: &Sorted) -> bool {
    // Clearly in z.
    if a.flat && b.flat {
        if a.z != b.z {
            return a.z < b.z;
        }
    } else {
        if a.z_top <= b.z {
            return true;
        }
        if a.z >= b.z_top {
            return false;
        }
    }
    // Clearly in y.
    let (y_flat_a, y_flat_b) = (a.y_far == a.y, b.y_far == b.y);
    if y_flat_a && y_flat_b {
        if a.y / 32 != b.y / 32 {
            return a.y < b.y;
        }
    } else {
        if a.y <= b.y_far {
            return true;
        }
        if a.y_far >= b.y {
            return false;
        }
    }
    // Clearly in x.
    let (x_flat_a, x_flat_b) = (a.x_left == a.x, b.x_left == b.x);
    if x_flat_a && x_flat_b {
        if a.x / 32 != b.x / 32 {
            return a.x < b.x;
        }
    } else {
        if a.x <= b.x_left {
            return true;
        }
        if a.x_left >= b.x {
            return false;
        }
    }
    // In z, with slack.
    if a.z_top - 8 <= b.z && a.z < b.z_top - 8 {
        return true;
    }
    if a.z >= b.z_top - 8 && a.z_top - 8 > b.z {
        return false;
    }
    // Flat in y against not.
    if y_flat_a != y_flat_b {
        if a.y / 32 <= b.y_far / 32 {
            return true;
        }
        if a.y_far / 32 >= b.y / 32 {
            return false;
        }
        let (ca, cb) = ((a.y_far / 32 + a.y / 32) / 2, (b.y_far / 32 + b.y / 32) / 2);
        if ca != cb {
            return ca < cb;
        }
    }
    // Flat in x against not.
    if x_flat_a != x_flat_b {
        if a.x / 32 <= b.x_left / 32 {
            return true;
        }
        if a.x_left / 32 >= b.x / 32 {
            return false;
        }
        let (ca, cb) = ((a.x_left / 32 + a.x / 32) / 2, (b.x_left / 32 + b.x / 32) / 2);
        if ca != cb {
            return ca < cb;
        }
    }
    // Flat things (in z).
    if a.flat || b.flat {
        if a.z != b.z {
            return a.z < b.z;
        }
        // First: flats, then the opaque, still, drawn, solid, occluding, big squares.
        for (p, q) in [
            (a.flat, b.flat),
            (!a.trans, !b.trans),
            (!a.anim, !b.anim),
            (a.draw, b.draw),
            (a.solid, b.solid),
            (a.occl, b.occl),
            (a.big_square, b.big_square),
        ] {
            if p != q {
                return p;
            }
        }
    }
    if a.x == b.x && a.y == b.y && a.trans != b.trans {
        return !a.trans;
    }
    // A kind marked to go over (byte 5 bit 0x40: rugs, pentagrams, curtains) goes over one that
    // isn't. (The original's compare, asked first in `before`, has this straight after its box
    // tests; here it only settles pairs that compare leaves open. Fire under a roof stays under
    // it because from outside the original doesn't draw it at all: see `Hidden`.)
    if a.over != b.over {
        return b.over;
    }
    // Land before roof; roofs first.
    if a.land && b.land && a.roof != b.roof {
        return !a.roof;
    }
    if a.roof != b.roof {
        return a.roof;
    }
    if a.z != b.z {
        return a.z < b.z;
    }
    // (ScummVM's next rule puts what's further right on screen first. Two things flat in y on
    // the same plane (pictures side by side on a wall) DOS draws nearer, larger x, last: the
    // tapestries on map 41 at x 18751 and 18815. Those go on to the x + y order below.)
    let same_plane = y_flat_a && y_flat_b && a.y == b.y;
    if !same_plane && (x_flat_a || x_flat_b || y_flat_a || y_flat_b) {
        // Further right on screen first; then higher on screen.
        if a.sx_left != b.sx_left {
            return a.sx_left > b.sx_left;
        }
        if a.sy_bot != b.sy_bot {
            return a.sy_bot < b.sy_bot;
        }
    }
    (a.x + a.y, a.x_left + a.y_far, a.y, a.x, a.shape, a.frame)
        < (b.x + b.y, b.x_left + b.y_far, b.y, b.x, b.shape, b.frame)
}

/// Where entry `idx`'s sprite goes on screen (with any weapon drawn over it); nowhere if it's
/// inside a container.
fn place(gd: &GameData, world: &World, idx: usize) -> [i32; 4] {
    let e = world.entry(idx);
    if e.parent.is_some() {
        return NO_RECT;
    }
    let Some(r) = sprite_rect(gd, &e.it, e.traits.anim) else { return NO_RECT };
    match world.overlay(world.id(idx)).and_then(|o| overlay_rect(gd, &e.it, o)) {
        Some(w) => {
            let (x0, y0) = (r[0].min(w[0]), r[1].min(w[1]));
            [x0, y0, (r[0] + r[2]).max(w[0] + w[2]) - x0, (r[1] + r[3]).max(w[1] + w[3]) - y0]
        }
        None => r,
    }
}

/// Screen rect of a weapon drawn over `it`.
fn overlay_rect(gd: &GameData, it: &Item, o: Overlay) -> Option<[i32; 4]> {
    let (sx, sy) = project(it.x, it.y, it.z);
    let f = gd.shapes.frame(o.shape, o.frame).filter(|f| f.width > 0)?;
    Some([sx + o.dx + f.left(o.flip), sy + o.dy - f.yoff, f.width as i32, f.height as i32])
}

/// What the roof hides (OCCLUDE.C Zbuffer): ground in 32-unit cells as seen along the view
/// (a point (x, y, z) in cell ((x - 4z) >> 5, (y - 4z) >> 5)), each holding the base height of
/// the highest fixed, occluding thing drawn over it whole. Something all of whose cells hold a
/// height above its own base isn't drawn: under a roof, seen from outside.
#[derive(Default)]
struct Hidden {
    /// What it was made for: the world, the cut and whether roofs show.
    made: Option<(u64, Option<i32>, bool)>,
    cells: HashMap<(i32, i32), i32>,
    /// Each thing's answer, by index (0 not known yet, 1 shown, 2 hidden), till it moves.
    known: Vec<u8>,
}

/// The type's own size (x and y not turned for a mirrored thing; a z size of 0 counts 1 unless
/// FIXED), and whether it's FIXED.
fn own_size(gd: &GameData, shape: u32) -> ((i32, i32, i32), bool) {
    let si = gd.typeflags.get(shape);
    let (fixed, (x, y, z)) = (si.has(flag::FIXED), si.dims());
    ((x, y, if z == 0 && !fixed { 1 } else { z }), fixed)
}

/// Drawn under the cut (and with roofs on or off)? As `in_view` decides it.
fn under_cut(e: &Entry, o: DrawOpts) -> bool {
    !(e.traits.roof && !o.roofs) && !(o.max_z.is_some_and(|z| e.it.z > z) && !e.traits.draw)
}

impl Hidden {
    /// Zbuffer::make: every fixed, occluding thing on the map drawn under the cut marks the
    /// cells wholly under it with its base height.
    fn make(&mut self, gd: &GameData, world: &World, o: DrawOpts) {
        self.made = Some((world.serial(), o.max_z, o.roofs));
        self.cells.clear();
        self.known = vec![0; world.entries().len()];
        for e in world.entries() {
            if !e.present() || e.parent.is_some() || !e.traits.occl || !under_cut(e, o) {
                continue;
            }
            let ((xd, yd, zd), fixed) = own_size(gd, e.it.shape);
            if !fixed {
                continue;
            }
            let (x1, y1) = (e.it.x - 4 * e.it.z - 4 * zd, e.it.y - 4 * e.it.z - 4 * zd);
            for cx in ((x1 - xd) >> 5) + 1..=((x1 + 1) >> 5) - 1 {
                for cy in ((y1 - yd) >> 5) + 1..=((y1 + 1) >> 5) - 1 {
                    let h = self.cells.entry((cx, cy)).or_insert(0);
                    *h = (*h).max(e.it.z);
                }
            }
        }
    }

    /// Is entry `i` hidden (remembered till it moves)?
    fn hides(&mut self, gd: &GameData, world: &World, i: usize) -> bool {
        if i >= self.known.len() {
            self.known.resize(i + 1, 0);
        }
        if self.known[i] == 0 {
            self.known[i] = 1 + self.under_cover(gd, &world.entry(i).it) as u8;
        }
        self.known[i] == 2
    }

    /// Zbuffer::isHidden: every cell under `it` (at least one) holds a height above its base.
    fn under_cover(&self, gd: &GameData, it: &Item) -> bool {
        let ((xd, yd, zd), _) = own_size(gd, it.shape);
        let (x, y) = (it.x - 4 * it.z, it.y - 4 * it.z);
        let (xs, ys) = ((x - 4 * zd - xd + 1) >> 5..=x >> 5, (y - 4 * zd - yd + 1) >> 5..=y >> 5);
        !xs.is_empty()
            && !ys.is_empty()
            && xs.clone().all(|cx| ys.clone().all(|cy| self.cells.get(&(cx, cy)).is_some_and(|&h| h > it.z)))
    }
}

/// Where item `i` is drawn on a canvas at `s` pixels per game pixel looking from `cam`: people to
/// the canvas's pixel (they walk by less than a game pixel), the scenery to whole game pixels,
/// as the original lays it out.
fn drawn_at(world: &World, i: usize, s: i32, cam: (i32, i32)) -> (i32, i32) {
    let e = world.entry(i);
    let it = &e.it;
    let (px, py) = if e.traits.actor {
        let (lx, ly, lz) = world.lag(world.id(i));
        project_fine(it.x + lx, it.y + ly, it.z + lz, s)
    } else {
        let (x, y) = project(it.x, it.y, it.z);
        (x * s, y * s)
    };
    (px - cam.0 * s, py - cam.1 * s)
}

/// [`project`] in 1/`s` game pixels (the same at `s` 1; finer, the rounding goes).
pub fn project_fine(x: i32, y: i32, z: i32, s: i32) -> (i32, i32) {
    (x * s / 4 - y * s / 4, x * s / 8 + y * s / 8 - z * s)
}

pub struct Painter {
    serial: u64,
    rects: Vec<[i32; 4]>,
    grid: HashMap<(i32, i32), Vec<usize>>,
    bounds: [i32; 4],
    hidden: Hidden,
    /// With lights: the lights in and about the last [`Painter::draw`]'s view (in the world).
    pub lights: Vec<crate::Light>,
    /// With lights: what each canvas pixel shows, as 1 + its index in [`Painter::boxes`] (0:
    /// nothing), and the top bit set if it glows by itself (lava, flames).
    pub ids: Vec<u32>,
    /// The boxes of the things drawn (world units: low x, y, z, 0, then high x, y, z, 0).
    pub boxes: Vec<[f32; 8]>,
    /// The last frame's camera (game pixels at the canvas's top left) and scale.
    pub view: ((i32, i32), i32),
}

impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}

impl Painter {
    pub fn new() -> Self {
        Self {
            serial: 0,
            rects: vec![],
            grid: HashMap::new(),
            bounds: [0; 4],
            hidden: Hidden::default(),
            lights: vec![],
            ids: vec![],
            boxes: vec![],
            view: ((0, 0), 1),
        }
    }

    /// Screen extent of the map when it was indexed ([x0, y0, x1, y1], hidden items excluded).
    pub fn bounds(&self) -> [i32; 4] {
        self.bounds
    }
    pub fn centre(&self) -> (i32, i32) {
        ((self.bounds[0] + self.bounds[2]) / 2, (self.bounds[1] + self.bounds[3]) / 2)
    }

    fn file(&mut self, idx: usize) {
        for c in cells(self.rects[idx], CELL) {
            self.grid.entry(c).or_default().push(idx);
        }
    }
    fn unfile(&mut self, idx: usize) {
        for c in cells(self.rects[idx], CELL) {
            if let Some(v) = self.grid.get_mut(&c) {
                v.retain(|&i| i != idx);
            }
        }
    }

    fn rebuild(&mut self, gd: &GameData, world: &World) {
        self.serial = world.serial();
        self.grid.clear();
        self.rects = (0..world.entries().len()).map(|i| place(gd, world, i)).collect();
        (0..self.rects.len()).for_each(|i| self.file(i));
        let mut b = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        for (e, r) in world.entries().iter().zip(&self.rects) {
            if e.shown() && *r != NO_RECT {
                b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[0] + r[2]), b[3].max(r[1] + r[3])];
            }
        }
        self.bounds = if b[0] > b[2] { [0; 4] } else { b };
    }

    /// Catch up with changes in the world. Returns true if anything changed inside `view`
    /// ([x, y, w, h], unscaled screen) — i.e. whether a redraw is needed.
    pub fn sync(&mut self, gd: &GameData, world: &mut World, view: [i32; 4]) -> bool {
        if world.serial() != self.serial {
            world.take_dirty();
            self.rebuild(gd, world);
            return true;
        }
        let mut visible = false;
        for idx in world.take_dirty() {
            if world.entry(idx).traits.occl {
                self.hidden.made = None; // (a fixed occluder may have come, gone or moved)
            }
            if let Some(k) = self.hidden.known.get_mut(idx) {
                *k = 0;
            }
            let new = place(gd, world, idx);
            if idx >= self.rects.len() {
                self.rects.resize(idx + 1, NO_RECT);
            }
            let old = self.rects[idx];
            visible |= overlap(&old, &view) || overlap(&new, &view);
            if old != new {
                self.unfile(idx);
                self.rects[idx] = new;
                self.file(idx);
            }
        }
        visible
    }

    /// Screen rect of an item's sprite as last synced (None inside a container: not on the map).
    pub fn rect(&self, world: &World, id: ObjId) -> Option<[i32; 4]> {
        world.index(id).and_then(|i| self.rects.get(i)).copied().filter(|r| *r != NO_RECT)
    }

    /// Indices of shown items whose rect touches `view`, in a stable order. Out of the game's
    /// editor view, what the roof hides isn't among them (CAMERA.C add_items_to_list).
    fn in_view(&mut self, gd: &GameData, world: &World, view: [i32; 4], o: DrawOpts) -> Vec<usize> {
        if !o.editor && self.hidden.made != Some((world.serial(), o.max_z, o.roofs)) {
            self.hidden.make(gd, world, o);
        }
        let mut seen = vec![false; self.rects.len()];
        let mut v: Vec<usize> = cells(view, CELL)
            .flat_map(|c| self.grid.get(&c).into_iter().flatten().copied())
            .filter(|&i| !std::mem::replace(&mut seen[i], true))
            .filter(|&i| {
                let e = world.entry(i);
                // Editor view also shows eggs, markers and invisible items.
                (if o.editor { e.present() } else { e.shown() || unseen(world, i) })
                    && overlap(&self.rects[i], &view)
                    && under_cut(e, o)
            })
            .collect();
        if !o.editor {
            v.retain(|&i| !self.hidden.hides(gd, world, i));
        }
        // (ScummVM's list order: lower first, flats before the rest at a height.)
        v.sort_unstable_by_key(|&i| {
            let e = world.entry(i);
            (e.it.z, e.z1 != e.it.z, e.it.x + e.it.y, i)
        });
        v
    }

    /// Painter's order for a set of items (DFS: everything below an item is painted first).
    fn sort(&self, gd: &GameData, world: &World, vis: &[usize]) -> Vec<usize> {
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (k, &i) in vis.iter().enumerate() {
            cells(self.rects[i], SORT_CELL).for_each(|c| grid.entry(c).or_default().push(k));
        }
        let boxes: Vec<Sorted> = vis.iter().map(|&i| Sorted::of(gd, world.entry(i))).collect();
        let mut state = vec![0u8; vis.len()];
        let mut order = Vec::with_capacity(vis.len());
        for root in 0..vis.len() {
            let mut stack = vec![(root, false)];
            while let Some((k, done)) = stack.pop() {
                if done {
                    state[k] = 2;
                    order.push(vis[k]);
                    continue;
                }
                if state[k] != 0 {
                    continue;
                }
                state[k] = 1;
                stack.push((k, true));
                let (me, mr) = (&boxes[k], &self.rects[vis[k]]);
                let mut deps: Vec<usize> = cells(*mr, SORT_CELL)
                    .flat_map(|c| grid.get(&c).into_iter().flatten().copied())
                    .filter(|&j| j != k && state[j] == 0 && overlap(mr, &self.rects[vis[j]]) && before(&boxes[j], me))
                    .collect();
                deps.sort_unstable();
                deps.dedup();
                stack.extend(deps.into_iter().rev().map(|j| (j, false)));
            }
        }
        order
    }

    /// Draw the world with `cam` (unscaled screen coords) at the canvas's top-left. The canvas is
    /// in sprite-cache pixels (`cache.scale` per game pixel).
    pub fn draw(
        &mut self,
        gd: &GameData,
        world: &mut World,
        cache: &mut SpriteCache,
        cam: (i32, i32),
        canvas: &mut Canvas,
        opts: DrawOpts,
    ) {
        let s = cache.scale as i32;
        let view = [cam.0, cam.1, canvas.w.div_ceil(s as u32) as i32, canvas.h.div_ceil(s as u32) as i32];
        self.sync(gd, world, view);
        cache.begin_frame();
        canvas.fill([0, 0, 0, 255]);
        self.lights.clear();
        (self.view, self.boxes) = ((cam, s), vec![]);
        self.ids.clear();
        if opts.lights {
            self.ids.resize((canvas.w * canvas.h) as usize, 0);
        }
        let vis = self.in_view(gd, world, view, opts);
        for i in self.sort(gd, world, &vis) {
            let e = world.entry(i);
            let it = &e.it;
            let Some(sp) = cache.get(gd, it.shape, it.frame, it.flags & FLIPPED != 0) else { continue };
            let (px, py) = drawn_at(world, i, s, cam);
            let ghost = unseen(world, i) && !opts.editor;
            let draw = |canvas: &mut Canvas, sp: &crate::Sprite, x, y| match ghost {
                true => canvas.recolour(sp, x, y, |c| gd.xform.unseen(&gd.palette, c)),
                false => canvas.blit(sp, x, y),
            };
            draw(canvas, &sp, px - sp.xoff, py - sp.yoff);
            let mut tag = 0;
            if opts.lights && !ghost {
                let (lo, hi) = world_box(world, i);
                self.boxes.push([lo[0], lo[1], lo[2], 0.0, hi[0], hi[1], hi[2], 0.0]);
                tag = self.boxes.len() as u32 | (crate::light::glows(it.shape, it.frame) as u32) << 31;
                mark(&mut self.ids, canvas.w, &sp, px - sp.xoff, py - sp.yoff, tag);
            }
            if let Some(o) = world.overlay(world.id(i)) {
                if let Some(wp) = cache.get(gd, o.shape, o.frame, o.flip) {
                    draw(canvas, &wp, px + o.dx * s - wp.xoff, py + o.dy * s - wp.yoff);
                    if tag != 0 {
                        mark(&mut self.ids, canvas.w, &wp, px + o.dx * s - wp.xoff, py + o.dy * s - wp.yoff, tag);
                    }
                }
            }
        }
        // The lights: those in view, and those just outside whose glow reaches in (so it doesn't
        // pop in when they come into view: a world reach R spans at most R √2 / 4 game pixels
        // across the screen, and R up and down it).
        if !opts.lights {
            return;
        }
        let reach = crate::light::REACH as f32 * crate::light::WORLD_PER_PIXEL;
        let (mx, my) = ((reach * 0.36) as i32, reach as i32 + 8);
        for i in self.in_view(gd, world, [view[0] - mx, view[1] - my, view[2] + 2 * mx, view[3] + 2 * my], opts) {
            let it = &world.entry(i).it;
            let Some((r, rgb, flame, down)) = crate::light::of(it.shape, it.frame) else { continue };
            if unseen(world, i) && !opts.editor {
                continue;
            }
            let Some(sp) = cache.get(gd, it.shape, it.frame, it.flags & FLIPPED != 0) else { continue };
            let (_, py) = drawn_at(world, i, s, cam);
            // (Over the middle of its footprint, as high as its sprite shows the light above that,
            // and at least a little over its base, so what lies level with it is lit too.)
            let y = (py - sp.yoff) as f32 + sp.h as f32 * down;
            let (lo, hi) = world_box(world, i);
            let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
            let base = crate::light::to_screen(mid).1 - cam.1 as f32;
            let up = ((base * s as f32 - y) / s as f32).max(crate::light::LIFT);
            let at = [mid[0], mid[1], lo[2] + up];
            let reach = r * crate::light::WORLD_PER_PIXEL;
            let wall = crate::light::wall_behind((lo, hi), &self.boxes);
            self.lights.push(crate::Light { at, reach, rgb, flame, id: world.id(i) as u32, wall });
        }
    }

    /// The order things in `view` (screen rect) are drawn in, first to last (for checking the
    /// sort).
    pub fn order(&mut self, gd: &GameData, world: &mut World, view: [i32; 4], opts: DrawOpts) -> Vec<ObjId> {
        self.sync(gd, world, view);
        let vis = self.in_view(gd, world, view, opts);
        self.sort(gd, world, &vis).into_iter().map(|i| world.id(i)).collect()
    }

    /// Must `a` be drawn before `b` (they overlap and the rules put `b` over)? For tests and tools.
    pub fn draws_before(gd: &GameData, world: &World, a: ObjId, b: ObjId) -> bool {
        let (Some(i), Some(j)) = (world.index(a), world.index(b)) else { return false };
        before(&Sorted::of(gd, world.entry(i)), &Sorted::of(gd, world.entry(j)))
    }

    /// Items under screen point (sx, sy), topmost first. `exact`: only where the sprite is opaque.
    pub fn pick_all(
        &mut self,
        gd: &GameData,
        world: &mut World,
        sx: i32,
        sy: i32,
        exact: bool,
        opts: DrawOpts,
    ) -> Vec<ObjId> {
        let view = [sx, sy, 1, 1];
        self.sync(gd, world, view);
        let vis = self.in_view(gd, world, view, opts);
        self.sort(gd, world, &vis)
            .into_iter()
            .rev()
            .filter(|&i| !exact || hit(gd, &world.entry(i).it, sx, sy))
            .map(|i| world.id(i))
            .collect()
    }

    /// The topmost item drawn at screen point (sx, sy).
    pub fn pick(&mut self, gd: &GameData, world: &mut World, sx: i32, sy: i32, opts: DrawOpts) -> Option<ObjId> {
        self.pick_all(gd, world, sx, sy, true, opts).into_iter().next()
    }

    /// What the pointer finds at screen point (sx, sy), topmost first: as `pick_all`, but
    /// clicked through what's flagged so (fire fields and globes, webs, lava: DLITEM.C is_target),
    /// for looking, using, dragging, dropping, aiming and targeting spells.
    pub fn targets(&mut self, gd: &GameData, world: &mut World, sx: i32, sy: i32, opts: DrawOpts) -> Vec<ObjId> {
        let mut v = self.pick_all(gd, world, sx, sy, true, opts);
        v.retain(|&id| world.get(id).is_some_and(|it| gd.typeflags.get(it.shape).flags & flag::IGNORE == 0));
        v
    }

    /// The topmost of `targets`.
    pub fn target(&mut self, gd: &GameData, world: &mut World, sx: i32, sy: i32, opts: DrawOpts) -> Option<ObjId> {
        self.targets(gd, world, sx, sy, opts).into_iter().next()
    }
}

/// Entry `i`'s box in the world as it's drawn (an actor where it's shown between steps).
fn world_box(world: &World, i: usize) -> ([f32; 3], [f32; 3]) {
    let (b, e) = (world.entry(i).bounds(), world.entry(i));
    let (lx, ly, lz) = if e.traits.actor { world.lag(world.id(i)) } else { (0, 0, 0) };
    let lo = [b.x0 + lx, b.y0 + ly, b.z0 + lz].map(|v| v as f32);
    let hi = [b.x1 + lx, b.y1 + ly, b.z1 + lz].map(|v| v as f32);
    (lo, hi)
}

/// Tag the pixels `sp` covers at (x, y) on a canvas `w` wide (the opaque ones, and those more
/// than half covered: what shows).
fn mark(tags: &mut [u32], w: u32, sp: &crate::Sprite, x: i32, y: i32, tag: u32) {
    let (w, h) = (w as i32, (tags.len() / w.max(1) as usize) as i32);
    let row = |r: u32| (0..h).contains(&(y + r as i32)).then(|| ((y + r as i32) * w) as usize);
    for &(r, a, b) in &sp.runs {
        let (a, b) = ((x + a as i32).max(0), (x + b as i32).min(w));
        if let Some(d) = row(r).filter(|_| a < b) {
            tags[d + a as usize..d + b as usize].fill(tag);
        }
    }
    for &(r, c) in &sp.blends {
        let dx = x + c as i32;
        if let Some(d) = row(r).filter(|_| (0..w).contains(&dx) && sp.rgba[((r * sp.w + c) * 4 + 3) as usize] >= 128) {
            tags[d + dx as usize] = tag;
        }
    }
}
