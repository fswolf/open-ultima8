//! Movement and collision: what fits where, sweeping things through the air, stepping
//! actors over floors and up ledges, and where things can be (canExistAt).
use super::*;

/// canExistAt's flags (MOTRAK.H): may stand on land, on water, needs nothing under it, may drop
/// up to 9 onto a floor.
pub mod exist {
    pub const LAND: u8 = 0x01;
    pub const SEA: u8 = 0x02;
    pub const FLOATS: u8 = 0x04;
    pub const DROPS: u8 = 0x08;
}

/// Which corners of a footprint rest on land ([`World::land_support`]).
pub mod corner {
    pub const NE: u8 = 1;
    pub const SE: u8 = 2;
    pub const SW: u8 = 4;
    pub const NW: u8 = 8;
    /// Two opposite corners: he stands.
    pub fn supported(c: u8) -> bool {
        c & (NW | SE) == NW | SE || c & (NE | SW) == NE | SW
    }
    /// Only the two corners on one side (east, west, north or south).
    pub fn one_side(c: u8) -> bool {
        c != 0 && [NE | SE, SW | NW, NE | NW, SE | SW].iter().any(|&s| c & !s == 0)
    }
}

impl World {
    /// The corners ([`corner`]) of `id`'s footprint with its base at `at` that rest on something
    /// solid and land (GRAVITY.C ItemSupport::figureInfo; COLBUF.C: a thing not land counts as
    /// not solid). Its footprint is halved on x and y; each such thing under it marks the
    /// corners it reaches. Only tops at the base count; `near`, tops up to 9 lower too, as long
    /// as one is at the base. At height 0 he's on the ground: all of them.
    pub fn land_support(&self, gd: &GameData, id: ObjId, (x, y, z): (i32, i32, i32), near: bool) -> u8 {
        use corner::*;
        if z <= 0 {
            return NE | SE | SW | NW;
        }
        let Some(i) = self.index(id) else { return 0 };
        let flipped = self.entries[i].it.flags & item_flag::FLIPPED != 0;
        let (dx, dy, _) = gd.typeflags.get(self.entries[i].it.shape).footpad(flipped);
        let (x0, y0) = (x - dx + 1, y - dy + 1);
        let (mx, my) = ((x0 + x) >> 1, (y0 + y) >> 1);
        let (mx2, my2) = ((x0 + x + 1) >> 1, (y0 + y + 1) >> 1);
        let (mut c, mut touching, low) = (0, false, if near { z - 9 } else { z });
        for j in self.near(x0 - 1, y0 - 1, x, y).filter(|&j| j != i) {
            let (p, b) = (&self.entries[j], self.entries[j].bounds());
            if !p.present() || p.marker() || !(p.traits.solid && p.traits.land) || !(low..=z).contains(&b.z1) {
                continue;
            }
            if b.x1 < x0 || b.y1 < y0 || b.x0 >= x || b.y0 >= y {
                continue;
            }
            touching |= b.z1 == z;
            // (Its near edges are x0 + 1 and y0 + 1, as the footprint's.)
            let (w, e, n, s) = (b.x0 < mx, b.x1 >= mx2, b.y0 < my, b.y1 >= my2);
            let k = |on: bool, corner: u8| if on { corner } else { 0 };
            c |= k(w && n, NW) | k(w && s, SW) | k(e && n, NE) | k(e && s, SE);
        }
        if touching {
            c
        } else {
            0
        }
    }

    /// Would `id` fit with its base at (x, y, z): nothing solid in the way, something to rest on?
    pub fn fits(&self, gd: &GameData, id: ObjId, at: (i32, i32, i32)) -> bool {
        let Some(i) = self.index(id) else { return false };
        let (blocked, resting) = self.room(gd, self.entries[i].it.shape, at, Some(i));
        !blocked && resting
    }

    /// The point of `id` that shows at (`sx`, `sy`) on the screen (game pixels, as
    /// `u8render::project` puts things), and whether it's on its top (CAMERA.C
    /// ScreenToWorldCoords: at the top's height, unless that's past its front corner; then back
    /// along the line of sight, down its side, and not on top).
    pub fn point_on(&self, id: ObjId, sx: i32, sy: i32) -> Option<((i32, i32, i32), bool)> {
        let b = self.entries.get(self.index(id)?)?.bounds();
        let (x, y, z) = (2 * sx + 4 * (sy + b.z1), 4 * (sy + b.z1) - 2 * sx, b.z1);
        let d = (x - b.x1).max(y - b.y1);
        Some(match d {
            d if d < 0 => ((x, y, z), true),
            d if z >= d >> 2 => ((x - d, y - d, z - (d >> 2)), false),
            _ => ((x, y, z), false),
        })
    }

    /// Is there room for `id` with its base at `at` (nothing solid in the way, resting or not)?
    pub fn room_for(&self, gd: &GameData, id: ObjId, at: (i32, i32, i32)) -> bool {
        self.index(id).is_some_and(|i| !self.room(gd, self.entries[i].it.shape, at, Some(i)).0)
    }

    /// Could `id` play `action` facing `dir` from where it stands — every frame's move (ANIM.DAT:
    /// rise, and 4 × its forward step) clear, ending on something? Where it ends up, if so.
    /// (ScummVM's tryAnim; climbing checks each height this way.)
    pub fn anim_fits(&self, gd: &GameData, id: ObjId, action: usize, dir: usize) -> Option<(i32, i32, i32)> {
        let i = self.index(id)?;
        let at = self.anim_trial(gd, id, action, dir, false)?;
        self.room(gd, self.entries[i].it.shape, at, Some(i)).1.then_some(at)
    }

    /// [`anim_fits`](Self::anim_fits) without asking for something to rest on at the end:
    /// played as a trial, where it ends if no frame is in the way. `moving`: as the original moves
    /// (MOTRAK.C), what it starts inside left out and the whole height a frame passes through
    /// counted; else each frame's box tested where it ends.
    pub fn anim_trial(
        &self,
        gd: &GameData,
        id: ObjId,
        action: usize,
        dir: usize,
        moving: bool,
    ) -> Option<(i32, i32, i32)> {
        let i = self.index(id)?;
        let it = self.entries[i].it;
        let frames = gd.anims.get(it.shape, action)?.frames.get(dir)?;
        let b = self.entries[i].bounds();
        let inside: Vec<usize> = match moving {
            true => {
                self.near(b.x0, b.y0, b.x1, b.y1).filter(|&j| j != i && self.entries[j].bounds().overlaps(&b)).collect()
            }
            false => vec![],
        };
        let mut at = (it.x, it.y, it.z);
        for f in frames {
            let fwd = 4 * f.ddir as i32;
            let q = (at.0 + crate::geom::DIRS[dir].0 * fwd, at.1 + crate::geom::DIRS[dir].1 * fwd, at.2 + f.dz as i32);
            let blocked = match moving {
                true => self.blocker(gd, it.shape, q, at.2, i, &inside).is_some(),
                false => self.room(gd, it.shape, q, Some(i)).0,
            };
            if blocked {
                return None;
            }
            at = q;
        }
        Some(at)
    }

    /// ScummVM's Item::ascend: `id` rises (or sinks) by `dz`, as far as it can, carrying what
    /// rests on it (not fixed things): each put back `dz` higher if there's room, else where it
    /// was. Whether it went all the way, and what was left where it was on the way down (to
    /// fall).
    pub fn ascend(&mut self, gd: &GameData, id: ObjId, dz: i32) -> (bool, Vec<ObjId>) {
        let Some(it) = self.get(id).filter(|_| dz != 0) else { return (dz == 0, vec![]) };
        let fixed = |w: &Self, o: ObjId| w.get(o).is_none_or(|i| gd.typeflags.get(i.shape).has(flag::FIXED));
        let riders: Vec<ObjId> =
            self.search_surface(id, true, false, false).into_iter().filter(|&o| !fixed(self, o)).collect();
        let was: Vec<(ObjId, Item)> = riders.iter().filter_map(|&o| Some((o, self.get(o)?))).collect();
        for &(o, _) in &was {
            self.set_void(o, true); // (out of the way while it moves)
        }
        let all_the_way = self.sweep(gd, id, (it.x, it.y, it.z + dz)).is_none();
        let moved = self.get(id).map_or(0, |now| now.z - it.z);
        let mut left = vec![];
        for (o, r) in was {
            let i = self.index(o).unwrap();
            let to = (r.x, r.y, r.z + moved);
            if !self.room(gd, r.shape, to, Some(i)).0 {
                self.move_to_map(gd, o, to);
            } else {
                self.move_to_map(gd, o, (r.x, r.y, r.z));
                if dz < 0 {
                    left.push(o);
                }
            }
        }
        (all_the_way, left)
    }

    /// Is there room for something of `shape` with its base at `at` (nothing solid in the
    /// way; it may hang in the air)? Only solid things need room: as ScummVM's isValidPosition,
    /// something blocks only if both are solid (a drowned Avatar's ripples spread over its body).
    pub fn clear_at(&self, gd: &GameData, shape: u32, at: (i32, i32, i32)) -> bool {
        gd.typeflags.get(shape).flags & u8data::typeflag::flag::SOLID == 0 || !self.room(gd, shape, at, None).0
    }

    /// The original's canExistAt (MOTRAK.C, its support test in MOTCHECK.ASM): room for something
    /// of `shape` at `at`, `mover` left out; and unless `flags` has [`exist::FLOATS`], standing on
    /// something. What's under the footprint with its top at the base (or up to 9 lower, with
    /// [`exist::DROPS`]) bears it if it's solid with a surface the mover may stand on (land,
    /// water, by the flags); a surface it may not stand on refuses the place outright.
    pub fn can_exist_at(
        &self,
        gd: &GameData,
        shape: u32,
        at: (i32, i32, i32),
        flags: u8,
        mover: Option<ObjId>,
    ) -> bool {
        use u8data::typeflag::flag::SOLID;
        let skip = mover.and_then(|m| self.index(m));
        let solid = gd.typeflags.get(shape).flags & SOLID != 0;
        if solid && self.room(gd, shape, at, skip).0 {
            return false;
        }
        flags & exist::FLOATS != 0 || self.bearing(gd, shape, at, flags, skip).is_some()
    }

    /// What bears something of `shape` with its base at `at` (MOTCHECK.ASM's support test): how
    /// far below the base the nearest top is (0, or up to 9 with [`exist::DROPS`]) of something
    /// solid under its footprint with a surface it may stand on (land, water, by the flags).
    /// None: nothing does, or a surface it may not stand on is there.
    fn bearing(&self, gd: &GameData, shape: u32, at: (i32, i32, i32), flags: u8, skip: Option<usize>) -> Option<i32> {
        use u8data::typeflag::flag::{LAND, SEA, SOLID};
        // (Surfaces it may not stand on; its footprint turned as `room` turns it.)
        let bad = (if flags & exist::LAND != 0 { 0 } else { LAND }) | (if flags & exist::SEA != 0 { 0 } else { SEA });
        let me = skip.map(|j| &self.entries[j].it);
        let flipped = me.is_some_and(|it| it.shape == shape && it.flags & item_flag::FLIPPED != 0);
        let (x, y, z) = at;
        let (dx, dy, _) = gd.typeflags.get(shape).footpad(flipped);
        let b = Bounds { x0: x - dx, y0: y - dy, z0: z, x1: x, y1: y, z1: z };
        let gap = if flags & exist::DROPS != 0 { 9 } else { 0 };
        let under = self.near(b.x0, b.y0, b.x1, b.y1).filter(|&j| Some(j) != skip).map(|j| &self.entries[j]);
        let (mut held, mut refused) = (None, false);
        for p in
            under.filter(|p| p.present() && !p.marker() && (z - gap..=z).contains(&p.z1) && p.bounds().overlaps_xy(&b))
        {
            let f = gd.typeflags.get(p.it.shape).flags;
            refused |= f & bad != 0;
            if f & SOLID != 0 && f & (LAND | SEA) & !bad != 0 {
                held = Some(held.map_or(z - p.z1, |h: i32| h.min(z - p.z1)));
            }
        }
        held.filter(|_| !refused)
    }

    /// Where a shift aside of `id` from `from` to `to` (on one level) ends, as the original tests
    /// it before a step (ANIMPRIM.C initialize, MOTRAK.C's tryMove on land, no step up): one
    /// move straight there, stopped by anything solid it meets (not what it already stands
    /// in), onto land at its height or up to 9 lower, where it settles if there's room. None:
    /// it won't go.
    pub fn shift_to(
        &self,
        gd: &GameData,
        id: ObjId,
        from: (i32, i32, i32),
        to: (i32, i32, i32),
    ) -> Option<(i32, i32, i32)> {
        let i = self.index(id)?;
        let e = &self.entries[i];
        let b = e.bounds().shifted(from.0 - e.it.x, from.1 - e.it.y, from.2 - e.it.z);
        let inside: Vec<usize> =
            self.near(b.x0, b.y0, b.x1, b.y1).filter(|&j| j != i && self.entries[j].bounds().overlaps(&b)).collect();
        let n = (to.0 - from.0).abs().max((to.1 - from.1).abs()).max(1);
        let at = |k: i32| (from.0 + (to.0 - from.0) * k / n, from.1 + (to.1 - from.1) * k / n, from.2);
        if (1..=n).any(|k| self.blocker(gd, e.it.shape, at(k), from.2, i, &inside).is_some()) {
            return None;
        }
        let gap = self.bearing(gd, e.it.shape, to, exist::LAND | exist::DROPS, Some(i))?;
        let low = (to.0, to.1, to.2 - gap);
        Some(if gap > 0 && !self.room(gd, e.it.shape, low, Some(i)).0 { low } else { to })
    }

    /// The first solid thing in the way of something of `shape` moving to `at` from height
    /// `from_z` (the whole height it passes through counts: floors are flat), ignoring entry `skip`.
    fn blocker(
        &self,
        gd: &GameData,
        shape: u32,
        (x, y, z): (i32, i32, i32),
        from_z: i32,
        skip: usize,
        inside: &[usize],
    ) -> Option<usize> {
        let flipped =
            self.entries.get(skip).is_some_and(|e| e.it.shape == shape && e.it.flags & item_flag::FLIPPED != 0);
        let (dx, dy, dz) = gd.typeflags.get(shape).footpad(flipped);
        let to = Bounds { x0: x - dx, y0: y - dy, z0: z.min(from_z), x1: x, y1: y, z1: z.max(from_z) + dz.max(1) };
        self.near(to.x0, to.y0, to.x1, to.y1).filter(|&j| j != skip && !inside.contains(&j)).find(|&j| {
            let p = &self.entries[j];
            p.physical() && p.traits.solid && p.bounds().overlaps_xy(&to) && p.z1 > to.z0 && p.it.z < to.z1
        })
    }

    /// Move `id` towards `to` as far as it goes (ScummVM's collideMove, in steps of up to 8
    /// units): None if it got there; else what stopped it and on which axes (1 x, 2 y, 4 z),
    /// the item left just short of it.
    pub fn sweep(&mut self, gd: &GameData, id: ObjId, to: (i32, i32, i32)) -> Option<(ObjId, u8)> {
        let i = self.index(id)?;
        let mut it = self.entries[i].it;
        // What it starts inside doesn't stop it (ScummVM: a thing thrown from the thrower's middle).
        let b = self.entries[i].bounds();
        let inside: Vec<usize> =
            self.near(b.x0, b.y0, b.x1, b.y1).filter(|&j| j != i && self.entries[j].bounds().overlaps(&b)).collect();
        let (at, stopped) = self.sweep_from(gd, it.shape, i, (it.x, it.y, it.z), to, &inside);
        (it.x, it.y, it.z) = at;
        self.set(gd, id, it);
        stopped.map(|(j, dirs)| (self.ids[j], dirs))
    }

    /// A test throw (GRAVITY.C, a flight given a target, as WORLD.C asks before a throw):
    /// something of `shape` leaving `from` at `v` a tick, pulled down by `gravity`, until it
    /// runs into anything (the ground too) or comes within 50 of `to` (the three distances
    /// added), for at most 200 ticks; `skip` (the thing itself, wherever it is) left out.
    /// Where it ends; nothing moves.
    pub fn test_flight(
        &self,
        gd: &GameData,
        (shape, skip): (u32, ObjId),
        from: (i32, i32, i32),
        mut v: (i32, i32, i32),
        gravity: i32,
        to: (i32, i32, i32),
    ) -> (i32, i32, i32) {
        let skip = self.index(skip).unwrap_or(usize::MAX);
        let mut at = from;
        for _ in 0..200 {
            if (at.0 - to.0).abs() + (at.1 - to.1).abs() + (at.2 - to.2).abs() < 50 {
                break;
            }
            let next = (at.0 + v.0, at.1 + v.1, at.2 + v.2);
            v.2 -= gravity;
            let (end, hit) = self.sweep_from(gd, shape, skip, at, (next.0, next.1, next.2.max(0)), &[]);
            at = end;
            if hit.is_some() || next.2 < 0 {
                break;
            }
        }
        at
    }

    /// [`sweep`](Self::sweep) for something of `shape` at `from` (entry `skip`, what it's
    /// `inside` left out): where it gets to, and what stopped it and how (entry, axes).
    fn sweep_from(
        &self,
        gd: &GameData,
        shape: u32,
        i: usize,
        from: (i32, i32, i32),
        to: (i32, i32, i32),
        inside: &[usize],
    ) -> ((i32, i32, i32), Option<(usize, u8)>) {
        let d = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
        let steps = (d.0.abs().max(d.1.abs()).max(d.2.abs()) + 7) / 8;
        let mut at = from;
        let mut stopped = None;
        for k in 1..=steps.max(1) {
            let q = (from.0 + d.0 * k / steps.max(1), from.1 + d.1 * k / steps.max(1), from.2 + d.2 * k / steps.max(1));
            if let Some(j) = self.blocker(gd, shape, q, at.2, i, inside) {
                // Which way(s) the move ran into it.
                let dirs = [(q.0, at.1, at.2), (at.0, q.1, at.2), (at.0, at.1, q.2)]
                    .iter()
                    .enumerate()
                    .filter(|&(_, &p)| p != at && self.blocker(gd, shape, p, at.2, i, inside).is_some())
                    .fold(0u8, |m, (k, _)| m | 1 << k);
                let dirs = if dirs == 0 { 7 } else { dirs };
                // Coming down onto it: settle on its top, not short of it.
                let top = self.entries[j].z1;
                if dirs & 4 != 0
                    && d.2 < 0
                    && (q.2..=at.2).contains(&top)
                    && self.blocker(gd, shape, (at.0, at.1, top), top, i, inside).is_none()
                {
                    at.2 = top;
                }
                stopped = Some((j, dirs));
                break;
            }
            at = q;
        }
        (at, stopped)
    }

    /// Is there room for something of `shape` with its base at `at`, nothing solid there
    /// (MOTRAK.C can_create), `skip` (the thing itself) left out?
    pub fn free_at(&self, gd: &GameData, shape: u32, at: (i32, i32, i32), skip: ObjId) -> bool {
        !self.room(gd, shape, at, self.index(skip)).0
    }

    /// (Something solid in the way, something to rest on) for `shape` at `at`, ignoring entry `skip`.
    fn room(&self, gd: &GameData, shape: u32, (x, y, z): (i32, i32, i32), skip: Option<usize>) -> (bool, bool) {
        let me = skip.map(|j| &self.entries[j].it);
        let flipped = me.is_some_and(|it| it.shape == shape && it.flags & item_flag::FLIPPED != 0);
        let (dx, dy, dz) = gd.typeflags.get(shape).footpad(flipped);
        let to = Bounds { x0: x - dx, y0: y - dy, z0: z, x1: x, y1: y, z1: z + dz.max(1) };
        let near: Vec<&Entry> = self
            .near(to.x0, to.y0, to.x1, to.y1)
            .filter(|&j| Some(j) != skip)
            .map(|j| &self.entries[j])
            .filter(|p| p.physical() && p.bounds().overlaps_xy(&to))
            .collect();
        let blocked = near.iter().any(|p| p.traits.solid && p.z1 > to.z0 && p.it.z < to.z1);
        let resting = near.iter().any(|p| p.underfoot() && p.z1 == z);
        (blocked, resting)
    }

    /// Airborne move of `id` by (dx, dy, dz), unless something solid occupies the new box.
    /// Things already overlapped (e.g. a saved position slightly inside a table) don't block.
    pub fn try_move_air(&self, id: ObjId, dx: i32, dy: i32, dz: i32) -> Option<(i32, i32, i32)> {
        let idx = self.index(id)?;
        let a = &self.entries[idx];
        let now = a.bounds();
        let z = (a.it.z + dz).max(0);
        let to = now.shifted(dx, dy, z - a.it.z);
        let blocked = self
            .near(to.x0, to.y0, to.x1, to.y1)
            .filter(|&i| i != idx)
            .map(|i| &self.entries[i])
            .filter(|p| p.present() && p.traits.solid && !p.marker())
            .any(|p| p.bounds().overlaps(&to) && !p.bounds().overlaps(&now));
        (!blocked).then_some((to.x1, to.y1, z))
    }

    /// Is there anything to come down on under `id` moved (dx, dy) (anything you could stand on,
    /// at whatever depth)? Not off the map's edge, or over a hole in the world.
    pub fn ground_below(&self, id: ObjId, dx: i32, dy: i32) -> bool {
        let Some(idx) = self.index(id) else { return false };
        let a = self.entries[idx].bounds().shifted(dx, dy, 0);
        self.near(a.x0, a.y0, a.x1, a.y1)
            .filter(|&i| i != idx)
            .map(|i| &self.entries[i])
            .any(|p| p.physical() && p.underfoot() && p.bounds().overlaps_xy(&a) && p.z1 <= a.z0 + STEP)
    }

    /// Is `id` standing on something: a top exactly at its feet under it (or the ground, at 0)?
    pub fn on_a_top(&self, id: ObjId) -> bool {
        let Some(idx) = self.index(id) else { return false };
        let a = self.entries[idx].bounds();
        a.z0 <= 0
            || self
                .near(a.x0, a.y0, a.x1, a.y1)
                .filter(|&i| i != idx)
                .map(|i| &self.entries[i])
                .any(|p| p.physical() && p.underfoot() && p.bounds().overlaps_xy(&a) && p.z1 == a.z0)
    }

    /// Height `id` lands at: the highest surface under it no more than a step above its feet.
    pub fn floor_under(&self, id: ObjId) -> Option<i32> {
        let idx = self.index(id)?;
        let a = self.entries[idx].bounds();
        self.near(a.x0, a.y0, a.x1, a.y1)
            .filter(|&i| i != idx)
            .map(|i| &self.entries[i])
            .filter(|p| p.physical() && p.underfoot() && p.bounds().overlaps_xy(&a))
            .map(|p| p.z1)
            .filter(|&top| top <= a.z0 + STEP)
            .max()
    }

    /// The roof over `id`, as the original's camera finds it (CAMERA.C, find_new_roof): its own
    /// box swept straight up from where it stands to z 250, and the first roof piece met (its
    /// base). The sweep meets only what's wholly above the box (MOTCHECK.ASM): not the flat roof
    /// it stands on, nor a ridge beside it. Only roofs count, not trees, walls or floors.
    pub fn ceiling(&self, id: ObjId) -> Option<i32> {
        let me = self.entries.get(self.index(id)?)?.bounds();
        let height = me.z1 - me.z0;
        self.near(me.x0, me.y0, me.x1, me.y1)
            .map(|i| &self.entries[i])
            .filter(|p| {
                p.present() && p.traits.roof && p.bounds().overlaps_xy(&me) && p.it.z >= me.z1 && p.it.z < 250 + height
            })
            .map(|p| p.it.z)
            .min()
    }

    /// Are `a` and `b` (or what they're in) on the same floor — no roof between them (one of
    /// [`ceiling`](Self::ceiling)'s, over the lower, at or below the higher's feet)? Speech and
    /// sounds from another storey (the hall under a roof the Avatar is on) are kept there.
    pub fn same_floor(&self, a: ObjId, b: ObjId) -> bool {
        let (a, b) = (self.root(a), self.root(b));
        let (Some(p), Some(q)) = (self.get(a), self.get(b)) else { return true };
        let (low, high) = if p.z <= q.z { (a, q.z) } else { (b, p.z) };
        !self.ceiling(low).is_some_and(|roof| roof <= high)
    }

    /// Where `id` ends up stepping by (dx, dy): climbs up to [`WALK_STEP`] onto surfaces (ScummVM's
    /// ±8 position search — stairs, not tables), drops onto lower ones, and is blocked by solid
    /// things in the way. None = blocked or nothing to stand on.
    pub fn try_move(&self, id: ObjId, dx: i32, dy: i32) -> Option<(i32, i32, i32)> {
        let it = self.get(id)?;
        self.step_from(id, (it.x, it.y, it.z), dx, dy, true, (WALK_STEP, i32::MAX))
    }

    /// A walking step: up or down at most [`WALK_STEP`] (stairs, not tables, walls or ledges).
    pub fn try_walk(&self, id: ObjId, dx: i32, dy: i32) -> Option<(i32, i32, i32)> {
        let it = self.get(id)?;
        self.step_from(id, (it.x, it.y, it.z), dx, dy, true, (WALK_STEP, WALK_STEP))
    }

    /// Where a frame of an animation takes `id` from `from` facing `dir`, as playing it does
    /// (`frame_to`): a frame on the ground walks (climbing and dropping), one off it moves
    /// through the air (a skull, a ghost's float). None if it won't go.
    pub fn frame_step(
        &self,
        id: ObjId,
        from: (i32, i32, i32),
        f: &u8data::anim::AnimFrame,
        dir: usize,
        actors: bool,
    ) -> Option<(i32, i32, i32)> {
        let fwd = 4 * f.ddir as i32;
        let (dx, dy) = (crate::geom::DIRS[dir].0 * fwd, crate::geom::DIRS[dir].1 * fwd);
        if f.flags & u8data::anim::AnimFrame::ON_GROUND != 0 {
            return if fwd == 0 {
                Some(from)
            } else {
                self.step_from(id, from, dx, dy, actors, (WALK_STEP, WALK_STEP))
            };
        }
        let idx = self.index(id)?;
        let a = &self.entries[idx];
        let start = a.bounds().shifted(from.0 - a.it.x, from.1 - a.it.y, from.2 - a.it.z);
        let z = (from.2 + f.dz as i32).max(0);
        let to = start.shifted(dx, dy, z - from.2);
        let blocked = self
            .near(to.x0, to.y0, to.x1, to.y1)
            .filter(|&i| i != idx)
            .map(|i| &self.entries[i])
            .filter(|p| p.present() && p.traits.solid && !p.marker() && (actors || !p.traits.actor))
            .any(|p| p.bounds().overlaps(&to) && !p.bounds().overlaps(&start));
        (!blocked).then_some((to.x1, to.y1, z))
    }

    /// [`try_move`](Self::try_move) as if `id` stood at `from`, climbing at most `up` and
    /// dropping at most `down`. With `actors` false, other people don't block (planning a
    /// route: they'll have moved by the time we get there). Nobody steps up onto what isn't
    /// land: as the original's step (MOTRAK.C tryMove, MOTCHECK.ASM: up 8, across, down onto
    /// land) he clears a low one and comes down to the floor in it. On one he already stands
    /// on he walks on, but for the Avatar climbing Classic, whom only land carries.
    pub fn step_from(
        &self,
        id: ObjId,
        from: (i32, i32, i32),
        dx: i32,
        dy: i32,
        actors: bool,
        (up, down): (i32, i32),
    ) -> Option<(i32, i32, i32)> {
        let idx = self.index(id)?;
        let a = &self.entries[idx];
        let h = a.z1 - a.it.z;
        let start = a.bounds().shifted(from.0 - a.it.x, from.1 - a.it.y, from.2 - a.it.z);
        let to = start.shifted(dx, dy, 0);
        let near: Vec<&Entry> = self
            .near(to.x0, to.y0, to.x1, to.y1)
            .filter(|&i| i != idx)
            .map(|i| &self.entries[i])
            .filter(|p| p.physical() && (actors || !p.traits.actor) && p.bounds().overlaps_xy(&to))
            .collect();
        let classic = self.classic && id == super::AVATAR;
        let carries = |p: &&&Entry| p.traits.land || (!classic && p.z1 <= from.2);
        let floor = near
            .iter()
            .filter(|p| p.underfoot() && carries(p))
            .map(|p| p.z1)
            .filter(|&top| top <= from.2 + up)
            .max()?;
        // (What it's already inside, a door swung into it, doesn't hold it there: ScummVM.)
        let solid_in =
            |p: &&&Entry, z: i32| p.traits.solid && p.z1 > z && p.it.z < z + h.max(8) && !p.bounds().overlaps(&start);
        // A low thing he won't stand on he steps over, if he has room up there, and comes down
        // to the floor in it.
        let raised = from.2 + up;
        let room_up = || floor >= raised - 9 && !near.iter().any(|p| solid_in(&p, raised));
        let over = |p: &&&Entry| !carries(p) && p.z1 <= raised && room_up();
        let blocked = floor < from.2.saturating_sub(down) || near.iter().any(|p| solid_in(&p, floor) && !over(&p));
        (!blocked).then_some((to.x1, to.y1, floor))
    }

    /// What `id` is in contact with, as the original's move counts it for events (MOTRAK.C,
    /// MOTCHECK.ASM: everything in the area its move takes up, solid or not): what it overlaps,
    /// and what it stands on (a top at its feet). Sorted; eggs aren't counted. Editor markers
    /// are: two are traps whose gotHit goes off underfoot (COLLAPSE 525, LIGTZAP 850).
    pub fn contacts(&self, id: ObjId) -> Vec<ObjId> {
        let Some(i) = self.index(id).filter(|&i| self.entries[i].present() && self.entries[i].parent.is_none()) else {
            return vec![];
        };
        let b = self.entries[i].bounds();
        let mut v: Vec<usize> = self
            .near(b.x0, b.y0, b.x1, b.y1)
            .filter(|&k| k != i)
            .filter(|&k| {
                let e = &self.entries[k];
                let o = e.bounds();
                e.present() && !e.traits.egg && o.overlaps_xy(&b) && (o.overlaps(&b) || o.z1 == b.z0)
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v.into_iter().map(|k| self.ids[k]).collect()
    }
}
