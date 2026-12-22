//! Things flying and falling (ScummVM's GravityProcess): a speed per tick, pulled down by
//! gravity; walls turn it back at half speed, landing on something not floor-like — or hard —
//! bounces it off at a random angle, and people who fall far are hurt. Also explosions, which
//! hurt and hurl whatever is near.
use crate::combat::dmg;
use crate::game::Game;
use crate::geom::dir_towards;
use crate::usecode::{event, Pid};
use crate::world::{item_flag, ObjId};
use u8data::{anim::action, typeflag::flag};

/// Falls at least this high hurt; this high or more kill.
const HURT_FROM: i32 = 80;
const KILL_FROM: i32 = 104;
/// What scripts' `fall` and knocked-over things fall with.
pub const GRAVITY: i32 = 4;
/// Explosions reach this far (world units, across and up or down) and hurt 6–11.
const BLAST: i32 = 160;
const BLAST_DAMAGE: (u32, u32) = (6, 11);
/// The explosion's look (U8: shape 578 frames 20–34) and sounds (one of two).
const BLAST_SPRITE: (u32, u32, u32) = (578, 20, 34);
const BLAST_SFX: [u16; 2] = [31, 158];

pub(crate) struct Flight {
    pub(crate) id: ObjId,
    v: (i32, i32, i32),
    gravity: i32,
    /// Highest point (people: how far they fall).
    top: i32,
    /// Scripts waiting for it to come to rest.
    pids: Vec<Pid>,
    /// Sliding off something (climbing Classic): a wall turns it right back, not at half speed.
    sliding: bool,
    /// Ticks in a row it was stopped sideways where it was, not moving at all.
    stalled: u8,
}

impl Game {
    /// Send `id` flying (`v` units a tick, pulled down by `gravity`); one already flying gets
    /// the push added. `pid` (if any) ends when it comes to rest. Things inside others don't fly.
    pub fn hurl(&mut self, id: ObjId, v: (i32, i32, i32), gravity: i32, pid: Option<Pid>) {
        let Some(it) = self.world.get(id).filter(|_| self.world.container(id).is_none()) else {
            self.finish_all(pid);
            return;
        };
        match self.flights.iter_mut().find(|f| f.id == id) {
            Some(f) => {
                f.v = (f.v.0 + v.0, f.v.1 + v.1, f.v.2 + v.2);
                f.gravity = f.gravity.max(gravity);
                f.pids.extend(pid);
            }
            None => {
                self.flights.push(Flight {
                    id,
                    v,
                    gravity,
                    top: it.z,
                    pids: pid.into_iter().collect(),
                    sliding: false,
                    stalled: 0,
                });
            }
        }
    }

    /// `id` drops if nothing holds it up (things fixed in place, weightless or hanging don't).
    pub fn fall(&mut self, id: ObjId) {
        let Some(it) = self.world.get(id) else { return };
        let tf = self.data.typeflags.get(it.shape);
        if tf.has(flag::FIXED) || tf.weight == 0 || it.flags & item_flag::HANGING != 0 {
            return;
        }
        self.hurl(id, (0, 0, 0), GRAVITY, None);
    }

    fn finish_all(&mut self, pids: impl IntoIterator<Item = Pid>) {
        if let Some(s) = &mut self.scripts {
            pids.into_iter().for_each(|p| s.vm.finish(p, 0));
        }
    }

    /// One tick of everything in the air.
    pub(crate) fn fly(&mut self) {
        let mut flights = std::mem::take(&mut self.flights);
        // Each tick's move is one collideMove (MOTRAK.C makeItSo): what it meets on the way that
        // it wasn't touching where this tick began gets hit (a body part landing on the next one
        // it lay beside when thrown, but bounced off the ceiling since).
        let starts: Vec<_> = flights
            .iter()
            .filter(|f| !self.world.is_void(f.id))
            .filter_map(|f| self.world.get(f.id).map(|it| (f.id, (it.x, it.y, it.z), self.world.contacts(f.id))))
            .collect();
        // Falling with the move button held, the Avatar may catch a ledge (GRAVITY.C).
        if let Some(i) = flights.iter().position(|f| f.id == crate::world::AVATAR).filter(|_| !self.avatar_dead) {
            if self.avatar.as_mut().is_some_and(|a| a.cling(&self.data, &mut self.world)) {
                let f = flights.remove(i);
                self.finish_all(f.pids);
            }
        }
        let (mut landed, mut struck) = (vec![], vec![]);
        flights.retain_mut(|f| {
            let Some(it) = self.world.get(f.id).filter(|_| !self.world.is_void(f.id)) else {
                landed.push((f.id, 0, std::mem::take(&mut f.pids)));
                return false;
            };
            f.top = f.top.max(it.z);
            if it.z <= 0 && f.v.2 < 0 {
                landed.push((f.id, f.top - it.z, std::mem::take(&mut f.pids)));
                return false;
            }
            let to = (it.x + f.v.0, it.y + f.v.1, (it.z + f.v.2).max(0));
            let Some((hit, dirs)) = self.world.sweep(&self.data, f.id, to) else {
                f.v.2 -= f.gravity; // free flight
                return true;
            };
            struck.push((f.id, hit));
            if dirs & 4 != 0 && f.v.2 < 0 {
                // Came down on something.
                let actor = it.npc != 0;
                let floor = self.world.index(hit).is_some_and(|i| self.world.entry(i).traits.land);
                let at = self.world.get(f.id).map_or(to, |i| (i.x, i.y, i.z));
                let mut done = true;
                if f.id == crate::world::AVATAR && self.world.classic {
                    done = self.slide(f, at);
                } else if !self.world.fits(&self.data, f.id, at) {
                    // On an edge: slide off.
                    done = false;
                    f.v.2 = 0;
                    if f.v.0.abs() < 16 {
                        f.v.0 = if f.v.0 >= 0 { 16 } else { -16 };
                    }
                    if f.v.1.abs() < 16 {
                        f.v.1 = if f.v.1 >= 0 { 16 } else { -16 };
                    }
                } else if f.v.2 < -2 && !actor && (!floor || f.v.2 < -2 * f.gravity) {
                    // A bounce, off at an angle.
                    f.v.2 = -f.v.2 / 3;
                    let speed = f.v.0.abs() + f.v.1.abs() + f.v.2;
                    let turn = (self.world.roll(1000) as f64 / 1000.0 - 0.5) * std::f64::consts::PI;
                    let heading = (f.v.1 as f64).atan2(f.v.0 as f64) + turn;
                    f.v.0 += (heading.cos() * speed as f64) as i32;
                    f.v.1 += (heading.sin() * speed as f64) as i32;
                    if floor {
                        (f.v.0, f.v.1, f.v.2) = (f.v.0 / 4, f.v.1 / 4, f.v.2 / 2);
                        done = f.v.2 == 0;
                    } else {
                        done = false;
                        if f.v.0.abs() > 2 {
                            f.v.0 /= 2;
                        }
                        if f.v.1.abs() > 2 {
                            f.v.1 /= 2;
                        }
                    }
                }
                let z = self.world.get(f.id).map_or(0, |i| i.z);
                if done {
                    landed.push((f.id, f.top - z, std::mem::take(&mut f.pids)));
                    return false;
                }
                f.top = z; // touched down, bouncing on
                return true;
            }
            // A wall (or a ceiling): back off at half speed (sliding: at full, GRAVITY.C). Wedged
            // between two, sliding, that rule alone turns it right back from each in turn for
            // good, never moving and never down: it drops down between them instead.
            let still = self.world.get(f.id).is_some_and(|n| (n.x, n.y, n.z) == (it.x, it.y, it.z));
            f.stalled = if still && f.sliding { f.stalled + 1 } else { 0 };
            if f.stalled >= 2 {
                (f.v.0, f.v.1) = (0, 0);
                return true;
            }
            let back = if f.sliding { 1 } else { 2 };
            if dirs & 1 != 0 {
                f.v.0 = -f.v.0 / back;
            }
            if dirs & 2 != 0 {
                f.v.1 = -f.v.1 / back;
            }
            if dirs & 4 != 0 {
                f.v.2 = -f.v.2 / 2;
            }
            true
        });
        flights.append(&mut self.flights); // any started meanwhile
        self.flights = flights;
        for (id, from, before) in starts {
            let Some(it) = self.world.get(id) else { continue };
            let d = (it.x - from.0, it.y - from.1, it.z - from.2);
            // What stopped it is struck first (MOTRAK.C makeItSo: hit and gotHit, but a pile
            // running into a pile of its own kind), then what it newly touches.
            let hit = struck.iter().find(|s| s.0 == id).map(|s| s.1).filter(|&h| !self.same_pile(id, h));
            if let Some(h) = hit {
                let args = |o: ObjId| [o.to_le_bytes(), crate::touch::force(d).to_le_bytes()].concat();
                self.trigger_with(id, event::HIT, &args(h));
                self.trigger_with(h, event::GOT_HIT, &args(id));
            }
            if d != (0, 0, 0) {
                // What else it meets gets no force: landing across water tiles, the others'
                // scripts find the Avatar no longer on them and don't splash again. Someone's
                // footing takes it in, so their step's contacts don't run these again.
                let before: Vec<ObjId> = before.into_iter().chain(hit).collect();
                let now = self.touched(id, &before, 0);
                if let Some(f) = self.footing.get_mut(&id) {
                    f.1 = now;
                }
            }
        }
        for (id, height, pids) in landed {
            self.landed(id, height);
            self.finish_all(pids);
        }
    }

    /// Climbing Classic, the Avatar come down on something (GRAVITY.C): standing if land is
    /// under two opposite corners of his footprint; else he slides, pushed 4 away from land on
    /// one side only, and 4 more each tick the way he drifts on each axis (a way at random if
    /// still) up to 16. True if he stands.
    fn slide(&mut self, f: &mut Flight, at: (i32, i32, i32)) -> bool {
        use crate::world::corner::*;
        let c = self.world.land_support(&self.data, f.id, at, false);
        f.sliding = !supported(c);
        if !f.sliding {
            return true;
        }
        let only = |s: u8| c != 0 && c & !s == 0;
        f.v.1 += 4 * (only(NE | NW) as i32 - only(SE | SW) as i32);
        f.v.0 += 4 * (only(SW | NW) as i32 - only(NE | SE) as i32);
        for v in [&mut f.v.0, &mut f.v.1] {
            if v.abs() < 16 {
                *v += match v.signum() {
                    0 => [4, -4][self.world.roll(2) as usize],
                    s => 4 * s,
                };
            }
        }
        f.v.2 = 0;
        false
    }

    /// Two piles of the same thing (they'd merge, not strike: MOTRAK.C).
    fn same_pile(&self, a: ObjId, b: ObjId) -> bool {
        use u8data::typeflag::family;
        let (Some(x), Some(y)) = (self.world.get(a), self.world.get(b)) else { return false };
        x.shape == y.shape && matches!(self.data.typeflags.get(x.shape).family, family::QUANTITY | family::REAGENT)
    }

    /// `id`'s flight ends where it is: its GravityTracker killed, which counts as failed, so
    /// nobody lands or is hurt by it (GRAVITY.C's destructor); whoever waited on it goes on.
    pub(crate) fn stop_flight(&mut self, id: ObjId) {
        if let Some(i) = self.flights.iter().position(|f| f.id == id) {
            let f = self.flights.remove(i);
            self.finish_all(f.pids);
        }
    }

    /// `id` came down from `height` above: a person falling far is hurt (or killed), then lands.
    fn landed(&mut self, id: ObjId, height: i32) {
        let alive = self.stats.get(id).filter(|s| !s.dead && self.world.get(id).is_some_and(|it| it.npc != 0));
        let Some(s) = alive else { return };
        let dir = self.world.get(id).and_then(|it| crate::avatar::facing(&self.data, &it)).unwrap_or(0);
        if height >= HURT_FROM {
            let damage = if height < KILL_FROM { (height - 72) / 4 } else { s.hp as i32 };
            self.receive_hit(id, 0, dir, damage, dmg::FALLING | dmg::PIERCE);
            self.sfx(51, 0);
        } else if self.world.last_anim(id) == action::DIE {
            // (Dying, it dies on: GravityTracker's end.)
        } else if id == crate::world::AVATAR {
            self.world.stop_acting(&self.data, id); // (a script's action of his ends)
            self.avatar.as_mut().map(crate::avatar::Avatar::land);
        } else {
            // What it was acting out ends; it lands (and, fighting, takes its stance).
            self.world.stop_acting(&self.data, id);
            let land = self.world.play(&self.data, id, action::LAND, dir).is_some();
            match self.world.in_combat(id) {
                true if land => self.world.then_play(id, action::COMBAT_STAND, dir),
                true => _ = self.world.play(&self.data, id, action::COMBAT_STAND, dir),
                false => {}
            }
        }
    }

    /// `id` blows up: a burst and a bang where it was, gone (if `destroy`), and everything near
    /// takes a blunt, fiery blow.
    pub fn explode(&mut self, id: ObjId, destroy: bool) {
        let Some(it) = self.world.get(id) else { return };
        let (shape, first, last) = BLAST_SPRITE;
        let pid = self.scripts.as_mut().map_or(0, |s| s.vm.spawn_external(0, 0));
        self.start_sprite(pid, shape, (first, last), 1, 1, (it.x, it.y, it.z));
        let sfx = BLAST_SFX[self.world.roll(2) as usize];
        if let Some(s) = &mut self.scripts {
            s.vm.events.push_back(crate::usecode::UiEvent::Sfx { sfx, item: 0, looping: false, bg: false });
        }
        if destroy {
            self.world.destroy(&self.data, id);
        }
        let near: Vec<ObjId> = self.world.area(it.x, it.y, BLAST).into_iter().filter(|&o| o != id).collect();
        for o in near {
            let Some(t) = self.world.get(o).filter(|t| (t.z - it.z).abs() <= BLAST && !self.world.is_void(o)) else {
                continue;
            };
            let dir = dir_towards(t.x - it.x, t.y - it.y) as usize;
            let damage = BLAST_DAMAGE.0 + self.world.roll(BLAST_DAMAGE.1 - BLAST_DAMAGE.0 + 1);
            self.receive_hit(o, 0, dir, damage as i32, dmg::BLUNT | dmg::FIRE);
        }
    }

    /// Is `id` the kind of thing that explodes when struck (TYPEFLAG)?
    pub(crate) fn explosive(&self, id: ObjId) -> bool {
        self.world.get(id).is_some_and(|it| self.data.typeflags.raw(it.shape)[5] & 0x20 != 0)
    }
}

/// Oil flasks (igniteChaos sets them off), and how far round the point it reaches.
const OIL_FLASK: u32 = 592;

impl Game {
    /// igniteChaos(x, y): every oil flask within reach of the point is used (lit).
    pub(crate) fn ignite(&mut self, x: i32, y: i32) {
        let flasks: Vec<ObjId> = self
            .world
            .area(x, y, BLAST)
            .into_iter()
            .filter(|&o| self.world.get(o).is_some_and(|it| it.shape == OIL_FLASK))
            .collect();
        for f in flasks {
            self.trigger(f, crate::usecode::event::USE);
        }
    }
}
