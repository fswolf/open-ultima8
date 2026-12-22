//! The mouse, as the original uses it: where the pointer aims, clicks that look and use, both
//! buttons to jump, dragging things between windows and the map, and the target cursor.
use super::*;
use crate::slider::{Answer, Dest, Slider};
use u8engine::{DropKind, Place};

/// Where the carried thing would go, shown as its outline (the original moves a see-through
/// copy of it there as the mouse moves: WORLD.C preDragItem, dragItem): its origin on the map's
/// screen, or in the view's windows, held where it was grabbed. In game pixels to a fraction,
/// so it glides with the pointer (ours: DOS's pointer is on the game's own pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ghost {
    Map((f64, f64)),
    Window((f64, f64)),
}

/// To whole game pixels (where a thing lands).
fn whole((x, y): (f64, f64)) -> (i32, i32) {
    (x.floor() as i32, y.floor() as i32)
}

impl App {
    /// Where the pointer aims from the Avatar, while the player controls it.
    pub(super) fn pointer(&self) -> Option<(usize, mouse::Reach)> {
        if !self.controlling() || self.menu_open() {
            return None;
        }
        // From a fixed point of the view (U8POINT.C), not his feet: the view keeps a pace of its
        // own, so his place on it swings a little. (A finger: from his feet, as before.)
        let a = self.game.world.get(AVATAR)?;
        let ((_, (w, h)), z) = (self.world_view(), self.view.zoom as f64);
        if self.owner == crate::Owner::Touch {
            let (fx, fy) = u8render::project(a.x, a.y, a.z + mouse::FEET_UP);
            let (mx, my) = self.mouse_world();
            return Some(mouse::touch_aim(mx - fx, my - fy, (w as u32, h as u32)));
        }
        let (x, y) = ((self.mouse.0 / z).floor() as i32, (self.mouse.1 / z).floor() as i32);
        Some(mouse::aim((x, y), (w as i32, h as i32)))
    }

    /// The point on the thing under the pointer (where a jump would leap to); on its side, not
    /// its top, or over nothing at all, it's on nothing (ANIM.C jumpAvatar: no leap, a shrug).
    pub(super) fn aim_point(&mut self) -> u8engine::avatar::Aim {
        let ((wx, wy), opts) = (self.mouse_world(), self.view.opts);
        let on = self.painter.target(&self.game.data, &mut self.game.world, wx, wy, opts);
        match on.and_then(|on| Some((on, self.game.world.point_on(on, wx, wy)?))) {
            Some((on, (at, top))) => u8engine::avatar::Aim { at, on: if top { on } else { 0 } },
            None => u8engine::avatar::Aim { at: (2 * wx + 4 * wy, 4 * wy - 2 * wx, 0), on: 0 },
        }
    }

    /// Movement: (facing, run, careful) from the pad's sticks or D-pad, else from the pointer's
    /// arrow while the right button (or the pad's RT) walks.
    pub(super) fn steering(&mut self) -> Option<pad::Walk> {
        let now = Instant::now();
        let tap = self.step_until.is_some_and(|t| now < t);
        if !tap {
            self.step_until = None;
        }
        // (A right press waits a moment first: the left may follow, a jump; in combat a double
        // click's time, a kick.)
        let waiting = self.right_wait.is_some_and(|t| now < t);
        let aim = self.pointer().map(|(s, r)| (mouse::facing(s), r == mouse::Reach::Long, r == mouse::Reach::Short));
        let held = self.right && !self.right_jumped;
        pad::steer(self.pad.walk(), aim, !waiting && (held || tap) || self.touch.walking())
    }

    /// Single click: look at the item under the mouse; double click: use it (doors, talking…).
    /// With the Avatar held still by a script, nothing is looked at or used, in the world or in
    /// a window (WORLD.C, CONTGUMP.C): a click only moves speech on (Beren's sentence can't be
    /// talked or recalled out of).
    pub(super) fn click(&mut self) {
        let ((gx, gy), (wx, wy), opts) = (self.mouse_game(), self.mouse_world(), self.view.opts);
        let stasis = self.game.in_stasis();
        let (Some(ui), Some(scripts)) = (&mut self.ui, &mut self.game.scripts) else { return };
        if ui.click(gx, gy, &mut scripts.vm) {
            self.dirty = true;
            return;
        }
        let in_window = self.art.as_ref().and_then(|a| self.windows.hit(&self.game.data, a, &self.game.world, gx, gy));
        let picked = match in_window {
            Some(gumps::Hit::Item(id)) if !stasis => Some(id),
            Some(gumps::Hit::Window(_) | gumps::Hit::Gauge) => return,
            _ if stasis => None,
            _ => self.painter.target(&self.game.data, &mut self.game.world, wx, wy, opts),
        };
        let Some(id) = picked else {
            let skipped = ui.skip_barks(&mut scripts.vm);
            self.dirty |= !skipped.is_empty();
            #[cfg(feature = "audio")]
            if let Some(a) = &mut self.audio {
                skipped.into_iter().for_each(|(item, s)| a.skip_speech(item, s));
            }
            return;
        };
        let now = Instant::now();
        let double = self.last_click.is_some_and(|(i, t)| i == id && now - t < DOUBLE_CLICK);
        // A single click during speech just skips it (but still counts towards a double click).
        let _skipped = ui.skip_barks(&mut scripts.vm);
        if !_skipped.is_empty() && !double {
            #[cfg(feature = "audio")]
            if let Some(a) = &mut self.audio {
                _skipped.into_iter().for_each(|(item, s)| a.skip_speech(item, s));
            }
            self.last_click = Some((id, now));
            self.dirty = true;
            return;
        }
        if double {
            self.use_thing(id);
        } else {
            self.pending_look = Some((id, now + DOUBLE_CLICK));
        }
        self.last_click = if double { None } else { Some((id, now)) };
        self.dirty = true;
    }

    /// Use `id` (a double click, the pad's X): open, talk, search a body; out of reach, the red
    /// cross for a moment.
    pub(super) fn use_thing(&mut self, id: ObjId) {
        self.pending_look = None;
        if self.game.in_stasis() {
            return; // held still by a script: nothing used (WORLD.C, CONTGUMP.C)
        }
        if self.game.can_use(id) {
            self.game.use_item(id);
        } else {
            self.cross_until = Some(Instant::now() + CROSS_FLASH);
        }
        self.dirty = true;
    }

    pub(super) fn left_button(&mut self, down: bool) {
        self.left = down;
        if !down {
            // (Let go once the block began: it ends. A click let go sooner still blocks, briefly.)
            let now = Instant::now();
            self.win_drag = None;
            self.guard = self.guard.filter(|&t| now < t);
            self.dirty |= std::mem::take(&mut self.stats_pressed);
        }
        if down && self.targeting.is_some() {
            self.left_jumped = true; // (the release isn't a click)
            self.pick_target();
            return;
        }
        if down && self.cheat.pick.is_some() {
            self.end_pick();
            self.left_jumped = true;
            return;
        }
        if down && self.window_press() {
            return;
        }
        if down {
            if self.right && self.controlling() {
                self.both_buttons(false);
            } else if self.controlling() && self.game.in_combat() && !self.over_window() && !self.for_words() {
                // In combat stance (WORLD.C): a press blocks while held, a double click swings.
                // The block waits out a double click's time (CMSELECT.C: the original holds a
                // press back until it knows it isn't the first of a double click), so a swing
                // isn't a block first.
                let now = Instant::now();
                let double = self.last_left.is_some_and(|t| now - t < DOUBLE_CLICK);
                (self.attack, self.guard) = (double, (!double).then_some(now + DOUBLE_CLICK));
                self.last_left = (!double).then_some(now);
                if !double && self.away().is_some() {
                    // (Away from where he faces: a turn that way, not a block. On the press,
                    // not a frame later, so a quick click turns him too.)
                    (self.face, self.guard) = (self.away(), None);
                }
                self.left_jumped = true; // (and isn't a click)
            } else {
                self.press = Some(self.mouse);
                self.press_item = self.item_under_mouse().filter(|_| !self.game.in_stasis());
                self.grab = self.press_item.and_then(|id| self.grab_at(id)).unwrap_or_default();
                (self.dragging, self.refused) = (false, false);
            }
            return;
        }
        if let Some(id) = self.item_drag.take() {
            self.drop_item(id);
            self.update_drag();
        } else if !std::mem::take(&mut self.left_jumped) && self.press.is_some() && !self.dragging {
            self.click();
        }
        self.left_jumped = false;
        (self.press, self.press_item, self.dragging) = (None, None, false);
    }

    /// A press for what's said: a question or a page is open (it has the mouse), or the pointer
    /// is on speech (a window of its own in the original: a click on it moves it on, in combat
    /// too, rather than reaching the world).
    fn for_words(&self) -> bool {
        let (gx, gy) = self.mouse_game();
        self.ui_blocking() || self.ui.as_ref().is_some_and(|u| u.on_speech(gx, gy))
    }

    /// What's under the pointer: in a window, else on the map.
    pub(super) fn thing_under_mouse(&mut self) -> Option<ObjId> {
        let ((gx, gy), (wx, wy), opts) = (self.mouse_game(), self.mouse_world(), self.view.opts);
        let art = self.art.as_ref()?;
        match self.windows.hit(&self.game.data, art, &self.game.world, gx, gy) {
            Some(gumps::Hit::Item(id)) => Some(id),
            Some(gumps::Hit::Window(_) | gumps::Hit::Gauge) => None,
            None => self.painter.target(&self.game.data, &mut self.game.world, wx, wy, opts),
        }
    }

    /// In combat, the way the pointer is when he doesn't face it (not close by him, not the pad
    /// aiming the way he faces, not while blocking): what a press there turns him to.
    pub(super) fn away(&self) -> Option<usize> {
        let d = self.pointer().filter(|p| p.1 != mouse::Reach::Short).map(|p| mouse::facing(p.0))?;
        let a = self.game.avatar.as_ref()?;
        (self.pad_aim != Some(pad::Aim::Facing) && a.dir != d && !a.blocking()).then_some(d)
    }

    /// Is world-screen point `p` on the original's 320x200 screen, centred on the Avatar? Its
    /// targeting pointer could reach no further (TARGGUMP.C: a click anywhere on that screen),
    /// so neither can ours, however far the camera's moved or zoomed out.
    pub(super) fn in_dos_view(&self, (x, y): (i32, i32)) -> bool {
        let Some(a) = self.game.world.get(AVATAR) else { return false };
        let (ax, ay) = u8render::project(a.x, a.y, a.z);
        (ax - 160..ax + 160).contains(&x) && (ay - 100..ay + 100).contains(&y)
    }

    /// A pick with the targeting pointer: what's under it, if it's in reach (see
    /// [`in_dos_view`](Self::in_dos_view)); else nothing happens and the pointer stays.
    pub(super) fn pick_target(&mut self) {
        if self.over_window() || self.in_dos_view(self.mouse_world()) {
            let id = self.thing_under_mouse();
            self.end_targeting(id.unwrap_or(0));
        }
    }

    /// The player picked `id` with the targeting cursor (0: declined).
    pub(super) fn end_targeting(&mut self, id: ObjId) {
        if let (Some(pid), Some(s)) = (self.targeting.take(), &mut self.game.scripts) {
            s.vm.finish(pid, id as u32);
        }
        self.dirty = true;
    }

    /// Is the pointer over an open window (so a click there is about the window, not the map)?
    pub(super) fn over_window(&self) -> bool {
        let (gx, gy) = self.mouse_game();
        self.art.as_ref().is_some_and(|art| self.windows.hit(&self.game.data, art, &self.game.world, gx, gy).is_some())
    }

    /// The item a left press would pick up: one in an open window, or on the map while the
    /// player controls the Avatar (not someone alive but with the Hackmover; a body, yes: WORLD.C
    /// preDragItem).
    pub(super) fn item_under_mouse(&mut self) -> Option<ObjId> {
        let (gx, gy) = self.mouse_game();
        let art = self.art.as_ref()?;
        if let Some(gumps::Hit::Item(id)) = self.windows.hit(&self.game.data, art, &self.game.world, gx, gy) {
            return Some(id);
        }
        if !self.controlling() {
            return None;
        }
        let ((wx, wy), opts) = (self.mouse_world(), self.view.opts);
        let id = self.painter.target(&self.game.data, &mut self.game.world, wx, wy, opts)?;
        let e = self.game.world.entry(self.game.world.index(id)?);
        let dead = self.game.stats.get(id).is_some_and(|s| s.dead);
        // (The Hackmover picks up anyone: WORLD.C preDragItem.)
        (!e.traits.actor || dead || self.game.hackmover && id != AVATAR).then_some(id)
    }

    /// Where on `id` the pointer is: the pointer less its drawn origin (game pixels, in a window
    /// or on the map). It's carried held there (WORLD.C prePreDragItem).
    fn grab_at(&self, id: ObjId) -> Option<(f64, f64)> {
        let (art, w) = (self.art.as_ref()?, &self.game.world);
        let (p, (x, y)) = match self.windows.item_at(&self.game.data, art, w, id) {
            Some(o) => (self.mouse_game_f(), o),
            None => (self.mouse_world_f(), w.get(id).map(|it| u8render::project(it.x, it.y, it.z))?),
        };
        Some((p.0 - x as f64, p.1 - y as f64))
    }

    /// The carried thing's origin with the pointer at `p` (game pixels, either kind).
    fn held_at(&self, p: (f64, f64)) -> (f64, f64) {
        (p.0 - self.grab.0, p.1 - self.grab.1)
    }

    /// Put down the item carried by the mouse: into the window (or the bag in a window) under it,
    /// else on whatever's under it on the map.
    pub(super) fn drop_item(&mut self, id: ObjId) {
        self.dirty = true;
        let dest = match self.pile_under_mouse(id) {
            // Onto a pile it goes with (coins on coins): one pile.
            Some(pile) => Dest::Pile(pile),
            None => {
                let (gx, gy) = self.mouse_game();
                let (at, on_map) =
                    (whole(self.held_at(self.mouse_game_f())), whole(self.held_at(self.mouse_world_f())));
                let Some(art) = &self.art else { return };
                let (gd, world) = (&self.game.data, &self.game.world);
                let wearable = world.get(id).is_some_and(|it| u8engine::equip::Slot::of(gd, it.shape).is_some());
                match self.windows.drop_target(gd, art, world, (gx, gy), at, id) {
                    Some(gumps::Drop::Into(container, at)) => Dest::To(u8engine::Place::Into { container, at }),
                    Some(gumps::Drop::Wear) if wearable => {
                        if let Err(why) = self.game.equip(id) {
                            self.notice(why);
                        }
                        return;
                    }
                    Some(gumps::Drop::Wear) => Dest::Stow,
                    Some(gumps::Drop::Nowhere) => return self.notice("It won't go there."),
                    None => match self.map_drop(id, self.mouse_world(), on_map) {
                        Some(to) => Dest::To(to),
                        None => return self.notice("It won't go there."),
                    },
                }
            }
        };
        // Part of a pile? The original asks how many, once who saw has been told.
        match self.game.world.get(id).filter(|_| self.game.is_pile(id)) {
            Some(it) => {
                self.game.let_go(id);
                self.slider = Some(Slider::new(id, it.quality, dest));
            }
            None => self.put(id, None, dest),
        }
    }

    /// While dragging: where it would go, and the pointer (WORLD.C dragItem): its outline where
    /// it'd be put, the target pointer where it'd be thrown, the red cross where it won't go.
    pub(super) fn update_drag(&mut self) {
        let (ghost, cursor) = match self.item_drag {
            Some(id) => self.drag_preview(id),
            None => (None, None),
        };
        if (ghost, cursor) != (self.drag_ghost, self.drag_cursor) {
            (self.drag_ghost, self.drag_cursor, self.dirty) = (ghost, cursor, true);
        }
    }

    fn drag_preview(&mut self, id: ObjId) -> (Option<Ghost>, Option<usize>) {
        if self.pile_under_mouse(id).is_some() {
            return (None, None); // (onto a pile it goes with)
        }
        let (gx, gy) = self.mouse_game();
        let (in_win, on_map) = (self.held_at(self.mouse_game_f()), self.held_at(self.mouse_world_f()));
        let Some(art) = &self.art else { return (None, None) };
        let target = self.windows.drop_target(&self.game.data, art, &self.game.world, (gx, gy), whole(in_win), id);
        let to = match target {
            Some(gumps::Drop::Into(container, at)) => Some(Place::Into { container, at }),
            Some(gumps::Drop::Wear) => return (None, None),
            Some(gumps::Drop::Nowhere) => None,
            None => self.map_drop(id, self.mouse_world(), whole(on_map)),
        };
        match to.map(|to| (self.game.drop_kind(id, to), to)) {
            None | Some((DropKind::Refused, _)) => (None, Some(mouse::CROSS)),
            Some((DropKind::Throw, _)) => (None, Some(mouse::TARGET)),
            Some((DropKind::Put, Place::Map(_) | Place::Avatar)) => (Some(Ghost::Map(on_map)), None),
            Some((DropKind::Put, Place::Into { .. })) if target.is_some() => (Some(Ghost::Window(in_win)), None),
            Some((DropKind::Put, Place::Into { .. })) => (None, None), // (into a bag on the map)
        }
    }

    /// Move `id` (or `n` of the pile) to `dest`, saying why not if it can't.
    pub(super) fn put(&mut self, id: ObjId, n: Option<u16>, dest: Dest) {
        let g = &mut self.game;
        let result = match (dest, n) {
            (Dest::Pile(p), None) => g.merge(id, p),
            (Dest::Pile(p), Some(n)) => g.split_onto(id, n, p),
            (Dest::To(to), None) => g.move_item(id, to),
            (Dest::To(to), Some(n)) => g.split_to(id, n, to),
            (Dest::Stow, None) => g.stow(id),
            (Dest::Stow, Some(n)) => match g.backpack() {
                Some(pack) => g.split_to(id, n, u8engine::Place::Into { container: pack, at: gumps::STOW_AT }),
                None => Err("You have no backpack."),
            },
            (Dest::Script(_), _) => Ok(()),
        };
        // (Let go on the Avatar, what won't go stays where it was: DOS says nothing.)
        match result {
            Err(why) if !matches!(dest, Dest::To(u8engine::Place::Avatar)) => self.notice(why),
            _ => {}
        }
        self.dirty = true;
    }

    /// The player answered the slider.
    pub(super) fn answer_slider(&mut self, a: Answer) {
        let Some(s) = self.slider.take() else { return };
        match (s.dest, a) {
            // (A script gets what's shown either way.)
            (Dest::Script(pid), _) => _ = self.game.vm().map(|vm| vm.finish(pid, s.amount() as i16 as u32)),
            (_, Answer::Take(n)) => self.put(s.item, Some(n), s.dest),
            _ => {}
        }
        self.dirty = true;
    }

    /// The pile `id` would be dropped on (in a window, or on the map), if it merges with it.
    fn pile_under_mouse(&mut self, id: ObjId) -> Option<ObjId> {
        let ((gx, gy), (wx, wy), opts) = (self.mouse_game(), self.mouse_world(), self.view.opts);
        let art = self.art.as_ref()?;
        let under = match self.windows.hit(&self.game.data, art, &self.game.world, gx, gy) {
            Some(gumps::Hit::Item(t)) => Some(t),
            Some(gumps::Hit::Window(_) | gumps::Hit::Gauge) => None,
            None => {
                let all = self.painter.targets(&self.game.data, &mut self.game.world, wx, wy, opts);
                all.into_iter().find(|&o| o != id)
            }
        };
        // (A pile out of reach: what's dropped there is thrown instead.)
        under.filter(|&t| self.game.can_merge(id, t) && self.game.within_reach(t))
    }

    /// Where an item dropped on the map with the pointer at screen point (sx, sy) goes: into the
    /// bag or chest drawn there, else onto the topmost surface drawn there, its origin at screen
    /// point `at` at that height (the pointer less where it was grabbed: EDITEM.C
    /// calculateLocation).
    pub(super) fn map_drop(&mut self, id: ObjId, (sx, sy): (i32, i32), at: (i32, i32)) -> Option<u8engine::Place> {
        let opts = self.view.opts;
        let under = self.painter.targets(&self.game.data, &mut self.game.world, sx, sy, opts);
        let w = &self.game.world;
        // It lands on what's drawn under the pointer, if that's a floor, a table or the like
        // ("land"): not a wall, door or person, nor anything hidden behind one.
        let top = under.into_iter().find(|&o| o != id)?;
        if top == AVATAR {
            return Some(u8engine::Place::Avatar); // (on his own figure: worn or into his pack)
        }
        if drops_into(&self.game.data, w, top) {
            return Some(u8engine::Place::Into { container: top, at: gumps::STOW_AT });
        }
        let below = Some(top).filter(|&o| w.index(o).is_some_and(|i| w.entry(i).traits.land))?;
        let z = w.entry(w.index(below)?).z1;
        // Screen to world at height z (sx = x/4 - y/4, sy = x/8 + y/8 - z; to within a unit or two).
        let (sum, diff) = (4 * (at.1 + z), 2 * at.0);
        Some(u8engine::Place::Map((sum + diff, sum - diff, z)))
    }

    /// A left press on a window's frame: bring it forward and drag it, or (double-click) use what
    /// it belongs to (which closes it).
    /// The paperdoll's stats button shows the health and mana gauge; the gauge drags, and a
    /// double click on it opens the paperdoll in its place.
    pub(super) fn window_press(&mut self) -> bool {
        let (gx, gy) = self.mouse_game();
        let Some(art) = &self.art else { return false };
        let item = match self.windows.hit(&self.game.data, art, &self.game.world, gx, gy) {
            Some(gumps::Hit::Window(i)) if self.windows.on_stats_button(i, gx, gy) => {
                self.windows.show_gauge(art, self.view_size());
                (self.stats_pressed, self.dirty) = (true, true);
                return true;
            }
            Some(gumps::Hit::Window(i)) => {
                let i = self.windows.raise(i);
                self.windows.item_of(i).unwrap_or(0)
            }
            Some(gumps::Hit::Gauge) => gumps::GAUGE_ID,
            _ => return false,
        };
        let now = Instant::now();
        if self.last_win_click.is_some_and(|(w, t)| w == item && now - t < DOUBLE_CLICK) {
            if item == gumps::GAUGE_ID {
                self.windows.gauge = None;
                // (Ours: DOS's gauge only closes. Not while a script holds him, as Z.)
                if !self.game.in_stasis() && !self.windows.items().contains(&AVATAR) {
                    self.game.trigger(AVATAR, event::USE); // the Avatar's script opens its paperdoll
                }
            } else {
                // Its owner is used (CONTGUMP.C ContainerGump, even while a script holds him: a
                // double click on the window uses the container), so its script closes it as it
                // opened it: a chest's lid shuts.
                self.game.use_item(item);
            }
            self.last_win_click = None;
        } else {
            self.last_win_click = Some((item, now));
            self.win_drag = Some((item, self.mouse));
        }
        self.dirty = true;
        true
    }

    /// Close an item's window (the game is told, so its scripts see it closed).
    pub(super) fn close_window(&mut self, item: ObjId) {
        self.windows.close(item);
        self.game.window_closed(item);
    }

    pub(super) fn close_windows(&mut self) -> bool {
        let items = self.windows.close_all();
        for &item in &items {
            self.game.window_closed(item);
        }
        !items.is_empty()
    }

    /// I: the Avatar's backpack (its own script opens the window).
    pub(super) fn open_backpack(&mut self) {
        if self.game.in_stasis() {
            return; // (WORLD.C: not while a script holds him)
        }
        match self.game.backpack() {
            Some(id) => {
                self.game.trigger(id, event::USE);
            }
            None => self.notice("No backpack."),
        }
    }

    /// Use the first thing of `shape` the Avatar carries, looking into each bag as it comes
    /// (WORLD.C: K for the keyring), as if double-clicked.
    pub(super) fn use_carried(&mut self, shape: u32) {
        if self.game.in_stasis() {
            return; // (WORLD.C: not while a script holds him)
        }
        let w = &self.game.world;
        let mut todo: Vec<ObjId> = w.contents(AVATAR).into_iter().rev().collect();
        while let Some(id) = todo.pop() {
            if w.get(id).is_some_and(|it| it.shape == shape) {
                self.game.trigger(id, event::USE);
                return;
            }
            todo.extend(w.contents(id).into_iter().rev());
        }
    }

    pub(super) fn right_button(&mut self, down: bool) {
        self.right = down;
        self.right_jumped &= down;
        if down && self.targeting.is_some() {
            self.end_targeting(0); // never mind
            return;
        }
        if down && self.cheat.pick.is_some() {
            return self.cancel_pick();
        }
        if down && self.controlling() && !self.ui_blocking() {
            let now = Instant::now();
            // (By its feet, or anywhere on its figure: the arrow's measured from the feet.)
            let (mx, my) = self.mouse_world();
            let on_figure = self
                .painter
                .rect(&self.game.world, AVATAR)
                .is_some_and(|r| (r[0]..r[0] + r[2]).contains(&mx) && (r[1]..r[1] + r[3]).contains(&my));
            let on_avatar = on_figure || self.pointer().is_some_and(|p| p.1 == mouse::Reach::Short);
            if self.left {
                self.both_buttons(true);
            } else if self.last_right.is_some_and(|t| now - t < DOUBLE_CLICK) {
                // Double right click: on the Avatar, weapon out or away; elsewhere in combat, a kick
                // (facing the pointer; else he turns to it). Held, it doesn't walk (WORLD.C: only
                // a single press moves him), so the kick isn't taken for a step.
                if on_avatar {
                    self.combat = true;
                } else {
                    self.kick = true;
                }
                (self.last_right, self.step_until, self.right_wait) = (None, None, None);
                self.right_jumped = true;
            } else {
                let combat = self.game.in_combat();
                let wait = if combat { DOUBLE_CLICK } else { CHORD };
                self.right_wait = Some(now + wait);
                // (In combat the press starts him turning to the pointer at once, the step
                // waiting: WORLD.C commandNoEvents. One way round he steps that way without a
                // turn; straight behind him he backs off that way, still facing as he was.)
                let aim = self.pointer().filter(|p| combat && p.1 != mouse::Reach::Short).map(|p| mouse::facing(p.0));
                if let (Some(d), Some(a)) = (aim, self.game.avatar.as_ref()) {
                    if ![a.dir, (a.dir + 1) % 8, (a.dir + 7) % 8, (a.dir + 4) % 8].contains(&d) {
                        self.face = Some(d);
                    }
                }
                self.step_until = Some(now + wait + TAP_STEP);
                self.last_right = (on_avatar || combat).then_some(now);
            }
        }
    }

    /// The pointer moved to `p` (window pixels), by the mouse or the pad's stick: a window being
    /// dragged follows, a press becomes a drag, highlights follow.
    pub(super) fn moved_to(&mut self, p: (f64, f64)) {
        if let Some((item, from)) = self.win_drag {
            let s = self.view.scale as f64;
            let (dx, dy) = (((p.0 - from.0) / s) as i32, ((p.1 - from.1) / s) as i32);
            if (dx, dy) != (0, 0) {
                self.windows.move_by(item, dx, dy);
                self.win_drag = Some((item, (from.0 + dx as f64 * s, from.1 + dy as f64 * s)));
                self.dirty = true;
            }
            self.mouse = p;
            return;
        }
        if let Some(d) = self.press {
            // A drag is never a click; dragging an item picks it up.
            self.dragging |= (p.0 - d.0).abs() + (p.1 - d.1).abs() > 6.0;
            if self.dragging && self.item_drag.is_none() {
                // Pick it up only if the Avatar can (else say why, once).
                if let Some(id) = self.press_item.take() {
                    match self.game.can_pick_up(id) {
                        Ok(()) => self.item_drag = Some(id),
                        Err(why) => {
                            self.refused = true;
                            self.notice(why)
                        }
                    }
                }
            }
        }
        // Middle drag pans; with a free camera, so does left drag.
        let left_pan = self.press.filter(|_| self.dragging && !self.controlling() && self.item_drag.is_none());
        if let Some(d) = self.pan.or(left_pan) {
            self.view.follow = false; // panning detaches the camera
            self.view.cam.0 -= ((p.0 - d.0) / self.view.zoom as f64) as f32;
            self.view.cam.1 -= ((p.1 - d.1) / self.view.zoom as f64) as f32;
            if self.pan.is_some() {
                self.pan = Some(p);
            } else {
                self.press = Some(p);
            }
            self.dirty = true;
        }
        self.mouse = p;
        let (gx, gy) = self.mouse_game();
        if let Some(s) = &mut self.slider {
            self.dirty |= s.drag(gx);
        }
        if let Some(ui) = &mut self.ui {
            self.dirty |= ui.hover(gx, gy);
        }
        if let Some(m) = self.menu.as_mut().filter(|m| m.is_open()) {
            self.dirty |= m.hover(gx, gy);
        }
        if let Some(p) = &mut self.panel {
            self.dirty |= p.hover(gx, gy);
        }
        // (A slider held: it follows the pointer.)
        if let Some(out) = self.panel.as_mut().and_then(|p| p.drag(gx, gy)) {
            self.panel_out(Some(out));
        }
    }

    /// A mouse button (or a finger, or the pad, as one), wherever it goes: the slider, a film, the
    /// book, or the game.
    pub(super) fn mouse_button(&mut self, button: MouseButton, down: bool, el: &ActiveEventLoop) {
        if self.slider.is_some() {
            let left = matches!((button, self.swapped), (MouseButton::Left, false) | (MouseButton::Right, true));
            let at = self.mouse_game();
            let (Some(s), Some(art)) = (&mut self.slider, &self.art) else { return };
            let answer = match (left, down) {
                (true, true) => s.press(art, at),
                (false, true) => Some(crate::slider::Answer::Cancel),
                _ => {
                    s.release();
                    None
                }
            };
            if let Some(a) = answer {
                self.answer_slider(a);
            }
            if !down {
                (self.left, self.right) = (false, false);
            }
            self.dirty = true;
            return;
        }
        if self.film.is_some() {
            if down {
                self.end_film(); // skipped
            }
            return;
        }
        if self.panel.is_some() {
            // The settings: a click works them (a slider follows the pointer while held), the
            // other button puts them away.
            if !down {
                (self.left, self.right) = (false, false);
                if let Some(p) = &mut self.panel {
                    p.release();
                }
                return;
            }
            let left = matches!((button, self.swapped), (MouseButton::Left, false) | (MouseButton::Right, true));
            let (gx, gy) = self.mouse_game();
            let out = match (left, &mut self.panel) {
                (true, Some(p)) => p.click(gx, gy),
                _ => Some(crate::panel::Out::Close),
            };
            return self.panel_out(out);
        }
        if self.menu_open() {
            if !down {
                (self.left, self.right) = (false, false); // pressed before the menu opened
            }
            let (gx, gy) = self.mouse_game();
            let Some(m) = self.menu.as_mut() else { return };
            let action = match (button, self.swapped, down) {
                (MouseButton::Left, false, true) | (MouseButton::Right, true, true) => m.click(gx, gy),
                (MouseButton::Right, false, true) | (MouseButton::Left, true, true) => {
                    m.back();
                    None
                }
                _ => None,
            };
            if let Some(a) = action {
                self.menu_action(a, el);
            }
            self.dirty = true;
            return;
        }
        match (button, self.swapped) {
            (MouseButton::Left, false) | (MouseButton::Right, true) => self.left_button(down),
            (MouseButton::Right, false) | (MouseButton::Left, true) => self.right_button(down),
            (MouseButton::Middle, _) => self.pan = down.then_some(self.mouse),
            _ => {}
        }
    }

    /// Let go of the left button without a click or a drop (a touch taken back, a finger that
    /// walks or pinches instead).
    pub(super) fn cancel_press(&mut self) {
        (self.press, self.press_item, self.item_drag, self.win_drag) = (None, None, None, None);
        (self.left, self.left_jumped, self.dragging, self.guard) = (false, false, false, None);
        self.update_drag();
    }

    /// Both buttons: jump towards the pointer (and a left press held isn't a click); the right
    /// one pressed `second`.
    pub(super) fn both_buttons(&mut self, second: bool) {
        self.jump = true;
        self.mouse_jump = true;
        // The right held as a move goes on moving after (WORLD.C: its held flag is set by a
        // press on its own and cleared only on letting go: running, the run goes on past the
        // leap; hanging, the pull-up walks on from the top). One pressed with the left, second
        // or within our wait for the left, isn't a step as well and walks no more till let go.
        let hanging = self.game.avatar.as_ref().is_some_and(|a| a.hanging());
        let chord = second || self.right_wait.is_some_and(|t| Instant::now() < t);
        (self.left_jumped, self.right_jumped) = (self.left, self.right && chord && !hanging);
        (self.press, self.step_until, self.right_wait) = (None, None, None);
    }
}

/// Locked chests (LCHST_EW, LCHST_NS: their look says "locked chest").
const LOCKED_CHESTS: [u32; 2] = [618, 673];

/// Does a thing dropped on `top` on the map go into it? A bag or chest, not someone, not a
/// locked chest. (Ours: DOS puts things into a container only through its open window.)
fn drops_into(gd: &u8data::GameData, w: &u8engine::world::World, top: ObjId) -> bool {
    let locked = w.get(top).is_some_and(|it| LOCKED_CHESTS.contains(&it.shape));
    w.index(top).is_some_and(|i| !w.entry(i).traits.actor) && !locked && u8engine::equip::holds(gd, w, top)
}

#[cfg(test)]
mod tests {
    use super::*;
    use u8engine::{avatar::Input, Game, Place};

    type Rect = [i32; 4];

    /// Dropped on the map onto a chest, a thing goes in; onto a locked chest, it doesn't.
    #[test]
    #[ignore]
    fn nothing_is_dropped_into_a_locked_chest() {
        let Some(dir) = std::env::var("U8_DATA").ok().map(std::path::PathBuf::from) else { return };
        let mut g = Game::open(&dir, Some(2), None).unwrap();
        let (mut locked, mut open) = (0, 0);
        for map in 1..60u16 {
            g.put_avatar(map, (0, 0, 0));
            for id in g.world.objects().collect::<Vec<_>>() {
                match g.world.get(id).map(|it| it.shape) {
                    Some(618 | 673) => (locked += 1, assert!(!drops_into(&g.data, &g.world, id))).0,
                    Some(78 | 117) => (open += 1, assert!(drops_into(&g.data, &g.world, id))).0,
                    _ => {}
                }
            }
        }
        assert!(locked > 0 && open > 0, "{locked} locked chests, {open} others");
    }

    /// Save 2 with the backpack open, interface and zoom at 4: the app, the pack and the bottle in it.
    fn carrying() -> Option<(App, ObjId, ObjId)> {
        let dir = std::path::PathBuf::from(std::env::var("U8_DATA").ok()?);
        let mut a = App::new(Game::open(&dir, Some(2), None).ok()?, &dir);
        (a.view.scale, a.view.zoom, a.view.zoom_to, a.view.mode) = (4, 4.0, 4.0, crate::view::Mode::Nearest);
        look_at(&mut a, 0, 0);
        let pack = a.game.backpack()?;
        a.game.trigger(pack, u8engine::usecode::event::USE);
        tick(&mut a, 10);
        let bottle = a
            .game
            .world
            .contents(pack)
            .into_iter()
            .find(|&id| a.game.world.get(id).is_some_and(|it| it.shape == 579))?;
        // (The pack's window up out of the way, the bottle at (100, 40): the Avatar's in the middle.)
        let r = in_pack(&a, bottle)?;
        a.windows.move_by(pack, 100 - r[0], 40 - r[1]);
        Some((a, pack, bottle))
    }

    /// Right then left a moment later: a jump, and no step besides; the right held on after it
    /// walks no more till pressed again.
    #[test]
    #[ignore]
    fn right_then_left_jumps_without_a_step() {
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        let ((_, (w, h)), z) = (a.world_view(), a.view.zoom as f64);
        a.mouse = (w as f64 * z * 0.7, h as f64 * z / 2.0); // (off to the right: a walk)
        a.right_button(true);
        assert!(a.steering().is_none(), "a right press waits a moment for the left");
        std::thread::sleep(CHORD / 2);
        a.left_button(true);
        assert!(a.jump, "both buttons jump");
        std::thread::sleep(CHORD + TAP_STEP);
        assert!(a.steering().is_none(), "no step after the jump, nor while right's held");
        (a.left, a.jump) = (false, false);
        a.right_button(false);
        a.right_button(true);
        std::thread::sleep(CHORD + Duration::from_millis(20));
        assert!(a.steering().is_some(), "pressed again, right walks");
    }

    /// Running, the left pressed: a running leap, and the right, held all along, runs on after
    /// it (WORLD.C: the held right's flag goes only when it's let go).
    #[test]
    #[ignore]
    fn the_run_goes_on_after_a_running_leap() {
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        let ((_, (w, h)), z) = (a.world_view(), a.view.zoom as f64);
        a.mouse = (w as f64 * z * 0.98, h as f64 * z / 2.0); // (far off to the right: a run)
        a.right_button(true);
        std::thread::sleep(CHORD + Duration::from_millis(20));
        assert!(a.steering().is_some_and(|i| i.1), "running");
        a.left_button(true);
        assert!(a.jump, "both buttons leap");
        (a.left, a.jump) = (false, false);
        assert!(a.steering().is_some_and(|i| i.1), "the right, still down, runs on");
    }

    /// Hanging from a ledge with the right button down (Climbing Classic): the left pressed and
    /// let go pulls him up, and the right, still down, walks on along the top (WORLD.C).
    #[test]
    #[ignore]
    fn the_pull_up_leaves_the_right_button_walking() {
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        a.game.set_classic_climbing(true);
        let at = (13791, 16487, 88); // (map 7, facing north: claude/climbing.md)
        a.game.put_avatar(7, at);
        let it = a.game.world.get(AVATAR).unwrap();
        a.game.world.set(&a.game.data, AVATAR, u8data::map::Item { x: at.0, y: at.1, z: at.2, ..it });
        a.game.avatar.as_mut().unwrap().dir = 0;
        look_at(&mut a, 0, 0);
        // (The pointer somewhere it walks north.)
        let (cx, cy) = floor_by_avatar(&a, 0, 0);
        let north = (0..64).map(|k| (cx + 2 * k, cy - 60)).find(|&p| {
            point_map(&mut a, p);
            a.pointer().is_some_and(|p| mouse::facing(p.0) == 0 && p.1 == mouse::Reach::Medium)
        });
        assert!(north.is_some(), "the pointer north");
        let run = |a: &mut App, n: usize| {
            for _ in 0..n {
                let walk = a.steering();
                let input = Input { dir: walk.map(|w| w.0), jump: std::mem::take(&mut a.jump), ..Default::default() };
                a.game.update(1.0 / 30.0, &input);
                a.game.take_events();
            }
        };
        a.right_button(true);
        std::thread::sleep(CHORD + Duration::from_millis(20));
        a.game.fall(AVATAR);
        run(&mut a, 30);
        assert!(a.game.avatar.as_ref().unwrap().hanging(), "caught the edge");
        a.left_button(true);
        a.left_button(false);
        assert!(a.steering().is_some(), "the right still walks");
        run(&mut a, 120);
        let p = a.game.world.get(AVATAR).map(|it| (it.x, it.y, it.z)).unwrap();
        assert!(p.2 == 112 && p.1 < 16383, "up and on along the top: {p:?}");
    }

    /// A fire globe over the Avatar (shape 703, flagged to be clicked through: DLITEM.C
    /// is_target): drawn on top, but a click on him finds him, not it.
    #[test]
    #[ignore]
    fn the_pointer_goes_through_a_fire_globe() {
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        let av = a.game.world.get(AVATAR).unwrap();
        let it = u8data::map::Item { shape: 703, x: av.x + 32, y: av.y + 32, z: av.z, ..Default::default() };
        let globe = a.game.world.add(&a.game.data, it, true);
        look_at(&mut a, 0, 0);
        let r = a.painter.rect(&a.game.world, AVATAR).unwrap();
        let (data, opts) = (&a.game.data, a.view.opts);
        let spots: Vec<(i32, i32)> =
            (r[1]..r[1] + r[3]).flat_map(|y| (r[0]..r[0] + r[2]).map(move |x| (x, y))).collect();
        let over = spots.iter().filter(|&&(x, y)| a.painter.pick(data, &mut a.game.world, x, y, opts) == Some(globe));
        let over: Vec<_> = over.copied().collect();
        assert!(!over.is_empty(), "the globe is drawn over him");
        for (x, y) in over {
            let t = a.painter.target(data, &mut a.game.world, x, y, opts);
            assert_ne!(t, Some(globe), "clicked through at {x}, {y}");
        }
        let hit = spots.iter().any(|&(x, y)| {
            a.painter.pick(data, &mut a.game.world, x, y, opts) == Some(globe)
                && a.painter.target(data, &mut a.game.world, x, y, opts) == Some(AVATAR)
        });
        assert!(hit, "he's found through it");
    }

    /// In combat, a left press with the pointer three ways round turns him there over a few
    /// frames, through the ways between, not at once (WORLD.C, ANIM.C turnToFace).
    #[test]
    #[ignore]
    fn in_combat_a_left_press_turns_him_over_a_few_frames() {
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        a.game.update(1.0 / 30.0, &Input { combat: true, ..Default::default() });
        tick(&mut a, 60);
        let from = a.game.avatar.as_ref().unwrap().dir;
        let to = (from + 3) % 8;
        look_at(&mut a, 0, 0);
        let (cx, cy) = floor_by_avatar(&a, 0, 0);
        let ring = (0..72)
            .map(|k| (k as f64 * 5f64).to_radians())
            .map(|t| (cx + (80.0 * t.cos()) as i32, cy + (50.0 * t.sin()) as i32));
        let spot = ring.collect::<Vec<_>>().into_iter().find(|&p| {
            point_map(&mut a, p);
            a.pointer().is_some_and(|p| mouse::facing(p.0) == to && p.1 != mouse::Reach::Short)
        });
        assert!(spot.is_some(), "a spot three ways round");
        a.left_button(true);
        a.left_button(false);
        let dir = |a: &App| a.game.avatar.as_ref().unwrap().dir;
        a.update();
        let mut seen = vec![dir(&a)];
        assert_ne!(seen[0], to, "not at once");
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(25));
            a.update();
            if seen.last() != Some(&dir(&a)) {
                seen.push(dir(&a));
            }
        }
        assert_eq!(seen.last(), Some(&to), "turned: {seen:?}");
        assert!(seen.len() >= 3, "through the ways between: {seen:?}");
    }

    /// In combat, the pointer straight behind him: he backs off towards it, still facing away.
    #[test]
    #[ignore]
    fn in_combat_the_pointer_behind_backs_off() {
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        let ((_, (w, h)), z) = (a.world_view(), a.view.zoom as f64);
        a.mouse = (w as f64 * z * 0.7, h as f64 * z / 2.0);
        let to = mouse::facing(a.pointer().unwrap().0);
        a.game.update(1.0 / 30.0, &Input { combat: true, ..Default::default() });
        tick(&mut a, 60);
        assert!(a.game.in_combat());
        let away = (to + 4) % 8;
        a.game.avatar.as_mut().unwrap().dir = away;
        let from = a.game.world.get(AVATAR).map(|it| (it.x, it.y)).unwrap();
        a.right_button(true);
        assert_eq!(a.game.avatar.as_ref().unwrap().dir, away, "no turn about");
        std::thread::sleep(DOUBLE_CLICK + Duration::from_millis(20));
        for _ in 0..40 {
            let walk = a.steering();
            let input = Input { dir: walk.map(|w| w.0), ..Default::default() };
            a.game.update(1.0 / 30.0, &input);
            a.game.take_events();
        }
        let (x, y) = a.game.world.get(AVATAR).map(|it| (it.x, it.y)).unwrap();
        let (dx, dy) = u8engine::geom::DIRS[to];
        assert!((x - from.0) * dx + (y - from.1) * dy > 0, "backed off towards the pointer: {from:?} to {:?}", (x, y));
        assert_eq!(a.game.avatar.as_ref().unwrap().dir, away, "still facing away");
    }

    /// In combat, a double click swings with no block first (CMSELECT.C holds a press back for
    /// a double click's time); a single press held past that blocks.
    #[test]
    #[ignore]
    fn in_combat_a_double_click_swings_without_a_block() {
        let Ok(dir) = std::env::var("U8_DATA").map(std::path::PathBuf::from) else { return };
        let mut a = App::new(Game::open(&dir, Some(2), None).unwrap(), &dir);
        (a.view.scale, a.view.zoom, a.view.zoom_to, a.view.mode) = (4, 4.0, 4.0, crate::view::Mode::Nearest);
        look_at(&mut a, 0, 0);
        a.windows.close_all();
        let ((_, (w, h)), z) = (a.world_view(), a.view.zoom as f64);
        a.mouse = (w as f64 * z * 0.7, h as f64 * z / 2.0);
        let to = mouse::facing(a.pointer().unwrap().0);
        a.game.update(1.0 / 30.0, &Input { combat: true, ..Default::default() });
        tick(&mut a, 60);
        a.game.avatar.as_mut().unwrap().dir = to;
        let blocks = |a: &mut App, n: usize| {
            (0..n).any(|_| {
                a.update();
                std::thread::sleep(Duration::from_millis(10));
                a.game.avatar.as_ref().unwrap().blocking()
            })
        };
        a.left_button(true);
        assert!(!blocks(&mut a, 5), "not yet: it may be a double click");
        a.left_button(false);
        a.left_button(true);
        assert!(a.attack, "the second press swings");
        a.left_button(false);
        assert!(!blocks(&mut a, 60), "and no block at all");
        std::thread::sleep(DOUBLE_CLICK);
        a.left_button(true);
        std::thread::sleep(DOUBLE_CLICK + Duration::from_millis(20));
        assert!(blocks(&mut a, 30), "held: a block, once a double click's time is past");
        a.left_button(false);
    }

    /// In combat, a double right click kicks the way the pointer is once he faces it; facing
    /// another way it turns him there (WORLD.C): held, the second press isn't a step, so no kick
    /// goes out the old way.
    #[test]
    #[ignore]
    fn in_combat_a_double_right_click_kicks_towards_the_pointer() {
        let Ok(dir) = std::env::var("U8_DATA").map(std::path::PathBuf::from) else { return };
        let mut a = App::new(Game::open(&dir, Some(2), None).unwrap(), &dir);
        (a.view.scale, a.view.zoom, a.view.zoom_to, a.view.mode) = (4, 4.0, 4.0, crate::view::Mode::Nearest);
        look_at(&mut a, 0, 0);
        a.windows.close_all();
        let ((_, (w, h)), z) = (a.world_view(), a.view.zoom as f64);
        a.mouse = (w as f64 * z * 0.7, h as f64 * z / 2.0);
        let to = mouse::facing(a.pointer().unwrap().0);
        a.game.update(1.0 / 30.0, &Input { combat: true, ..Default::default() });
        tick(&mut a, 60);
        let kick = |a: &mut App| {
            a.right_button(true);
            a.right_button(false);
            a.right_button(true);
            let k = (0..60).find_map(|_| {
                a.update();
                std::thread::sleep(Duration::from_millis(10));
                let av = a.game.avatar.as_ref().unwrap();
                (av.action() == u8data::anim::action::KICK).then_some(av.dir)
            });
            a.right_button(false);
            k
        };
        // (One way round, straight behind, two ways round: the press before doesn't always
        // turn him.)
        for away in [1, 7, 4, 6] {
            // (The last kick over and him settled: busy, the original doesn't turn him either.)
            let mut settled = 0;
            for _ in 0..300 {
                let kicking = a.game.avatar.as_ref().unwrap().action() == u8data::anim::action::KICK;
                settled = if kicking { 0 } else { settled + 1 };
                if settled == 30 {
                    break;
                }
                a.update();
                std::thread::sleep(Duration::from_millis(10));
            }
            a.game.avatar.as_mut().unwrap().dir = (to + away) % 8;
            std::thread::sleep(DOUBLE_CLICK);
            let k = kick(&mut a);
            assert!(k.is_none_or(|d| d == to), "{away} ways round: never the old way: {k:?}");
            for _ in 0..60 {
                a.update();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(a.game.avatar.as_ref().unwrap().dir, to, "{away} ways round: turned to the pointer");
            std::thread::sleep(DOUBLE_CLICK);
            assert_eq!(kick(&mut a), Some(to), "facing it, a kick that way");
        }
    }

    /// In combat (the pointer red), a press with a question open goes to the question, and one
    /// on speech moves it on: neither is a block or a swing.
    #[test]
    #[ignore]
    fn in_combat_speech_and_questions_still_take_the_mouse() {
        use u8engine::usecode::UiEvent;
        let Some((mut a, _, _)) = carrying() else { return };
        a.windows.close_all();
        a.game.update(1.0 / 30.0, &Input { combat: true, ..Default::default() });
        tick(&mut a, 60);
        assert!(a.game.in_combat());
        let (vw, vh) = a.view_size();
        let pal = a.game.data.palette.clone();
        let mut buf = vec![0u8; (vw * vh * 4) as usize];
        let ask = UiEvent::Ask { pid: 0, item: 0, options: vec!["Name".into(), "Bye.".into()] };
        a.ui.as_mut().unwrap().push(ask, &pal, None, None);
        a.ui.as_mut().unwrap().draw(&mut u8render::Canvas::new(&mut buf, vw, vh), 1, (vw, vh), |_| None);
        point_win(&mut a, (vw as i32 / 2, vh as i32 / 3));
        a.left_button(true);
        assert!(a.guard.is_none() && !a.attack && a.press.is_some(), "not a block: the question has the mouse");
        a.left_button(false);
        a.ui.as_mut().unwrap().clear();
        let bark = UiEvent::Bark { pid: 0, item: 1, text: "Hello there.".into() };
        a.ui.as_mut().unwrap().push(bark, &pal, None, None);
        let over = |_| Some([vw as i32 / 2, vh as i32 / 2, 0, 0]);
        a.ui.as_mut().unwrap().draw(&mut u8render::Canvas::new(&mut buf, vw, vh), 1, (vw, vh), over);
        point_win(&mut a, (vw as i32 / 2, vh as i32 / 2 - 3));
        a.left_button(true);
        assert!(a.guard.is_none() && !a.attack, "not a block: on the speech");
        a.left_button(false);
        assert!(a.ui.as_ref().unwrap().is_empty(), "the speech moved on");
        point_win(&mut a, (vw as i32 / 2, vh as i32 - 4));
        a.left_button(true);
        assert!(a.guard.is_some() || a.face.is_some(), "elsewhere, a combat press as ever (a block, or a turn)");
        a.left_button(false);
    }

    /// The view on the floor by the Avatar, `dx`, `dy` from him (world units).
    fn look_at(a: &mut App, dx: i32, dy: i32) {
        let (x, y) = floor_by_avatar(a, dx, dy);
        (a.view.cam, a.view.opts.max_z) = ((x as f32, y as f32), a.game.roof()); // (the roof cut away)
        let v = a.view_rect();
        a.painter.sync(&a.game.data, &mut a.game.world, v);
    }

    fn tick(a: &mut App, n: usize) {
        for _ in 0..n {
            a.game.update(1.0 / 30.0, &Input::default());
            for e in a.game.take_events() {
                a.event(e);
            }
        }
    }

    /// The pointer onto game pixel (x, y) of the windows (its middle), or of the map's screen.
    fn point_win(a: &mut App, (x, y): (i32, i32)) {
        let s = a.view.scale as f64;
        a.moved_to(((x as f64 + 0.5) * s, (y as f64 + 0.5) * s));
    }
    fn point_map(a: &mut App, (x, y): (i32, i32)) {
        let v = a.view_rect();
        a.painter.sync(&a.game.data, &mut a.game.world, v); // (as each frame does)
        let ((ox, oy), _) = a.world_view();
        let z = a.view.zoom as f64;
        a.moved_to(((x as f64 + 0.5 - ox as f64) * z, (y as f64 + 0.5 - oy as f64) * z));
    }

    /// Pressed at `from`, carried to `to` (a few steps), let go.
    fn drag(a: &mut App, from: (i32, i32), to: (i32, i32), point: fn(&mut App, (i32, i32))) {
        point(a, from);
        a.left_button(true);
        for k in 1..=4 {
            point(a, (from.0 + (to.0 - from.0) * k / 4, from.1 + (to.1 - from.1) * k / 4));
        }
        a.left_button(false);
    }

    fn in_pack(a: &App, id: ObjId) -> Option<Rect> {
        a.windows.item_rect(&a.game.data, a.art.as_ref()?, &a.game.world, id)
    }
    fn on_map(a: &App, id: ObjId) -> Option<Rect> {
        let it = a.game.world.get(id).filter(|_| a.game.world.container(id).is_none())?;
        let f = a.game.data.shapes.frame(it.shape, it.frame)?;
        let (x, y) = u8render::project(it.x, it.y, it.z);
        Some([x - f.xoff, y - f.yoff, f.width as i32, f.height as i32])
    }

    /// Somewhere on the floor by the Avatar (game pixels of the map's screen).
    fn floor_by_avatar(a: &App, dx: i32, dy: i32) -> (i32, i32) {
        let av = a.game.world.get(AVATAR).unwrap();
        u8render::project(av.x + dx, av.y + dy, av.z)
    }

    /// K uses the keyring he carries, wherever in his bags (WORLD.C): its script asks for a
    /// target. Without one, nothing.
    #[test]
    #[ignore]
    fn k_uses_the_keyring() {
        let Some((mut a, pack, _)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        let carried = |a: &App| {
            let (w, mut todo, mut found) = (&a.game.world, vec![AVATAR], vec![]);
            while let Some(id) = todo.pop() {
                todo.extend(w.contents(id));
                found.extend(w.get(id).filter(|it| it.shape == 79).map(|_| id));
            }
            found
        };
        assert_eq!(carried(&a).len(), 1, "save 2's keyring");
        carried(&a).into_iter().for_each(|id| a.game.world.remove(id));
        a.command(Command::Keyring);
        tick(&mut a, 10);
        assert!(a.targeting.is_none(), "none carried, nothing");
        let w = &a.game.world;
        let bag = w.contents(pack).into_iter().find(|&id| w.get(id).is_some_and(|it| it.shape == 529));
        let ring = u8data::map::Item { shape: 79, ..Default::default() };
        a.game.world.add_inside(&a.game.data, ring, bag.expect("the bag in the pack"));
        a.command(Command::Keyring);
        tick(&mut a, 10);
        assert!(a.targeting.is_some(), "the keyring's asking what to open");
    }

    /// The game waits as the original's does: while a book is open, while something is carried
    /// or refused, and while Grant Peace waits for its pick; not while another pick is asked for.
    #[test]
    #[ignore]
    fn the_game_waits_for_pages_drags_and_grant_peace() {
        let Some(dir) = std::env::var("U8_DATA").ok().map(std::path::PathBuf::from) else { return };
        let mut a = App::new(Game::open(&dir, Some(10), None).unwrap(), &dir);
        tick(&mut a, 5);
        assert!(!a.game_waits());
        let pack = a.game.backpack().expect("a backpack");
        let book = u8data::map::Item { shape: 613, ..Default::default() };
        let book = a.game.world.add_inside(&a.game.data, book, pack);
        a.game.trigger(book, u8engine::usecode::event::USE);
        tick(&mut a, 10);
        assert!(a.ui.as_ref().is_some_and(|u| u.reading()) && a.game_waits(), "a book open");
        let vm = a.game.scripts.as_mut().map(|s| &mut s.vm).unwrap();
        a.ui.as_mut().unwrap().close(vm, false);
        assert!(!a.game_waits(), "put away");
        a.item_drag = Some(book);
        assert!(a.game_waits(), "carried");
        a.item_drag = None;
        (a.dragging, a.refused) = (true, true);
        assert!(a.game_waits(), "refused, the button still down");
        (a.dragging, a.refused) = (false, false);
        let ring = u8data::map::Item { shape: 79, ..Default::default() };
        a.game.world.add_inside(&a.game.data, ring, pack);
        a.command(Command::Keyring);
        tick(&mut a, 10);
        assert!(a.targeting.is_some() && !a.game_waits(), "the keyring's pick: the game goes on");
        a.end_targeting(0);
        a.game.call_intrinsic(0xB8, &[]);
        for _ in 0..90 {
            tick(&mut a, 1);
            if a.targeting.is_some() {
                break;
            }
        }
        assert!(a.targeting.is_some() && a.game_waits(), "Grant Peace's pick");
        a.end_targeting(0);
        assert!(!a.game_waits(), "picked");
    }

    /// The targeting pointer reaches only what the original's 320x200 screen round the Avatar
    /// shows (TARGGUMP.C), however far the camera's moved: a pick beyond does nothing and the
    /// pointer stays; one on him is taken.
    #[test]
    #[ignore]
    fn targeting_reaches_only_the_originals_screen() {
        let Some(dir) = std::env::var("U8_DATA").ok().map(std::path::PathBuf::from) else { return };
        let mut a = App::new(Game::open(&dir, Some(10), None).unwrap(), &dir);
        (a.view.scale, a.view.mode) = (1, crate::view::Mode::Nearest);
        let pack = a.game.backpack().expect("a backpack");
        let ring = u8data::map::Item { shape: 79, ..Default::default() };
        a.game.world.add_inside(&a.game.data, ring, pack);
        a.command(Command::Keyring);
        tick(&mut a, 10);
        assert!(a.targeting.is_some(), "the keyring asks what to open");
        let it = a.game.world.get(AVATAR).unwrap();
        let (ax, ay) = u8render::project(it.x, it.y, it.z);
        let at = |a: &mut App, (x, y): (i32, i32)| {
            let ((ox, oy), _) = a.world_view();
            let z = a.view.zoom as f64;
            a.mouse = ((x as f64 - ox as f64 + 0.5) * z, (y as f64 - oy as f64 + 0.5) * z);
        };
        (a.view.zoom, a.view.zoom_to) = (1.0, 1.0);
        a.view.cam = (ax as f32 + 300.0, ay as f32);
        at(&mut a, (ax + 250, ay));
        a.left_button(true);
        a.left_button(false);
        assert!(a.targeting.is_some(), "250 off to the side: out of reach, still asking");
        at(&mut a, (ax + 150, ay - 90));
        assert!(a.in_dos_view(a.mouse_world()), "inside the original's screen");
        a.view.cam = (ax as f32, ay as f32);
        at(&mut a, (ax, ay - 20));
        a.left_button(true);
        assert!(a.targeting.is_none(), "on him: taken");
    }

    /// The thing's held where it was grabbed (WORLD.C prePreDragItem): dropped in the pack, the
    /// bottle's top is as far above the pointer as it was pressed below it (DOS: 4 and 14).
    #[test]
    #[ignore]
    fn a_thing_in_a_window_is_held_where_grabbed() {
        let Some((mut a, _, bottle)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        for (below, by) in [(5, -8), (14, 8)] {
            let was = in_pack(&a, bottle).unwrap();
            let from = (was[0] + 3, was[1] + below);
            let to = (from.0 + by, from.1 + by);
            drag(&mut a, from, to, point_win);
            let r = in_pack(&a, bottle).expect("still in the pack");
            assert_eq!((to.0 - r[0], to.1 - r[1]), (3, below), "grabbed {below} below its top");
        }
    }

    /// On the floor too: grabbed by its middle, it lands with its middle under the pointer
    /// (DOS: within a pixel; ours used to be about 5 higher).
    #[test]
    #[ignore]
    fn a_thing_on_the_floor_is_held_where_grabbed() {
        let Some((mut a, _, bottle)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        let av = a.game.world.get(AVATAR).unwrap();
        a.game.move_item(bottle, Place::Map((av.x + 64, av.y, av.z))).expect("put down by him");
        look_at(&mut a, 0, 0);
        for (dx, dy) in [(-128, 0), (0, -128)] {
            let r = on_map(&a, bottle).unwrap();
            let from = (r[0] + r[2] / 2, r[1] + r[3] / 2);
            let to = floor_by_avatar(&a, dx, dy);
            drag(&mut a, from, to, point_map);
            let r = on_map(&a, bottle).expect("on the floor");
            let mid = (r[0] + r[2] / 2, r[1] + r[3] / 2);
            assert!((mid.0 - to.0).abs() <= 1 && (mid.1 - to.1).abs() <= 1, "middle {mid:?}, pointer {to:?}");
        }
    }

    /// The grab survives the trip: from the pack to the floor and back, the point pressed is
    /// under the pointer (within a game pixel) where it's let go.
    #[test]
    #[ignore]
    fn the_grab_holds_between_window_and_floor() {
        let Some((mut a, pack, bottle)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        // (Room in the pack to put it back: the save's is over full with a bag in it.)
        let bag =
            a.game.world.contents(pack).into_iter().find(|&id| a.game.world.get(id).is_some_and(|it| it.shape == 529));
        let av = a.game.world.get(AVATAR).unwrap();
        a.game.world.move_to_map(&a.game.data, bag.unwrap(), (av.x, av.y + 64, av.z));
        let r = in_pack(&a, bottle).unwrap();
        let grab = (r[2] / 2 - 2, 6);
        point_win(&mut a, (r[0] + grab.0, r[1] + grab.1));
        a.left_button(true);
        let to = floor_by_avatar(&a, 0, -128);
        for _ in 0..3 {
            point_map(&mut a, to);
        }
        a.left_button(false);
        let r = on_map(&a, bottle).expect("on the floor");
        assert!((to.0 - r[0] - grab.0).abs() <= 1 && (to.1 - r[1] - grab.1).abs() <= 1, "{r:?} {to:?}");
        // And back into the pack, pressed somewhere else on it.
        let grab = (r[2] / 2, r[3] - 4);
        point_map(&mut a, (r[0] + grab.0, r[1] + grab.1));
        a.left_button(true);
        let to = (100 + grab.0, 40 + grab.1); // (where it was in the pack)
        for _ in 0..3 {
            point_win(&mut a, to);
        }
        a.left_button(false);
        let r = in_pack(&a, bottle).expect("in the pack again");
        assert!((to.0 - r[0] - grab.0).abs() <= 1 && (to.1 - r[1] - grab.1).abs() <= 1, "{r:?} {to:?}");
    }

    /// The outline glides with the pointer, not the game's pixel grid: at scale and zoom 4, a
    /// window pixel's move moves it a window pixel, over a window and over the floor.
    #[test]
    #[ignore]
    fn the_outline_follows_the_pointer_smoothly() {
        let Some((mut a, _, bottle)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        let r = in_pack(&a, bottle).unwrap();
        point_win(&mut a, (r[0] + 3, r[1] + 5));
        a.left_button(true);
        let start = a.mouse;
        a.moved_to((start.0 + 10.0, start.1 + 4.0)); // (a drag now)
        let (_, ui_ss) = a.set_scales();
        let mut seen = vec![];
        for k in 0..8 {
            a.moved_to((start.0 + 10.0 + k as f64, start.1 + 4.0));
            a.update_drag();
            let Some(Ghost::Window(at)) = a.drag_ghost else { panic!("an outline in the pack: {:?}", a.drag_ghost) };
            seen.push(crate::draw::ghost_px(at, (0, 0), ui_ss).0);
        }
        assert!(seen.windows(2).all(|w| w[1] - w[0] == 1), "in the pack: {seen:?}");
        let to = floor_by_avatar(&a, 0, -128);
        point_map(&mut a, to);
        let (world_ss, _) = a.set_scales();
        let (start, o) = (a.mouse, a.view_origin());
        seen.clear();
        for k in 0..8 {
            a.moved_to((start.0 + k as f64, start.1));
            a.update_drag();
            let Some(Ghost::Map(at)) = a.drag_ghost else { panic!("an outline on the floor: {:?}", a.drag_ghost) };
            seen.push(crate::draw::ghost_px(at, o, world_ss).0);
        }
        assert!(seen.windows(2).all(|w| w[1] - w[0] == 1), "on the floor: {seen:?}");
    }

    /// A body can be dragged about the floor (WORLD.C preDragItem: a dead person, as a thing);
    /// someone alive can't.
    #[test]
    #[ignore]
    fn a_body_can_be_dragged() {
        let Some((mut a, _, _)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        a.close_windows();
        let av = a.game.world.get(AVATAR).unwrap();
        let id = (2..256u16)
            .find(|&id| a.game.world.get(id).is_some() && a.game.stats.get(id).is_some_and(|s| !s.dead && !s.immortal))
            .expect("someone");
        let mut it = a.game.world.get(id).unwrap();
        (it.x, it.y, it.z) = (av.x + 64, av.y, av.z);
        a.game.world.set(&a.game.data, id, it);
        look_at(&mut a, 0, 0);
        let mid = |a: &App| on_map(a, id).map(|r| (r[0] + r[2] / 2, r[1] + r[3] * 3 / 4)).unwrap();
        let (from, to) = (mid(&a), floor_by_avatar(&a, 0, -128));
        drag(&mut a, from, to, point_map);
        assert_eq!(a.game.world.get(id).map(|i| (i.x, i.y)), Some((it.x, it.y)), "alive: not carried");
        a.game.receive_hit(id, 0, 2, 999, u8engine::combat::dmg::PIERCE);
        tick(&mut a, 60);
        look_at(&mut a, 0, 0);
        let (from, lay) = (mid(&a), a.game.world.get(id).map(|i| (i.x, i.y)));
        assert_eq!(a.game.can_pick_up(id), Ok(()), "within reach");
        drag(&mut a, from, to, point_map);
        assert_ne!(a.game.world.get(id).map(|i| (i.x, i.y)), lay, "the body moved");
    }

    /// A press that's let go where it was is a click as before: a look, nothing moved; two, a use.
    #[test]
    #[ignore]
    fn a_press_without_a_move_is_still_a_click() {
        let Some((mut a, _, bottle)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        let r = in_pack(&a, bottle).unwrap();
        point_win(&mut a, (r[0] + 3, r[1] + 5));
        a.left_button(true);
        a.left_button(false);
        assert_eq!(in_pack(&a, bottle), Some(r), "not moved");
        assert_eq!(a.pending_look.map(|l| l.0), Some(bottle), "a look to come");
        assert!(a.item_drag.is_none());
        a.left_button(true);
        a.left_button(false);
        assert_eq!(in_pack(&a, bottle), Some(r), "not moved");
        assert!(a.pending_look.is_none(), "a double click: used, no look");
    }

    /// Climbing and containers (Settings, Game): Classic unless chosen, and a change reaches the
    /// game at once and goes into the settings.
    #[test]
    #[ignore]
    fn climbing_is_classic_and_changes_at_once() {
        let Some((mut a, _, _)) = carrying() else { return assert!(std::env::var("U8_DATA").is_err()) };
        a.apply_settings(crate::settings::Settings::default());
        assert!(a.game.world.classic, "Classic by default");
        a.change_setting(crate::panel::Setting::Climbing, 1, true);
        assert!(!a.game.world.classic && !a.current_settings().classic_climbing, "Enhanced at once");
        a.change_setting(crate::panel::Setting::Climbing, 1, true);
        assert!(a.game.world.classic && a.current_settings().classic_climbing);
        // Containers the same way.
        assert!(!a.game.world.roomy_bags, "Classic by default");
        a.change_setting(crate::panel::Setting::Containers, 1, true);
        assert!(a.game.world.roomy_bags && !a.current_settings().classic_containers, "Enhanced at once");
    }
}
