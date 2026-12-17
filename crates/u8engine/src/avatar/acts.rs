//! Playing the Avatar's actions (ANIMPRIM.C): each frame shown for the action's pace, carrying
//! him 4 × its forward amount (a jump at the pointer: its share of the way there) and its rise;
//! what happens when the way is blocked or runs out; catching a ledge in a fall and hanging
//! from it (GRAVITY.C).
use super::*;
use crate::world::WALK_STEP;

/// ANIM.DAT action flag: a two-step action that loops (the walk; see `anim_range`).
const LOOPING: u16 = 0x04;

/// Where a frame's move takes him.
enum Way {
    To((i32, i32, i32)),
    /// Off an edge, more than a step down: there, to fall.
    Over((i32, i32, i32)),
    Blocked,
}

/// Actions in the air (the rest keep to the ground, but for climbs, whose way was checked).
fn airborne(action: usize) -> bool {
    matches!(action, action::JUMP | action::RUNNING_JUMP | action::JUMP_UP | action::AIRWALK_JUMP)
}

/// Not standing on anything where he is (up off the floor, if only a little, or with nothing
/// but something above his feet): he falls. Climbing Classic, land under two opposite corners
/// of his footprint, one of them at his feet (ANIMPRIM.C checkGravity, GRAVITY.C figureInfo);
/// Enhanced, anything solid with its top at his feet.
fn unsupported(gd: &GameData, world: &World) -> bool {
    let Some(it) = world.get(AVATAR) else { return false };
    match world.classic {
        true => !supported(world.land_support(gd, AVATAR, (it.x, it.y, it.z), true)),
        false => !world.on_a_top(AVATAR),
    }
}

fn climb(action: usize) -> bool {
    (action::CLIMB_16..=action::CLIMB_72).contains(&action) || action == action::CLIMB_UP
}

impl Avatar {
    /// Begin the next queued action, if nothing is playing.
    pub(super) fn next(&mut self, gd: &GameData, world: &mut World) {
        while self.act.is_none() {
            let Some((action, dir)) = self.then.pop_front() else { return };
            let mut dir = dir.unwrap_or(self.dir) % 8;
            let mut action = action;
            self.slip = None;
            if matches!(action, action::WALK | action::RUN | action::STEP) && !(action == action::STEP && self.over) {
                let was = world.get(AVATAR).map(|it| (it.x, it.y, it.z));
                (action, dir) = self.choose_move(gd, world, action, dir);
                // (Shifted aside at once: drawn going there over the first frame, not hopping.)
                self.slip = was.filter(|&w| world.get(AVATAR).is_some_and(|it| (it.x, it.y, it.z) != w));
            }
            let Some((it, a)) = world.get(AVATAR).and_then(|it| Some((it, gd.anims.get(it.shape, action)?))) else {
                continue;
            };
            let Some(size) = a.frames.get(dir).map(Vec::len).filter(|&n| n > 0) else { continue };
            self.dir = dir;
            let leap = (action == action::JUMP).then(|| self.aimed.take()).flatten().map(|to| Leap {
                from: (it.x, it.y),
                to: (to.0, to.1),
                rise: to.2 - it.z,
                total: a.frames[dir].iter().map(|f| 4 * f.ddir as i32).sum(),
            });
            self.act = Some(Act {
                action,
                dir,
                flags: a.flags,
                frames: anim_range(a.flags, size, self.first, self.last.0 == action),
                step: 0,
                wait: 0.0,
                pace: (a.repeat as f32 + 1.0) / 30.0,
                struck: false,
                stopped: false,
                leap,
            });
            world.starts(gd, AVATAR, action);
            self.over &= action != action::STEP; // (the step over the edge, taken)
            self.last = (action, dir);
            // Exertion: swings and kicks; climbs by their height (a pull-up as 40).
            self.effort = match action {
                action::ATTACK | action::KICK => Some(Effort::Strike),
                action::CLIMB_UP => Some(Effort::Climb(3)),
                a if climb(a) => Some(Effort::Climb((a - action::CLIMB_16) as u32)),
                _ => self.effort,
            };
        }
    }

    /// How `action` facing `dir` would go from `at` (ANIMPRIM.C, run as a test): Some(false) it
    /// plays out, Some(true) it goes over an edge (which a test counts as failing too), None
    /// it's blocked. A walk's second step, tested, plays on into the frame that begins the next
    /// first step (ANIMPRIM.C process: at that frame it asks whether the same action comes
    /// next, and in a test it does), so it needs that much more room.
    fn try_act(
        &self,
        gd: &GameData,
        world: &World,
        action: usize,
        dir: usize,
        mut at: (i32, i32, i32),
    ) -> Option<bool> {
        let a = world.get(AVATAR).and_then(|it| gd.anims.get(it.shape, action))?;
        let frames = a.frames.get(dir)?;
        let mut ks = anim_range(a.flags, frames.len(), self.first, self.last.0 == action);
        if crate::world::two_step(a.flags) && a.flags & LOOPING != 0 && !self.first {
            ks.push(frames.len() - 1);
        }
        for k in ks {
            let fwd = 4 * frames.get(k).map_or(0, |f| f.ddir as i32);
            if fwd != 0 {
                let to =
                    world.step_from(AVATAR, at, DIRS[dir].0 * fwd, DIRS[dir].1 * fwd, true, (WALK_STEP, i32::MAX))?;
                if to.2 < at.2 - STEP {
                    return Some(true);
                }
                at = to;
            }
        }
        Some(false)
    }

    /// The Avatar's walk, run or careful step about to start, as ANIMPRIM.C's initialize
    /// chooses it: of run, walk and careful step, from the one asked on, the first that plays
    /// out, tried as asked; a careful step turned right, then left; shifted 16 to the left, to
    /// the right, then 32; a walk or run turned right, then left; shifted 48 left, then right.
    /// A shift is made at once (and tested as one move there: [`World::shift_to`]). Nothing
    /// plays out: the move asked if it takes him over an edge (he walks off), else he stands.
    fn choose_move(&self, gd: &GameData, world: &mut World, action: usize, dir: usize) -> (usize, usize) {
        let Some(mut it) = world.get(AVATAR) else { return (action, dir) };
        let start = (it.x, it.y, it.z);
        let found = {
            let fits = |m: usize, d: usize, at| self.try_act(gd, world, m, d, at) == Some(false);
            let turned = |m: usize| [(dir + 1) % 8, (dir + 7) % 8].into_iter().find(|&d| fits(m, d, start));
            // (Tested from the spot at his height; he ends there on whatever bears him.)
            let shifted = |m: usize, by: i32| {
                [(dir + 6) % 8, (dir + 2) % 8].into_iter().find_map(|side| {
                    let to = (start.0 + DIRS[side].0 * by, start.1 + DIRS[side].1 * by, start.2);
                    world.shift_to(gd, AVATAR, start, to).filter(|_| fits(m, dir, to))
                })
            };
            let moves = [action::RUN, action::WALK, action::STEP];
            let first = moves.iter().position(|&m| m == action).unwrap_or(2);
            moves[first..].iter().find_map(|&m| {
                let step = m == action::STEP;
                let turn = |ok: bool| ok.then(|| turned(m)).flatten().map(|d| (m, d, None));
                let shift = |by: &[i32]| by.iter().find_map(|&b| shifted(m, b)).map(|p| (m, dir, Some(p)));
                fits(m, dir, start)
                    .then_some((m, dir, None))
                    .or_else(|| turn(step))
                    .or_else(|| shift(&[16, 32]))
                    .or_else(|| turn(!step))
                    .or_else(|| shift(&[48]))
            })
        };
        match found {
            Some((m, d, shift)) => {
                if let Some(p) = shift {
                    (it.x, it.y, it.z) = p;
                    world.set(gd, AVATAR, it);
                }
                (m, d)
            }
            None if self.try_act(gd, world, action, dir, start) == Some(true) => (action, dir),
            None => (action::STAND, dir),
        }
    }

    /// Play on for `dt` seconds.
    pub(super) fn update_act(&mut self, gd: &GameData, world: &mut World, dt: f32) -> bool {
        let mut changed = self.glide_by(world, dt);
        self.next(gd, world);
        if let Some(j) = &mut self.act {
            j.wait -= dt;
        }
        while self.act.as_ref().is_some_and(|j| j.wait <= 0.0) {
            changed |= self.frame(gd, world);
        }
        if std::mem::take(&mut self.stopped) && !self.hanging {
            self.drop |= unsupported(gd, world); // (stopped up in the air, a blow mid-jump: down he comes)
        }
        changed | self.glide_by(world, 0.0)
    }

    /// The next frame of the action (or its end): its move, and if he made it, the frame shown,
    /// its sound, its strike (the original shows nothing of a frame that couldn't move).
    fn frame(&mut self, gd: &GameData, world: &mut World) -> bool {
        self.glide_by(world, f32::MAX); // (the last frame's move drawn done)
        let (Some(mut j), Some(mut it)) = (self.act.take(), world.get(AVATAR)) else { return false };
        let frames = gd.anims.get(it.shape, j.action).and_then(|a| a.frames.get(j.dir)).cloned().unwrap_or_default();
        let Some(&k) = j.frames.get(j.step).filter(|&&k| k < frames.len()) else {
            self.finish(gd, world, j);
            return true;
        };
        let f = frames[k];
        let fwd = 4 * f.ddir as i32;
        let (mut dx, mut dy, mut dz) = (DIRS[j.dir].0 * fwd, DIRS[j.dir].1 * fwd, f.dz as i32);
        if let Some(l) = j.leap.filter(|l| l.total != 0) {
            // Its share of the way to the point, and of the rise after the take-off.
            (dx, dy) = ((l.to.0 - l.from.0) * fwd / l.total, (l.to.1 - l.from.1) * fwd / l.total);
            if k > 5 {
                dz += l.rise / (frames.len() as i32 - 5);
            }
        }
        dz = dz.max(-it.z);
        let here = (it.x, it.y, it.z);
        // Stopped, the rest plays where he is; a frame on the ground tests his footing there, and
        // unsupported, he falls from there (ANIMPRIM.C: stopMoving, checkGravity).
        if j.stopped && f.flags & AnimFrame::ON_GROUND != 0 && unsupported(gd, world) {
            self.stop();
            self.drop = true;
            return true;
        }
        let to = match if (dx, dy, dz) == (0, 0, 0) { Way::To(here) } else { self.way(world, &mut j, &f, (dx, dy, dz)) }
        {
            Way::Blocked => {
                self.fail(gd, world, &j);
                return true;
            }
            Way::Over(to) => {
                self.stop();
                self.drop = true;
                self.fling = (to.0 - here.0, to.1 - here.1, to.2 - here.2);
                to
            }
            Way::To(to) => {
                let from = self.slip.take().unwrap_or(here);
                self.glide = Some(Glide { from, to, t: -j.wait, pace: j.pace });
                j.step += 1;
                j.wait += j.pace;
                to
            }
        };
        (it.x, it.y, it.z) = to;
        show(&mut it, (f.frame, f.flags & AnimFrame::FLIPPED != 0));
        world.set(gd, AVATAR, it);
        self.pose = (j.action, k);
        if f.sfx != 0 {
            self.sounds.push((f.sfx as u16, None));
        }
        let draw = matches!(j.action, action::READY_WEAPON | action::UNREADY_WEAPON);
        if draw && f.flags & AnimFrame::SPECIAL != 0 && equip::worn(gd, world, AVATAR, Slot::Weapon).is_some() {
            self.sounds.push((0x51 + world.roll(2) as u16, None)); // (the blade drawn or sheathed)
        }
        let run = j.action == action::RUN;
        self.sounds.extend(world.footstep(AVATAR, j.action, f.flags).map(|s| (s, Some(run))));
        if f.attack_range() > 0 && !j.struck {
            self.swing = Some((j.dir, f.attack_range()));
        }
        if !self.drop {
            self.act = Some(j);
        }
        true
    }

    /// Where the frame's move (`d`) takes him: on the ground as walking does (up a step, down
    /// any way, over an edge (a careful step gets there only as the step over the edge he
    /// teetered at, or when nothing else would go: see `choose_move`)); a climb as its frames
    /// say; in the air only if the way is clear. Blocked, the frame fails (ANIMPRIM.C: no
    /// sliding along what's in the way), but for an unstoppable action (a standing jump, an
    /// advance or retreat into a wall), whose frames play on where he is.
    fn way(&self, world: &World, j: &mut Act, f: &AnimFrame, (dx, dy, dz): (i32, i32, i32)) -> Way {
        let Some(it) = world.get(AVATAR) else { return Way::Blocked };
        if climb(j.action) {
            return Way::To((it.x + dx, it.y + dy, it.z + dz));
        }
        if j.stopped {
            return Way::To((it.x, it.y, it.z));
        }
        let way = if !airborne(j.action) || f.flags & AnimFrame::ON_GROUND != 0 {
            match world.try_move(AVATAR, dx, dy) {
                Some(p) if p.2 >= it.z - STEP => Way::To(p),
                Some(_) => world.try_move_air(AVATAR, dx, dy, 0).map_or(Way::Blocked, Way::Over),
                None => Way::Blocked,
            }
        } else {
            let clear = ((dx, dy) == (0, 0) || world.ground_below(AVATAR, dx, dy))
                .then(|| world.try_move_air(AVATAR, dx, dy, dz))
                .flatten();
            clear.map_or(Way::Blocked, Way::To)
        };
        match way {
            Way::Blocked if j.flags & UNSTOPPABLE != 0 => {
                j.stopped = true;
                Way::To((it.x, it.y, it.z))
            }
            way => way,
        }
    }

    /// The way was blocked (ANIMPRIM.C's failFunction): running or leaping into it may hurt
    /// (the game decides), and stops all he was to do; else what's queued goes on, and with
    /// nothing more to do, he stands. Up off the ground, he falls.
    fn fail(&mut self, gd: &GameData, world: &World, j: &Act) {
        self.last.0 = FAILED;
        if j.flags & (BUMPS | HURTS) != 0 {
            self.stop(); // (everything he was to do, dropped)
            self.bump = Some(j.flags & HURTS != 0);
        } else {
            // (What was to come still comes; with nothing, he stands.)
            (self.act, self.glide, self.aimed, self.over) = (None, None, None, false);
            if self.then.is_empty() {
                self.queue(self.stance(), None);
            }
        }
        self.drop = unsupported(gd, world);
    }

    /// The action's done: the other foot leads next (walking); after a jump, on something at his
    /// feet or falling from there; after a climb, down on whatever is underneath, or more than a
    /// step over it, falling; climbing Classic, falling from anywhere not supported (ANIMPRIM.C
    /// checkGravity, GRAVITY.C); on to the next.
    fn finish(&mut self, gd: &GameData, world: &mut World, j: Act) {
        if crate::world::two_step(j.flags) {
            self.first = !self.first;
        }
        if j.action == action::STAND_UP {
            self.down = false;
        }
        if airborne(j.action) && unsupported(gd, world) {
            // (Where the jump left him: on something at his feet, or he falls from there.)
            self.stop();
            self.drop = true;
            return;
        }
        if climb(j.action) {
            let Some(mut it) = world.get(AVATAR) else { return };
            match world.floor_under(AVATAR) {
                Some(z) if z >= it.z - STEP => {
                    it.z = z;
                    world.set(gd, AVATAR, it);
                }
                _ => {
                    self.stop();
                    self.drop = true;
                    return;
                }
            }
        }
        // (Not after the pull-up with the move button held: it always ends half over the edge,
        // and DOS tests nothing there; the walk the button asks for tests once it's moved him on.)
        let walks_on = j.action == action::CLIMB_UP && self.held;
        if world.classic && !walks_on && unsupported(gd, world) {
            self.stop();
            self.drop = true;
            return;
        }
        self.next(gd, world);
        match &mut self.act {
            Some(n) => n.wait = j.wait, // (the time over, carried)
            None => self.spare = Some(j.wait),
        }
    }

    /// Draw the frame's move `dt` further on (none once something else has moved him).
    pub(super) fn glide_by(&mut self, world: &mut World, dt: f32) -> bool {
        let was = world.lag(AVATAR);
        let Some(mut g) = self.glide else {
            world.set_lag(AVATAR, (0, 0, 0)); // (stopped mid-frame: drawn where he is)
            return was != (0, 0, 0);
        };
        g.t = (g.t + dt).min(g.pace);
        let k = if g.pace > 0.0 { g.t.max(0.0) / g.pace } else { 1.0 };
        let there = world.get(AVATAR).is_some_and(|it| (it.x, it.y, it.z) == g.to);
        self.glide = (k < 1.0 && there).then_some(g);
        let back = |a: i32, b: i32| ((a - b) as f32 * (1.0 - k)).round() as i32;
        // (Up at once, down at the end: never drawn part way into a step.)
        let lag = (back(g.from.0, g.to.0), back(g.from.1, g.to.1), (g.from.2.max(g.to.2) - g.to.2) * (k < 1.0) as i32);
        world.set_lag(AVATAR, if self.glide.is_some() { lag } else { (0, 0, 0) });
        world.lag(AVATAR) != was
    }

    /// Would a careful step `dir` take him over an edge?
    pub(super) fn step_falls(&self, gd: &GameData, world: &World, dir: usize) -> bool {
        let Some(it) = world.get(AVATAR) else { return false };
        let Some(frames) = gd.anims.get(it.shape, action::STEP).and_then(|a| a.frames.get(dir)) else { return false };
        let mut at = (it.x, it.y, it.z);
        for f in frames.iter().filter(|f| f.ddir != 0) {
            let fwd = 4 * f.ddir as i32;
            let (dx, dy) = (DIRS[dir].0 * fwd, DIRS[dir].1 * fwd);
            // (In the way: no step at all.)
            let Some(to) = world.step_from(AVATAR, at, dx, dy, true, (crate::world::WALK_STEP, i32::MAX)) else {
                return false;
            };
            if to.2 < it.z - STEP {
                return true;
            }
            at = to;
        }
        false
    }

    /// Falling with the move button held (GRAVITY.C's clinging fall): a ledge just ahead, one
    /// a 40-high climb would take him onto, caught by the hands. True if he's hanging now.
    ///
    /// Climbing Classic as the original: from 64, 32, 16 or 0 ahead at his height to 8 below,
    /// the first spot the climb plays out from onto land on one side only (a ledge's edge).
    pub fn cling(&mut self, gd: &GameData, world: &mut World) -> bool {
        let Some(it) = world.get(AVATAR).filter(|_| self.held && !self.hanging) else { return false };
        let (z, (ex, ey)) = (it.z & !7, DIRS[self.dir]);
        for k in [64, 32, 16, 0] {
            let at = Item { x: it.x + ex * k, y: it.y + ey * k, z, ..it };
            world.set(gd, AVATAR, at);
            let edge = |end| one_side(world.land_support(gd, AVATAR, end, true));
            let caught = match world.classic {
                true => world.anim_trial(gd, AVATAR, CLIMB_40, self.dir, true).is_some_and(edge),
                false => {
                    world.room_for(gd, AVATAR, (at.x, at.y, at.z))
                        && world.floor_under(AVATAR).is_none_or(|f| f < z - GRAB_SLACK)
                        && world.anim_fits(gd, AVATAR, CLIMB_40, self.dir).is_some()
                }
            };
            if caught {
                self.hang(gd, world);
                return true;
            }
        }
        world.set(gd, AVATAR, it);
        false
    }

    /// Hanging by the hands where he is.
    pub(super) fn hang(&mut self, gd: &GameData, world: &mut World) {
        self.stop();
        self.hanging = true;
        self.hung_at = world.get(AVATAR).map_or((0, 0, 0), |it| (it.x, it.y, it.z));
        self.last = (action::HANG, self.dir);
        self.hold_frame(gd, world);
    }

    /// Hanging: both buttons pull up onto the ledge (climbing Classic, played without a test, as
    /// WORLD.C: where it ends decides whether he stays); letting go of the move button drops.
    pub(super) fn update_hanging(&mut self, gd: &GameData, world: &mut World, input: &Input, released: bool) -> bool {
        if world.get(AVATAR).is_some_and(|it| (it.x, it.y, it.z) != self.hung_at) {
            // Moved (by a script) from where he hung: standing again. (Not for a floor near
            // under him: in DOS he hangs with one there, B2 and B4, half in a stump.)
            self.hanging = false;
            return self.stand(gd, world);
        }
        if input.jump && (world.classic || world.anim_fits(gd, AVATAR, action::CLIMB_UP, self.dir).is_some()) {
            self.hanging = false;
            self.queue(action::CLIMB_UP, None);
            self.next(gd, world);
            return true;
        }
        if released {
            self.hanging = false;
            self.drop = true;
            self.last = (action::STAND, self.dir);
            return self.stand(gd, world);
        }
        false
    }

    /// Keep showing the hanging frame (scripts may have set another).
    pub(super) fn hold_frame(&mut self, gd: &GameData, world: &mut World) -> bool {
        let Some(mut it) = world.get(AVATAR) else { return false };
        let was = (it.frame, it.flags);
        self.pose(gd, &mut it, action::HANG, 0);
        world.set(gd, AVATAR, it);
        was != (it.frame, it.flags)
    }
}
