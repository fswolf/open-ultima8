//! People's state the world keeps: who's in combat and after whom, ANIM.DAT actions run for
//! scripts, the last action started, and weapons drawn over them.
use super::*;

/// An actor going through an ANIM.DAT action, each frame shown for the action's frame repeat + 1
/// game ticks (ScummVM: a run every other 60 Hz tick, a frame every repeat + 1 runs); the last
/// frame stays.
#[derive(Clone, Debug)]
pub(super) struct Acting {
    pub(super) id: ObjId,
    pub(super) action: usize,
    pub(super) dir: usize,
    pub(super) step: usize,
    /// The frames it plays, in order (see [`World::frames_to_play`]).
    pub(super) frames: Vec<usize>,
    pub(super) wait: u32,
    /// Ticks each frame shows.
    pub(super) per: u32,
    /// Played last frame first (and standing still): getting up, run back, is falling down.
    pub(super) backwards: bool,
    /// A two-step action (walking): finishing it switches which step comes next.
    pub(super) two_step: bool,
    /// How `id` looked before the first frame, and where that frame left it, until a tick has
    /// passed: the original shows an action's first frame on its first run, so one stopped at
    /// once never showed.
    pub(super) before: Option<(Item, (i32, i32, i32))>,
    /// What to play when this ends, in turn (see [`Next`]).
    pub(super) then: Vec<Next>,
    /// An unstoppable action that ran into something: it plays on without moving.
    pub(super) stuck: bool,
    /// The script's process waiting on it (doAnim's), ended with it if it fails; and if
    /// `ends`, when it ends too (one queued: no timer stands in for it).
    pub(super) proc: crate::usecode::Pid,
    pub(super) ends: bool,
}

/// An action queued to play (NPC.C doAnim): action, facing (8: the way it faces when it
/// starts) and the script's process waiting on it (0: none).
pub(crate) type Next = (usize, usize, crate::usecode::Pid);

/// An action, a facing and a frame of it.
type Frame = (usize, usize, usize);

/// A frame's move facing `dir` (ANIMPRIM.C getPoint): 4 × its forward amount along the facing,
/// and its rise.
fn frame_move(f: &u8data::anim::AnimFrame, dir: usize) -> (i32, i32, i32) {
    let fwd = 4 * f.ddir as i32;
    (crate::geom::DIRS[dir].0 * fwd, crate::geom::DIRS[dir].1 * fwd, f.dz as i32)
}

/// The frames an action of `size` frames plays (ANIMPRIM.C figureStartingPhase and process): a
/// two-step action (walking, running) plays one step — the first half when `first_step`, else
/// the second — and a looping one never shows its frame 0 once under way, so done `again` (the
/// last action was this one, whichever way) it starts on its second frame. Any other action
/// plays from its frame 0 every time.
pub fn anim_range(flags: u16, size: usize, first_step: bool, again: bool) -> Vec<usize> {
    let looping = flags & LOOPING != 0;
    let (start, end) = if flags & TWO_STEP != 0 {
        match first_step {
            true => (if looping { size - 1 } else { 0 }, size / 2),
            false => (size / 2, if looping { size - 1 } else { size }),
        }
    } else if looping && again && size > 1 {
        (1, size)
    } else {
        (0, size)
    };
    let next = |f: usize| match f + 1 {
        n if n == end => end,
        n if n >= size => looping as usize,
        n => n,
    };
    let mut v = vec![];
    let mut f = start;
    while f != end && v.len() < 2 * size {
        v.push(f);
        f = next(f);
    }
    if v.is_empty() {
        v.push(start.min(size.saturating_sub(1)));
    }
    v
}

/// Does a two-step action switch feet when done?
pub fn two_step(flags: u16) -> bool {
    flags & TWO_STEP != 0
}

/// ANIM.DAT action flags (ScummVM's AnimAction).
const TWO_STEP: u16 = 0x0001;
const LOOPING: u16 = 0x0004;
/// Plays on, without moving, when it runs into something (ASTREAM.H unstoppable).
const UNSTOPPABLE: u16 = 0x0008;
/// Hangs in the air: failing, it doesn't fall (ASTREAM.H hanging).
const HANGING: u16 = 0x0080;

/// Someone starts `action`: their hanging status (0x1000) on if ANIM.DAT marks the action
/// hanging, off if not (ANIMPRIM.C process). Gravity won't drop someone with it (GRAVITY.C fall),
/// so a script's lift (STRATOS) holds them only until their next action.
pub fn hang_status(gd: &GameData, it: &mut Item, action: usize) {
    let hangs = gd.anims.get(it.shape, action).is_some_and(|a| a.flags & HANGING != 0);
    it.flags = if hangs { it.flags | item_flag::HANGING } else { it.flags & !item_flag::HANGING };
}

/// The last action of one whose action failed (ANIMPRIM.C failFunction).
const FAILED: usize = 61;
/// The actor is gone once the action ends (ASTREAM.H destroyActor): the deaths of ghosts, skulls,
/// air servants, changelings and shapes 81 and 808.
const DESTROYS: u16 = 0x8000;

/// Whom someone in combat is after: `now`, and `fixed` — the first one a script (or a blow)
/// named, whom they go back to while still about (0: anyone hostile).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub now: ObjId,
    pub fixed: ObjId,
}

/// Ticks an action shows each frame.
fn per_frame(a: &u8data::anim::Action) -> u32 {
    a.repeat as u32 + 1
}

/// A held weapon drawn over an actor's sprite (WPNOVLAY.DAT): the weapon's overlay shape and
/// frame, its offset in screen pixels from the actor's origin, and whether it's mirrored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlay {
    pub shape: u32,
    pub frame: u32,
    pub dx: i32,
    pub dy: i32,
    pub flip: bool,
}

/// The footstep in the shallows (floor shapes 126, 128), which splashes too.
pub(crate) const WET_STEP: u16 = 0xcd;

impl World {
    pub fn in_combat(&self, id: ObjId) -> bool {
        self.fighting.contains_key(&id)
    }

    pub fn set_in_combat(&mut self, id: ObjId, on: bool) {
        if on {
            self.fighting.entry(id).or_default();
        } else {
            self.fighting.remove(&id);
        }
    }

    /// Everyone in combat stance.
    pub fn fighters(&self) -> Vec<ObjId> {
        let mut v: Vec<ObjId> = self.fighting.keys().copied().collect();
        v.sort_unstable();
        v
    }

    /// Back in combat after `t`, exactly as saved.
    pub fn restore_target(&mut self, id: ObjId, t: Target) {
        self.fighting.insert(id, t);
    }

    pub fn target(&self, id: ObjId) -> Target {
        self.fighting.get(&id).copied().unwrap_or_default()
    }

    /// Send `id` (into combat, if it isn't) after `t`; the first one named stays its quarry.
    pub fn set_target(&mut self, id: ObjId, t: ObjId) {
        let tg = self.fighting.entry(id).or_default();
        tg.now = t;
        if tg.fixed == 0 {
            tg.fixed = t;
        }
    }

    /// Who `id` is after right now (the quarry kept).
    pub fn retarget(&mut self, id: ObjId, t: ObjId) {
        if let Some(tg) = self.fighting.get_mut(&id) {
            tg.now = t;
        }
    }

    /// Start `id` on `action` facing `dir` (instead of whatever it was playing). Returns how
    /// many ticks it takes (0: its first frame won't go, so it failed at once, see
    /// [`fail`](Self::fail)), or None if its shape has no such action.
    pub fn play(&mut self, gd: &GameData, id: ObjId, action: usize, dir: usize) -> Option<u32> {
        self.play_part(gd, id, action, dir, 0)
    }

    /// `id` starts `action`: its hanging status set by it ([`hang_status`]).
    pub fn starts(&mut self, gd: &GameData, id: ObjId, action: usize) {
        let Some(mut it) = self.get(id) else { return };
        let was = it.flags;
        hang_status(gd, &mut it, action);
        if it.flags != was {
            self.set(gd, id, it);
        }
    }

    /// [`play`](Self::play), stopping after `steps` frames (0: all of them). A two-step action
    /// cut short doesn't count as a step taken (the same foot leads next time).
    pub fn play_part(&mut self, gd: &GameData, id: ObjId, action: usize, dir: usize, steps: usize) -> Option<u32> {
        let it = self.get(id)?;
        let before = Some(it);
        let a = gd.anims.get(it.shape, action)?;
        self.starts(gd, id, action);
        let mut frames = self.frames_to_play(id, action, a.flags, a.frames.get(dir)?.len());
        let cut = steps > 0 && steps < frames.len();
        if cut {
            frames.truncate(steps);
        }
        crate::avatar::anim_frame(gd, it.shape, action, dir, *frames.first()?)?;
        self.drop_acting(id);
        // (Its first frame too must fit, or it fails before anything shows: he only turns.)
        let to = self.frame_to(gd, id, action, dir, frames[0]);
        if id == AVATAR {
            self.avatar_turned = Some(dir);
        }
        if to.is_err() && a.flags & UNSTOPPABLE == 0 {
            self.last_dir.insert(id, dir);
            self.fail(gd, id, (action, dir, frames[0]), vec![], 0);
            return Some(0);
        }
        self.show_frame(gd, id, action, dir, frames[0], to.ok().flatten());
        self.check_support(gd, id, (action, dir, frames[0]), (it.x, it.y, it.z));
        let before = before.zip(self.get(id).map(|i| (i.x, i.y, i.z)));
        let (per, two_step) = (per_frame(a), a.flags & TWO_STEP != 0 && !cut);
        let ticks = frames.len() as u32 * per;
        self.acting.push(Acting {
            id,
            action,
            dir,
            step: 0,
            frames,
            wait: per,
            per,
            backwards: false,
            two_step,
            before,
            then: vec![],
            stuck: to.is_err(),
            proc: 0,
            ends: false,
        });
        self.last_anim.insert(id, action);
        self.last_dir.insert(id, dir);
        Some(ticks)
    }

    /// Where `id` would be after walking (`action`, facing `dir`) its next step — `steps`
    /// frames of it, 0 for all — each frame's move taken as walking takes it (up or down a
    /// step); None if something's in the way, or a move starts or ends partly out of the fast
    /// area (ScummVM's tryAnim before each step of a path; MOTRAK.C isClear).
    pub fn walk_fits(
        &self,
        gd: &GameData,
        id: ObjId,
        action: usize,
        dir: usize,
        steps: usize,
    ) -> Option<(i32, i32, i32)> {
        let it = self.get(id)?;
        let a = gd.anims.get(it.shape, action)?;
        let frames = a.frames.get(dir)?;
        let mut at = (it.x, it.y, it.z);
        let ks = self.frames_to_play(id, action, a.flags, frames.len());
        for k in ks.into_iter().take(if steps == 0 { usize::MAX } else { steps }) {
            let to = self.frame_step(id, at, &frames[k], dir, true)?;
            if !self.loaded_at(id, (at.0, at.1)) || !self.loaded_at(id, (to.0, to.1)) {
                return None;
            }
            at = to;
        }
        Some(at)
    }

    /// Would `id`'s next step (`action` facing `dir`, as [`walk_fits`](Self::walk_fits)) run
    /// into `target` (ANIMPRIM.C's test step for a pathfinder, reachedTarget): a frame's move
    /// taking it into the target's box, on the way or where the step stops.
    pub fn walk_meets(&self, gd: &GameData, id: ObjId, action: usize, dir: usize, target: ObjId) -> bool {
        let (Some(it), Some(i), Some(t)) = (self.get(id), self.index(id), self.index(target)) else { return false };
        let Some(frames) = gd.anims.get(it.shape, action).and_then(|a| Some((a.flags, a.frames.get(dir)?))) else {
            return false;
        };
        let (own, goal) = (self.entries[i].bounds(), self.entries[t].bounds());
        let mut at = (it.x, it.y, it.z);
        for k in self.frames_to_play(id, action, frames.0, frames.1.len()) {
            let f = &frames.1[k];
            let fwd = 4 * f.ddir as i32;
            let (dx, dy) = (crate::geom::DIRS[dir].0 * fwd, crate::geom::DIRS[dir].1 * fwd);
            if own.shifted(at.0 - it.x + dx, at.1 - it.y + dy, at.2 - it.z).overlaps(&goal) {
                return true;
            }
            match self.frame_step(id, at, f, dir, true) {
                Some(p) => at = p,
                None => return false,
            }
        }
        false
    }

    /// Which foot `id` leads with next: true for a two-step action's first half.
    pub fn first_step(&self, id: ObjId) -> bool {
        self.first_step.contains(&id)
    }
    pub fn set_first_step(&mut self, id: ObjId, on: bool) {
        match on {
            true => self.first_step.insert(id),
            false => self.first_step.remove(&id),
        };
    }

    /// The way `id` faces: as its frame shows it, or (a frame no walking or standing has, such
    /// as a spell's) the way its last action went, as the original keeps it on the actor.
    pub fn facing(&self, gd: &GameData, id: ObjId) -> Option<usize> {
        let it = self.get(id)?;
        let guess = |exact| crate::avatar::facing_by(gd, &it, exact);
        guess(true).or_else(|| self.last_dir(id)).or_else(|| guess(false))
    }

    /// The facing `id` last started an action in.
    pub fn last_dir(&self, id: ObjId) -> Option<usize> {
        self.last_dir.get(&id).copied()
    }
    pub fn set_last_dir(&mut self, id: ObjId, dir: usize) {
        self.last_dir.insert(id, dir);
    }

    fn frames_to_play(&self, id: ObjId, action: usize, flags: u16, size: usize) -> Vec<usize> {
        anim_range(flags, size, self.first_step.contains(&id), self.last_anim(id) == action)
    }

    /// Play `action` last frame first, in place, ending on its first frame; `id`'s last action
    /// counts as `as_action` (a fall made of standing up, run backwards, is a death).
    pub fn play_backwards(
        &mut self,
        gd: &GameData,
        id: ObjId,
        action: usize,
        dir: usize,
        as_action: usize,
    ) -> Option<u32> {
        let mut it = self.get(id)?;
        let before = Some(it);
        let a = gd.anims.get(it.shape, action)?;
        let (len, per) = (a.frames.get(dir)?.len(), per_frame(a));
        let (frame, flip) = crate::avatar::anim_frame(gd, it.shape, action, dir, len.checked_sub(1)?)?;
        it.frame = frame;
        it.flags = if flip { it.flags | item_flag::FLIPPED } else { it.flags & !item_flag::FLIPPED };
        self.set(gd, id, it);
        self.drop_acting(id);
        let frames = (0..len).rev().collect();
        self.acting.push(Acting {
            id,
            action,
            dir,
            step: 0,
            frames,
            wait: per,
            per,
            backwards: true,
            two_step: false,
            before: before.map(|b| (b, (b.x, b.y, b.z))),
            then: vec![],
            stuck: false,
            proc: 0,
            ends: false,
        });
        self.last_anim.insert(id, as_action);
        Some(len as u32 * per)
    }

    /// Where frame `step` of `action` takes `id` (ANIMPRIM.C process): 4 × its forward amount
    /// along the facing, and its rise (in combat, a hanging action's 1 nearer the target's
    /// height); a frame on the ground climbs and drops as walking does,
    /// and where there's nothing to step onto (a drop too deep: nothing hit) goes straight on
    /// through the air (to fall: [`check_support`](Self::check_support)). None: it has no move.
    /// Err: something's in the way. The move is all or none (ITEM.C superlegal_move). He's
    /// mirrored as the frame is first, as the original does before the move (a mirrored
    /// footpad turns).
    fn frame_to(
        &mut self,
        gd: &GameData,
        id: ObjId,
        action: usize,
        dir: usize,
        step: usize,
    ) -> Result<Option<(i32, i32, i32)>, ()> {
        let mut it = self.get(id).ok_or(())?;
        let Some(f) = gd.anims.get(it.shape, action).and_then(|a| a.frames.get(dir)?.get(step).copied()) else {
            return Ok(None);
        };
        if let Some((_, flip)) = crate::avatar::anim_frame(gd, it.shape, action, dir, step) {
            if flip != (it.flags & item_flag::FLIPPED != 0) {
                it.flags ^= item_flag::FLIPPED;
                self.set(gd, id, it);
            }
        }
        let (dx, dy, mut dz) = frame_move(&f, dir);
        let hangs = gd.anims.get(it.shape, action).is_some_and(|a| a.flags & HANGING != 0);
        if let Some(t) = self.get(self.target(id).now).filter(|_| hangs && self.in_combat(id)) {
            dz += (t.z - it.z).signum();
        }
        let ground = f.flags & u8data::anim::AnimFrame::ON_GROUND != 0;
        match (dx, dy, dz) {
            // (In place on the ground he still settles, as every such frame's move does in the
            // original (superlegal_move): sunk a little into a floor, by a script's lift, he
            // steps up onto it; a little over one, down. Nowhere to go, he stays.)
            (0, 0, 0) if ground => Ok(self.try_walk(id, 0, 0).filter(|&p| p != (it.x, it.y, it.z))),
            (0, 0, 0) => Ok(None),
            _ if ground => self.try_walk(id, dx, dy).or_else(|| self.try_move_air(id, dx, dy, dz)).map(Some).ok_or(()),
            _ => self.try_move_air(id, dx, dy, dz).map(Some).ok_or(()),
        }
    }

    /// After a frame of `id`'s on the ground, `from` where he was (ANIMPRIM.C checkGravity):
    /// where he now is not holding him up (GRAVITY.C figureInfo, strict: [`land_support`]),
    /// he's sent off with the frame's move (Item::hurl, gravity 2) and falls.
    ///
    /// [`land_support`]: Self::land_support
    fn check_support(&mut self, gd: &GameData, id: ObjId, (action, dir, step): Frame, from: (i32, i32, i32)) {
        let Some(it) = self.get(id) else { return };
        let ground = gd.anims.get(it.shape, action).and_then(|a| a.frames.get(dir)?.get(step).copied());
        let ground = ground.is_some_and(|f| f.flags & u8data::anim::AnimFrame::ON_GROUND != 0);
        if ground && !corner::supported(self.land_support(gd, id, (it.x, it.y, it.z), true)) {
            self.aloft.push((id, (it.x - from.0, it.y - from.1, it.z - from.2)));
        }
    }

    /// Show frame `step` of `action`, `id` moved `to` where it took him: its sprite, its sound,
    /// a footstep on what he now stands on, and what a ghost or a skull does on it.
    fn show_frame(
        &mut self,
        gd: &GameData,
        id: ObjId,
        action: usize,
        dir: usize,
        step: usize,
        to: Option<(i32, i32, i32)>,
    ) {
        let Some(mut it) = self.get(id) else { return };
        let Some(f) = gd.anims.get(it.shape, action).and_then(|a| a.frames.get(dir)?.get(step).copied()) else {
            return;
        };
        if let Some((frame, flip)) = crate::avatar::anim_frame(gd, it.shape, action, dir, step) {
            it.frame = frame;
            it.flags = if flip { it.flags | item_flag::FLIPPED } else { it.flags & !item_flag::FLIPPED };
        }
        if let Some((x, y, z)) = to {
            (it.x, it.y, it.z) = (x, y, z);
        }
        self.set(gd, id, it);
        if f.sfx != 0 {
            self.sounds.push((f.sfx as u16, id, None));
        }
        let run = action == u8data::anim::action::RUN;
        self.sounds.extend(self.footstep(id, action, f.flags).map(|s| (s, id, Some(run))));
        if f.flags & u8data::anim::AnimFrame::SPECIAL != 0
            && matches!(it.shape, crate::monsters::GHOST | crate::monsters::SKULL)
        {
            self.calls.push((id, action));
        }
    }

    /// `id`'s action ran into something at frame `step` and fails (ANIMPRIM.C failFunction,
    /// fail): the frame isn't shown nor the feet switched, the last action is 61, the process
    /// waiting on it (`proc`) ends, and he plays what was to come next or, with nothing, stands
    /// in its facing (a combat stand in combat). Unless the action hangs, where he is not
    /// holding him up (checkGravity) he's sent off with the frame's move.
    /// One that ends with him gone still does, and nothing more (what was queued goes with
    /// him: ITEMCACH.C destroy). (Not the original's hurt on running into
    /// something, header bits 0x10 and 0x20: only the Avatar's own run and jumps have them,
    /// and acts.rs deals those.)
    fn fail(
        &mut self,
        gd: &GameData,
        id: ObjId,
        (action, dir, step): Frame,
        then: Vec<Next>,
        proc: crate::usecode::Pid,
    ) {
        if proc != 0 {
            self.ended.push(proc);
        }
        let Some(it) = self.get(id) else { return self.ended.extend(procs(&then)) };
        self.last_anim.insert(id, FAILED);
        *self.fails.entry(id).or_default() += 1;
        if self.note_destroys(gd, id, action) {
            return self.ended.extend(procs(&then));
        }
        let a = gd.anims.get(it.shape, action);
        let hangs = a.is_some_and(|a| a.flags & HANGING != 0);
        if !hangs && !corner::supported(self.land_support(gd, id, (it.x, it.y, it.z), true)) {
            let f = a.and_then(|a| a.frames.get(dir)?.get(step).copied());
            self.aloft.push((id, f.map_or((0, 0, 0), |f| frame_move(&f, dir))));
        }
        use u8data::anim::action::{COMBAT_STAND, STAND};
        let stand = match self.in_combat(id) && gd.anims.get(it.shape, COMBAT_STAND).is_some() {
            true => COMBAT_STAND,
            false => STAND,
        };
        match then.is_empty() {
            false => self.play_next(gd, id, then),
            true if action != stand => _ = self.play(gd, id, stand, dir),
            true => {}
        };
    }

    /// How many of `id`'s actions have failed.
    pub fn fails(&self, id: ObjId) -> u32 {
        self.fails.get(&id).copied().unwrap_or(0)
    }

    /// The script's process `proc` waits on what `id` is acting out: it ends if that fails.
    /// What `id` is acting out ends `proc` when it ends (or fails).
    pub fn end_with(&mut self, id: ObjId, proc: crate::usecode::Pid) {
        if let Some(a) = self.acting.iter_mut().find(|a| a.id == id) {
            (a.proc, a.ends) = (proc, true);
        }
    }

    pub fn wait_on_acting(&mut self, id: ObjId, proc: crate::usecode::Pid) {
        if let Some(a) = self.acting.iter_mut().find(|a| a.id == id) {
            a.proc = proc;
        }
    }

    /// How far from where `id` is it's drawn (world units): the Avatar on his way there.
    pub fn lag(&self, id: ObjId) -> (i32, i32, i32) {
        self.lag.filter(|l| l.0 == id).map_or((0, 0, 0), |l| l.1)
    }
    pub fn set_lag(&mut self, id: ObjId, d: (i32, i32, i32)) {
        self.lag = (d != (0, 0, 0)).then_some((id, d));
    }

    /// The footstep a frame of `action` (its `flags`) makes, if it calls for one (ANIMCALL.C):
    /// by what `id` stands on (stone, water, wood...), another running. Not the creatures whose
    /// frames do other things, nor the Avatar's shape readying a weapon.
    pub fn footstep(&self, id: ObjId, action: usize, flags: u16) -> Option<u16> {
        use u8data::anim::action::{READY_WEAPON, RUN, UNREADY_WEAPON};
        let shape = self.get(id)?.shape;
        let other = matches!(shape, 411 | 413) || (shape == 1 && matches!(action, READY_WEAPON | UNREADY_WEAPON));
        if flags & u8data::anim::AnimFrame::SPECIAL == 0 || other {
            return None;
        }
        let floor = *self.search_surface(id, false, true, false).first()?;
        let run = action == RUN;
        Some(match self.get(floor)?.shape {
            3 | 4 | 9 | 11 | 92 | 94 => 0x2b,
            161..=164 if run => 0x91,
            161..=164 => 0x99,
            126 | 128 => WET_STEP,
            _ if run => 0x90,
            _ => 0x97,
        })
    }

    /// Sounds of animation frames shown since last asked: (sound, who, a footstep: running?).
    pub fn take_sounds(&mut self) -> Vec<(u16, ObjId, Option<bool>)> {
        std::mem::take(&mut self.sounds)
    }

    /// The action `id` last started (standing if nothing's known).
    pub fn last_anim(&self, id: ObjId) -> usize {
        self.last_anim.get(&id).copied().unwrap_or(u8data::anim::action::STAND)
    }

    pub fn set_last_anim(&mut self, id: ObjId, action: usize) {
        self.last_anim.insert(id, action);
    }

    /// Is `id` playing an animation?
    pub fn is_acting(&self, id: ObjId) -> bool {
        self.acting.iter().any(|a| a.id == id) || self.starting.iter().any(|s| s.0 == id)
    }

    /// The action, facing and frame `id` is on, if it's playing one.
    pub fn acting(&self, id: ObjId) -> Option<(usize, usize, usize)> {
        self.acting.iter().find(|a| a.id == id).map(|a| (a.action, a.dir, a.frames[a.step]))
    }

    /// One game tick of everyone's animations; those `falling` wait (ANIMPRIM.C). Returns who
    /// a frame left unsupported, and how fast he's sent off: they fall. (One an action started
    /// since the last tick left unsupported is among them: every action that moves on the
    /// ground shows a frame 2 ticks or more, so none plays on before he's off.)
    pub fn tick_acting(&mut self, gd: &GameData, falling: &[ObjId]) -> Vec<(ObjId, (i32, i32, i32))> {
        let mut playing = std::mem::take(&mut self.acting);
        let mut next = vec![];
        playing.retain_mut(|a| {
            a.before = None;
            if falling.contains(&a.id) {
                return true;
            }
            a.wait -= 1;
            if a.wait > 0 {
                return true;
            }
            a.step += 1;
            a.wait = a.per;
            if a.step >= a.frames.len() {
                if a.two_step && !self.first_step.remove(&a.id) {
                    self.first_step.insert(a.id); // (the other foot next time)
                }
                if a.ends {
                    self.ended.push(a.proc);
                }
                if !a.then.is_empty() {
                    next.push((a.id, std::mem::take(&mut a.then)));
                }
                self.note_destroys(gd, a.id, a.action);
                return false;
            }
            let Some(mut it) = self.get(a.id) else {
                self.ended.extend(procs(&a.then).chain(a.ends.then_some(a.proc)));
                return false;
            };
            let frame_no = a.frames[a.step];
            if a.backwards {
                if let Some((frame, flip)) = crate::avatar::anim_frame(gd, it.shape, a.action, a.dir, frame_no) {
                    it.frame = frame;
                    it.flags = if flip { it.flags | item_flag::FLIPPED } else { it.flags & !item_flag::FLIPPED };
                    self.set(gd, a.id, it);
                }
                return true;
            }
            let to = match a.stuck {
                true => Ok(None),
                false => self.frame_to(gd, a.id, a.action, a.dir, frame_no),
            };
            let unstoppable = gd.anims.get(it.shape, a.action).is_some_and(|x| x.flags & UNSTOPPABLE != 0);
            if to.is_err() && !unstoppable {
                self.fail(gd, a.id, (a.action, a.dir, frame_no), std::mem::take(&mut a.then), a.proc);
                return false;
            }
            a.stuck |= to.is_err();
            self.show_frame(gd, a.id, a.action, a.dir, frame_no, to.ok().flatten());
            self.check_support(gd, a.id, (a.action, a.dir, frame_no), (it.x, it.y, it.z));
            true
        });
        for (id, then) in next.into_iter().chain(std::mem::take(&mut self.starting)) {
            self.play_next(gd, id, then);
        }
        playing.append(&mut self.acting); // any started meanwhile (or next)
        self.acting = playing;
        std::mem::take(&mut self.aloft)
    }

    /// When what `id` is acting out ends, play `action` facing `dir` (instead of what was queued).
    pub fn then_play(&mut self, id: ObjId, action: usize, dir: usize) {
        if let Some(a) = self.acting.iter_mut().find(|a| a.id == id) {
            self.ended.extend(procs(&a.then));
            a.then = vec![(action, dir, 0)];
        }
    }

    /// Queue `action` facing `dir` (8: the way it faces when it starts) after whatever `id` is
    /// acting out and was queued, or play it now (NPC.C doAnim, ANIMPRIM.C initialize); `proc`
    /// (not 0) ends when it does, or as it's passed over.
    pub fn queue(&mut self, id: ObjId, action: usize, dir: usize, proc: crate::usecode::Pid) {
        match self.acting.iter_mut().find(|a| a.id == id) {
            Some(a) => a.then.push((action, dir, proc)),
            None => match self.starting.iter_mut().find(|s| s.0 == id) {
                Some(s) => s.1.push((action, dir, proc)),
                None => self.starting.push((id, vec![(action, dir, proc)])),
            },
        }
    }

    /// How many actions `id` is acting out or has queued.
    pub fn queued(&self, id: ObjId) -> usize {
        let starting = self.starting.iter().find(|s| s.0 == id).map_or(0, |s| s.1.len());
        starting + self.acting.iter().find(|a| a.id == id).map_or(0, |a| 1 + a.then.len())
    }

    /// Play the first of `then` that goes, the rest queued after it (one its shape hasn't, or
    /// whose first frame won't go, is passed over).
    fn play_next(&mut self, gd: &GameData, id: ObjId, then: Vec<Next>) {
        for (i, &(action, dir, proc)) in then.iter().enumerate() {
            let dir = if dir < 8 { dir } else { self.facing(gd, id).unwrap_or(0) };
            if self.play(gd, id, action, dir).is_some_and(|t| t > 0) {
                if let Some(a) = self.acting.iter_mut().find(|a| a.id == id) {
                    (a.then, a.proc, a.ends) = (then[i + 1..].to_vec(), proc, proc != 0);
                }
                return;
            }
            if proc != 0 {
                self.ended.push(proc);
            }
        }
    }

    /// `id`'s action (if any) is replaced: those waiting on it, or on what was queued, end.
    pub(super) fn drop_acting(&mut self, id: ObjId) {
        if let Some(i) = self.starting.iter().position(|s| s.0 == id) {
            let s = self.starting.remove(i);
            self.ended.extend(procs(&s.1));
        }
        let Some(i) = self.acting.iter().position(|a| a.id == id) else { return };
        let a = self.acting.remove(i);
        self.ended.extend(procs(&a.then).chain(a.ends.then_some(a.proc)));
    }

    /// Stop what `id` is acting out (the scripts' resetRef of its animations), where it is; one
    /// begun this tick is undone, never having shown.
    pub fn stop_acting(&mut self, gd: &GameData, id: ObjId) {
        if let Some(i) = self.starting.iter().position(|s| s.0 == id) {
            let s = self.starting.remove(i);
            self.ended.extend(procs(&s.1));
        }
        let Some(i) = self.acting.iter().position(|a| a.id == id) else { return };
        let a = self.acting.remove(i);
        self.ended.extend(procs(&a.then).chain(a.ends.then_some(a.proc)));
        self.note_destroys(gd, id, a.action); // (stopped, as ended: ANIMPRIM.C fail)
                                              // (Moved since by something else, a script's teleport: only how it looked.)
        if let (Some((was, at)), Some(now)) = (a.before, self.get(id)) {
            let it = match (now.x, now.y, now.z) == at {
                true => was,
                false => Item { frame: was.frame, flags: was.flags, ..now },
            };
            self.set(gd, id, it);
        }
    }

    /// An action of `id`'s that ends with it gone (ANIMPRIM.C pop and fail): noted for the game.
    fn note_destroys(&mut self, gd: &GameData, id: ObjId, action: usize) -> bool {
        let shape = self.get(id).map_or(0, |it| it.shape);
        let gone = id != super::AVATAR && gd.anims.get(shape, action).is_some_and(|a| a.flags & DESTROYS != 0);
        if gone {
            self.gone.push(id);
        }
        gone
    }

    pub fn overlay(&self, id: ObjId) -> Option<Overlay> {
        self.overlays.get(&id).copied()
    }

    /// Draw (or stop drawing) a weapon over `id`.
    pub fn set_overlay(&mut self, id: ObjId, o: Option<Overlay>) {
        if self.overlay(id) == o {
            return;
        }
        match o {
            Some(o) => self.overlays.insert(id, o),
            None => self.overlays.remove(&id),
        };
        if let Some(i) = self.index(id) {
            self.touch(i);
        }
    }
}

/// The script processes waiting on queued actions.
fn procs(then: &[Next]) -> impl Iterator<Item = crate::usecode::Pid> + '_ {
    then.iter().map(|q| q.2).filter(|&p| p != 0)
}
