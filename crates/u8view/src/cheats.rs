//! The cheat panel (with Cheats on in the settings, the ` key): the original's debugging window
//! (WORLD.C CheatWindow, F9 in DOS) and its F-keys' cheats (ANIM.C), laid out as the settings panel.
//! Numbers are typed into their rows; people and things are picked with the targeting pointer,
//! as the original's TargetGump. (Not on its F-keys: Alt-F4 and Ctrl-F4 close windows on Windows.)
use super::*;
use crate::panel::{self, Kind, Row};
use u8engine::cheats::{Hardiness as Hardy, MONSTERS};
use u8render::Canvas;

pub const TABS: [&str; 5] = ["Avatar", "Teleport", "People", "Things", "World"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cheat {
    Hackmover,
    Hardiness,
    Str,
    Dex,
    Int,
    Restore,
    Die,
    DevMenu,
    Npc,
    ToNpc,
    X,
    Y,
    Z,
    Map,
    ToPlace,
    EggMap,
    Egg,
    ToEgg,
    SetOn,
    SendTo,
    Monster,
    MakeMonster,
    EndFights,
    Person,
    PStr,
    PDex,
    PInt,
    PHp,
    PMana,
    PDead,
    Weapons,
    Bombs,
    Armour,
    Thing,
    TShape,
    TQuality,
    TKind,
    TFlags,
    Hour,
    FlagBit,
    FlagBits,
    FlagValue,
    Footpads,
    EggBounds,
    Sfx,
    PlaySfx,
    Song,
    PlaySong,
}

pub const ON_TAB: [&[Cheat]; 5] = {
    use Cheat::*;
    [
        &[Hackmover, Hardiness, Str, Dex, Int, Restore, Die, DevMenu],
        &[Npc, ToNpc, X, Y, Z, Map, ToPlace, EggMap, Egg, ToEgg],
        &[SetOn, SendTo, Monster, MakeMonster, EndFights, Person, PStr, PDex, PInt, PHp, PMana, PDead],
        &[Weapons, Bombs, Armour, Thing, TShape, TQuality, TKind, TFlags],
        &[Hour, FlagBit, FlagBits, FlagValue, Footpads, EggBounds, Sfx, PlaySfx, Song, PlaySong],
    ]
};

/// What a pick with the targeting pointer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// F4: who to set on someone, then (`Victim`) on whom.
    Attacker,
    Victim(ObjId),
    /// F5: who to send, then (`WalkTo`) where.
    Walker,
    WalkTo(ObjId),
    /// NPC Stats, Item Stats.
    Person,
    Thing,
}

impl Pick {
    fn prompt(self) -> &'static str {
        match self {
            Pick::Attacker => "Pick who attacks.",
            Pick::Victim(_) => "Now pick whom.",
            Pick::Walker => "Pick who goes.",
            Pick::WalkTo(_) => "Now pick where, or to whom.",
            Pick::Person => "Pick someone.",
            Pick::Thing => "Pick a thing.",
        }
    }
}

/// The panel's numbers and picks, kept while it's away.
#[derive(Default)]
pub struct State {
    pub tab: usize,
    npc: u32,
    place: [u32; 4],
    egg: (u32, u32),
    monster: usize,
    person: Option<ObjId>,
    thing: Option<ObjId>,
    flag: (u32, u32),
    sfx: u32,
    song: u32,
    pub footpads: bool,
    pub egg_bounds: bool,
    pub pick: Option<Pick>,
    /// The row last typed into: typing into another starts its number afresh.
    typed: Option<Cheat>,
}

impl State {
    /// A new map or a loaded game: ids picked are its own no more.
    pub fn new_map(&mut self) {
        (self.person, self.thing, self.pick) = (None, None, None);
    }

    /// Cheats turned off: nothing of theirs stays on.
    pub fn off(&mut self) {
        self.new_map();
        (self.footpads, self.egg_bounds) = (false, false);
    }
}

/// What Enter on a number does: the row after it that uses it.
fn enter_goes_to(c: Cheat) -> Option<Cheat> {
    use Cheat::*;
    Some(match c {
        Npc => ToNpc,
        X | Y | Z | Map => ToPlace,
        EggMap | Egg => ToEgg,
        Sfx => PlaySfx,
        Song => PlaySong,
        _ => return None,
    })
}

/// The kinds of thing (TYPEFLAG's family).
fn family_name(f: u8) -> String {
    let names = ["plain", "quality", "quantity", "glob egg", "egg", "breakable", "container", "monster egg"];
    match f {
        8 => "teleport egg".into(),
        9 => "reagent".into(),
        _ => names.get(f as usize).map_or(f.to_string(), |n| n.to_string()),
    }
}

/// Each number's highest value.
fn most(c: Cheat) -> u32 {
    use Cheat::*;
    match c {
        Str | Dex | Int => 25,
        Npc => 255,
        X | Y => 0x7FFF,
        Z => 249,
        Map | EggMap | Egg => 254,
        PStr | PDex | PInt => 255,
        PHp | PMana => 32767,
        TQuality => 0xFFFF,
        Hour => 99_999,
        FlagBit => 0x7FFF,
        FlagBits => 16,
        FlagValue => 0xFFFF,
        Sfx => 255,
        Song => 255,
        _ => 0,
    }
}

/// What a row does (the panel's line under the rows).
fn note(c: Cheat) -> &'static str {
    use Cheat::*;
    match c {
        Hackmover => "Move and use anything, however heavy, far or fixed.",
        Hardiness => "Normal; can't die (hurt, never below 1 hit point); can't be hurt.",
        Str | Dex | Int => "The Avatar's own. Type a number or step it.",
        Restore => "Hit points and mana back to full.",
        Die => "The Avatar is killed, as by a blow.",
        DevMenu => "The original developers' menu: items, spells, time, story jumps.",
        Npc => "Type an NPC's number (named people show their name).",
        ToNpc => "Teleport to wherever that NPC is now.",
        X | Y | Z | Map => "Type a place (it starts as the Avatar's), then Enter to go.",
        ToPlace => "Teleport to that place.",
        EggMap | Egg => "A teleporter by map and number; Enter goes to it.",
        ToEgg => "Arrive as if through that teleporter.",
        SetOn => "Pick someone, then whom they attack.",
        SendTo => "Pick someone, then where (or to whom) they walk.",
        Monster => "The monster the next row makes (step it).",
        MakeMonster => "Make that monster beside the Avatar.",
        EndFights => "Everyone fighting near the Avatar stops.",
        Person => "Pick someone (the Avatar too) to see and change below.",
        PStr | PDex | PInt | PHp | PMana => "Theirs. Type a number or step it.",
        PDead => "Their dead flag only, as the original's Alt-F5: nothing plays.",
        Weapons => "One of every weapon at the Avatar's feet.",
        Bombs => "Bombs at the Avatar's feet.",
        Armour => "One of every armour at the Avatar's feet.",
        Thing => "Pick a thing to see what it is and change its quality.",
        TShape => "Its shape and frame numbers.",
        TQuality => "A key's lock, a stack's count... Type a number or step it.",
        TKind => "Its family and weight, from the game's type flags.",
        TFlags => "Its type flags.",
        Hour => "Game hours since the start. Type one to go to it.",
        FlagBit => "A story flag by its bit number (type it).",
        FlagBits => "How many bits the flag has (most have 1).",
        FlagValue => "The flag's value now. Type a number to set it.",
        Footpads => "Outline what everything stands on.",
        EggBounds => "Outline the map's triggers (eggs).",
        Sfx => "A sound effect by number (type it).",
        PlaySfx => "Play that sound effect.",
        Song => "A song by number (type it).",
        PlaySong => "Play that song.",
    }
}

const FLAG_NAMES: [(u16, &str); 13] = {
    use u8data::typeflag::flag::*;
    [
        (FIXED, "fixed"),
        (SOLID, "solid"),
        (SEA, "sea"),
        (LAND, "land"),
        (OCCL, "occludes"),
        (BAG, "bag"),
        (DAMAGING, "damaging"),
        (NOISY, "noisy"),
        (DRAW, "draw"),
        (IGNORE, "ignore"),
        (ROOF, "roof"),
        (TRANSL, "see-through"),
        (EDITOR, "editor"),
    ]
};

impl App {
    /// ` (cheats on): the cheat panel, or away again.
    pub(super) fn open_cheats(&mut self) {
        if !self.cheats {
            return self.notice("Cheats are off (Settings, Game tab).");
        }
        if self.panel.is_some() {
            return self.close_settings();
        }
        if let Some(m) = &mut self.menu {
            m.close();
        }
        if self.cheat.place == [0; 4] {
            if let Some(a) = self.game.world.get(AVATAR) {
                self.cheat.place = [a.x as u32, a.y as u32, a.z as u32, self.game.map() as u32];
                self.cheat.egg.0 = self.game.map() as u32;
            }
            self.cheat.flag.1 = 1;
        }
        let mut p = panel::Panel::of(Kind::Cheats, false);
        p.set_tab(self.cheat.tab);
        self.panel = Some(p);
        self.refresh_panel();
        self.dirty = true;
    }

    /// The cheat panel's rows for tab `tab`, with their values now.
    pub(super) fn cheat_rows(&self, tab: usize) -> Vec<(Row, String, String)> {
        ON_TAB.get(tab).map_or(vec![], |t| {
            t.iter().filter_map(|&c| self.cheat_row(c).map(|(l, v)| (Row::Cheat(c), l, v))).collect()
        })
    }

    /// What a cheat panel row does.
    pub(super) fn cheat_note(&self, r: Row) -> String {
        match r {
            Row::Cheat(c) => note(c).into(),
            Row::Set(_) => String::new(),
        }
    }

    /// NPC `n`'s name, as its script's (people of the story; none for the rest).
    fn npc_name(&self, n: u32) -> Option<String> {
        let name = self.game.scripts.as_ref()?.usecode.class_name(1024 + n)?;
        let mut c = name.chars();
        Some(c.next()?.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect())
    }

    fn cheat_row(&self, c: Cheat) -> Option<(String, String)> {
        use Cheat::*;
        let g = &self.game;
        let st = &self.cheat;
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        let go = || "Enter".to_string();
        let me = g.stats.get(AVATAR);
        let them = st.person.and_then(|p| g.stats.get(p).map(|s| (p, s)));
        let thing = st.thing.and_then(|t| g.world.get(t).map(|it| (t, it)));
        let n = |v: u32| v.to_string();
        let named = |v: u32| self.npc_name(v).map_or(n(v), |name| format!("{v} {name}"));
        Some(match c {
            Hackmover => ("Hackmover (move, use anything)".into(), on(g.hackmover)),
            Hardiness => ("Avatar's toughness".into(), toughness(g.hardiness()).into()),
            Str => ("Strength".into(), n(me?.str as u32)),
            Dex => ("Dexterity".into(), n(me?.dex as u32)),
            Int => ("Intelligence".into(), n(me?.int as u32)),
            Restore => ("Restore hit points and mana".into(), go()),
            Die => ("Kill the Avatar".into(), go()),
            DevMenu => ("The developers' menu".into(), go()),
            Npc => ("NPC number".into(), named(st.npc)),
            ToNpc => ("Go to that NPC".into(), go()),
            X => ("X".into(), n(st.place[0])),
            Y => ("Y".into(), n(st.place[1])),
            Z => ("Z".into(), n(st.place[2])),
            Map => ("Map".into(), n(st.place[3])),
            ToPlace => ("Go to that place".into(), go()),
            EggMap => ("Teleport egg's map".into(), n(st.egg.0)),
            Egg => ("Teleport egg's number".into(), n(st.egg.1)),
            ToEgg => ("Go to that teleport egg".into(), go()),
            SetOn => ("Set someone on someone".into(), "Pick".into()),
            SendTo => ("Send someone somewhere".into(), "Pick".into()),
            Monster => ("Monster".into(), MONSTERS[st.monster].1.into()),
            MakeMonster => ("Make one by the Avatar".into(), go()),
            EndFights => ("End every fight nearby".into(), go()),
            Person => ("Someone's stats".into(), them.map_or("Pick".into(), |(p, _)| named(p as u32))),
            PStr => ("  Strength".into(), n(them?.1.str as u32)),
            PDex => ("  Dexterity".into(), n(them?.1.dex as u32)),
            PInt => ("  Intelligence".into(), n(them?.1.int as u32)),
            PHp => ("  Hit points".into(), n(them?.1.hp.max(0) as u32)),
            PMana => ("  Mana".into(), n(them?.1.mana.max(0) as u32)),
            PDead => ("  Dead".into(), if them?.1.dead { "Yes" } else { "No" }.into()),
            Weapons => ("Drop one of every weapon".into(), go()),
            Bombs => ("Drop bombs".into(), go()),
            Armour => ("Drop every armour".into(), go()),
            Thing => ("A thing's stats".into(), thing.map_or("Pick".into(), |(t, _)| format!("Item {t}"))),
            TShape => {
                let it = thing?.1;
                ("  Shape, frame".into(), format!("{}, {}", it.shape, it.frame))
            }
            TQuality => ("  Quality".into(), n(thing?.1.quality as u32)),
            TKind => {
                let tf = g.data.typeflags.get(thing?.1.shape);
                ("  Kind, weight".into(), format!("{}, {}", family_name(tf.family), tf.weight))
            }
            TFlags => {
                let tf = g.data.typeflags.get(thing?.1.shape);
                let set: Vec<&str> = FLAG_NAMES.iter().filter(|f| tf.has(f.0)).map(|f| f.1).collect();
                ("  Flags".into(), if set.is_empty() { "none".into() } else { set.join(" ") })
            }
            Hour => ("Hours since the start".into(), n(g.hours())),
            FlagBit => ("Story flag (bit number)".into(), n(st.flag.0)),
            FlagBits => ("  How many bits".into(), n(st.flag.1)),
            FlagValue => {
                let v = g.scripts.as_ref()?.vm.global_bits(st.flag.0 as usize, st.flag.1 as usize);
                ("  Value".into(), n(v))
            }
            Footpads => ("Footpads".into(), on(st.footpads)),
            EggBounds => ("Egg bounds".into(), on(st.egg_bounds)),
            Sfx => ("Sound effect".into(), n(st.sfx)),
            PlaySfx => ("Play it".into(), go()),
            Song => ("Song (music number)".into(), n(st.song)),
            PlaySong => ("Play it".into(), go()),
        })
    }

    /// A number of the panel's, and setting it (those that are the game's take effect at once).
    fn cheat_number(&self, c: Cheat) -> Option<u32> {
        self.cheat_row(c)?.1.split(' ').next()?.parse().ok()
    }

    fn set_cheat_number(&mut self, c: Cheat, v: u32) {
        use Cheat::*;
        let v = v.min(most(c));
        let st = &mut self.cheat;
        let (person, thing) = (st.person, st.thing);
        match c {
            Npc => st.npc = v,
            X | Y | Z | Map => st.place[[X, Y, Z, Map].iter().position(|&k| k == c).unwrap_or(0)] = v,
            EggMap => st.egg.0 = v,
            Egg => st.egg.1 = v,
            FlagBit => st.flag.0 = v,
            FlagBits => st.flag.1 = v.max(1),
            Sfx => st.sfx = v,
            Song => st.song = v,
            Hour => self.game.set_hours(v),
            FlagValue => {
                let (bit, bits) = (st.flag.0 as usize, st.flag.1 as usize);
                if let Some(vm) = self.game.vm() {
                    vm.set_global_bits(bit, bits, v);
                }
            }
            TQuality => {
                if let Some((t, mut it)) = thing.and_then(|t| self.game.world.get(t).map(|it| (t, it))) {
                    it.quality = v as u16;
                    self.game.world.set(&self.game.data, t, it);
                }
            }
            _ => {
                let who = if matches!(c, Str | Dex | Int) { Some(AVATAR) } else { person };
                let Some(s) = who.and_then(|w| self.game.stats.get_mut(w)) else { return };
                match c {
                    Str | PStr => s.str = v as u8,
                    Dex | PDex => s.dex = v as u8,
                    Int | PInt => s.int = v as u8,
                    PHp => s.hp = v as i16,
                    PMana => s.mana = v as i16,
                    _ => {}
                }
            }
        }
    }

    /// A digit typed into a row (None: the last one taken off).
    pub(super) fn type_cheat(&mut self, c: Cheat, digit: Option<u32>) {
        if most(c) == 0 {
            return;
        }
        let Some(v) = self.cheat_number(c) else { return };
        // (The first digit into a row replaces what's there.)
        let fresh = self.cheat.typed.replace(c) != Some(c);
        let v = if fresh && digit.is_some() { 0 } else { v };
        let v = match digit {
            Some(d) => (v.saturating_mul(10) + d).min(most(c)),
            None => v / 10,
        };
        self.set_cheat_number(c, v);
    }

    /// A row stepped by `d` (Enter and clicks: `wrap`, which also does the row's thing).
    pub(super) fn change_cheat(&mut self, c: Cheat, d: i32, wrap: bool) {
        use Cheat::*;
        self.cheat.typed = None;
        if let (true, Some(then)) = (wrap && most(c) > 0, enter_goes_to(c)) {
            return self.do_cheat(then); // (Enter after typing a number: go)
        }
        if most(c) > 0 {
            if wrap {
                return; // (nothing to do with it but type or step it)
            }
            if let Some(v) = self.cheat_number(c) {
                let (v, top) = (v as i64 + d as i64, most(c) as i64);
                // (The NPC number goes round: back from 0 is the last one.)
                let v = if c == Npc { v.rem_euclid(top + 1) } else { v.clamp(0, top) };
                self.set_cheat_number(c, v as u32);
            }
            return;
        }
        match c {
            Hackmover => {
                self.game.hackmover = !self.game.hackmover;
                return;
            }
            Hardiness => {
                let order = [Hardy::Normal, Hardy::Immortal, Hardy::Invincible];
                let i = order.iter().position(|&h| h == self.game.hardiness()).unwrap_or(0) as i32;
                self.game.set_hardiness(order[(i + d).rem_euclid(3) as usize]);
                return;
            }
            Monster => {
                self.cheat.monster = (self.cheat.monster as i32 + d).rem_euclid(MONSTERS.len() as i32) as usize;
                return;
            }
            Footpads => {
                self.cheat.footpads = !self.cheat.footpads;
                return;
            }
            // (ANIM.C altF5Key: the flag only; alive again, he's free to move.)
            PDead => {
                if let Some(s) = self.cheat.person.and_then(|p| self.game.stats.get_mut(p)) {
                    s.dead = !s.dead;
                    s.anim_lock &= s.dead;
                }
                return;
            }
            EggBounds => {
                self.cheat.egg_bounds = !self.cheat.egg_bounds;
                return;
            }
            _ if !wrap => return, // (the arrows don't do things)
            _ => {}
        }
        self.do_cheat(c);
    }

    fn do_cheat(&mut self, c: Cheat) {
        use Cheat::*;
        let st = &self.cheat;
        let msg: String = match c {
            Restore => {
                self.game.restore_avatar();
                "Restored.".into()
            }
            Die => {
                self.close_settings();
                if let Some(s) = self.game.stats.get(AVATAR).filter(|s| !s.dead) {
                    let (hp, immortal) = (s.hp as i32, s.immortal);
                    self.game.set_hardiness(Hardy::Normal);
                    self.game.receive_hit(AVATAR, 0, 0, hp.max(1) + 999, u8engine::combat::dmg::PIERCE);
                    if immortal {
                        self.game.set_hardiness(Hardy::Immortal);
                    }
                }
                return;
            }
            DevMenu => {
                // (The original's own, from the Avatar's look script: items, spells, the time,
                // jumps ahead in the story.)
                self.close_settings();
                if let Some(s) = &mut self.game.scripts {
                    s.vm.dev_menu = true;
                }
                self.game.look(AVATAR);
                return;
            }
            ToNpc => match self.game.whereabouts(st.npc as ObjId) {
                Some((m, at)) => self.cheat_go(m, at),
                None => format!("{} is at lunch.", st.npc),
            },
            ToPlace => {
                let p = st.place;
                self.cheat_go(p[3] as u16, (p[0] as i32, p[1] as i32, p[2] as i32))
            }
            ToEgg => {
                let (m, e) = st.egg;
                if self.game.teleport(m as u16, e as u8) {
                    self.close_settings();
                    self.recentre();
                    return;
                }
                "No such egg.".into()
            }
            SetOn => return self.start_pick(Pick::Attacker),
            SendTo => return self.start_pick(Pick::Walker),
            Person => return self.start_pick(Pick::Person),
            Thing => return self.start_pick(Pick::Thing),
            MakeMonster => {
                let (shape, name) = MONSTERS[st.monster];
                match self.game.create_monster(shape) {
                    Some(_) => format!("A {} appears.", name.to_lowercase()),
                    None => "No room for one.".into(),
                }
            }
            EndFights => format!("{} stopped fighting.", self.game.end_fights_near()),
            Weapons => format!("{} weapons dropped.", self.game.drop_weapons()),
            Bombs => format!("{} dropped.", self.game.drop_bombs()),
            Armour => format!("{} pieces of armour dropped.", self.game.drop_armour()),
            PlaySfx => {
                #[cfg(feature = "audio")]
                if let Some(a) = &mut self.audio {
                    a.sfx(st.sfx as u16, 0, false, false, None);
                }
                return;
            }
            PlaySong => {
                #[cfg(feature = "audio")]
                if let Some(a) = &mut self.audio {
                    let i = a.songs.iter().position(|s| s.index == st.song as usize);
                    a.play(i);
                }
                return;
            }
            _ => return,
        };
        if !msg.is_empty() {
            self.notice(&msg);
        }
    }

    /// Teleport the Avatar (the panel goes away if he went).
    fn cheat_go(&mut self, map: u16, at: (i32, i32, i32)) -> String {
        if self.game.cheat_teleport(map, at) {
            self.close_settings();
            self.view.follow = self.game.avatar.is_some();
            self.recentre(); // (on the same map too: a jump, not a glide)
            String::new()
        } else {
            "Not a valid destination!".into()
        }
    }

    /// The panel goes away while the player picks with the targeting pointer.
    fn start_pick(&mut self, p: Pick) {
        self.close_settings();
        self.cheat.pick = Some(p);
        self.notice(p.prompt());
    }

    /// The pick was made (left button): `id` under the pointer, `at` where it points.
    pub(super) fn end_pick(&mut self) {
        let Some(p) = self.cheat.pick.take() else { return };
        let id = self.thing_under_mouse();
        let person = id.filter(|&i| i < 256 && self.game.world.get(i).is_some_and(|it| it.npc != 0));
        let msg = match (p, person, id) {
            (Pick::Attacker, Some(a), _) if a != AVATAR => return self.next_pick(Pick::Victim(a)),
            (Pick::Victim(a), Some(v), _) => {
                if self.game.set_on(a, v) {
                    "Done."
                } else {
                    "Not them."
                }
            }
            (Pick::Walker, Some(w), _) if w != AVATAR => return self.next_pick(Pick::WalkTo(w)),
            (Pick::WalkTo(w), Some(t), _) => {
                if self.game.send_to(w, Ok(t)) {
                    "Off they go."
                } else {
                    "Not them."
                }
            }
            (Pick::WalkTo(w), None, _) => {
                let at = self.aim_point().at;
                if self.game.send_to(w, Err(at)) {
                    "Off they go."
                } else {
                    "Not there."
                }
            }
            (Pick::Person, Some(p), _) => {
                self.cheat.person = Some(p);
                self.cheat.tab = 2;
                return self.open_cheats();
            }
            (Pick::Thing, _, Some(t)) => {
                self.cheat.thing = Some(t);
                self.cheat.tab = 3;
                return self.open_cheats();
            }
            _ => "Not that.",
        };
        self.notice(msg);
    }

    fn next_pick(&mut self, p: Pick) {
        self.cheat.pick = Some(p);
        self.notice(p.prompt());
    }

    /// Esc or the other button: no pick after all.
    pub(super) fn cancel_pick(&mut self) {
        self.cheat.pick = None;
        self.dirty = true;
    }
}

/// Footpads and egg bounds over the world (WORLD.C's toggles: DL_ItemNode::showFootpads,
/// EggHatcher::eggOutlineVisible), drawn on its frame whose top-left is game pixel `o`.
pub(super) fn draw_outlines(st: &State, w: &u8engine::World, canvas: &mut Canvas, o: (i32, i32), ss: u32) {
    if !st.footpads && !st.egg_bounds {
        return;
    }
    let s = ss as i32;
    let (cw, ch) = (canvas.w as i32, canvas.h as i32);
    let to_px = |x: i32, y: i32, z: i32| {
        let (sx, sy) = u8render::project(x, y, z);
        ((sx - o.0) * s, (sy - o.1) * s)
    };
    let diamond = |canvas: &mut Canvas, (x0, y0, x1, y1, z): (i32, i32, i32, i32, i32), c: [u8; 3]| {
        let p = [to_px(x1, y1, z), to_px(x0, y1, z), to_px(x0, y0, z), to_px(x1, y0, z)];
        let near = p.iter().any(|&(x, y)| x > -cw && x < 2 * cw && y > -ch && y < 2 * ch);
        if near {
            for i in 0..4 {
                line(canvas, p[i], p[(i + 1) % 4], c);
            }
        }
    };
    let eggs: std::collections::HashSet<usize> = w.eggs().iter().copied().collect();
    for id in w.objects() {
        let Some(i) = w.index(id) else { continue };
        let e = w.entry(i);
        if st.egg_bounds && eggs.contains(&i) {
            let (rx, ry) = ((e.it.npcnum >> 4) as i32 * 32, (e.it.npcnum & 0xF) as i32 * 32);
            diamond(canvas, (e.it.x - rx, e.it.y - ry, e.it.x + rx, e.it.y + ry, e.it.z), [255, 80, 200]);
        } else if st.footpads && e.shown() {
            let b = e.bounds();
            diamond(canvas, (b.x0, b.y0, b.x1, b.y1, b.z0), [80, 220, 255]);
        }
    }
}

/// How the toughness reads (the original's Normal, Immortal, Invincible).
fn toughness(h: Hardy) -> &'static str {
    match h {
        Hardy::Normal => "Normal",
        Hardy::Immortal => "Can't die",
        Hardy::Invincible => "Can't be hurt",
    }
}

/// A line on the canvas, one pixel wide.
fn line(canvas: &mut Canvas, (x0, y0): (i32, i32), (x1, y1): (i32, i32), c: [u8; 3]) {
    let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=n {
        let (x, y) = (x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n);
        if x >= 0 && y >= 0 && x < canvas.w as i32 && y < canvas.h as i32 {
            let d = ((y * canvas.w as i32 + x) * 4) as usize;
            canvas.px[d..d + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::Out;
    use winit::keyboard::KeyCode as K;

    fn app() -> Option<App> {
        let dir = std::path::PathBuf::from(std::env::var("U8_DATA").ok()?);
        let mut a = App::new(Game::open(&dir, Some(2), None).ok()?, &dir);
        a.cheats = true;
        Some(a)
    }

    /// Keys on the cheat panel: `out` of each, as the window sends them.
    fn keys(a: &mut App, ks: &[K]) {
        for &k in ks {
            let out = a.panel.as_mut().and_then(|p| p.key(k, false));
            a.panel_out(out);
        }
    }

    /// Named people show their name by their number (as their script's, not shouting); every row
    /// says what it does; the dead flag flips (the Avatar's too) and clears his lock alive again.
    #[test]
    #[ignore]
    fn the_cheat_panel_names_explains_and_flips_the_dead() {
        let Some(mut a) = app() else { return };
        a.open_cheats();
        keys(&mut a, &[K::Tab]); // Teleport
        keys(&mut a, &[K::Digit5]);
        let p = a.panel.as_ref().unwrap();
        assert_eq!(p.rows[0].2, "5 Darion");
        assert_eq!(p.notes.len(), p.rows.len());
        assert!(p.notes.iter().all(|n| !n.is_empty()));
        keys(&mut a, &[K::Digit0]);
        assert_eq!(a.cheat.npc, 50, "the name doesn't get in the way of typing");
        a.close_settings();
        (a.cheat.person, a.cheat.tab) = (Some(AVATAR), 2);
        a.open_cheats();
        let row = a.panel.as_ref().unwrap().rows.iter().position(|r| r.0 == Row::Cheat(Cheat::PDead)).unwrap();
        a.panel.as_mut().unwrap().row = row;
        a.game.stats.get_mut(AVATAR).unwrap().anim_lock = true;
        keys(&mut a, &[K::Enter]);
        assert!(a.game.stats.get(AVATAR).unwrap().dead);
        keys(&mut a, &[K::Enter]);
        let s = a.game.stats.get(AVATAR).unwrap();
        assert!(!s.dead && !s.anim_lock, "alive, and free to move");
    }

    /// The panel opens only with cheats on; numbers are typed into rows (and stop at their
    /// most; the NPC number steps round); Enter on a row does it: to NPC 32 (Beren) goes there.
    #[test]
    #[ignore]
    fn the_cheat_panel_types_numbers_and_teleports() {
        let Some(mut a) = app() else { return };
        a.cheats = false;
        a.open_cheats();
        assert!(a.panel.is_none(), "cheats off");
        a.cheats = true;
        a.open_cheats();
        let p = a.panel.as_ref().unwrap();
        assert_eq!((p.kind, p.tab), (Kind::Cheats, 0));
        keys(&mut a, &[K::Tab]); // Teleport
        assert_eq!(a.panel.as_ref().unwrap().rows[0].0, Row::Cheat(Cheat::Npc));
        keys(&mut a, &[K::Digit3, K::Digit2]);
        assert_eq!(a.cheat.npc, 32);
        keys(&mut a, &[K::Digit9]);
        assert_eq!(a.cheat.npc, 255, "no more than 255");
        keys(&mut a, &[K::Backspace, K::Backspace, K::Digit2]);
        assert_eq!(a.cheat.npc, 22);
        keys(&mut a, &[K::ArrowRight, K::ArrowRight, K::ArrowLeft]);
        assert_eq!(a.cheat.npc, 23);
        keys(&mut a, &[K::Backspace, K::Backspace, K::ArrowLeft]);
        assert_eq!(a.cheat.npc, 255, "back from 0 goes round to the last");
        keys(&mut a, &[K::ArrowRight]);
        assert_eq!(a.cheat.npc, 0, "and on from the last to 0");
        keys(&mut a, &[K::Backspace, K::Backspace, K::Digit3, K::Digit2, K::ArrowDown, K::Enter]);
        assert!(a.panel.is_none(), "gone, with the Avatar");
        let (map, at) = a.game.whereabouts(32).unwrap();
        let av = a.game.world.get(AVATAR).unwrap();
        assert_eq!((a.game.map(), (av.x, av.y, av.z)), (map, at));
        // The Avatar's tab: hardiness steps round; the Hackmover switches.
        a.open_cheats();
        keys(&mut a, &[K::Tab, K::Tab, K::Tab, K::Tab, K::ArrowDown, K::ArrowRight]);
        assert_eq!(a.game.hardiness(), Hardy::Immortal);
        keys(&mut a, &[K::ArrowUp, K::Enter]);
        assert!(a.game.hackmover);
        assert_eq!(a.panel.as_mut().unwrap().key(K::Backquote, false), Some(Out::Close));
        // Typing into X replaces the number there; Enter on a number goes (to that place).
        a.panel.as_mut().unwrap().set_tab(1);
        a.refresh_panel();
        keys(&mut a, &[K::ArrowDown, K::ArrowDown, K::Digit7]);
        assert_eq!(a.cheat.place[0], 7, "typed afresh");
        keys(&mut a, &[K::Backspace]);
        let at = a.game.whereabouts(32).unwrap().1;
        a.cheat.place[0] = at.0 as u32 + 64;
        keys(&mut a, &[K::Enter]);
        assert!(a.panel.is_none(), "went");
        assert_eq!(a.game.world.get(AVATAR).unwrap().x, at.0 + 64);
        // Cheats off: the Hackmover with them.
        a.cheat.person = Some(32);
        a.change_setting(crate::panel::Setting::Cheats, 1, true);
        assert!(!a.cheats && !a.game.hackmover && a.cheat.person.is_none());
    }

    /// A pick: set someone on someone is two picks with the targeting pointer; Esc or the
    /// other button calls it off.
    #[test]
    #[ignore]
    fn picks_go_in_turn_and_can_be_called_off() {
        let Some(mut a) = app() else { return };
        a.open_cheats();
        a.panel.as_mut().unwrap().set_tab(2);
        a.refresh_panel();
        keys(&mut a, &[K::Enter]); // Set someone on someone
        assert!(a.panel.is_none());
        assert_eq!(a.cheat.pick, Some(Pick::Attacker));
        a.command(Command::Menu);
        assert_eq!(a.cheat.pick, None, "called off");
        a.start_pick(Pick::Walker);
        a.right_button(true);
        assert_eq!(a.cheat.pick, None, "called off by the other button");
    }
}
