//! The original's mouse: the pointer is an arrow out from where the Avatar stands. Its direction
//! is where to go, where it is how: close = careful step, far out = run, between = walk
//! (both buttons: jump). In combat stance the arrows are red: towards where the Avatar faces
//! advances, away retreats.
use std::path::Path;
use u8data::{palette::Palette, shape::Shape};
use u8render::upscale;
use winit::{
    event_loop::ActiveEventLoop,
    window::{Cursor, CursorIcon, CustomCursor, Window},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    Short,
    Medium,
    Long,
}

/// Where a finger (or the pad's pointer brought home) is the Avatar's arrow: his feet, this far
/// (world z) above his base.
pub const FEET_UP: i32 = 6;
/// A finger's arrow is short this close at least (past his figure).
const SHORT_AT_LEAST: f32 = 28.0;

/// A finger held at (dx, dy) game pixels from his feet in a vw×vh view (touch is ours, not the
/// original's): (screen sector, reach), in 45-degree slices with up-down counted double; short
/// within an eighth of the view, long past 0.4 of it.
pub fn touch_aim(dx: i32, dy: i32, (vw, vh): (u32, u32)) -> (usize, Reach) {
    let (x, y) = (dx as f32, dy as f32 * 2.0);
    let sector = ((x.atan2(-y).to_degrees() + 360.0 + 22.5) / 45.0) as usize % 8;
    let (vw, vh) = (vw as f32, vh as f32);
    let short = (vw / 8.0).min(vh / 6.0).max(SHORT_AT_LEAST);
    let medium = (vw * 0.4).min(vh * 0.4).max(short * 2.4);
    let d = (dx as f32).hypot(dy as f32);
    (sector, [Reach::Short, Reach::Medium, Reach::Long][(d >= short) as usize + (d >= medium) as usize])
}

/// The pointer at (x, y) game pixels in a w×h view, as the original reads it (U8POINT.C
/// getFrame, calcErection): from a fixed point, the view's middle 14 down ((160, 114) at
/// 320×200: a point on the screen, not his feet, which are 8 below it, as in DOS); the way by
/// the slope dy·8/dx in whole numbers: up or down from 12 either way, left or right within 2,
/// slanted between; careful steps within 30 across and 25 up or down of the point, a walk
/// between, a run out past [`RUN_AT`]. Returns (screen sector 0–7, clockwise from up, reach).
pub fn aim((x, y): (i32, i32), (w, h): (i32, i32)) -> (usize, Reach) {
    let (dx, dy) = (x - w / 2, y - (h / 2 + 14));
    let sector = match if dx == 0 { 12 } else { dy * 8 / dx } {
        s if s.abs() >= 12 => 4 * (dy > 0) as usize,
        s if s < -2 => 1 + 4 * (dx < 0) as usize,
        s if s > 2 => 3 + 4 * (dy <= 0) as usize,
        _ => 2 + 4 * (dx < 0) as usize,
    };
    // How far out a run starts each way (across, up, down): DOS's, or less in a small view.
    // (Never inside the careful box, however small the view.)
    let edge = |d: i32, to_edge: i32| d.min(to_edge * RUN_SHARE.0 / RUN_SHARE.1).max(31);
    let (rx, up, down) = (edge(RUN_AT.0, w / 2), edge(RUN_AT.1, h / 2 + 14), edge(RUN_AT.2, h / 2 - 14));
    let reach = if dx.abs() >= rx || dy <= -up || dy >= down {
        Reach::Long
    } else if dx.abs() <= 30 && dy.abs() <= 25 {
        Reach::Short
    } else {
        Reach::Medium
    };
    (sector, reach)
}

/// Where a run starts (across, up, down from the pointer's point), as DOS's 320×200 has it: in
/// the band 10 in from each edge (x below 10 or past 310, y below 10 or past 190). The same
/// distance on the map in a bigger view, so the pointer needn't go to the window's edge.
pub const RUN_AT: (i32, i32, i32) = (151, 105, 77);
/// In a view too small for that, a run starts this share of the way to its edge (ours: DOS's
/// band, at the window's very edge, is easily missed in a window).
const RUN_SHARE: (i32, i32) = (3, 4);

/// U8 facing (0 = NE … 7 = N) for a screen sector.
pub fn facing(sector: usize) -> usize {
    (sector + 7) % 8
}

/// U8MOUSE.SHP: 0–23 blue arrows (8 per reach, by sector), then dots, combat arrows, hand, quill….
pub fn arrow(sector: usize, reach: Reach) -> usize {
    reach as usize * 8 + sector
}

/// U8MOUSE.SHP 25–32: the red combat arrows, one per sector.
/// The targeting cursor (scripts asking the player to pick something).
pub const TARGET: usize = 34;
/// The red cross: out of reach.
pub const CROSS: usize = 40;
/// The blue dot: the pad's pointer where there's no arrow (menus, a free camera).
pub const DOT: usize = 24;

pub fn combat_arrow(sector: usize) -> usize {
    25 + sector
}

/// The game's cursors as OS cursors (drawn by the compositor, so moving the mouse never redraws).
pub struct Cursors {
    shape: Shape,
    pal: Palette,
    made: Vec<Option<CustomCursor>>,
    style: (u32, bool),
    shown: Option<Option<usize>>,
}

impl Cursors {
    pub fn load(data: &Path, pal: &Palette) -> Option<Self> {
        let d = std::fs::read(u8data::find_file(data, "STATIC/U8MOUSE.SHP").ok()?).ok()?;
        let shape = u8data::shape::parse_shape(&d).map_err(|e| eprintln!("no game cursors: {e}")).ok()?;
        Some(Self { made: vec![None; shape.len()], shape, pal: pal.clone(), style: (0, false), shown: None })
    }

    /// Cursor `frame` as a sprite `ss` times the size, for the overlay (the pad's pointer, which
    /// the system cursor can't follow everywhere).
    pub fn sprite(&self, frame: usize, ss: u32) -> Option<u8render::Sprite> {
        let f = self.shape.get(frame).filter(|f| f.width > 0 && f.height > 0)?;
        let rgba = upscale::nearest(&f.to_rgba(&self.pal, None), f.width, f.height, ss);
        let (x, y) = (f.xoff.max(0) * ss as i32, f.yoff.max(0) * ss as i32);
        Some(u8render::Sprite::new(f.width * ss, f.height * ss, x, y, rgba))
    }

    /// Show cursor `frame` (None: the system arrow) at `scale`, smoothed with xBRZ or not.
    pub fn show(&mut self, el: &ActiveEventLoop, win: &Window, frame: Option<usize>, scale: u32, smooth: bool) {
        if self.style != (scale, smooth) {
            self.style = (scale, smooth);
            self.made.iter_mut().for_each(|c| *c = None);
            self.shown = None;
        }
        if self.shown == Some(frame) {
            return;
        }
        self.shown = Some(frame);
        let cursor = frame.and_then(|i| {
            if self.made.get(i)?.is_none() {
                let f = self.shape.get(i).filter(|f| f.width > 0 && f.height > 0)?;
                let rgba = f.to_rgba(&self.pal, None);
                let up = if smooth { upscale::xbrz } else { upscale::nearest };
                let s = scale.clamp(1, 6);
                let src = CustomCursor::from_rgba(
                    up(&rgba, f.width, f.height, s),
                    (f.width * s) as u16,
                    (f.height * s) as u16,
                    (f.xoff.max(0) as u32 * s) as u16,
                    (f.yoff.max(0) as u32 * s) as u16,
                )
                .ok()?;
                self.made[i] = Some(el.create_custom_cursor(src));
            }
            self.made[i].clone()
        });
        win.set_cursor(cursor.map_or(Cursor::Icon(CursorIcon::Default), Cursor::Custom));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pointer places at 320×200 against the way DOS went (each checked there by where he
    /// went): the arrow's facing and reach.
    #[test]
    fn steering_is_the_originals() {
        let v = (320, 200);
        let at = |x, y| {
            let (s, r) = aim((x, y), v);
            (facing(s), r)
        };
        let walks = [((240, 60), 0), ((240, 114), 1), ((215, 165), 2), ((160, 170), 3)];
        let more = [((100, 154), 4), ((70, 114), 5), ((80, 74), 6), ((160, 50), 7)];
        for (p, f) in walks.into_iter().chain(more) {
            assert_eq!(at(p.0, p.1), (f, Reach::Medium), "{p:?}");
        }
        for (p, f) in [((312, 38), 0), ((315, 114), 1), ((312, 190), 2)] {
            assert_eq!(at(p.0, p.1), (f, Reach::Long), "{p:?}");
        }
        assert_eq!(at(184, 98), (0, Reach::Short));
        // The edges: the careful box 30 either side and 25 up and down; a run from 3/4 of the
        // way out at this size (DOS: the band 10 in from the edges).
        assert_eq!((at(190, 139).1, at(191, 114).1, at(160, 140).1), (Reach::Short, Reach::Medium, Reach::Medium));
        assert_eq!(
            (at(41, 100).1, at(40, 100).1, at(279, 100).1, at(280, 100).1),
            (Reach::Medium, Reach::Long, Reach::Medium, Reach::Long)
        );
        assert_eq!(
            (at(160, 30).1, at(160, 29).1, at(160, 177).1, at(160, 178).1),
            (Reach::Medium, Reach::Long, Reach::Medium, Reach::Long)
        );
        // A bigger view: a run as far out on the map as DOS's, not at the window's edge.
        let big = |x, y| aim((x, y), (1280, 720)).1;
        assert_eq!(
            (big(640, 360), big(640 + 150, 374), big(640 + 151, 374)),
            (Reach::Short, Reach::Medium, Reach::Long)
        );
        assert_eq!(
            (big(640, 374 - 104), big(640, 374 - 105), big(640, 374 + 77)),
            (Reach::Medium, Reach::Long, Reach::Long)
        );
        // Screen right walks like the right arrow key (facing 1), up like the up key (7).
        assert_eq!((facing(2), facing(0)), (1, 7));
        assert_eq!(arrow(2, Reach::Long), 18);
    }
}
