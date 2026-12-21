//! A frame's work before drawing (that's `draw`): advancing the game with the player's input,
//! passing script events to the UI and the speakers, Discord's status, the title, dying.
use super::*;

impl App {
    /// Advance the game to now. Sets `moving` / `scripting` for the frame pacing.
    pub(super) fn update(&mut self) {
        let now = Instant::now();
        if let Some(t) = self.last_update {
            self.gaps.push(now, now - t);
        }
        self.zooming = self.ease_zoom(self.last_update.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1));
        if self.film.is_some() {
            self.tick_film(self.last_update.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1));
        }
        if let Some((r, _)) = &mut self.roll {
            let dt = self.last_update.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1);
            self.dirty = true;
            if r.tick(dt) {
                self.end_roll();
            }
        }
        if self.menu_open() || self.game_waits() {
            // The game waits while a menu is open, and as the original's does (game_waits).
            self.last_update = Some(now);
            (self.moving, self.scripting) = (false, false);
            if let Some(ui) = &mut self.ui {
                self.dirty |= ui.expire_notices();
            }
            self.show_presence();
            return;
        }
        let dt = self.last_update.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1);
        self.last_update = Some(now);
        let controlling = self.controlling();
        let (ax, ay) = self.held.axes();
        if !controlling && (ax, ay) != (0, 0) {
            let sp = SCROLL_SPEED * dt * if self.held.shift() { 3.0 } else { 1.0 };
            self.view.cam.0 += ax as f32 * sp;
            self.view.cam.1 += ay as f32 * sp;
            self.dirty = true;
        }
        let free = controlling && !self.ui_blocking();
        let walk = self.steering().filter(|_| free);
        let mut input = match (self.held.dir(), walk) {
            (Some(d), _) => Input { dir: Some(d), run: self.held.shift(), ..Default::default() },
            (None, Some((d, run, careful))) => Input { dir: Some(d), run, careful, ..Default::default() },
            _ => Input { run: self.held.shift(), ..Default::default() },
        };
        input.jump = std::mem::take(&mut self.jump) && free;
        input.combat = std::mem::take(&mut self.combat) && free;
        input.attack = std::mem::take(&mut self.attack) && free;
        input.kick = std::mem::take(&mut self.kick) && free;
        // (A press's block once a double click's time is past: while held; a click let go
        // sooner, a moment's block, as WORLD.C on its release.)
        let due = self.guard.is_some_and(|t| now >= t);
        input.block = free && due;
        if due && !self.left {
            self.guard = None;
        }
        // (From the pad with nothing leaning and the pointer not moved since it walked: the way
        // the Avatar faces, not where the pointer was left.)
        let facing = self.pad_aim == Some(pad::Aim::Facing);
        input.face = std::mem::take(&mut self.face).filter(|_| free);
        if (input.attack || input.kick || input.block) && input.dir.is_none() {
            // Not facing the pointer (WORLD.C): a block press or a kick only turns him (the
            // game turns him over a few frames), a swing turns him and swings if it's one way
            // round; busy, he does none of it.
            if let Some(d) = self.away() {
                input.face = Some(d);
                input.kick = false;
                if input.block {
                    (input.block, self.guard) = (false, None);
                }
            }
        }
        if input.jump && std::mem::take(&mut self.mouse_jump) {
            // Both buttons (WORLD.C): the pointer's way and how far (close: straight up), and the
            // point it's on, to leap to.
            if facing {
                (input.dir, input.run, input.careful) = (self.game.avatar.as_ref().map(|a| a.dir), false, false);
            } else if let Some((s, reach)) = self.pointer() {
                input.dir = Some(mouse::facing(s));
                (input.run, input.careful) = (reach == mouse::Reach::Long, reach == mouse::Reach::Short);
                input.aim = Some(self.aim_point());
            }
        }
        if self.pending_look.is_some_and(|(_, t)| now >= t) {
            let (id, _) = self.pending_look.take().unwrap();
            if self.game.world.get(id).is_some() {
                self.game.look(id);
            }
        }
        let (_, seen) = self.world_view();
        self.game.set_view(seen.0, seen.1); // (the fast area covers what's on screen)
        let status = self.game.update(dt, &input);
        // (The original moves the picture right by the shake's x: the view's origin goes left.)
        let (qx, qy) = self.game.shake.at;
        let shake = (-(qx as i32), qy as i32);
        if shake != self.shake {
            (self.shake, self.dirty) = (shake, true);
        }
        #[cfg(feature = "audio")]
        if let Some(a) = &mut self.audio {
            if !self.game.avatar_dead() {
                a.set_combat(self.game.in_combat(), self.game.avatar.as_ref().is_some_and(|v| v.combat_pending()));
            }
        }
        // Into combat stance: the paperdoll goes (DOS closes it within a moment of the first swing).
        let fighting = self.game.in_combat();
        let was = std::mem::replace(&mut self.was_fighting, fighting);
        if fighting && !was && self.windows.items().contains(&AVATAR) {
            self.close_window(AVATAR);
            self.dirty = true;
        }
        if self.game.avatar_dead() {
            self.dying(now);
        }
        if status.map_changed {
            self.on_map_loaded(); // walked through a teleporter
        } else if self.view.follow {
            self.follow_camera(dt); // the Avatar walking, or a cutscene's camera
        }
        for e in self.game.take_events() {
            self.event(e);
        }
        // Windows of things gone, or left behind, close.
        for item in self.windows.items() {
            if !self.game.near_avatar(item, WINDOW_RANGE.0, WINDOW_RANGE.1) {
                self.close_window(item);
                self.dirty = true;
            }
        }
        if let (Some(ui), Some(vm)) = (&mut self.ui, self.game.scripts.as_mut().map(|s| &mut s.vm)) {
            self.dirty |= ui.expire(vm, dt);
        }
        // Cutaway: hide the roof over the Avatar, as the game keeps it (see `Game::roof`).
        let max_z = match self.view.cutaway {
            true => self.game.roof(),
            false => None,
        };
        if max_z != self.view.opts.max_z {
            self.view.opts.max_z = max_z;
            self.dirty = true;
        }
        // The Avatar's numbers (paperdoll, gauge) as last drawn.
        let st = self.game.stats.get(AVATAR).map(|s| [s.str as i16, s.int as i16, s.dex as i16, s.hp, s.mana]);
        if st != self.stats_seen {
            (self.stats_seen, self.dirty) = (st, true);
        }
        let view = self.view_rect();
        self.dirty |= self.painter.sync(&self.game.data, &mut self.game.world, view);
        #[cfg(feature = "audio")]
        if let Some(a) = &mut self.audio {
            let (world, cam, eye) = (&self.game.world, self.view.cam, ears(&self.game));
            a.place(|id| sound_place(world, cam, eye, id));
        }
        self.show_presence();
        let talking = self.ui.as_ref().is_some_and(|u| !u.is_empty());
        self.moving = status.moving || (ax, ay) != (0, 0) || self.right;
        self.scripting = status.scripting || talking;
    }

    /// What Discord shows (Settings: Discord status): where, what's going on, health and mana.
    fn show_presence(&mut self) {
        use presence::{Doing, Status};
        let st = self.game.stats.get(AVATAR);
        let status = st.filter(|_| self.discord).map(|st| {
            let ui = self.ui.as_ref();
            let doing = if self.game.avatar_dead() {
                Doing::Dead
            } else if self.film.is_some() {
                Doing::Watching
            } else if self.menu_open() {
                Doing::Menu
            } else if ui.is_some_and(|u| u.reading()) {
                Doing::Reading
            } else if ui.is_some_and(|u| u.asking()) {
                Doing::Talking
            } else if self.game.in_combat() {
                Doing::Fighting
            } else {
                Doing::Exploring
            };
            Status { map: self.game.map(), doing, hp: (st.hp, st.max_hp()), mana: (st.mana, st.max_mana()) }
        });
        self.presence.show(status);
    }

    /// Something a script wants seen or heard.
    pub(super) fn event(&mut self, e: UiEvent) {
        #[cfg(feature = "audio")]
        let spoken = self.sound(&e);
        #[cfg(not(feature = "audio"))]
        let spoken = None;
        match &e {
            UiEvent::Target { pid } => self.targeting = Some(*pid),
            UiEvent::Endgame => {
                // Finished: from now on the main menu offers the quotes and the ending. And the
                // game is over: the gate's script set the Avatar dead first (BGATE), and the menu
                // won't go back to a dead Avatar (MAINMENU.C: Esc resumes only a live one), so
                // only a game loaded or begun leaves it.
                if let Some(m) = &mut self.menu {
                    (m.finished, m.stay) = (true, true);
                }
                self.settings.finished = true;
                self.settings.save();
                // The gate's script left the world faded to black; the film and the menu after
                // it set their own palettes (FLICPLAY.C playEndgame), so that fade goes.
                if let Some(s) = &mut self.game.scripts {
                    s.vm.fade = Default::default();
                }
                self.start_film(films::Which::Endgame, films::After::Menu);
            }
            UiEvent::OpenGump { item, gump } => {
                let view = self.view_size();
                if let Some(art) = &self.art {
                    let parent = self.game.world.container(*item);
                    let spot = gumps::Spot::of(&self.game.world, *item);
                    self.windows.open(art, *item, *gump as u32, parent, spot, view);
                }
                self.dirty = true;
            }
            UiEvent::CloseGump { item } => self.dirty |= self.windows.close(*item),
            UiEvent::CloseItemGumps => self.dirty |= self.close_windows(),
            UiEvent::Slider { pid, min, max, step } => {
                self.slider = Some(crate::slider::Slider::for_script(*pid, *min, *max, *step));
                self.dirty = true;
            }
            _ => {}
        }
        if let Some(ui) = &mut self.ui {
            let shown = matches!(e, UiEvent::Bark { .. } | UiEvent::Ask { .. } | UiEvent::Read { .. });
            ui.push(e, &self.game.data.palette, spoken, self.art.as_ref());
            self.dirty |= shown; // new speech or a menu: draw it now
        }
    }

    /// Play the sound side of a script event. For a bark, the length of its recorded speech.
    #[cfg(feature = "audio")]
    pub(super) fn sound(&mut self, e: &UiEvent) -> Option<f32> {
        let eye = ears(&self.game);
        let a = self.audio.as_mut()?;
        match e {
            UiEvent::Sfx { sfx, item, looping } => {
                let at = (*item != 0).then(|| sound_place(&self.game.world, self.view.cam, eye, *item)).flatten();
                let bg = self.game.world.get(*item).is_some_and(|it| BACKGROUND.contains(&it.shape));
                a.sfx(*sfx, *item, *looping, bg, at)
            }
            UiEvent::Step { sfx, item, run } => {
                let at = sound_place(&self.game.world, self.view.cam, eye, *item);
                a.step(*sfx, *item, *run, at)
            }
            UiEvent::StopSfx { sfx, item } => a.stop_sfx(*sfx, *item),
            UiEvent::SfxVolume { sfx, volume } => a.set_sfx_volume(*sfx, *volume),
            UiEvent::Music(n) => a.play_track(*n as usize),
            UiEvent::Victory => a.fanfare(),
            UiEvent::Bark { item, text, .. } => {
                // Titans, statues and the Guardian have recorded lines (SOUND/E<shape>.FLX). 666
                // is always the Guardian, heard from nowhere in particular (DSFXMAN.C
                // playSpeech), whatever ours numbers 666 on the map.
                if *item == ui::GUARDIAN {
                    return a.speak(ui::GUARDIAN as u32, text, 0);
                }
                let (shape, quality) = self.game.world.get(*item).map_or((0, 0), |it| (it.shape, it.quality));
                if !self.game.world.same_floor(AVATAR, *item) {
                    return None; // (not heard from another storey)
                }
                // A voice pack's clip for the speaker, if it has one; else the game's own lines.
                let name = self.game.scripts.as_ref().map_or("", |s| s.vm.avatar_name.as_str());
                if let Some(mp3) = a.voices_on.then(|| self.voices.clip(*item, shape, quality, text, name)).flatten() {
                    return a.speak_clip(mp3, *item);
                }
                return a.speak(shape, text, *item);
            }
            _ => {}
        }
        None
    }

    /// Just the name; the frame time setting adds it, and over the last second the shortest and
    /// longest time between updates and how many were over 1.5 times the middle one.
    pub(super) fn update_title(&mut self, win: &Window) {
        let now = Instant::now();
        // (Not every frame: setting a window's title takes the system time, which would show in
        // the very numbers it gives.)
        let recent = self.titled.is_some_and(|t| now - t < std::time::Duration::from_millis(500));
        if self.view.stats && recent {
            return;
        }
        let mut title = String::from("Open Ultima8");
        if self.view.stats {
            title += &format!(" ({:.1} ms/frame", self.frame_ms);
            if let Some((lo, hi, slow)) = self.gaps.summary() {
                title += &format!(", updates {lo:.1}-{hi:.1} ms, {slow} slow");
            }
            title += ")";
        }
        if title != self.title {
            win.set_title(&title);
            (self.title, self.titled) = (title, Some(now));
        }
    }
}

impl App {
    /// The Avatar's death, as the DOS game's: the death song as it falls; 10 seconds after the
    /// fall, the colours back to normal and the tombstone, put away only by a key (clicks don't);
    /// then the game menu, which stays open until a game is loaded or begun.
    fn dying(&mut self, now: Instant) {
        let falling = self.game.world.is_acting(AVATAR);
        self.death = match self.death {
            Death::Alive => {
                #[cfg(feature = "audio")]
                if let Some(a) = &mut self.audio {
                    a.death();
                }
                Death::Falling
            }
            Death::Falling if falling => Death::Falling,
            Death::Falling => Death::Fallen(now),
            Death::Fallen(t) if now - t >= DEATH_PAUSE && !self.menu_open() => {
                if let Some(s) = &mut self.game.scripts {
                    s.vm.fade = Default::default();
                }
                let (gump, text) = TOMBSTONE;
                let read = UiEvent::Read {
                    pid: u8engine::usecode::Pid::MAX,
                    kind: u8engine::usecode::ReadKind::Grave,
                    item: 0,
                    gump,
                    text: text.into(),
                };
                self.event(read);
                if let Some(u) = &mut self.ui {
                    u.keys_only();
                }
                self.dirty = true;
                Death::Tombstone
            }
            Death::Tombstone if !self.ui.as_ref().is_some_and(|u| u.reading()) => {
                self.open_menu(menu::Page::Main);
                if let Some(m) = &mut self.menu {
                    m.stay = true;
                }
                Death::Over
            }
            d => d,
        };
    }
}

/// Where a sound at `id` is heard from the view centred on `cam`: (volume 0–1, pan −1…1), or
/// None if it isn't anywhere. By its world position (emitters are often invisible markers),
/// what it's in counts (something carried sounds from its carrier); nothing through a floor (a
/// fire or a clock in the hall under the roof is silent up there), but the original's sound
/// markers (SFX, 712: wind, birds) are the whole place's and heard on every storey; fading with
/// the square of the distance left, so what's at the edge of a wide view is faint.
/// The original's sound marker (usecode class SFX): a place's own sounds, wind and the like.
#[cfg(feature = "audio")]
const SFX_MARKER: u32 = 712;
/// Things whose sounds are background sounds, at that level (audio.rs AMBIENT): the sound markers
/// (the wind on the docks, drips) and the lightning zappers (LITZAPEW, LITZAPNS: Mythran's back
/// rooms). Ryan: far too loud as other effects.
#[cfg(feature = "audio")]
const BACKGROUND: [u32; 3] = [SFX_MARKER, 59, 837];

/// How loud a thing's sound is `d2` (the distance squared, world units) from the camera's spot
/// (DSFXMAN.C GetVolumeByDistance): full under 10, then a step down at 50 and every 50 to 650,
/// at 800 and 1000, silent from 1000; each step 16 of 255.
/// Where sounds are heard from: the camera's spot (the Avatar's, if it's on nothing here).
#[cfg(feature = "audio")]
fn ears(game: &Game) -> (i32, i32, i32) {
    let a = game.world.get(AVATAR).map(|a| (a.x, a.y, a.z));
    game.camera().or(a).unwrap_or_default()
}

#[cfg(feature = "audio")]
fn heard(d2: i64) -> f32 {
    let step = match d2 {
        ..100 => 16,
        100..2_500 => 15,
        2_500..422_500 => 14 - ((d2 as f64).sqrt() as i64 / 50 - 1) as i32,
        422_500..640_000 => 2,
        640_000..1_000_000 => 1,
        _ => 0,
    };
    if step == 0 {
        0.0
    } else {
        (step * 16 - 1) as f32 / 255.0
    }
}

/// A thing's sound (or what holds it): (volume, pan). Its volume by its plain distance from the
/// camera's spot `eye` (world units), as the original's; left and right by where it is on the
/// screen from the middle of the view `cam` (game pixels; ours). On another storey, silent but
/// for the sound markers (ours).
#[cfg(feature = "audio")]
fn sound_place(world: &u8engine::world::World, cam: (f32, f32), eye: (i32, i32, i32), id: ObjId) -> Option<(f32, f32)> {
    let root = world.root(id);
    let it = world.get(root)?;
    let (sx, _) = project(it.x, it.y, it.z);
    let pan = ((sx as f32 - cam.0) / 320.0).clamp(-1.0, 1.0);
    if it.shape != SFX_MARKER && !world.same_floor(AVATAR, root) {
        return Some((0.0, pan));
    }
    let d = [it.x - eye.0, it.y - eye.1, it.z - eye.2].map(|d| d as i64);
    Some((heard(d.iter().map(|d| d * d).sum()), pan))
}

#[cfg(all(test, feature = "audio"))]
mod tests {
    use super::*;

    /// Sounds are placed where they are: something the Avatar carries is heard from the Avatar
    /// (not from its spot in a bag's window), at full volume where the camera is and faint 900
    /// away; something gone isn't anywhere.
    #[test]
    #[ignore]
    fn sounds_come_from_where_things_are() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
        let world = u8engine::world::World::build(&gd, 40);
        let a = world.get(AVATAR).unwrap();
        let (sx, sy) = project(a.x, a.y, a.z);
        let (cam, eye) = ((sx as f32, sy as f32), (a.x, a.y, a.z));
        let carried = world.contents(AVATAR).into_iter().find(|&id| !world.contents(id).is_empty()).unwrap();
        let deep = world.contents(carried)[0];
        assert_eq!(sound_place(&world, cam, eye, deep), Some((1.0, 0.0)), "from the Avatar");
        let (far, _) = sound_place(&world, cam, (a.x + 900, a.y, a.z), AVATAR).unwrap();
        assert!(far > 0.0 && far < 0.15, "faint 900 away: {far}");
        let gone = (1..u16::MAX).rev().find(|&id| world.get(id).is_none()).unwrap();
        assert_eq!(sound_place(&world, cam, eye, gone), None);
        // The wind under the docks is heard up on them (as the original: no floor in the way).
        let mut avatar = world.get(AVATAR).unwrap();
        let mut world = u8engine::world::World::build(&gd, 3);
        let wind = world
            .objects()
            .find(|&id| world.get(id).is_some_and(|it| it.shape == SFX_MARKER && it.x == 11679 && it.y == 6527));
        let wind = wind.expect("the docks' wind");
        (avatar.x, avatar.y, avatar.z) = (11732, 6300, 48);
        world.put_actor(&gd, avatar);
        let a = avatar;
        assert!(!world.same_floor(AVATAR, wind), "the deck is over it");
        let (sx, sy) = project(a.x, a.y, a.z);
        assert!(sound_place(&world, (sx as f32, sy as f32), (a.x, a.y, a.z), wind).unwrap().0 > 0.5);
    }

    /// A thing's sound by its plain distance from the camera's spot, in the original's steps
    /// (DSFXMAN.C GetVolumeByDistance; claude/sound-distance.md): the fireplace and the clock in
    /// the stone house on map 41 heard from the street north of it, as measured in DOS (175 of
    /// 255 from 223 and 226 away), and farther on by the table; the same all round.
    #[test]
    #[ignore]
    fn sounds_fade_by_real_distance() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
        let mut avatar = u8engine::world::World::build(&gd, 40).get(AVATAR).unwrap();
        let mut world = u8engine::world::World::build(&gd, 41);
        let at = |w: &u8engine::world::World, p: (i32, i32, i32)| {
            w.objects().find(|&id| w.get(id).is_some_and(|it| (it.x, it.y, it.z) == p)).expect("there")
        };
        let (fire, clock) = (at(&world, (15711, 9823, 48)), at(&world, (15487, 9823, 56)));
        let mut level = |world: &mut u8engine::world::World, eye: (i32, i32, i32), id| {
            (avatar.x, avatar.y, avatar.z) = eye; // (the Avatar where the camera is, as walking there)
            world.put_actor(&gd, avatar);
            (sound_place(world, (0.0, 0.0), eye, id).unwrap().0 * 255.0).round() as u32
        };
        assert_eq!(level(&mut world, (15700, 9600, 48), fire), 175, "T1, DOS measured");
        assert_eq!(level(&mut world, (15452, 9600, 48), clock), 175, "T2, DOS measured");
        assert_eq!(level(&mut world, (16100, 9600, 48), fire), 111, "T3");
        assert_eq!(level(&mut world, (15100, 9600, 48), fire), 31, "T4");
        assert_eq!(level(&mut world, (14700, 9600, 48), fire), 0, "T5");
        // T6: the same 300 east, west, north and south.
        let f = world.get(fire).unwrap();
        let round: Vec<u32> = [(300, 0), (-300, 0), (0, 300), (0, -300)]
            .iter()
            .map(|&(dx, dy)| level(&mut world, (f.x + dx, f.y + dy, f.z), fire))
            .collect();
        assert!(round.iter().all(|&v| v == round[0] && v > 0), "{round:?}");
    }
}

/// The times between updates over the last second.
#[derive(Default)]
pub(crate) struct Gaps(std::collections::VecDeque<(Instant, f32)>);

impl Gaps {
    pub(crate) fn push(&mut self, now: Instant, gap: std::time::Duration) {
        self.0.push_back((now, gap.as_secs_f32() * 1000.0));
        while self.0.front().is_some_and(|&(t, _)| now - t > std::time::Duration::from_secs(1)) {
            self.0.pop_front();
        }
    }

    /// The shortest and longest (ms), and how many were over 1.5 times the middle one.
    pub(crate) fn summary(&self) -> Option<(f32, f32, usize)> {
        let mut v: Vec<f32> = self.0.iter().map(|g| g.1).collect();
        v.sort_by(f32::total_cmp);
        let mid = *v.get(v.len() / 2)?;
        Some((v[0], v[v.len() - 1], v.iter().filter(|&&g| g > 1.5 * mid).count()))
    }
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    /// The readout over the last second: shortest, longest, and the slow ones.
    #[test]
    fn update_gaps_over_the_last_second() {
        let (mut g, t0) = (Gaps::default(), Instant::now());
        assert_eq!(g.summary(), None);
        let ms = |n: u64| std::time::Duration::from_millis(n);
        for (i, gap) in [16, 17, 16, 40, 16, 15, 33].into_iter().enumerate() {
            g.push(t0 + ms(i as u64 * 20), ms(gap));
        }
        assert_eq!(g.summary(), Some((15.0, 40.0, 2)));
        g.push(t0 + ms(1500), ms(16)); // (a second on: the rest have gone)
        assert_eq!(g.summary(), Some((16.0, 16.0, 0)));
    }
}
