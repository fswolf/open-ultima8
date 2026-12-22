//! Enhanced lighting (ours, not the original's: Settings → Graphics): what gives off light, and
//! where things are. The painter notes each light it draws, at its place in the world, and for
//! each pixel the box of the thing drawn there; the presenter works out the world point each
//! pixel shows ([`on_box`]) and lights it by its distance from each light and the way it faces.

/// A light: where it is in the world (world units), its pool's radius on the screen (game
/// pixels; it lights nothing further off in the world than [`WORLD_PER_PIXEL`] times that), its
/// colour, whether it's a flame (flickers), and what gives it (each flame flickers in its own
/// time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub at: [f32; 3],
    pub r: f32,
    pub rgb: [f32; 3],
    pub flame: bool,
    pub id: u32,
    /// Against a wall (a lamp on it, a fireplace in it): the wall's face, as `(nx, ny, d)`, the
    /// light lighting only what's on its side (`nx x + ny y >= d`), not through it into the room
    /// or the street behind ([`wall_behind`]).
    pub wall: Option<[f32; 3]>,
}

const FIRE: [f32; 3] = [1.0, 0.58, 0.26];
const CANDLE: [f32; 3] = [1.0, 0.74, 0.44];
const LAMP: [f32; 3] = [1.0, 0.88, 0.58];
const LAVA: [f32; 3] = [1.0, 0.38, 0.12];
const BLUE: [f32; 3] = [0.45, 0.55, 1.0];
const RUBY: [f32; 3] = [0.8, 0.12, 0.1];

/// The widest any light's pool is (game pixels).
pub const REACH: i32 = 130;

/// How far off in the world a light still lights things, per game pixel of its pool's radius:
/// what shows inside the pool but lies far behind or below the light (the ground behind a lamp
/// post, the street under a balcony) stays dark. Mirrored in `lightmap.wgsl`.
pub const WORLD_PER_PIXEL: f32 = 4.0;

/// A light stands at least this far over its base (world units), so what lies level with it
/// (the shore round lava, the floor round a fire) faces it.
pub const LIFT: f32 = 16.0;

/// How far over a top a light must be to light it fully (world units): a top level with a light
/// or over it isn't lit (eaves by a wall lamp under them), one just below it a little.
pub const OVER: f32 = 12.0;

/// A shape's light in this frame (lit frames only, by looking at them): its reach in game
/// pixels, colour, whether it flickers, and where in its sprite it sits, down from the top
/// (0 top, 1 bottom).
pub fn of(shape: u32, frame: u32) -> Option<(f32, [f32; 3], bool, f32)> {
    Some(match (shape, frame) {
        (267, _) => (90.0, FIRE, true, 0.6),        // campfire
        (276 | 277, _) => (110.0, FIRE, true, 0.7), // fireplaces
        (318, _) => (110.0, FIRE, true, 0.5),       // fire pit
        (400, 0..=9) => (80.0, FIRE, true, 0.7),    // fire field
        (400, 10..) => (80.0, BLUE, true, 0.7),
        (111, 1..) => (120.0, LAVA, false, 0.5), // lava
        (755, 0..=6) => (70.0, LAVA, false, 0.5),
        (603, 2..=4) => (40.0, LAVA, false, 0.5),           // lava bubbles
        (452, _) => (55.0, CANDLE, true, 0.15),             // candelabra
        (454, 0..=7 | 9..=11) => (40.0, CANDLE, true, 0.1), // candles (8 and 12 aren't lit)
        (454, 13..=15) => (40.0, BLUE, true, 0.1),
        (453, 0..=3 | 9..=11) => (50.0, CANDLE, true, 0.05), // tall candle (4 and 8 aren't lit)
        (453, 5..=7) => (50.0, BLUE, true, 0.05),
        (314 | 317, _) => (80.0, LAMP, false, 0.3), // wall lamps
        (67, 0 | 5) => (130.0, LAMP, false, 0.15),  // street lamp (facing either way): its head
        (805, _) => (45.0, RUBY, false, 0.42),      // the Skull of Quakes' niche: its red stone
        // Sorcery and blasts: the effects sheet (a fireball's burst, a blast, the Explosion
        // spell's ring before its smoke), the flames of a ring of fire, a fireball, the blue gate.
        (578, 0..=17) => (130.0, FIRE, true, 0.5),
        (578, 20..=34) => (110.0, FIRE, true, 0.5),
        (578, 40..=52) => (120.0, FIRE, true, 0.5),
        (230 | 569, _) => (40.0, FIRE, true, 0.6),
        (260, 4) => (60.0, FIRE, true, 0.5),
        (703, 2..) => (100.0, BLUE, false, 0.5),
        _ => return None,
    })
}

/// Lava and flames glow by themselves: drawn as they are, however dark it is (lamps and the
/// skull's stone light round them, but their posts and niches don't glow).
pub fn glows(shape: u32, frame: u32) -> bool {
    shape == 409 || of(shape, frame).is_some_and(|l| ![LAMP, RUBY].contains(&l.1))
}

/// The world point a box `lo`–`hi` (world units) shows at game-screen point `g`: the view looks
/// along (−4, −4, −1) (each step up the screen is a unit up or 8 across the ground), so of the
/// points that project to `g` (`x − y = 4 gx`, `(x + y) / 8 − z = gy`) it's the one nearest
/// the viewer still in the box, on its top or one of its two front faces. A sprite reaching past
/// its box (leaves, a cloak) gets the nearest point of it. Mirrored in `lightmap.wgsl`.
pub fn on_box(lo: [f32; 3], hi: [f32; 3], g: (f32, f32)) -> [f32; 3] {
    let b = [2.0 * g.0 + 4.0 * g.1, -2.0 * g.0 + 4.0 * g.1];
    let enter = ((lo[0] - b[0]) / 4.0).max((lo[1] - b[1]) / 4.0).max(lo[2]);
    let exit = ((hi[0] - b[0]) / 4.0).min((hi[1] - b[1]) / 4.0).min(hi[2]);
    let t = if enter <= exit { exit } else { (enter + exit) / 2.0 };
    let p = [b[0] + 4.0 * t, b[1] + 4.0 * t, t];
    [0, 1, 2].map(|k| p[k].clamp(lo[k], hi[k]))
}

/// The face of a wall a light (its box `lo`–`hi`) stands against, out of the `boxes` drawn (see
/// `Painter::boxes`), as [`Light::wall`]: something at least [`WALL`] high reaching up to the
/// light (or to just under it), along one side of its box and close behind it (within 40: some
/// hang on a trim along the wall).
pub fn wall_behind((lo, hi): ([f32; 3], [f32; 3]), boxes: &[[f32; 8]]) -> Option<[f32; 3]> {
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let behind = |gap: f32| (-8.0..=40.0).contains(&gap);
    boxes.iter().find_map(|b| {
        let (wl, wh) = ([b[0], b[1], b[2]], [b[4], b[5], b[6]]);
        if (wl, wh) == (lo, hi) {
            return None; // (itself)
        }
        // (Up to its height, or up to just under it: lamps hang on the top of a wall.)
        let tall = wh[2] - wl[2] >= WALL && wl[2] <= mid[2] && wh[2] >= lo[2] - 8.0;
        let along = |k: usize| wl[k] <= mid[k] && wh[k] >= mid[k];
        // (Its face toward the light: low x / y, the wall's high side, faces +x / +y.)
        match () {
            _ if !tall => None,
            _ if along(1) && behind(lo[0] - wh[0]) => Some([1.0, 0.0, wh[0]]),
            _ if along(1) && behind(wl[0] - hi[0]) => Some([-1.0, 0.0, -wl[0]]),
            _ if along(0) && behind(lo[1] - wh[1]) => Some([0.0, 1.0, wh[1]]),
            _ if along(0) && behind(wl[1] - hi[1]) => Some([0.0, -1.0, -wl[1]]),
            _ => None,
        }
    })
}

/// How high a thing must be to count as a wall a light stands against (world units).
pub const WALL: f32 = 24.0;

/// The game-screen point of world point `p` (as `crate::project`, unrounded).
pub fn to_screen(p: [f32; 3]) -> (f32, f32) {
    (p[0] / 4.0 - p[1] / 4.0, p[0] / 8.0 + p[1] / 8.0 - p[2])
}

#[cfg(test)]
mod tests {
    /// Fires, lamps and lit candles give light; unlit candles and plain things don't.
    #[test]
    fn what_gives_light() {
        assert!(super::of(276, 3).is_some(), "a fireplace");
        assert!(super::of(314, 0).is_some(), "a wall lamp");
        assert!(super::of(454, 1).is_some() && super::of(454, 8).is_none(), "a candle, lit and not");
        assert!(super::of(453, 4).is_none() && super::of(453, 5).is_some(), "a tall candle");
        assert!(super::of(145, 0).is_none(), "a wall");
        assert!(super::of(805, 0).is_some() && !super::glows(805, 0), "the skull's niche: a red light round it");
        assert!(
            super::glows(578, 45) && super::glows(569, 3) && super::of(578, 60).is_none(),
            "a blast, not its smoke"
        );
        let reach = (0..1000).flat_map(|s| (0..32).filter_map(move |f| super::of(s, f))).map(|l| l.0 as i32).max();
        assert_eq!(reach, Some(super::REACH), "REACH is the furthest");
    }

    /// Lava and fires glow; a lamp's post and a wall don't. Tags keep the height and the glow.
    #[test]
    fn what_glows() {
        assert!(super::glows(409, 3) && super::glows(267, 0) && super::glows(454, 1));
        assert!(!super::glows(67, 0) && !super::glows(145, 0) && !super::glows(454, 8));
    }

    /// Each pixel finds the point of its box it shows: on a floor's top, a wall's front, a
    /// column's top; and back to the same screen point. Past the box, its nearest point.
    #[test]
    fn pixels_find_their_world_points() {
        use super::{on_box, to_screen};
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
        // A floor tile 128 square at height 48: a point on its top.
        let (lo, hi) = ([1000.0, 2000.0, 48.0], [1128.0, 2128.0, 48.0]);
        let p = [1064.0, 2064.0, 48.0];
        assert!(near(on_box(lo, hi, to_screen(p)), p));
        // A wall 32 thick, 128 long, 40 high: its front face (x high) halfway up.
        let (lo, hi) = ([1000.0, 2000.0, 0.0], [1032.0, 2128.0, 40.0]);
        let p = [1032.0, 2060.0, 20.0];
        assert!(near(on_box(lo, hi, to_screen(p)), p), "{:?}", on_box(lo, hi, to_screen(p)));
        // The top of a column, not its far side.
        let (lo, hi) = ([1000.0, 2000.0, 0.0], [1032.0, 2032.0, 80.0]);
        let p = [1010.0, 2020.0, 80.0];
        assert!(near(on_box(lo, hi, to_screen(p)), p));
        // Above a flat thing: the nearest point of it.
        let (lo, hi) = ([1000.0, 2000.0, 0.0], [1032.0, 2032.0, 0.0]);
        let q = on_box(lo, hi, (to_screen([1016.0, 2016.0, 0.0]).0, -500.0));
        assert!((0..3).all(|k| q[k] >= lo[k] && q[k] <= hi[k]));
    }

    /// A lamp on the front of a wall lights the street side only; one standing free, or a
    /// low thing beside it (a bench), anywhere round it.
    #[test]
    fn lights_against_walls_light_their_side() {
        let b = |lo: [f32; 3], hi: [f32; 3]| [lo[0], lo[1], lo[2], 0.0, hi[0], hi[1], hi[2], 0.0];
        let wall = b([1000.0, 2000.0, 48.0], [1032.0, 2256.0, 88.0]); // along y, its face at x 1032
        let lamp = ([1032.0, 2100.0, 72.0], [1064.0, 2196.0, 88.0]);
        assert_eq!(super::wall_behind(lamp, &[wall]), Some([1.0, 0.0, 1032.0]));
        let on_top = ([1032.0, 2100.0, 88.0], [1064.0, 2196.0, 104.0]);
        assert_eq!(super::wall_behind(on_top, &[wall]), Some([1.0, 0.0, 1032.0]), "hung at its top");
        let trim = ([1064.0, 2100.0, 72.0], [1096.0, 2196.0, 88.0]);
        assert_eq!(super::wall_behind(trim, &[wall]), Some([1.0, 0.0, 1032.0]), "on a trim along it");
        let far = ([1100.0, 2100.0, 72.0], [1132.0, 2196.0, 88.0]);
        assert_eq!(super::wall_behind(far, &[wall]), None, "standing free");
        let bench = b([1000.0, 2000.0, 48.0], [1032.0, 2256.0, 56.0]);
        assert_eq!(super::wall_behind(lamp, &[bench]), None, "a bench isn't a wall");
    }
}
