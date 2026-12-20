//! Walking somewhere. Scripts' walks (`pathfindToItem`, `pathfindToPoint`), fighters closing in
//! on their quarry and loitering go as the original's pathfinder does (PATHFIND.C, [`Dos`]): a
//! step at a time, the way to the goal or the next way round, following a wall once turned
//! aside, giving up after the steps it was given. [`Walk::new`] instead plans a route with
//! [`path::find`] and takes it one doAnim at a time, as ScummVM's PathfinderProcess.
//! Either way the animation moves the walker, and whoever waits is told whether it got there.
use crate::avatar::anim_frame;
use crate::path::{self, Step};
use crate::usecode::Pid;
use crate::world::{item_flag::FLIPPED, ObjId, World};
use u8data::{anim::action, GameData};

/// Plans made again before giving up (a step that won't go: someone's in the way).
const REPLANS: u32 = 3;
/// Give up after this long whatever happens.
const MAX_TICKS: u32 = 30 * 60;
/// Arrival slack for the two footprints.
pub(crate) const SLACK: i32 = 48;

#[derive(Clone, Debug)]
pub struct Walk {
    pub pid: Pid,
    pub actor: ObjId,
    to: (i32, i32, i32),
    range: i32,
    route: Option<Vec<Step>>,
    next: usize,
    dir: usize,
    ticks: u32,
    replans: u32,
    /// The walker's failed actions when it began its last step (one more: that step failed).
    fails: u32,
    /// A script's walk: the original's way.
    dos: Option<Dos>,
}

/// The original's pathfinder (PATHFIND.C) for a walk a script ordered.
#[derive(Clone, Copy, Debug)]
struct Dos {
    /// Walking to an item: its id, and whether it's solid (then the walk ends on bumping into
    /// it, following it as it moves; else, or to a point, once a step lands within [`NEAR`]).
    target: Option<ObjId>,
    solid: bool,
    /// The nearest it has been (across, the larger axis), the way it last stepped and the one
    /// before, and whether it's following a wall (turning left or right round it).
    best: i32,
    last: usize,
    before: usize,
    sweeping: bool,
    left: bool,
    /// The step that gets there is under way.
    arrived: bool,
    /// Steps taken, and at most how many (as many as a script asks; a fighter's walk at its
    /// quarry and a loiter: 12; none for the cheat panel's sending).
    steps: u32,
    max: Option<u32>,
}

/// A step landing this near a point (or an item that isn't solid) gets there.
const NEAR: i32 = 64;
/// The ways tried, from the goal's own: either side of it by one, two, three, then behind.
const TURNS: [i32; 8] = [0, -1, 1, -2, 2, -3, 3, -4];

impl Walk {
    pub fn new(pid: Pid, actor: ObjId, to: (i32, i32, i32), range: i32) -> Self {
        Self { pid, actor, to, range, route: None, next: 0, dir: 0, ticks: 0, replans: 0, fails: 0, dos: None }
    }

    /// A script's walk to `target` (at `to`), or to the point `to`, as the original's.
    pub fn to(
        gd: &GameData,
        world: &World,
        pid: Pid,
        actor: ObjId,
        to: (i32, i32, i32),
        target: Option<ObjId>,
    ) -> Self {
        let solid = target.and_then(|t| world.get(t)).is_some_and(|t| {
            let tf = gd.typeflags.get(t.shape);
            tf.has(u8data::typeflag::flag::SOLID) && tf.dims().2 > 0
        });
        let best = world.get(actor).map_or(i32::MAX, |a| chess((a.x, a.y), (to.0, to.1)));
        let dos = Dos {
            target,
            solid,
            best,
            last: 8,
            before: 8,
            sweeping: false,
            left: false,
            arrived: false,
            steps: 0,
            max: None,
        };
        Self { dos: Some(dos), ..Self::new(pid, actor, to, 0) }
    }

    /// At most `n` steps (more to go fails it).
    pub fn capped(mut self, n: u32) -> Self {
        if let Some(d) = &mut self.dos {
            d.max = Some(n);
        }
        self
    }

    /// Which way it's walking.
    pub fn dir(&self) -> usize {
        self.dir
    }

    fn reach(&self) -> i32 {
        self.range.max(0) + SLACK
    }

    /// Walking, or in combat advancing.
    fn action(gd: &GameData, world: &World, id: ObjId) -> usize {
        let shape = world.get(id).map_or(0, |it| it.shape);
        match world.in_combat(id) && gd.anims.get(shape, action::ADVANCE).is_some() {
            true => action::ADVANCE,
            false => action::WALK,
        }
    }

    /// Advance one tick. Some(true) = arrived, Some(false) = gave up, None = still walking.
    pub fn step(&mut self, gd: &GameData, world: &mut World) -> Option<bool> {
        if self.dos.is_some() {
            return self.step_dos(gd, world);
        }
        self.ticks += 1;
        if world.is_acting(self.actor) {
            return None; // mid-step
        }
        let it = world.get(self.actor)?;
        if (it.x - self.to.0).abs().max((it.y - self.to.1).abs()) <= self.reach() {
            self.stand(gd, world);
            return Some(true);
        }
        if self.ticks > MAX_TICKS {
            self.stand(gd, world);
            return Some(false);
        }
        let act = Self::action(gd, world, self.actor);
        if self.route.is_some() && world.fails(self.actor) != self.fails {
            // The last step ran into something on the way (ANIMPRIM.C fails it): plan again.
            if let r @ Some(_) = self.replan(gd, world) {
                return r;
            }
        }
        if self.route.is_none() {
            // After a step wouldn't go, plan round people too.
            let goal = (self.to.0, self.to.1);
            match path::find(world, gd, self.actor, act, goal, self.reach(), self.replans > 0) {
                Some(r) => (self.route, self.next) = (Some(r.steps), 0),
                None => {
                    self.stand(gd, world);
                    return Some(false); // no way there (ScummVM's walk fails too: nobody goes part way)
                }
            }
        }
        let Some(&s) = self.route.as_ref()?.get(self.next) else {
            // Steps all taken but not there (they came out other than planned): plan again.
            return self.replan(gd, world);
        };
        if world.walk_fits(gd, self.actor, act, s.dir, s.frames).is_some() {
            self.dir = s.dir;
            self.fails = world.fails(self.actor);
            world.play_part(gd, self.actor, act, s.dir, s.frames);
            self.next += 1;
            return None;
        }
        self.replan(gd, world)
    }

    /// A step of a script's walk (PATHFIND.C process): nothing while the walker is out of the fast
    /// area or acting; done once the step that gets there is taken, or standing on the goal's
    /// spot (at its height; else it fails); else the next step ([`next_way`](Self::next_way)),
    /// failing when no way goes or its steps are used up. Each step is turned to first (a turn
    /// of more than one way round, or before the step that gets there any turn or a stand); it
    /// ends turning to face the goal and standing (PATHFIND.C end).
    fn step_dos(&mut self, gd: &GameData, world: &mut World) -> Option<bool> {
        let mut d = self.dos?;
        if !world.is_fast(self.actor) || world.is_acting(self.actor) {
            return None;
        }
        let it = world.get(self.actor)?;
        if let Some(t) = d.target.filter(|_| d.solid).and_then(|t| world.get(t)) {
            self.to = (t.x, t.y, t.z);
        }
        let done = match () {
            _ if d.arrived => Some(true),
            _ if (it.x, it.y) == (self.to.0, self.to.1) => Some(it.z == self.to.2),
            _ => None,
        };
        let done = done.or_else(|| match self.next_way(gd, world, &mut d) {
            Some(_) if !d.arrived && d.max == Some(d.steps) => Some(false),
            Some(dir) => {
                (self.dir, d.before, d.last, d.steps) = (dir, d.last, dir, d.steps + 1);
                turn_to(gd, world, self.actor, dir, d.arrived);
                world.queue(self.actor, Self::action(gd, world, self.actor), dir, 0);
                None
            }
            None => Some(false),
        });
        self.dos = Some(d);
        if done.is_some() {
            let at = d.target.and_then(|t| world.get(t)).map_or(self.to, |t| (t.x, t.y, t.z));
            self.dir = crate::geom::dir_towards(at.0 - it.x, at.1 - it.y) as usize;
            if !turn_to(gd, world, self.actor, self.dir, true) {
                world.queue(self.actor, stand_of(world, self.actor), 8, 0);
            }
        }
        done
    }

    /// Which way the next step goes (PATHFIND.C getLegalDir): nearer the goal than ever, its
    /// own way frees it from a wall it followed; then the ways in turn (from the goal's, or
    /// round from the last step's while following a wall) till one goes. A step that would
    /// bump into a solid target, or land within [`NEAR`] of the goal, is the last. Turned
    /// aside, it starts following the wall on that side. None: no way goes.
    fn next_way(&self, gd: &GameData, world: &World, d: &mut Dos) -> Option<usize> {
        let (id, act) = (self.actor, Self::action(gd, world, self.actor));
        let it = world.get(id)?;
        let goal = crate::geom::dir_towards(self.to.0 - it.x, self.to.1 - it.y) as usize;
        let far = chess((it.x, it.y), (self.to.0, self.to.1));
        if far < d.best {
            d.best = far;
            if world.walk_fits(gd, id, act, goal, 0).is_some() {
                d.sweeping = false;
            }
        }
        let turn = |base: usize, by: i32| (base as i32 + by).rem_euclid(8) as usize;
        let side = if d.left { -1 } else { 1 };
        let ways: Vec<usize> = match d.sweeping {
            true => (0..8).map(|i| turn(d.last, 4 + side * (i + 1))).collect(),
            false => TURNS.iter().map(|&t| turn(goal, t)).collect(),
        };
        let first = (d.sweeping && d.last != d.before) as usize;
        for (i, &way) in ways.iter().enumerate().skip(first) {
            let landed = world.walk_fits(gd, id, act, way, 0);
            let there = match (d.solid, d.target) {
                (true, Some(t)) => world.walk_meets(gd, id, act, way, t),
                _ => landed.is_some_and(|p| chess((p.0, p.1), (self.to.0, self.to.1)) <= NEAR),
            };
            if there {
                d.arrived = true;
                return Some(way);
            }
            if landed.is_some() {
                if way != goal && !d.sweeping {
                    (d.sweeping, d.left) = (true, i % 2 == 1);
                }
                return Some(way);
            }
        }
        None
    }

    /// Plan again next (round people too), or give up after [`REPLANS`]: Some(false).
    fn replan(&mut self, gd: &GameData, world: &mut World) -> Option<bool> {
        if self.replans >= REPLANS {
            self.stand(gd, world);
            return Some(false);
        }
        (self.replans, self.route) = (self.replans + 1, None);
        None
    }

    /// Back to standing, facing the way it was going, for a walk cut short (its script stopped,
    /// a loiter ended). The walk stays its last action (a killed pathfinder plays no stand):
    /// Corinth, his round cut short by Beren's coming, says "That person is a thief!" as in DOS,
    /// which a last action of standing turns to "This".
    pub fn stand(&self, gd: &GameData, world: &mut World) {
        let Some(mut it) = world.get(self.actor) else { return };
        if let Some((f, flip)) = anim_frame(gd, it.shape, action::STAND, self.dir, 0) {
            it.frame = f;
            it.flags = if flip { it.flags | FLIPPED } else { it.flags & !FLIPPED };
            world.set(gd, self.actor, it);
        }
    }
}

/// The stand `id` turns and ends a walk with: in a fight its combat stand.
fn stand_of(world: &World, id: ObjId) -> usize {
    if world.in_combat(id) {
        action::COMBAT_STAND
    } else {
        action::STAND
    }
}

/// Turn `id` to face `to` (ANIM.C turnToFace), queued after what it's doing: by more than one
/// way round (or `force`d, any), a look left or right (in a fight its combat stand) for each
/// way passed, from where it faces, then a stand facing `to`, after a walk if it was running;
/// `force`d and already facing it, a stand unless it last stood. True if anything was queued.
pub(crate) fn turn_to(gd: &GameData, world: &mut World, id: ObjId, to: usize, force: bool) -> bool {
    let dir = world.facing(gd, id).unwrap_or(to);
    let (stand, last) = (stand_of(world, id), world.last_anim(id));
    if to != dir && (force || (to != (dir + 7) % 8 && to != (dir + 1) % 8)) {
        let clockwise = (1..=4).any(|k| (dir + k) % 8 == to);
        let n = if clockwise { (to + 8 - dir) % 8 } else { (dir + 8 - to) % 8 };
        if matches!(last, action::RUN | action::RUNNING_JUMP) {
            world.queue(id, action::WALK, dir, 0);
        }
        let look = match (world.in_combat(id), clockwise) {
            (true, _) => stand,
            (_, true) => action::LOOK_RIGHT,
            _ => action::LOOK_LEFT,
        };
        for k in 0..n {
            world.queue(id, look, if clockwise { (dir + k) % 8 } else { (dir + 8 - k) % 8 }, 0);
        }
        world.queue(id, stand, to, 0);
        return true;
    }
    if force && last != stand {
        world.queue(id, stand, dir, 0);
        return true;
    }
    false
}

/// The larger of the two distances across (DIST.C).
fn chess(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}
