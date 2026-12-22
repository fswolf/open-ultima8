//! Drawing a frame: the world at its zoom, then over it (at the interface's size) the windows,
//! the carried thing, speech, pages, menus and the settings; and showing both on the GPU.
use super::*;
use u8render::upscale::Smooth;

/// The paperdoll's stats panel as the original draws it: names right-aligned to the dotted line
/// (x 123, a colon every 9 rows from y 19), green numbers right-aligned after it, and the stats
/// button in the box under them.
fn paperdoll_stats(
    canvas: &mut Canvas,
    art: &mut art::GumpArt,
    ss: u32,
    ui: &ui::ScriptUi,
    gd: &u8data::GameData,
    (st, load, armour, pressed): (u8engine::stats::Npc, u32, i32, bool),
    at: (i32, i32),
) {
    let rows = [
        ("STR", st.str as u32),
        ("INT", st.int as u32),
        ("DEX", st.dex as u32),
        ("ARMR", armour.max(0) as u32),
        ("HITS", st.hp.max(0) as u32),
        ("MANA", st.mana.max(0) as u32),
        ("WGHT", load),
    ];
    for (k, (name, value)) in rows.iter().enumerate() {
        let mid = at.1 + 23 + k as i32 * 9;
        let (name, value) =
            (ui.text(STAT_NAMES, name, &gd.palette), ui.text(STAT_VALUES, &value.to_string(), &gd.palette));
        text::draw_plain(canvas, ss, &name, at.0 + 122 - name.w as i32, mid - name.h as i32 / 2);
        // Names end at the window's dotted colons (x 122); numbers centred between them and the
        // panel's right edge (124–148).
        text::draw_plain(canvas, ss, &value, at.0 + 136 - value.w as i32 / 2, mid - value.h as i32 / 2);
    }
    gumps::Windows::draw_stats_button(canvas, art, pressed, at);
}

/// Where speech goes over something on the map (screen pixels, unzoomed): centred on where it
/// stands, 16 above the top of its box — ScummVM's ItemRelativeGump, not the sprite, so a
/// halberd's swing (or a speaker hidden behind a wall) doesn't push it aside.
/// Also where its feet are (screen y), for what goes below it, and how wide its box shows.
fn speech_anchor(world: &u8engine::world::World, id: ObjId) -> Option<((i32, i32), i32, i32)> {
    let e = world.entry(world.index(world.root(id))?); // (something carried: over its carrier)
    let (sx, sy) = u8render::project(e.it.x, e.it.y, e.z1);
    let b = e.bounds();
    let wide = (b.x1 - b.x0 + b.y1 - b.y0) / 4;
    Some(((sx, sy - 16), u8render::project(e.it.x, e.it.y, e.it.z).1, wide))
}

/// Where a carried thing's outline origin `at` (game pixels, to a fraction) falls on a canvas of
/// `ss` pixels a game pixel whose top-left is game pixel `o`: to the canvas's own pixel.
pub(crate) fn ghost_px((x, y): (f64, f64), o: (i32, i32), ss: u32) -> (i32, i32) {
    let s = ss as f64;
    (((x - o.0 as f64) * s).round() as i32, ((y - o.1 as f64) * s).round() as i32)
}

/// Where the world's frame goes under the screen (in its own pixels, at `fs` a game pixel and
/// `k` of them a screen pixel) for a view `o` game pixels into it: to the whole screen pixel,
/// since a view a fraction of one off blurs the frame's pixels between two, and as it moves
/// they pulse soft and sharp.
fn snap(o: f32, fs: f32, k: f32) -> f32 {
    (o * fs / k).round() * k
}

/// How much bigger xBRZ or MMPX makes things for a zoom (none below 1.5×; the GPU does the rest).
fn xbrz_factor(zoom: f32) -> u32 {
    (zoom.round() as u32).clamp(1, MAX_XBRZ)
}

impl App {
    /// The world frame's pixels per game pixel. The looks drawn from the sprites themselves
    /// (xBRZ, MMPX, or plain pixels) are made at the zoom, rounded, so people move by less than a
    /// game pixel — smooth when zoomed in; the GPU's filters work on the original pixels (1).
    /// Kept while the zoom eases (the sprites are remade once it settles).
    pub(super) fn world_ss(&self) -> u32 {
        match self.view.mode {
            Mode::XbrzSprites | Mode::MmpxSprites | Mode::Nearest if self.zooming => self.cache.scale,
            Mode::XbrzSprites | Mode::MmpxSprites | Mode::Nearest => xbrz_factor(self.view.zoom_to),
            _ => 1,
        }
    }

    /// Draw what's changed, and show the world and what's over it.
    pub(super) fn redraw(&mut self) {
        let (Some(win), Some(_)) = (self.window.clone(), &self.gpu) else { return };
        let sz = win.inner_size();
        if sz.width == 0 || sz.height == 0 {
            return; // minimised
        }
        self.update();
        if self.item_drag.is_some() {
            self.update_drag(); // (once a frame: the pointer moved, or the Avatar brought things into reach)
        }
        if self.dirty {
            let t0 = Instant::now();
            self.draw_frame();
            self.dirty = false;
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            self.frame_ms = if self.frame_ms == 0.0 { ms } else { self.frame_ms * 0.9 + ms * 0.1 };
            self.update_title(&win);
        }
        self.present();
    }

    /// Is anything over the world? (Nothing, the usual while walking about: no overlay to draw
    /// or send.)
    fn overlay_used(&self) -> bool {
        !self.windows.items().is_empty()
            || self.windows.gauge.is_some()
            || self.item_drag.is_some()
            || self.ui.as_ref().is_some_and(|u| !u.is_empty())
            || self.roll.is_some()
            || self.pad_cursor.is_some()
            || self.touch_buttons_up()
            || self.menu_open()
    }

    /// The world frame's and the overlay's pixels per game pixel, the sprite caches made to
    /// match. (Pages to read and the settings are drawn at the window's resolution, so their
    /// type is crisp.)
    pub(super) fn set_scales(&mut self) -> (u32, u32) {
        let smooth = self.view.mode.sprites();
        let world_ss = self.world_ss();
        let world_smooth = if world_ss > 1 { smooth } else { Smooth::None };
        let reading = self.ui.as_ref().is_some_and(|u| u.reading()) || self.panel.is_some();
        // (Speech in the readable type is set at the screen's resolution too.)
        let typed = self.ui.as_ref().is_some_and(|u| u.typed());
        // (And while something's carried: its outline glides with the pointer, finer than a
        // game pixel.)
        let carrying = self.item_drag.is_some();
        let ui_ss = if smooth != Smooth::None || reading || typed || carrying { self.view.scale } else { 1 };
        let up = |smooth: Smooth| -> u8render::Upscaler { Box::new(smooth.up()) };
        if (self.cache.scale, self.world_smooth) != (world_ss, world_smooth) {
            self.cache.set_scale(world_ss, up(world_smooth));
            self.world_smooth = world_smooth;
        }
        // (Things in windows as smooth as the windows' art: only with smoothed sprites.)
        let ui_smooth = if ui_ss > 1 { smooth } else { Smooth::None };
        if (self.ui_cache.scale, self.ui_smooth) != (ui_ss, ui_smooth) {
            self.ui_cache.set_scale(ui_ss, up(ui_smooth));
            self.ui_smooth = ui_smooth;
        }
        (world_ss, ui_ss)
    }

    /// Draw the world and the overlay and hand them to the GPU.
    fn draw_frame(&mut self) {
        let (world_ss, ui_ss) = self.set_scales();
        let (ww, wh) = self.world_size();
        let (bw, bh) = (ww * world_ss, wh * world_ss);
        self.buf.resize((bw * bh * 4) as usize, 0);
        let cam = self.view_origin();
        let mut canvas = Canvas::new(&mut self.buf, bw, bh);
        let opts = u8render::DrawOpts { lights: self.view.lighting, ..self.view.opts };
        self.painter.draw(&self.game.data, &mut self.game.world, &mut self.cache, cam, &mut canvas, opts);
        crate::cheats::draw_outlines(&self.cheat, &self.game.world, &mut canvas, cam, world_ss);
        // Where the carried thing would go: its outline (drawn see-through, as the original
        // draws its copy flagged unseen: DLITEM.C).
        if let (Some(controls::Ghost::Map(at)), Some(it)) =
            (self.drag_ghost, self.item_drag.and_then(|id| self.game.world.get(id)))
        {
            let gd = &self.game.data;
            if let Some(sp) =
                self.cache.get(gd, it.shape, it.frame, it.flags & u8engine::world::item_flag::FLIPPED != 0)
            {
                let (px, py) = ghost_px(at, cam, world_ss);
                canvas.recolour(&sp, px - sp.xoff, py - sp.yoff, |c| gd.xform.unseen(&gd.palette, c));
            }
        }
        // Over it, at the interface's size (in a buffer of its own while the rest of `self` draws).
        let used = self.overlay_used();
        let (vw, vh) = self.view_size();
        let (ow, oh) = if used { (vw * ui_ss, vh * ui_ss) } else { (1, 1) };
        let mut px = std::mem::take(&mut self.overlay);
        px.resize((ow * oh * 4) as usize, 0);
        let mut canvas = Canvas::new(&mut px, ow, oh);
        canvas.clear();
        if used {
            self.draw_overlay(&mut canvas, ui_ss, (vw, vh));
        }
        self.overlay = px;
        let gpu = self.gpu.as_mut().unwrap();
        gpu.upload(gpu::Layer::World, &self.buf, bw, bh);
        gpu.upload_ids(&self.painter.ids);
        if used {
            gpu.upload(gpu::Layer::Overlay, &self.overlay, ow, oh);
        }
        (self.frame_ss, self.overlay_ss, self.overlay_shown) = (world_ss, ui_ss, used);
    }

    /// Everything over the world, bottom to top: windows, the carried thing, speech and pages,
    /// the credits, a film, the slider, the book, the touch buttons, the settings, the pad's
    /// pointer.
    fn draw_overlay(&mut self, canvas: &mut Canvas, ui_ss: u32, (vw, vh): (u32, u32)) {
        let (mouse, buttons_up) = (self.mouse_game(), self.touch_buttons_up());
        self.draw_windows(canvas, ui_ss);
        if let (Some(controls::Ghost::Window(at)), Some(it)) =
            (self.drag_ghost, self.item_drag.and_then(|id| self.game.world.get(id)))
        {
            // Where the carried thing would go in a window: its outline there.
            let (gd, flip) = (&self.game.data, it.flags & u8engine::world::item_flag::FLIPPED != 0);
            if let Some(sp) = self.ui_cache.get(gd, it.shape, it.frame, flip) {
                let (x, y) = ghost_px(at, (0, 0), ui_ss);
                canvas.recolour(&sp, x - sp.xoff, y - sp.yoff, |c| gd.xform.unseen(&gd.palette, c));
            }
        }
        self.draw_speech(canvas, ui_ss, (vw, vh));
        if let Some((r, _)) = &self.roll {
            r.draw(canvas, ui_ss, (vw, vh));
        }
        if let Some(f) = &self.film {
            f.draw(canvas, ui_ss, (vw, vh));
        }
        if let (Some(sl), Some(art)) = (self.slider.as_mut(), self.art.as_mut()) {
            sl.draw(canvas, art, self.menu.as_ref().map(|m| m.fonts()), ui_ss, (vw, vh));
        }
        if let (Some(m), Some(art)) = (self.menu.as_mut().filter(|m| m.is_open()), self.art.as_mut()) {
            let name = self.game.data.avatar_name.as_deref().unwrap_or("");
            if m.avatar != name {
                m.avatar = name.to_string();
            }
            m.draw(canvas, art, (vw, vh));
            if let Some(ui) = &mut self.ui {
                ui.draw_notices(canvas, ui_ss, vw); // "Not now." etc. stay readable over the book
            }
        }
        // The touch screen's buttons, down the right edge.
        if let (true, Some(ui)) = (buttons_up, &self.ui) {
            for (r, (_, name)) in touch::button_rects((vw, vh)).iter().zip(touch::BUTTONS) {
                text::shade(canvas, ui_ss, *r);
                let img = ui.text(0, name, &self.game.data.palette);
                let (x, y) = (r[0] + (r[2] - img.w as i32) / 2, r[1] + (r[3] - img.h as i32) / 2);
                text::draw_plain(canvas, ui_ss, &img, x, y);
            }
        }
        if let Some(p) = &mut self.panel {
            p.draw(canvas, ui_ss, (vw, vh));
            if let Some(ui) = &mut self.ui {
                ui.draw_notices(canvas, ui_ss, vw); // ("Cheats on" and the like)
            }
        }
        // The pad's pointer, over everything (the system's cursor is hidden meanwhile).
        if let Some(sp) = self.pad_cursor.and_then(|f| self.cursors.as_ref()?.sprite(f, ui_ss)) {
            canvas.blit(&sp, mouse.0 * ui_ss as i32 - sp.xoff, mouse.1 * ui_ss as i32 - sp.yoff);
        }
    }

    /// The item windows (the paperdoll's stats with it) and the health and mana gauge.
    fn draw_windows(&mut self, canvas: &mut Canvas, ui_ss: u32) {
        if let Some(art) = &mut self.art {
            art.set_style(ui_ss, self.view.mode.sprites());
            let (game, gd, ui, stats_pressed) = (&self.game, &self.game.data, &self.ui, self.stats_pressed);
            // The paperdoll's stats panel goes with its window (under any window above it).
            // (A changeling as the Avatar opens its own paperdoll, as in the original: its numbers,
            // its kind's armour, what it carries.)
            let weighs = |id: ObjId| match id {
                AVATAR => game.load().0,
                _ => game
                    .world
                    .contents(id)
                    .iter()
                    .map(|&t| u8engine::equip::weight(gd, &game.world, t))
                    .sum::<u32>()
                    .div_ceil(10),
            };
            let armour = |id: ObjId| match id {
                AVATAR => game.armour_class(),
                _ => game.world.get(id).and_then(|it| u8engine::monsters::get(it.shape)).map_or(0, |m| m.armour as i32),
            };
            let stats = |canvas: &mut Canvas, art: &mut art::GumpArt, item: ObjId, gump: u32, at: (i32, i32)| {
                let st = game.stats.get(item);
                if let (Some(st), Some(ui), gumps::PAPERDOLL) = (st, ui, gump) {
                    // (Weighing walks everything carried: only when the paperdoll is open.)
                    paperdoll_stats(canvas, art, ui_ss, ui, gd, (st, weighs(item), armour(item), stats_pressed), at);
                }
            };
            self.windows.draw(canvas, art, gd, &self.game.world, &mut self.ui_cache, stats);
            if let Some(st) = self.game.stats.get(AVATAR) {
                let bars = [(st.hp, st.max_hp()), (st.mana, st.max_mana())];
                self.windows.draw_gauge(canvas, art, gd, ui_ss, bars);
            }
        }
    }

    /// Speech over whoever speaks, replies, and pages to read.
    fn draw_speech(&mut self, canvas: &mut Canvas, ui_ss: u32, (vw, vh): (u32, u32)) {
        // Where things on the map are on the overlay.
        let ((ox, oy), _) = self.world_view();
        let k = self.view.zoom / self.view.scale as f32;
        if let Some(ui) = &mut self.ui {
            let (world, windows, art, gd) = (&self.game.world, &self.windows, &self.art, &self.game.data);
            // Speech goes over the thing speaking: on the map, or in an open window.
            // (ScummVM's ItemRelativeGump.)
            let rect_of = |id| {
                let middle = Some([vw as i32 / 2, vh as i32 - 8, 0, 0]);
                if id == ui::GUARDIAN {
                    return middle; // (whatever ours numbers 666 on the map: see `ui::GUARDIAN`)
                }
                // In an open window: over it there (on the overlay).
                if world.container(id).is_some() {
                    if let Some(r) = art.as_ref().and_then(|a| windows.item_rect(gd, a, world, id)) {
                        return Some([r[0], r[1] - 2, r[2], r[3] + 2]); // (2 clear of it)
                    }
                }
                // Else over what it's in, on the map (a bag on someone's back: over them).
                let id = world.root(id);
                if world.get(id).is_none() || world.is_void(id) {
                    // Nobody to stand over (the Guardian): low in the middle, its bottom 8 up.
                    return middle;
                }
                if !world.same_floor(AVATAR, id) {
                    return None; // (nor seen from another storey)
                }
                // (Over the head, down to the feet.)
                let ((sx, sy), feet, wide) = speech_anchor(world, id)?;
                let (x, y) = ((sx as f32 - ox) * k, (sy as f32 - oy) * k);
                let (down, w) = (((feet - sy) as f32 * k).round() as i32, (wide as f32 * k).round().max(1.0) as i32);
                Some([x.round() as i32 - w / 2, y.round() as i32, w, down])
            };
            ui.draw(canvas, ui_ss, (vw, vh), rect_of);
            ui.draw_reading(canvas, self.art.as_mut(), ui_ss, (vw, vh));
        }
    }

    /// Show the world (placed to the screen pixel, in its look) and the overlay.
    fn present(&mut self) {
        let (s, zoom) = (self.view.scale, self.view.zoom);
        // The world's frame starts at whole game pixels; the view, at a fraction of one.
        let ((x, y), _) = self.world_view();
        let (tx, ty) = self.view_origin();
        let (fs, k) = (self.frame_ss as f32, self.frame_ss as f32 / zoom);
        let snap = |o: f32| snap(o, fs, k);
        let world = gpu::Place {
            k,
            off: (snap(x - tx as f32), snap(y - ty as f32)),
            filter: match self.view.mode {
                Mode::Smooth => gpu::Filter::Plain,
                Mode::Xbr => gpu::Filter::Xbr,
                Mode::ScaleFx => gpu::Filter::ScaleFx,
                Mode::Crt => gpu::Filter::Crt,
                Mode::Nearest | Mode::XbrzSprites | Mode::MmpxSprites => gpu::Filter::Sharp,
            },
        };
        // (Windows and text stay crisp whatever the world's look.)
        // (At the scale it was last drawn at: the window's while a book is open, so its type is crisp.)
        let overlay = gpu::Place { k: self.overlay_ss as f32 / s as f32, off: (0.0, 0.0), filter: gpu::Filter::Sharp };
        let (ambient, lights) = self.lighting();
        let view = self.painter_view();
        self.gpu.as_mut().unwrap().present(
            [Some(world), self.overlay_shown.then_some(overlay)],
            self.view.gamma,
            self.view.colour_fix,
            self.game.scripts.as_ref().map_or(u8engine::fade::Fade::default().rows(), |s| s.vm.fade.rows()),
            self.game.scripts.as_ref().map_or(0, |s| s.vm.inverter.state),
            gpu::Lit { ambient, lights: &lights, boxes: &self.painter.boxes, view },
        );
    }

    /// Where the last world frame was drawn from: its top left (game-screen pixels) and its
    /// canvas pixels to a game pixel (see [`gpu::Lit`]).
    fn painter_view(&self) -> ((f32, f32), f32) {
        let ((x, y), s) = self.painter.view;
        ((x as f32, y as f32), s as f32)
    }

    /// Enhanced lighting now: how bright the world is away from lights, and its lights (see
    /// [`gpu::Lit`]). Off: as drawn.
    fn lighting(&self) -> (f32, Vec<[f32; 12]>) {
        if !self.view.lighting {
            return (1.0, vec![]);
        }
        let under = UNDERGROUND.contains(&self.game.world.map());
        let (ambient, glow) = lighting_at(self.game.minutes() % (24 * 60), self.view.light, under);
        if glow <= 0.0 {
            return (ambient, vec![]); // (by day: nothing to paint)
        }
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let t = START.get_or_init(Instant::now).elapsed().as_secs_f32();
        let lights = (self.painter.lights.iter())
            .map(|l| {
                // Flames flicker, each in its own time.
                let p = t * 7.0 + l.id as f32 * 1.7;
                let k = glow * if l.flame { 0.9 + 0.06 * p.sin() + 0.04 * (p * 2.3).sin() } else { 1.0 };
                let [nx, ny, d] = l.wall.unwrap_or([0.0, 0.0, -1e9]);
                [l.at[0], l.at[1], l.at[2], l.reach, l.rgb[0] * k, l.rgb[1] * k, l.rgb[2] * k, 0.0, nx, ny, d, 0.0]
            })
            .collect();
        (ambient, lights)
    }
}

/// Maps under the ground (caves, catacombs, tombs, the lava caves): night at every hour. Not the
/// island of the sorcerers (12, where it rains) nor maps that are partly in the open (8).
const UNDERGROUND: [u16; 16] = [14, 15, 16, 24, 25, 26, 28, 31, 33, 44, 47, 49, 50, 51, 54, 57];

/// Enhanced lighting at `minute` of the day and `strength` (0–1), `under` the ground or not:
/// how bright the world is away
/// from lights (night, at full strength, about a third as bright; dusk and dawn between) and
/// how strongly lights add to it (not by day: it's bright already; growing at dusk). Lava and
/// flames keep their daytime look, so they stand out only as the rest darkens.
fn lighting_at(minute: u32, strength: f32, under: bool) -> (f32, f32) {
    let h = minute as f32 / 60.0;
    let night = match h {
        _ if under => 1.0,
        h if !(4.0..22.0).contains(&h) => 1.0,
        h if h < 7.0 => (7.0 - h) / 3.0,
        h if h >= 18.0 => (h - 18.0) / 4.0,
        _ => 0.0,
    };
    (1.0 - 0.65 * strength * night, 1.2 * strength * night)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Day as drawn; night darkest; dusk and dawn between; off at no strength; lights glow only
    /// as night falls, by the strength.
    #[test]
    fn night_falls_and_lights_glow() {
        let at = |h: u32| lighting_at(h * 60, 1.0, false);
        assert_eq!(at(12).0, 1.0, "noon as drawn");
        assert!((at(0).0 - 0.35).abs() < 1e-6, "midnight");
        assert!(at(20).0 < 1.0 && at(20).0 > at(23).0 && at(5).0 > at(2).0 && at(5).0 < 1.0, "dusk, dawn");
        assert_eq!(lighting_at(0, 0.0, false), (1.0, 0.0), "no strength: no change");
        assert_eq!(lighting_at(12 * 60, 1.0, true), at(0), "under the ground it's always night");
        assert_eq!(at(12).1, 0.0, "no glow by day");
        assert!(
            at(20).1 > 0.0 && at(0).1 > at(20).1 && lighting_at(0, 0.5, false).1 < at(0).1,
            "by night and strength"
        );
    }

    /// The world lands on whole screen pixels at any zoom (so its pixels stay crisp as it
    /// glides), never more than half a screen pixel from where the view is.
    #[test]
    fn the_world_lands_on_whole_screen_pixels() {
        for (fs, zoom) in [(2.0, 2.0), (3.0, 2.5), (1.0, 3.0), (4.0, 4.0)] {
            let k = fs / zoom;
            for o in [0.0, 0.1, 0.37, 0.5, 0.9] {
                let screen = snap(o, fs, k) / k;
                assert_eq!(screen, screen.round(), "zoom {zoom}: {o}");
                assert!((screen - o * zoom).abs() <= 0.5, "zoom {zoom}: {o}");
            }
        }
    }

    /// The gauge comes up twice its old size in the bottom-left corner, answers clicks over all
    /// of it, and fills its bars from the bottom; the paperdoll's numbers sit centred between
    /// the dotted colons and the panel's edge. With `U8_SHOTS` set, written there as PPM.
    #[test]
    #[ignore]
    fn gauge_is_bigger_and_stats_are_centred() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
        let root = std::path::PathBuf::from(&dir);
        let mut art = art::GumpArt::load(&root, &gd.palette).unwrap();
        let read = |p: &str| std::fs::read(u8data::find_file(&root, p).unwrap()).unwrap();
        let ui = ui::ScriptUi::new(u8data::font::Fonts::parse(
            &u8data::flex::Flex::parse(read("STATIC/U8FONTS.FLX")).unwrap(),
        ));
        let world = u8engine::world::World::build(&gd, 0);
        let (vw, vh) = (320u32, 200u32);
        let mut w = gumps::Windows::default();
        w.show_gauge(&art, (vw, vh));
        let (gx, gy) = w.gauge.unwrap();
        let (sw, sh) = art.size(gumps::GAUGE);
        assert_eq!((gx, gy + sh * gumps::GAUGE_SCALE), (5, vh as i32 - 5), "bottom-left, at its new size");
        let (cx, cy) = (gx + sw * gumps::GAUGE_SCALE - 4, gy + sh * gumps::GAUGE_SCALE - 4);
        assert!(matches!(w.hit(&gd, &art, &world, cx, cy), Some(gumps::Hit::Gauge)), "its far corner is part of it");
        let mut px = vec![0u8; (vw * vh * 4) as usize];
        let mut canvas = Canvas::new(&mut px, vw, vh);
        art.set_style(1, Smooth::None);
        w.draw_gauge(&mut canvas, &mut art, &gd, 1, [(15, 30), (30, 30)]);
        // Ryan: without the art's black outline — its outermost pixels aren't drawn.
        let k = gumps::GAUGE_SCALE;
        let edge = [(gx, gy), (gx + sw * k - 1, gy), (gx + 4 * k, gy + sh * k - 1), (gx, gy + 6 * k)];
        assert!(edge.iter().all(|&(x, y)| canvas.px[((y as u32 * vw + x as u32) * 4 + 3) as usize] == 0));
        assert!(canvas.px[(((gy + k) as u32 * vw + (gx + 2 * k) as u32) * 4 + 3) as usize] == 255, "the rest is");
        let st = u8engine::stats::Npc { str: 15, int: 15, dex: 15, hp: 30, mana: 30, ..Default::default() };
        art.draw(&mut canvas, gumps::PAPERDOLL, 0, 100, 10);
        paperdoll_stats(&mut canvas, &mut art, 1, &ui, &gd, (st, 35, 7, false), (100, 10));
        // Values: centred about x 136 in the window.
        let ink = |x0: i32, x1: i32, y0: i32, y1: i32| {
            let cols: Vec<i32> = (x0..x1)
                .filter(|&x| (y0..y1).any(|y| px_at(&px, vw, x, y)[1] as i32 > px_at(&px, vw, x, y)[0] as i32 + 60))
                .collect();
            (cols.first().copied(), cols.last().copied())
        };
        let (l, r) = ink(100 + 124, 100 + 150, 10 + 18, 10 + 28); // STR's "15", in green
        let (l, r) = (l.unwrap() - 100, r.unwrap() - 100);
        assert!(((l + r) / 2 - 136).abs() <= 1, "15 spans {l}..{r}");
        if let Ok(out) = std::env::var("U8_SHOTS") {
            let mut ppm = format!("P6 {vw} {vh} 255\n").into_bytes();
            px.chunks(4).for_each(|p| ppm.extend(&p[..3]));
            std::fs::write(format!("{out}/gauge_stats.ppm"), ppm).unwrap();
        }
    }

    /// Speech sits over where someone stands, the same whichever frame they're on (a guard's
    /// halberd swinging wide doesn't push it aside): 16 above their head, centred on their feet.
    #[test]
    #[ignore]
    fn speech_sits_over_the_speaker_whatever_the_frame() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
        let mut world = u8engine::world::World::build(&gd, 40);
        let guard = world.objects().find(|&id| world.get(id).is_some_and(|it| it.shape == 574)).expect("a guard");
        let it = world.get(guard).unwrap();
        let at = speech_anchor(&world, guard).unwrap();
        assert_eq!(at.0 .0, it.x / 4 - it.y / 4, "centred on where it stands");
        assert!(at.2 > 0, "as wide as it shows");
        let e = world.entry(world.index(guard).unwrap());
        assert_eq!(at.0 .1, it.x / 8 + it.y / 8 - e.z1 - 16, "16 above its head");
        assert_eq!(at.1, it.x / 8 + it.y / 8 - it.z, "and its feet");
        for f in 0..gd.shapes.get(574).len() as u32 {
            world.set(&gd, guard, u8data::map::Item { frame: f, ..it });
            assert_eq!(speech_anchor(&world, guard), Some(at), "frame {f}");
        }
    }

    /// Something in a closed container speaks from over the container on the map (in a bag on
    /// someone's back: over them).
    #[test]
    #[ignore]
    fn things_inside_speak_from_their_container() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
        let g = u8engine::Game::new(gd, None, Some(40)).unwrap();
        let world = &g.world;
        let held = (1..u16::MAX).find(|&id| world.container(id).is_some()).expect("something in a chest");
        let carrier = world.root(held);
        assert_ne!(carrier, held);
        assert!(speech_anchor(world, held).is_some());
        assert_eq!(speech_anchor(world, held), speech_anchor(world, carrier));
    }

    fn px_at(px: &[u8], w: u32, x: i32, y: i32) -> [u8; 4] {
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }
}
