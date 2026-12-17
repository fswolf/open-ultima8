//! The game menu (the original's book) as the app drives it: opening pages, acting on choices,
//! the settings panel and the settings file it's kept in, and the credits and quotes.
use super::*;

impl App {
    /// Put saved settings into effect (fullscreen waits for the window).
    pub(super) fn apply_settings(&mut self, s: settings::Settings) {
        let v = &mut self.view;
        // (The CPU's full-frame xBRZ gave way to the GPU's xBR.)
        let name = if s.upscaler == "xBRZ full-frame" { Mode::Xbr.name() } else { &s.upscaler };
        if let Some(m) = Mode::ALL.into_iter().find(|m| m.name() == name) {
            v.mode = m;
        }
        // (None saved yet: 2 until the window shows how big the screen is.)
        self.auto_scale = s.scale == 0;
        v.scale = if self.auto_scale { 2 } else { s.scale.clamp(1, MAX_SCALE) };
        self.auto_zoom = s.zoom == 0.0;
        v.zoom = if self.auto_zoom { 2.0 } else { s.zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]) };
        v.zoom_to = v.zoom;
        v.cutaway = s.cutaway;
        v.smooth = s.smooth_camera;
        v.gamma = s.gamma;
        v.colour_fix |= s.colour_fix;
        (v.lighting, v.light) = (s.lighting, s.light);
        self.swapped = s.left_handed;
        (self.cheats, self.restored, self.classic_climbing) = (s.cheats, s.restored, s.classic_climbing);
        self.classic_containers = s.classic_containers;
        self.apply_game_options();
        self.discord = s.discord;
        self.touch.buttons = s.touch_buttons;
        (self.pad.on, self.pad.speed, self.pad.deadzone, self.pad.swap) =
            (s.pad, s.pad_speed, s.pad_deadzone, s.swap_sticks);
        if let Some(m) = &mut self.menu {
            m.finished = s.finished;
        }
        if let Some(ui) = &mut self.ui {
            ui.style = if s.classic_text { ui::Style::Classic } else { ui::Style::Modern };
            ui.set_speech(s.speech_font, s.speech_size);
        }
        #[cfg(feature = "audio")]
        if let Some(a) = &mut self.audio {
            a.change_volume(s.volume - a.volume);
            a.set_ambience(s.ambience);
            (a.sfx_on, a.steps_on, a.voices_on) = (s.effects, s.footsteps, s.voices);
            a.set_effects_volume(s.effects_volume);
            a.set_voice_volume(s.voice_volume);
            a.set_remade(s.soundtrack);
            if !s.music {
                a.music_off();
            }
        }
        self.settings = s;
    }

    pub(super) fn current_settings(&self) -> settings::Settings {
        let v = &self.view;
        #[allow(unused_mut)]
        let mut s = settings::Settings {
            upscaler: v.mode.name().to_string(),
            scale: if self.auto_scale { 0 } else { v.scale },
            touch_buttons: self.touch.buttons,
            zoom: if self.auto_zoom { 0.0 } else { (v.zoom_to * 100.0).round() / 100.0 },
            classic_text: self.ui.as_ref().is_some_and(|u| u.style == ui::Style::Classic),
            speech_font: self.ui.as_ref().map_or(self.settings.speech_font, |u| u.typed()),
            speech_size: self.ui.as_ref().map_or(self.settings.speech_size, |u| u.speech_size),
            cutaway: v.cutaway,
            smooth_camera: v.smooth,
            fullscreen: self.fullscreen,
            left_handed: self.swapped,
            cheats: self.cheats,
            restored: self.restored,
            classic_climbing: self.classic_climbing,
            classic_containers: self.classic_containers,
            discord: self.discord,
            pad: self.pad.on,
            pad_speed: self.pad.speed,
            pad_deadzone: self.pad.deadzone,
            swap_sticks: self.pad.swap,
            gamma: v.gamma,
            lighting: v.lighting,
            light: v.light,
            // U8_COLOUR_FIX only applies to this run.
            colour_fix: if std::env::var_os("U8_COLOUR_FIX").is_some() {
                self.settings.colour_fix
            } else {
                v.colour_fix
            },
            ..self.settings.clone()
        };
        #[cfg(feature = "audio")]
        if let Some(a) = &self.audio {
            (s.music, s.effects, s.footsteps, s.voices, s.volume, s.ambience) =
                (a.music_on(), a.sfx_on, a.steps_on, a.voices_on, a.volume, a.ambience);
            s.soundtrack = a.remade;
            (s.effects_volume, s.voice_volume) = (a.effects_volume, a.voice_volume);
        }
        s
    }

    /// The game knows whether restored content is on, how the Avatar climbs and how bags hold (a
    /// loaded game is told again).
    pub(super) fn apply_game_options(&mut self) {
        self.game.restored.on = self.restored;
        self.game.set_classic_climbing(self.classic_climbing);
        self.game.set_classic_containers(self.classic_containers);
    }

    /// Write the settings file if anything changed.
    pub(super) fn keep_settings(&mut self) {
        let s = self.current_settings();
        if s != self.settings {
            s.save();
            self.settings = s;
        }
    }

    pub(super) fn menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| m.is_open())
            || self.panel.is_some()
            || self.roll.is_some()
            || self.film.is_some()
            || self.slider.is_some()
    }

    /// Roll the credits or the quotes (from the main menu), to their own music.
    pub(super) fn start_roll(&mut self, r: credits::Roll) {
        let file = u8data::lang::file(&self.root, r.file()).ok().and_then(|p| std::fs::read(p).ok());
        let (Some(d), Some(m)) = (file, &mut self.menu) else {
            self.notice("The credits (STATIC/ECREDITS.DAT, QUOTES.DAT) are missing.");
            return;
        };
        let (fonts, pal) = m.fonts();
        let scroller = credits::Scroller::new(r, &u8data::credits::decode(&d), fonts, pal);
        m.close();
        #[allow(unused_mut)]
        let mut back = 0;
        #[cfg(feature = "audio")]
        if let Some(a) = &mut self.audio {
            back = a.wanted_track();
            a.play_track(r.song() as usize);
        }
        self.roll = Some((scroller, back));
        self.dirty = true;
    }

    /// The credits are over (or the player had enough): back to the game and its music.
    pub(super) fn end_roll(&mut self) {
        #[cfg_attr(not(feature = "audio"), allow(unused_variables))]
        if let Some((_, back)) = self.roll.take() {
            #[cfg(feature = "audio")]
            if let Some(a) = &mut self.audio {
                a.play_track(back);
            }
            self.open_menu(menu::Page::Main); // back where it was rolled from
        }
        self.dirty = true;
    }

    pub(super) fn open_menu(&mut self, page: menu::Page) {
        match (&mut self.menu, &self.art) {
            (Some(m), Some(_)) => m.open(page),
            _ => self.notice("The menu art (STATIC/U8GUMPS.FLX) is missing."),
        }
        self.let_go_of_everything();
    }

    /// Nothing carries on under a menu: no held keys or buttons, no walking.
    fn let_go_of_everything(&mut self) {
        self.held.clear();
        self.pad.stop();
        (self.press, self.pan, self.left, self.right, self.dragging, self.step_until) =
            (None, None, false, false, false, None);
        (self.right_jumped, self.right_wait, self.face) = (false, None, None);
        self.dirty = true;
    }

    /// Open the settings panel (`from_menu`: the book's Options, which it goes back to); F1
    /// again puts it away.
    pub(super) fn open_settings(&mut self, from_menu: bool) {
        if self.panel.is_some() {
            return self.close_settings();
        }
        if let Some(m) = &mut self.menu {
            m.close();
        }
        self.let_go_of_everything();
        let mut p = panel::Panel::new(from_menu);
        p.set_tab(self.panel_tab); // (where it was last time)
        self.panel = Some(p);
        self.refresh_panel();
    }

    pub(super) fn close_settings(&mut self) {
        let Some(p) = self.panel.take() else { return };
        match p.kind {
            panel::Kind::Settings => self.panel_tab = p.tab,
            panel::Kind::Cheats => self.cheat.tab = p.tab,
        }
        if p.from_menu {
            self.open_menu(menu::Page::Main);
        }
        self.dirty = true;
    }

    /// What the panel did.
    pub(super) fn panel_out(&mut self, out: Option<panel::Out>) {
        match out {
            Some(panel::Out::Close) => self.close_settings(),
            Some(panel::Out::Change(panel::Row::Set(s), d, wrap)) => self.change_setting(s, d, wrap),
            Some(panel::Out::Change(panel::Row::Cheat(c), d, wrap)) => self.change_cheat(c, d, wrap),
            Some(panel::Out::Type(panel::Row::Cheat(c), digit)) => self.type_cheat(c, digit),
            Some(panel::Out::Set(panel::Row::Set(s), v)) => self.set_level(s, v),
            Some(panel::Out::Type(panel::Row::Set(_), _) | panel::Out::Set(panel::Row::Cheat(_), _)) | None => {}
        }
        self.refresh_panel();
        self.dirty = true;
    }

    /// The panel's rows for its tab, with their values now.
    pub(super) fn refresh_panel(&mut self) {
        let Some((kind, tab)) = self.panel.as_ref().map(|p| (p.kind, p.tab)) else { return };
        let rows: Vec<(panel::Row, String, String, Option<f32>)> = match kind {
            panel::Kind::Cheats => self.cheat_rows(tab).into_iter().map(|(r, l, v)| (r, l, v, None)).collect(),
            panel::Kind::Settings => panel::ON_TAB
                .get(tab)
                .map(|t| {
                    t.iter()
                        .filter_map(|&s| {
                            let (l, v) = self.setting_row(s)?;
                            Some((panel::Row::Set(s), l.to_string(), v, self.level(s)))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let off = if self.view.lighting { vec![] } else { vec![panel::Row::Set(panel::Setting::LightStrength)] };
        let notes = match kind {
            panel::Kind::Cheats => rows.iter().map(|r| self.cheat_note(r.0)).collect(),
            panel::Kind::Settings => vec![],
        };
        if let Some(p) = &mut self.panel {
            (p.rows, p.off, p.notes) = (rows, off, notes);
        }
    }

    /// A setting shown as a slider: its level, 0 to 1.
    fn level(&self, s: panel::Setting) -> Option<f32> {
        if s == panel::Setting::LightStrength {
            return Some(self.view.light);
        }
        #[cfg(feature = "audio")]
        {
            use panel::Setting::*;
            let a = self.audio.as_ref()?;
            match s {
                Volume => Some(a.volume),
                EffectsVolume => Some(a.effects_volume),
                VoiceVolume => Some(a.voice_volume),
                Ambience => Some(a.ambience),
                _ => None,
            }
        }
        #[cfg(not(feature = "audio"))]
        {
            let _ = s;
            None
        }
    }

    /// A slider set to `v` (0 to 1), clicked or dragged.
    pub(super) fn set_level(&mut self, s: panel::Setting, v: f32) {
        if s == panel::Setting::LightStrength {
            self.view.light = (v * 100.0).round() / 100.0;
        }
        #[cfg(feature = "audio")]
        if let Some(a) = &mut self.audio {
            use panel::Setting::*;
            match s {
                Volume => a.change_volume(v - a.volume),
                EffectsVolume => a.set_effects_volume(v),
                VoiceVolume => a.set_voice_volume(v),
                Ambience => a.set_ambience(crate::audio::level(v)),
                _ => {}
            }
        }
        #[cfg(not(feature = "audio"))]
        let _ = (s, v);
        self.keep_settings();
    }

    /// A setting's label and value (None: not in this build).
    fn setting_row(&self, s: panel::Setting) -> Option<(&'static str, String)> {
        use panel::Setting::*;
        let v = &self.view;
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        let tenths = |f: f32| format!("{}%", (f * 10.0).round() * 10.0);
        #[cfg(feature = "audio")]
        let percent = |f: f32| format!("{}%", (f * 100.0).round());
        #[cfg(feature = "audio")]
        let audio = self.audio.as_ref();
        #[cfg(not(feature = "audio"))]
        let audio: Option<&()> = None;
        let pad = cfg!(feature = "gamepad").then_some(&self.pad);
        Some(match s {
            Upscaler => ("Upscaler", v.mode.label().into()),
            Scale => ("Menu and text size", format!("x{}{}", v.scale, if self.auto_scale { " (auto)" } else { "" })),
            Zoom => (
                "Zoom",
                format!("x{}{}", (v.zoom_to * 100.0).round() / 100.0, if self.auto_zoom { " (auto)" } else { "" }),
            ),
            Fullscreen => ("Full screen", on(self.fullscreen)),
            Brightness => ("Brightness", format!("{:.1}", v.gamma)),
            ColourFix => ("Colour correction", on(v.colour_fix)),
            Lighting => ("Enhanced lighting", on(v.lighting)),
            LightStrength => ("Lighting strength", format!("{}%", (v.light * 100.0).round())),
            SmoothCamera => ("Smooth camera", on(v.smooth)),
            FrameTime => ("Show frame time in title bar", on(v.stats)),
            #[cfg(feature = "audio")]
            Music => {
                let a = audio?;
                ("Music", if a.music_ready { on(a.music_on()) } else { "No SoundFont".into() })
            }
            #[cfg(feature = "audio")]
            Soundtrack => {
                let a = audio?;
                let what = if a.soundtrack.is_empty() {
                    "Original only"
                } else if a.remade {
                    "Remade"
                } else {
                    "Original"
                };
                ("Soundtrack", what.into())
            }
            #[cfg(feature = "audio")]
            Volume => ("Music volume", percent(audio?.volume)),
            #[cfg(feature = "audio")]
            Song => {
                let a = audio?;
                ("Song", a.current.and_then(|i| a.songs.get(i)).map_or("None".into(), |s| s.name.clone()))
            }
            #[cfg(feature = "audio")]
            Effects => ("Sound effects", on(audio?.sfx_on)),
            #[cfg(feature = "audio")]
            EffectsVolume => ("Effects volume", percent(audio?.effects_volume)),
            #[cfg(feature = "audio")]
            Footsteps => ("Footsteps", on(audio?.steps_on)),
            #[cfg(feature = "audio")]
            Voices => ("Voices", if self.voices.any() { on(audio?.voices_on) } else { "No voice pack".into() }),
            #[cfg(feature = "audio")]
            VoiceVolume => ("Voice volume", percent(audio?.voice_volume)),
            #[cfg(feature = "audio")]
            Ambience => ("Ambient sounds", percent(audio?.ambience)),
            #[cfg(not(feature = "audio"))]
            Music | Soundtrack | Volume | Song | Effects | EffectsVolume | Footsteps | Voices | VoiceVolume
            | Ambience => {
                audio?;
                return None;
            }
            Buttons => ("Mouse buttons", if self.swapped { "Left-handed" } else { "Right-handed" }.into()),
            Pad => ("Controller", on(pad?.on)),
            PadSpeed => ("Pointer speed", tenths(pad?.speed)),
            Deadzone => ("Stick deadzone", tenths(pad?.deadzone)),
            SwapSticks => ("Walk with", if pad?.swap { "Right stick" } else { "Left stick" }.into()),
            TouchButtons => ("Touch screen buttons", on(self.touch.buttons)),
            TextStyle => {
                let classic = self.ui.as_ref().is_some_and(|u| u.style == ui::Style::Classic);
                ("Dialogue choices", if classic { "Classic" } else { "Numbered" }.into())
            }
            SpeechFont => ("Speech font", if self.ui.as_ref()?.typed() { "Clear" } else { "Original" }.into()),
            SpeechSize => ("Speech text size", ui::SPEECH_SIZES[self.ui.as_ref()?.speech_size].0.into()),
            Cutaway => ("See inside buildings", on(v.cutaway)),
            Roofs => ("Roofs", if v.opts.roofs { "Shown" } else { "Hidden" }.into()),
            Follow => ("Camera", if v.follow { "Follow the Avatar" } else { "Free" }.into()),
            Cheats => ("Cheats", on(self.cheats)),
            Restored => ("Restored content", on(self.restored)),
            Climbing => ("Climbing", if self.classic_climbing { "Classic" } else { "Enhanced" }.into()),
            Containers => ("Containers", if self.classic_containers { "Classic" } else { "Enhanced" }.into()),
            Discord => ("Show game in Discord status", on(self.discord)),
            Editor => ("Show hidden editor objects", on(v.opts.editor)),
            Language => {
                let now = u8data::lang::of(&self.root);
                let next = u8data::lang::available(&self.root)
                    .into_iter()
                    .find(|l| l.eq_ignore_ascii_case(&self.settings.language))
                    .unwrap_or_else(|| now.clone());
                let later = if next == now { "" } else { " (on restart)" };
                ("Language", format!("{}{later}", u8data::lang::name(&next)))
            }
        })
    }

    /// Change a setting by `d` steps; `wrap`: past either end goes round (else it stops there).
    pub(super) fn change_setting(&mut self, s: panel::Setting, d: i32, wrap: bool) {
        use panel::Setting::*;
        // A value stepped by `d`, kept to lo..=hi or taken round.
        let by = |v: f32, step: f32, lo: f32, hi: f32| {
            let n = ((hi - lo) / step).round() as i32 + 1;
            let i = ((v - lo) / step).round() as i32 + d;
            let i = if wrap { i.rem_euclid(n) } else { i.clamp(0, n - 1) };
            lo + i as f32 * step
        };
        let flip = |b: &mut bool| *b = !*b;
        let v = &mut self.view;
        match s {
            Upscaler => v.mode = v.mode.step(d),
            Scale => {
                v.scale = by(v.scale as f32, 1.0, 1.0, MAX_SCALE as f32) as u32;
                self.auto_scale = false; // (chosen now: kept)
            }
            Zoom => self.zoom_by(d as f32),
            Fullscreen => self.command(Command::Fullscreen),
            Brightness => v.gamma = (by(v.gamma, 0.1, 0.3, 3.0) * 10.0).round() / 10.0,
            ColourFix => flip(&mut v.colour_fix),
            Lighting => flip(&mut v.lighting),
            SmoothCamera => flip(&mut v.smooth),
            FrameTime => flip(&mut v.stats),
            Music => self.command(Command::MusicToggle),
            Effects => self.command(Command::SfxToggle),
            Footsteps | Voices =>
            {
                #[cfg(feature = "audio")]
                if let Some(a) = self.audio.as_mut().filter(|_| s == Footsteps || self.voices.any()) {
                    let on = if s == Footsteps { &mut a.steps_on } else { &mut a.voices_on };
                    *on = !*on;
                }
            }
            Song => self.command(if d < 0 { Command::MusicPrev } else { Command::MusicNext }),
            Soundtrack =>
            {
                #[cfg(feature = "audio")]
                if let Some(a) = self.audio.as_mut().filter(|a| !a.soundtrack.is_empty()) {
                    a.set_remade(!a.remade);
                }
            }
            // (The levels by 1%: held arrows sweep them.)
            Volume | EffectsVolume | VoiceVolume | Ambience | LightStrength => {
                let now = self.level(s).unwrap_or(0.0);
                self.set_level(s, by(now, 0.01, 0.0, 1.0));
            }
            Buttons => flip(&mut self.swapped),
            Pad | PadSpeed | Deadzone | SwapSticks => {
                let p = &mut self.pad;
                match s {
                    Pad => flip(&mut p.on),
                    PadSpeed => p.speed = by(p.speed, 0.1, 0.1, 1.0),
                    Deadzone => p.deadzone = by(p.deadzone, 0.1, 0.1, 0.4),
                    _ => flip(&mut p.swap),
                }
                if self.owner == crate::Owner::Pad {
                    self.owner = crate::Owner::Mouse;
                }
            }
            TouchButtons => flip(&mut self.touch.buttons),
            TextStyle => {
                if let Some(ui) = &mut self.ui {
                    ui.toggle_style();
                }
            }
            SpeechFont | SpeechSize => {
                if let Some(ui) = &mut self.ui {
                    let (on, n) = (ui.typed(), ui.speech_size);
                    match s {
                        SpeechFont => ui.set_speech(!on, n),
                        _ => ui.set_speech(on, by(n as f32, 1.0, 0.0, (ui::SPEECH_SIZES.len() - 1) as f32) as usize),
                    }
                }
            }
            Cutaway => flip(&mut v.cutaway),
            Roofs => flip(&mut v.opts.roofs),
            Follow => self.command(Command::ToggleFollow),
            Editor => self.command(Command::ToggleEditor),
            Cheats => {
                self.cheats = !self.cheats;
                self.apply_game_options();
                if !self.cheats {
                    self.game.hackmover = false;
                    self.cheat.off();
                }
                self.notice(if self.cheats {
                    "Cheats on: click the Avatar, or press ` for more."
                } else {
                    "Cheats off."
                });
            }
            Restored => {
                self.restored = !self.restored;
                self.apply_game_options();
                self.notice(if self.restored {
                    "Restored content on: no longer the original game."
                } else {
                    "Restored content off."
                });
            }
            Climbing => {
                self.classic_climbing = !self.classic_climbing;
                self.apply_game_options();
            }
            Containers => {
                self.classic_containers = !self.classic_containers;
                self.apply_game_options();
            }
            Discord => flip(&mut self.discord),
            Language => {
                // (The scripts are loaded at the start: it's the next start's language.)
                let have = u8data::lang::available(&self.root);
                let now = Some(self.settings.language.clone())
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| u8data::lang::of(&self.root));
                let at = have.iter().position(|c| c.eq_ignore_ascii_case(&now)).unwrap_or(0) as i32;
                if let Some(c) = have.get(((at + d).rem_euclid(have.len().max(1) as i32)) as usize) {
                    self.settings.language = c.clone();
                    self.settings.save();
                    if have.len() < 2 {
                        self.notice("Only English is installed.");
                    }
                }
            }
        }
        self.keep_settings();
        self.dirty = true;
    }

    pub(super) fn menu_action(&mut self, a: menu::Action, el: &ActiveEventLoop) {
        use menu::Action;
        let close = |app: &mut Self| {
            if let Some(m) = &mut app.menu {
                m.close();
            }
        };
        match a {
            Action::Close => close(self),
            Action::Quit => el.exit(),
            Action::Roll(r) => self.start_roll(r),
            Action::Film(w) => _ = self.start_film(w, films::After::Menu),
            Action::Name(name) => self.game.set_avatar_name(&name),
            Action::Save { slot, desc } => {
                if self.save_to(slot, &desc) {
                    close(self);
                } else if let Some(m) = &mut self.menu {
                    m.open(menu::Page::Diary(menu::Diary::Write));
                }
            }
            Action::Load(slot) => {
                close(self);
                self.load(slot);
            }
            Action::Settings => self.open_settings(true),
        }
        self.keep_settings();
        self.dirty = true;
    }
}
