//! Tony's balls (LEVER's TonysBalls), as BALLS.C has them: a ball (260, its frame the ball's
//! type) after a target, gaining a unit a tick on each axis towards it up to 25, trailing child
//! flames (261) along its path. A ball of type 1 or 4 that runs into a person burns the target
//! (5 to 10 fire) and bursts; type 2 splits off another ball; others bounce back. Two balls that
//! meet burst if either is of type 1 or 4. Into anything else it bounces back, bursting 1 time in
//! 20. Type 0 turns into type 1 one tick in 600; a type 3 splits off a new ball (type 1 or 2)
//! and becomes type 0; a type 2 that runs into a person stops for 3 seconds as type 3.
//! Bursting (BALLS.C Explode) turns the ball and its flames into 261's burst frames for 7 ticks.
use crate::combat::dmg;
use crate::game::Game;
use crate::geom::{dir_towards, DIRS};
use crate::world::{item_flag, ObjId, AVATAR};
use u8data::map::Item;

const BALL: u32 = 260;
const FLAME: u32 = 261;
const MAX_SPEED: i32 = 25;

#[derive(Clone, Debug)]
pub(crate) struct Fireball {
    id: ObjId,
    target: ObjId,
    /// Bit 1: moves in z too; bit 2: trails flames (BALLS.H BallVariety).
    variety: u16,
    v: (i32, i32, i32),
    tail: Vec<ObjId>,
    /// Ticks it holds still before a type 3 splits (Wait(90)).
    pause: u32,
    bursting: bool,
}

impl Game {
    /// TonysBalls(type, variety, at): a ball after the Avatar.
    pub(crate) fn tonys_ball(&mut self, kind: u32, variety: u16, at: (i32, i32, i32)) {
        self.new_ball(kind, variety, AVATAR, at);
    }

    /// Nothing flies on into another map.
    pub(crate) fn drop_fireballs(&mut self) {
        self.fireballs.clear();
    }

    /// Ball::init: placed at the first spot with room from 100 back on x and y, in steps of 25
    /// over a 200 square (35 up for one that moves in z); none if nowhere has room.
    fn new_ball(&mut self, kind: u32, variety: u16, target: ObjId, (x, y, z): (i32, i32, i32)) -> bool {
        let z = if variety & 1 != 0 { z + 35 } else { z };
        let Some((x, y)) = (0..8)
            .flat_map(|j| (0..8).map(move |i| (x - 100 + 25 * i, y - 100 + 25 * j)))
            .find(|&(x, y)| self.world.clear_at(&self.data, BALL, (x, y, z)))
        else {
            return false;
        };
        let flags = item_flag::FAST_ONLY | item_flag::DISPOSABLE;
        let it = Item { shape: BALL, frame: kind, x, y, z, flags, ..Default::default() };
        let id = self.world.add(&self.data, it, true);
        let tail = match variety & 2 {
            0 => vec![],
            _ => (0..if kind == 4 { 3 } else { 5 })
                .map(|i| {
                    let frame = if kind == 4 { i + 1 } else { kind };
                    self.world.add(&self.data, Item { shape: FLAME, frame, x: x + 64, ..it }, true)
                })
                .collect(),
        };
        self.fireballs.push(Fireball { id, target, variety, v: (0, 0, 0), tail, pause: 0, bursting: false });
        true
    }

    /// One tick of every ball (Ball::process), and of every burst.
    pub(crate) fn fly_fireballs(&mut self) {
        let mut balls = std::mem::take(&mut self.fireballs);
        let mut met = vec![];
        balls.retain_mut(|f| {
            let Some(b) = self.world.get(f.id) else { return false };
            if f.bursting {
                // (Explode: a frame a tick, gone after 7; it still drifts as it was going.)
                self.burn_out(f.id);
                for &t in &f.tail {
                    self.burn_out(t);
                }
                if self.world.get(f.id).is_none() {
                    return false;
                }
            }
            if f.pause > 0 {
                f.pause -= 1;
                return true;
            }
            // The flames follow: each to the one ahead of it, the first to the ball.
            for k in (0..f.tail.len()).rev() {
                let to = if k == 0 { Some(b) } else { self.world.get(f.tail[k - 1]) };
                if let (Some(to), Some(mut t)) = (to, self.world.get(f.tail[k])) {
                    (t.x, t.y, t.z) = (to.x, to.y, to.z);
                    self.world.set(&self.data, f.tail[k], t);
                }
            }
            if f.bursting {
                _ = self.ball_step(f);
                return true;
            }
            if b.frame == 3 {
                // (Split: a new ball, type 1 or 2, where it is; then it's type 0.)
                let kind = if self.world.roll(2) == 0 { 2 } else { 1 };
                if self.new_ball(kind, f.variety, AVATAR, (b.x, b.y, b.z)) {
                    self.set_frame(f.id, 0);
                }
            }
            if b.frame == 0 && self.world.roll(600) == 0 {
                self.set_frame(f.id, 1);
            }
            let Some(hit) = self.ball_step(f) else { return true };
            let hot = matches!(b.frame, 1 | 4);
            if self.is_person(hit) {
                if hot {
                    let n = 5 + self.world.roll(6) as i32;
                    let facing = self.world.facing(&self.data, f.target).unwrap_or(0);
                    self.receive_hit(f.target, f.id, (facing + 4) % 8, n, dmg::FIRE);
                    self.ball_burst(f);
                } else if b.frame == 2 {
                    self.set_frame(f.id, 3);
                    (f.pause, f.v.0, f.v.1) = (90, 0, 0);
                } else {
                    (f.v.0, f.v.1) = (-f.v.0, -f.v.1);
                }
            } else if self.world.get(hit).is_some_and(|o| o.shape == BALL) {
                if hot || self.world.get(hit).is_some_and(|o| matches!(o.frame, 1 | 4)) {
                    met.push(hit);
                    self.ball_burst(f);
                } else {
                    (f.v.0, f.v.1) = (-f.v.0, -f.v.1);
                }
            } else if self.world.roll(20) == 0 {
                self.ball_burst(f);
            } else {
                (f.v.0, f.v.1) = (-f.v.0, -f.v.1);
            }
            true
        });
        // A ball another one met bursts too.
        balls.append(&mut self.fireballs); // (and those just split off)
        for id in met {
            if let Some(k) = balls.iter().position(|f| f.id == id) {
                let mut f = balls[k].clone();
                self.ball_burst(&mut f);
                balls[k] = f;
            }
        }
        self.fireballs = balls;
    }

    /// Ball::cantMove: speed up towards the target, then move there if the way is clear (else,
    /// moving in z, try it level); what was in the way, if anything.
    fn ball_step(&mut self, f: &mut Fireball) -> Option<ObjId> {
        let b = self.world.get(f.id)?;
        let t = self.world.get(f.target)?;
        let d = DIRS[dir_towards(t.x - b.x, t.y - b.y) as usize];
        f.v.0 = (f.v.0 + d.0).clamp(-MAX_SPEED, MAX_SPEED);
        f.v.1 = (f.v.1 + d.1).clamp(-MAX_SPEED, MAX_SPEED);
        let rises = f.variety & 1 != 0;
        if rises {
            f.v.2 += if t.z > b.z { 1 } else { -1 };
        }
        let mut z = b.z + f.v.2;
        let bounced = !(0..240).contains(&z);
        if bounced {
            z = z.clamp(0, 240);
            f.v.2 = -f.v.2;
        }
        // (The original doesn't move it at all unless the whole way is clear.)
        let hit = self.world.sweep(&self.data, f.id, (b.x + f.v.0, b.y + f.v.1, z)).map(|(h, _)| h);
        if hit.is_some() {
            self.world.set(&self.data, f.id, b);
            if rises && self.world.sweep(&self.data, f.id, (b.x + f.v.0, b.y + f.v.1, b.z)).is_none() {
                if !bounced {
                    f.v.2 = -f.v.2;
                }
                return None; // (level, the way was clear)
            }
            self.world.set(&self.data, f.id, b);
        }
        hit
    }

    /// Explode: the ball and its flames turn into 261's bursts.
    fn ball_burst(&mut self, f: &mut Fireball) {
        if f.bursting {
            return;
        }
        f.bursting = true;
        for id in [f.id].into_iter().chain(f.tail.iter().copied()) {
            if let Some(mut it) = self.world.get(id) {
                it.frame = match it.frame {
                    0 => 5,
                    1 | 4 => 15,
                    2 => 25,
                    _ => 35,
                };
                // (The burst's count of 7 rides in the frame: start + 6 is its last.)
                it.quality = 1;
                it.shape = FLAME;
                self.world.set(&self.data, id, it);
            }
        }
    }

    /// A burst's next frame; gone after its seventh tick.
    fn burn_out(&mut self, id: ObjId) {
        let Some(mut it) = self.world.get(id) else { return };
        it.quality += 1;
        if it.quality > 7 {
            self.world.remove(id);
        } else {
            it.frame += 1;
            self.world.set(&self.data, id, it);
        }
    }

    fn set_frame(&mut self, id: ObjId, frame: u32) {
        if let Some(mut it) = self.world.get(id) {
            it.frame = frame;
            self.world.set(&self.data, id, it);
        }
    }
}
