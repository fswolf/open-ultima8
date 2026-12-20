//! Monsters from eggs. A monster egg (family 7) holds a creature's shape in its quality (low 11
//! bits; the top 5 its chance of hatching) and an id and activity in its map byte (id above
//! bit 3, activity below). Scripts hatch them: a usecode egg (MONEGG) or a fast-area marker
//! (MONFAST) runs over the monster eggs about and calls `hatch` on those with its id.
//!
//! A hatched creature takes a free NPC slot, the way the original's saves show: numbers are
//! handed out lowest first, and a creature is put away again (into the void, marked ETHEREAL,
//! its slot free) when it leaves the fast area or the Avatar leaves the map. Its hit points and
//! dexterity are rolled from its kind's ranges ([`monsters`]); strength and intelligence 0.
use crate::game::Game;
use crate::monsters;
use crate::stats::Npc;
use crate::world::{item_flag, ObjId, World, AVATAR};
use u8data::{anim::action, map::Item};

/// Put away: in the void, and marked so in saves.
const PARKED: u16 = item_flag::ETHEREAL | item_flag::FAST_ONLY;
/// Monster egg quality: the creature's shape; above it, which of these chances in a hundred it
/// has of hatching each time (MONEGG.C).
const SHAPE_MASK: u16 = 0x7FF;
const HATCH_CHANCE: [u32; 8] = [5, 10, 20, 35, 50, 65, 80, 100];
/// How far round a ghost its skulls are counted (ANIMCALL.C).
const SKULL_COUNT: i32 = 1536;

/// Distance between two things (the larger of the ground and height gaps).
fn dist(a: &Item, b: &Item) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs()).max((a.z - b.z).abs())
}

/// Monster egg map byte: activity (0 loiter, 1 fight, 2 stand).
const ACTIVITY_MASK: u8 = 0x07;

fn parked(it: &Item) -> bool {
    it.flags & PARKED == PARKED
}

impl Game {
    /// A script hatching monster egg `e`: by its chance, as [`hatch_monster`](Self::hatch_monster).
    pub fn hatch_by_chance(&mut self, e: Item) -> Option<ObjId> {
        let chance = HATCH_CHANCE.get((e.quality >> 11) as usize).copied().unwrap_or(100);
        (self.world.roll(100) < chance).then(|| self.hatch_monster(e)).flatten()
    }

    /// Hatch monster egg `e`: its creature appears there, if there's room and a free slot.
    pub fn hatch_monster(&mut self, e: Item) -> Option<ObjId> {
        let shape = (e.quality & SHAPE_MASK) as u32;
        if shape == 0 || !self.world.clear_at(&self.data, shape, (e.x, e.y, e.z)) {
            return None;
        }
        let id = self.make_monster(shape, (e.x, e.y, e.z), None)?;
        match e.mapnum & ACTIVITY_MASK {
            0 => self.start_loitering(id),
            1 => self.world.set_in_combat(id, true),
            _ => {} // stand
        }
        Some(id)
    }

    /// A new creature of `shape` at `at` facing `dir` (else any way), in a free NPC slot, with
    /// hit points and dexterity rolled for its kind; thrown away on leaving the fast area.
    pub(crate) fn make_monster(&mut self, shape: u32, (x, y, z): (i32, i32, i32), dir: Option<usize>) -> Option<ObjId> {
        let id = self.free_npc()?;
        for w in self.visited.values_mut() {
            Self::clear_slot(w, id);
        }
        Self::clear_slot(&mut self.world, id);
        let dir = dir.unwrap_or_else(|| self.world.roll(8) as usize);
        let frame = crate::avatar::anim_frame(&self.data, shape, action::STAND, dir, 0).map_or(0, |f| f.0);
        let flags = item_flag::FAST_ONLY | item_flag::DISPOSABLE | item_flag::IN_NPC_LIST;
        let map = self.map() as u8;
        let it = Item { x, y, z, shape, frame, flags, npc: id, npcnum: id as u8, mapnum: map, ..Item::default() };
        self.world.put_actor(&self.data, it);
        self.world.set_void(id, false);
        let kind = monsters::get(shape);
        let roll = |w: &mut World, (lo, hi): (u16, u16)| lo + w.roll(hi.saturating_sub(lo) as u32 + 1) as u16;
        let hp = kind.map_or(1, |m| roll(&mut self.world, m.hp));
        let dex = kind.map_or(10, |m| roll(&mut self.world, (m.dex.0 as u16, m.dex.1 as u16)) as u8);
        let align = kind.map_or(0, |m| m.alignment);
        if let Some(s) = self.stats.get_mut(id) {
            *s = Npc { hp: hp as i16, dex, alignment: align & 0xF, enemies: align >> 4, ..Npc::default() };
        }
        Some(id)
    }

    /// Creatures' special frames (ANIMCALL.C generalAnimCall): a ghost swinging pulls off a
    /// skull and sends it after whoever it fights (six at most about); a skull that comes close
    /// to the Avatar bursts.
    pub(crate) fn anim_calls(&mut self) {
        for (id, act) in std::mem::take(&mut self.world.calls) {
            let dead = self.stats.get(id).is_some_and(|s| s.dead);
            let Some(it) = self.world.get(id).filter(|_| !self.world.is_void(id) && !dead) else { continue };
            match it.shape {
                monsters::GHOST if act == action::ATTACK && self.near(monsters::SKULL, &it, SKULL_COUNT) < 6 => {
                    let dir = self.world.facing(&self.data, id).unwrap_or(0);
                    let (dx, dy) = crate::geom::DIRS[dir];
                    if let Some(s) =
                        self.make_monster(monsters::SKULL, (it.x + dx * 32, it.y + dy * 32, it.z + 32), Some(dir))
                    {
                        let t = self.world.target(id).now;
                        self.world.set_in_combat(s, true);
                        self.world.set_target(s, t);
                    }
                }
                monsters::SKULL if self.world.get(AVATAR).is_some_and(|a| dist(&a, &it) <= 96) => self.skull_bursts(id),
                _ => {}
            }
        }
    }

    /// A skull bursts: dead, blown up, gone (ANIMCALL.C: setDead, explode).
    pub(crate) fn skull_bursts(&mut self, id: ObjId) {
        if let Some(s) = self.stats.get_mut(id) {
            s.dead = true;
        }
        self.explode(id, false);
        self.put_away(id);
    }

    /// How many living `shape`s are within `range` of `it`.
    pub(crate) fn near(&self, shape: u32, it: &Item, range: i32) -> usize {
        let alive = |o: &ObjId| !self.stats.get(*o).is_some_and(|s| s.dead) && !self.world.is_void(*o);
        let close = |o: &ObjId| self.world.get(*o).is_some_and(|t| t.shape == shape && dist(&t, it) <= range);
        self.world.area(it.x, it.y, range).into_iter().filter(|o| close(o) && alive(o)).count()
    }

    /// The lowest NPC number nobody holds: never used, or a creature put away.
    fn free_npc(&self) -> Option<ObjId> {
        self.free_npcs().first().copied()
    }

    /// A script made actor `id` (createActor): whatever held its slot on other maps is gone.
    pub(crate) fn made_actor(&mut self, id: ObjId) {
        for w in self.visited.values_mut() {
            Self::clear_slot(w, id);
        }
    }

    /// NPC numbers nobody holds, lowest first.
    pub(crate) fn free_npcs(&self) -> Vec<ObjId> {
        let worlds: Vec<&World> = std::iter::once(&self.world).chain(self.visited.values()).collect();
        let loaded = |m: usize| worlds.iter().any(|w| w.map() as usize == m);
        (AVATAR + 1..255) // (255 is the original's free-list tail: never handed out)
            .filter(|&n| {
                let mut here = worlds.iter().filter_map(|w| w.index(n).map(|i| &w.entry(i).it)).peekable();
                if here.peek().is_some() {
                    return here.all(parked);
                }
                // Not in any map we hold: as the save has it (a map we hold without it: gone).
                match self.data.itemcach.as_deref().and_then(|d| u8data::map::actor_row(d, n as usize)) {
                    None => true,
                    Some((m, it)) => parked(&it) || (loaded(m) && (it.x, it.y) != (0, 0)),
                }
            })
            .collect()
    }

    /// Clear whatever held NPC slot `id` in `w` (a creature put away), with its belongings.
    fn clear_slot(w: &mut World, id: ObjId) {
        if w.index(id).is_some_and(|i| !w.entry(i).gone) {
            w.take_contents(id);
            w.remove(id);
        }
    }

    /// Put a hatched creature away: off the map, its slot free (it stays in the save as the
    /// original leaves them).
    pub(crate) fn put_away(&mut self, id: ObjId) {
        let Some(mut it) = self.world.get(id) else { return };
        self.end_procs(id); // (its slot is handed out again: nothing of its own may outlive it)
        it.flags |= item_flag::ETHEREAL;
        self.world.set(&self.data, id, it);
        self.world.set_void(id, true);
        self.world.set_in_combat(id, false);
        self.fights.remove(&id);
        self.stop_loitering(id);
        self.rising.retain(|&(r, ..)| r != id);
        self.stop_walking(id);
    }

    /// `id` is destroyed (ITEM.C destroy, ITEMCACH.C destroy): what it held is left where it
    /// stood, its processes end and its NPC slot is free (put away, as a hatched creature).
    pub(crate) fn vanish(&mut self, id: ObjId) {
        let Some(it) = self.world.get(id).filter(|_| !self.world.is_void(id)) else { return };
        for c in self.world.contents(id) {
            self.world.move_to_map(&self.data, c, (it.x, it.y, it.z));
        }
        self.put_away(id);
        if let Some(mut it) = self.world.get(id) {
            it.flags |= PARKED;
            self.world.set(&self.data, id, it);
        }
    }

    /// End every process running for `id`.
    pub(crate) fn end_procs(&mut self, id: ObjId) {
        if let Some(s) = &mut self.scripts {
            s.vm.kill_item_procs(id, crate::usecode::vm::PROC_TYPE_ALL, 0);
        }
    }

    /// Is `id` something thrown away when it leaves the fast area (a hatched creature)?
    pub(crate) fn fast_only(&self, id: ObjId) -> bool {
        id != AVATAR && self.world.get(id).is_some_and(|it| it.flags & item_flag::FAST_ONLY != 0 && it.npc != 0)
    }

    /// Leaving the map: its hatched creatures go.
    pub(crate) fn put_away_all(&mut self) {
        let gone: Vec<ObjId> = (AVATAR + 1..256).filter(|&id| self.fast_only(id) && !self.world.is_void(id)).collect();
        for id in gone {
            self.put_away(id);
        }
    }
}

/// Loitering (activity 0, LOITER.C): walk by the scripts' walker at a spot up to this far off
/// each way from where he stands, for at most [`LOITER_STEPS`] steps (no route planned: a door
/// is only gone through if the way or a wall leads him there). After each walk, got there or
/// not, half the time he waits 4 to 7 whole seconds; else he makes an idle move of his kind
/// twice, if he has one, and walks on.
const LOITER_REACH: u32 = 320;
const LOITER_STEPS: u32 = 12;

/// Someone loitering: the walk under way, or ticks till the next; and its process (LOITER.C's
/// is an activity, 0x205, so a script killing that one stops it: a talk's enterConvo).
pub(crate) struct Loiter {
    walk: Option<crate::npc::Walk>,
    wait: u32,
    pid: crate::usecode::Pid,
}

impl Game {
    /// Start `id` loitering (activity 0): wandering about where it is.
    pub(crate) fn start_loitering(&mut self, id: ObjId) {
        self.stop_loitering(id);
        let pid = self.scripts.as_mut().map_or(0, |s| s.vm.spawn_external(id, crate::usecode::vm::ACTIVITY));
        self.loiters.insert(id, Loiter { walk: None, wait: 0, pid });
    }

    /// `id` stops loitering (standing where its walk had got to).
    pub(crate) fn stop_loitering(&mut self, id: ObjId) {
        let Some(l) = self.loiters.remove(&id) else { return };
        if let Some(w) = &l.walk {
            w.stand(&self.data, &mut self.world);
        }
        if let Some(s) = &mut self.scripts {
            s.vm.finish(l.pid, 0);
        }
    }

    /// After a loiter's walk: ticks to wait, or 0 with an idle move (one of the two his kind
    /// has, by chance if both) queued twice.
    fn between_walks(&mut self, id: ObjId, shape: u32) -> u32 {
        let has = |a| self.data.anims.get(shape, a).is_some();
        let (one, two) = (has(action::IDLE_1), has(action::IDLE_2));
        if self.world.roll(2) == 0 || !(one || two) {
            return (4 + self.world.roll(4)) * 30;
        }
        let idle = if (one && self.world.roll(2) == 0) || !two { action::IDLE_1 } else { action::IDLE_2 };
        (0..2).for_each(|_| self.world.queue(id, idle, 8, 0));
        0
    }

    /// One tick of everyone loitering in the fast area.
    pub(crate) fn loiter(&mut self) {
        let ids: Vec<ObjId> = self.loiters.keys().copied().collect();
        for id in ids {
            let still = self.world.get(id).filter(|_| !self.world.is_void(id) && !self.world.in_combat(id));
            let killed = self.loiters.get(&id).is_some_and(|l| l.pid != 0)
                && self.scripts.as_ref().is_some_and(|s| !s.vm.alive(self.loiters[&id].pid));
            let Some(it) = still.filter(|_| !killed && !self.stats.get(id).is_some_and(|s| s.dead)) else {
                self.stop_loitering(id);
                continue;
            };
            if !self.world.is_fast(id) || self.world.is_acting(id) {
                continue;
            }
            let Some(mut l) = self.loiters.remove(&id) else { continue };
            if let Some(w) = &mut l.walk {
                if w.step(&self.data, &mut self.world).is_some() {
                    l.walk = None;
                    l.wait = self.between_walks(id, it.shape);
                }
            } else if l.wait > 0 {
                l.wait -= 1;
            } else {
                let mut off = || self.world.roll(2 * LOITER_REACH + 1) as i32 - LOITER_REACH as i32;
                let to = (it.x + off(), it.y + off(), it.z);
                let walk = crate::npc::Walk::to(&self.data, &self.world, 0, id, to, None).capped(LOITER_STEPS);
                l.walk = Some(walk);
            }
            self.loiters.insert(id, l);
        }
    }
}

/// The window a dead body opens in (its belongings, for searching).
pub const BODY_GUMP: u16 = 12;
/// Where loot lands in a body's window: anywhere in this box (window position).
const LOOT_AREA: (i32, i32) = (60, 40);
/// Those who rise again do so after 2 to 25 seconds (ITEM.C receiveHit: Wait rndRange(2, 25)
/// × 30).
const RISE_AFTER: (u32, u32) = (2 * 30, 25 * 30);
/// Sorcerers' foci (wand, rod, symbol, talisman: frames for charged and spent), and reagents.
const FOCUS: u32 = 397;
const REAGENT: u32 = 398;

impl Game {
    /// Someone has died (`kind`: what killed it; `target`: whom it was fighting, whom it goes back
    /// to if it rises). A hatched one loses what it carried; then what its shape leaves (ANIMCALL.C
    /// deathAnimCall); a skeleton not burnt gets up again later, and leaves nothing.
    pub(crate) fn monster_died(&mut self, id: ObjId, kind: u16, target: crate::world::Target) {
        if self.fast_only(id) {
            self.world.take_contents(id); // what a hatched creature picked up goes with it
        }
        let m = self.monster(id);
        let rises = m.is_some_and(|m| m.resurrects) && kind & crate::combat::dmg::FIRE == 0;
        if rises {
            let wait = RISE_AFTER.0 + self.world.roll(RISE_AFTER.1 - RISE_AFTER.0 + 1);
            self.rising.push((id, wait, target));
        }
        let Some(it) = self.world.get(id) else { return };
        // What each shape leaves, as bits: 1 coins, 2 oil flasks (592), 4 shape 579, 0x10 a weapon,
        // 0x20 a torax's 537, 0x40 a 766, 0x80 a sorcerer's reagents and foci, 0x100 a daemon's
        // reagents. Coins and the rest come in amounts by the kind's wealth.
        let drops = match it.shape {
            119 if !rises => 0x5f,
            83 => 0x5f,
            214 => 3,
            357 => 7,
            574 => 0x1f,
            monsters::GHOST => {
                if self.map() == 54 {
                    // (A place's own treasure, made plainly: it stays when left.)
                    let thing = self.loot_item(id, 821, 0, 0);
                    if let Some(t) = self.world.get(thing) {
                        self.world.set(&self.data, thing, Item { flags: t.flags & !item_flag::DISPOSABLE, ..t });
                    }
                }
                0x43
            }
            120 => 0x20,
            187 | 191 | 192 | 200 | 315 | 316 => 0xc0,
            269 => 0x41,
            96 => 0x102 | if id == 57 { 0x80 } else { 0 },
            _ => 0,
        };
        let wealth = m.map_or(0, |m| m.wealth());
        let w = &mut self.world;
        let roll = |w: &mut World, n: u32| w.roll(n.max(1));
        let range = |w: &mut World, lo: u32, hi: u32| lo + w.roll(hi - lo + 1);
        let mut made: Vec<(u32, u32, u16)> = vec![];
        if drops & 1 != 0 && roll(w, 2) == 0 {
            made.push((143, 0, (wealth / 5 + roll(w, wealth / 4 + 1)) as u16));
        }
        if drops & 2 != 0 && roll(w, 3) == 0 {
            for _ in 0..roll(w, (wealth / 25 + 2).min(3)) + 1 {
                made.push((592, if roll(w, 2) == 0 { 0 } else { 4 }, 0));
            }
        }
        if drops & 4 != 0 && roll(w, 3) == 0 {
            for _ in 0..roll(w, wealth / 10 + 2) {
                made.push((579, if roll(w, 2) == 0 { 0 } else { 4 }, 0));
            }
        }
        if drops & 0x10 != 0 {
            // Each weapon by its chance in a hundred, in this order; after one, half the time no more.
            for (shape, chance) in [(540, 7), (541, 5), (542, 3), (420, 2), (419, 1), (418, 15), (417, 9)] {
                if roll(w, 100) < chance {
                    made.push((shape, 0, 0));
                    if roll(w, 2) == 0 {
                        break;
                    }
                }
            }
        }
        if drops & 0x20 != 0 {
            made.push((537, 2, 0));
        }
        if drops & 0x80 != 0 {
            for _ in 0..roll(w, 9) {
                made.push((REAGENT, roll(w, 14), 0));
            }
            for _ in 0..roll(w, 5) {
                made.push((REAGENT, range(w, 14, 20), 0));
            }
            // The foci: by its chance, the charged one (quality: charges low, spell high) by
            // another, else the spent one; the symbol always, one way or the other.
            let foci =
                [(80, 40, 0, 15, (3, 6), (1, 4)), (60, 20, 3, 16, (3, 6), (1, 7)), (20, 10, 9, 18, (1, 2), (10, 11))];
            for (odds, live, charged, spent, lo, hi) in foci {
                if roll(w, 100) < odds {
                    made.push(match roll(w, 100) < live {
                        true => (FOCUS, charged, (range(w, lo.0, lo.1) | range(w, hi.0, hi.1) << 8) as u16),
                        false => (FOCUS, spent, 0),
                    });
                }
            }
            made.push(if roll(w, 100) < 50 { (FOCUS, 12, (1 | range(w, 10, 11) << 8) as u16) } else { (FOCUS, 19, 0) });
        }
        if drops & 0x100 != 0 {
            for (frame, odds) in [(18, 80), (19, 70), (20, 50), (20, 50)] {
                if roll(w, 100) < odds {
                    made.push((REAGENT, frame, 0));
                }
            }
        }
        if drops & 0x40 != 0 && roll(w, 2) == 0 {
            let frames = self.data.shapes.get(766).len().max(1) as u32;
            let f = self.world.roll(frames);
            made.push((766, f, 0));
        }
        for (shape, frame, q) in made {
            let thing = self.loot_item(id, shape, frame, q);
            if shape == 143 {
                self.trigger(thing, crate::usecode::event::COMBINE); // its frame shows the amount
            }
        }
    }

    /// Put a new thing in `id`'s belongings (thrown away with it, if it goes).
    fn loot_item(&mut self, id: ObjId, shape: u32, frame: u32, quality: u16) -> ObjId {
        let it = Item { shape, frame, quality, flags: item_flag::DISPOSABLE, ..Item::default() };
        let thing = self.world.add(&self.data, it, false);
        let at = (self.world.roll(LOOT_AREA.0 as u32) as i32, self.world.roll(LOOT_AREA.1 as u32) as i32);
        self.world.move_inside(&self.data, thing, id, at);
        thing
    }

    /// One tick of the dead who rise again: up, fresh (their kind's numbers and sides again:
    /// NPC.C insertNpcData), and fighting whom they fought (ITEM.C: the combat brain lives on).
    pub(crate) fn rise(&mut self) {
        let mut up = vec![];
        self.rising.retain_mut(|(id, wait, target)| {
            *wait = wait.saturating_sub(1);
            if *wait == 0 {
                up.push((*id, *target));
            }
            *wait > 0
        });
        for (id, target) in up {
            let dead = self.stats.get(id).is_some_and(|s| s.dead);
            let Some(it) = self.world.get(id).filter(|_| dead && !self.world.is_void(id)) else { continue };
            if it.flags & item_flag::GUMP_OPEN != 0 {
                self.close_window(id); // someone was going through its belongings
            }
            let roll = |w: &mut World, (lo, hi): (u16, u16)| lo + w.roll(hi.saturating_sub(lo) as u32 + 1) as u16;
            if let Some(m) = monsters::get(it.shape) {
                let (hp, dex) = (roll(&mut self.world, m.hp), roll(&mut self.world, (m.dex.0 as u16, m.dex.1 as u16)));
                if let Some(s) = self.stats.get_mut(id) {
                    (s.hp, s.dex, s.dead, s.withstand_death) = (hp as i16, dex as u8, false, false);
                    (s.alignment, s.enemies) = (m.alignment & 0xF, m.alignment >> 4);
                }
            }
            self.world.set_in_combat(id, true);
            if target.fixed != 0 {
                self.world.set_target(id, target.fixed);
            }
            self.world.retarget(id, target.now);
            let dir = crate::avatar::facing(&self.data, &it).unwrap_or(0);
            self.world.play(&self.data, id, action::STAND_UP, dir);
        }
    }

    /// Can the player use `id` (a double click)? People always (to talk, or search the dead);
    /// anything else within reach, as the original (ScummVM's GameMapGump: canReach, else the
    /// red cross).
    pub fn can_use(&self, id: ObjId) -> bool {
        let person = id < 256 || self.world.get(id).is_some_and(|it| it.npc != 0);
        person || self.hackmover || self.within_reach(id)
    }

    /// Double-click on `id`: a dead body opens (or closes) for searching; anything else is used,
    /// but for someone fighting (no talking to them then).
    pub fn use_item(&mut self, id: ObjId) -> bool {
        let dead = id != AVATAR
            && self.world.get(id).is_some_and(|it| it.npc != 0)
            && self.stats.get(id).is_some_and(|s| s.dead);
        if !dead {
            // Someone fighting won't be used, talked to (ITEM.C Item::use).
            if id != AVATAR && id < 256 && self.world.in_combat(id) {
                return false;
            }
            return self.trigger(id, crate::usecode::event::USE);
        }
        let Some(mut it) = self.world.get(id) else { return false };
        if it.flags & item_flag::GUMP_OPEN != 0 {
            self.close_window(id);
        } else {
            it.flags |= item_flag::GUMP_OPEN;
            self.world.set(&self.data, id, it);
            if let Some(s) = &mut self.scripts {
                s.vm.events.push_back(crate::usecode::UiEvent::OpenGump { item: id, gump: BODY_GUMP });
            }
        }
        true
    }

    /// Close `id`'s window (and tell the host).
    fn close_window(&mut self, id: ObjId) {
        if let Some(mut it) = self.world.get(id) {
            it.flags &= !item_flag::GUMP_OPEN;
            self.world.set(&self.data, id, it);
        }
        if let Some(s) = &mut self.scripts {
            s.vm.events.push_back(crate::usecode::UiEvent::CloseGump { item: id });
        }
    }
}
