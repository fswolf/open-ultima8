//! The original's own debugging cheats (WORLD.C CheatWindow, ANIM.C's F-keys, GRANTPEA.C
//! createNpc), for the viewer's cheat panel: teleports, the Hackmover, setting people on each
//! other, sending them about, making monsters and scattering kit.
use crate::game::Game;
use crate::world::{item_flag, ObjId, AVATAR};
use u8data::map::Item;

/// Shift-F1's creatures: shape, and the name the original's prompt gives (fuller here).
pub const MONSTERS: [(u32, &str); 18] = [
    (142, "Ghoul"),
    (411, "Ghost"),
    (119, "Skeleton"),
    (120, "Torax"),
    (83, "Troll"),
    (96, "Daemon"),
    (214, "Golem"),
    (509, "Seeker"),
    (413, "Giant head"),
    (357, "Troodle"),
    (574, "Guard"),
    (807, "Spider"),
    (806, "Rat"),
    (707, "Peasant"),
    (76, "Kith"),
    (808, "Invisible man"),
    (824, "Bug"),
    (377, "Twister"),
];
/// Shift-F2: one of each weapon.
const WEAPONS: [u32; 15] = [540, 541, 542, 420, 419, 418, 417, 815, 822, 816, 821, 820, 819, 818, 817];
/// Shift-F3: (shape, frame) of the bombs and the like.
const BOMBS: [(u32, u32); 5] = [(579, 0), (579, 4), (750, 0), (592, 0), (592, 4)];
/// Shift-F5: every second frame of each armour.
const ARMOURS: [u32; 12] = [539, 532, 531, 523, 530, 841, 64, 842, 844, 845, 843, 823];

/// The Avatar's state as Shift-F4 steps it round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hardiness {
    Normal,
    Immortal,
    Invincible,
}

impl Game {
    /// Where NPC `n` is: map and spot (None: nowhere, "at lunch" as the original puts it).
    pub fn whereabouts(&self, n: ObjId) -> Option<(u16, (i32, i32, i32))> {
        if !(1..256).contains(&n) {
            return None;
        }
        let here = self.world.get(n).filter(|_| !self.world.is_void(n)).map(|it| (self.map(), (it.x, it.y, it.z)));
        let elsewhere = || {
            let seen = self.visited.iter().find_map(|(&m, w)| w.get(n).filter(|_| !w.is_void(n)).map(|it| (m, it)));
            let (m, it) = seen.or_else(|| self.data.actor(n).map(|(m, it)| (m as u16, it)))?;
            Some((m, (it.x, it.y, it.z)))
        };
        here.or_else(elsewhere).filter(|&(m, _)| m != 0)
    }

    /// The Avatar to (x, y, z) on `map`: a real place only (height under 250, map 1 to 254, and
    /// one with something on it: the original went to an empty map too, and you fell forever).
    pub fn cheat_teleport(&mut self, map: u16, at: (i32, i32, i32)) -> bool {
        let real = (0..250).contains(&at.2) && (1..255).contains(&map) && at.0 >= 0 && at.1 >= 0;
        real && self.maps.contains(&map) && self.put_avatar(map, at)
    }

    /// F4: `attacker` goes after `victim` (into combat if it isn't), whoever they are (the
    /// living: the dead don't fight).
    pub fn set_on(&mut self, attacker: ObjId, victim: ObjId) -> bool {
        let alive = |id: ObjId| self.stats.get(id).is_none_or(|s| !s.dead);
        let person = |id: ObjId| id < 256 && self.world.get(id).is_some_and(|it| it.npc != 0) && alive(id);
        if attacker == AVATAR || !person(attacker) || !person(victim) || attacker == victim {
            return false;
        }
        self.world.set_in_combat(attacker, true);
        let mut t = self.world.target(attacker);
        (t.now, t.fixed) = (victim, victim);
        self.world.restore_target(attacker, t);
        true
    }

    /// F5: `npc` walks to `to` (someone, or a spot), as far as a way goes (the original's
    /// pathfinder), its routine stopped.
    pub fn send_to(&mut self, npc: ObjId, to: Result<ObjId, (i32, i32, i32)>) -> bool {
        if npc == AVATAR || !self.world.get(npc).is_some_and(|it| it.npc != 0) {
            return false;
        }
        let (at, target) = match to {
            Ok(t) => match self.world.get(t) {
                Some(it) => ((it.x, it.y, it.z), Some(t)),
                None => return false,
            },
            Err(p) => (p, None),
        };
        // (Its routine stops, or the next order it gives takes the walk over; ours.)
        self.stop_walking(npc);
        self.stop_loitering(npc);
        let Some(s) = self.scripts.as_mut() else { return false };
        s.vm.kill_item_procs(npc, crate::usecode::vm::PROC_TYPE_ALL, 0);
        let pid = s.vm.spawn_external(npc, crate::usecode::vm::PATHFINDER);
        let walk = crate::npc::Walk::to(&self.data, &self.world, pid, npc, at, target);
        self.walks.push(walk);
        true
    }

    /// Shift-F1: a creature of `shape` somewhere free within 250 of the Avatar (ten tries).
    pub fn create_monster(&mut self, shape: u32) -> Option<ObjId> {
        let at = self.free_spot(shape, 250)?;
        self.make_monster(shape, at, None)
    }

    /// Shift-F2, F3, F5: one of each weapon, the bombs, every second frame of each armour,
    /// scattered about the Avatar (each where it fits, ten tries; gone once out of the fast
    /// area, as the original makes them). How many were put down.
    pub fn drop_weapons(&mut self) -> usize {
        WEAPONS.iter().filter(|&&s| self.drop_near(s, 0, 400)).count()
    }
    pub fn drop_bombs(&mut self) -> usize {
        BOMBS.iter().filter(|&&(s, f)| self.drop_near(s, f, 300)).count()
    }
    pub fn drop_armour(&mut self) -> usize {
        let frames: Vec<(u32, u32)> = ARMOURS
            .iter()
            .flat_map(|&s| (0..self.data.shapes.get(s).len() as u32).step_by(2).map(move |f| (s, f)))
            .collect();
        frames.into_iter().filter(|&(s, f)| self.drop_near(s, f, 400)).count()
    }

    fn drop_near(&mut self, shape: u32, frame: u32, spread: i32) -> bool {
        let Some((x, y, z)) = self.free_spot(shape, spread) else { return false };
        let it = Item { shape, frame, x, y, z, flags: item_flag::FAST_ONLY, ..Item::default() };
        let id = self.world.add(&self.data, it, true);
        self.world.set_fast(id, self.world.in_fast_area(x, y));
        true
    }

    /// A spot within `spread` of the Avatar on his level where `shape` can be (ten tries).
    fn free_spot(&mut self, shape: u32, spread: i32) -> Option<(i32, i32, i32)> {
        let a = self.world.get(AVATAR)?;
        (0..10).find_map(|_| {
            let mut off = || self.world.roll(2 * spread as u32 + 1) as i32 - spread;
            let at = (a.x + off(), a.y + off(), a.z);
            self.world.can_exist_at(&self.data, shape, at, crate::world::exist::LAND, None).then_some(at)
        })
    }

    /// How hard the Avatar is to kill.
    pub fn hardiness(&self) -> Hardiness {
        match self.stats.get(AVATAR) {
            Some(s) if s.immortal => Hardiness::Immortal,
            Some(s) if s.invincible => Hardiness::Invincible,
            _ => Hardiness::Normal,
        }
    }

    pub fn set_hardiness(&mut self, h: Hardiness) {
        if let Some(s) = self.stats.get_mut(AVATAR) {
            (s.immortal, s.invincible) = (h == Hardiness::Immortal, h == Hardiness::Invincible);
        }
    }

    /// Alt-F4: hit points and mana back up to twice strength and intelligence.
    pub fn restore_avatar(&mut self) {
        if let Some(s) = self.stats.get_mut(AVATAR) {
            (s.hp, s.mana) = (2 * s.str as i16, 2 * s.int as i16);
        }
    }

    /// Ctrl-F4: everyone fighting within 2048 of the Avatar stops.
    pub fn end_fights_near(&mut self) -> usize {
        let Some(a) = self.world.get(AVATAR) else { return 0 };
        let near: Vec<ObjId> = self
            .world
            .fighters()
            .into_iter()
            .filter(|&id| id != AVATAR && self.stats.get(id).is_none_or(|s| !s.dead))
            .filter(|&id| self.world.get(id).is_some_and(|it| (it.x - a.x).abs().max((it.y - a.y).abs()) <= 0x800))
            .collect();
        for &id in &near {
            self.world.set_in_combat(id, false);
        }
        near.len()
    }

    /// The game's hour (since the start), and setting it (the time menu).
    pub fn hours(&self) -> u32 {
        self.minutes() / 60
    }
    pub fn set_hours(&mut self, h: u32) {
        self.set_minutes(h * 60);
        self.scheduled = None;
    }
}
