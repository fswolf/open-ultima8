//! Enhanced lighting (ours, not the original's: Settings → Graphics): what gives off light. The
//! painter notes each one it draws; the presenter darkens the world by the hour and lights it
//! round them, a soft round pool on the screen each (added up where they overlap).

/// A light where it was drawn: its middle and the radius of its pool in canvas pixels, its
/// colour, whether it's a flame (flickers), and what gives it (each flame flickers in its own
/// time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub rgb: [f32; 3],
    pub flame: bool,
    pub id: u32,
}

const FIRE: [f32; 3] = [1.0, 0.58, 0.26];
const CANDLE: [f32; 3] = [1.0, 0.74, 0.44];
const LAMP: [f32; 3] = [1.0, 0.88, 0.58];
const LAVA: [f32; 3] = [1.0, 0.38, 0.12];
const BLUE: [f32; 3] = [0.45, 0.55, 1.0];
const RUBY: [f32; 3] = [0.8, 0.12, 0.1];
const SPARK_RED: [f32; 3] = [0.9, 0.2, 0.2];
const SPARK_GOLD: [f32; 3] = [0.75, 0.8, 0.35];

/// The widest any light's pool is (game pixels).
pub const REACH: i32 = 130;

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
        (603, 2..=4) => (40.0, LAVA, false, 0.5), // lava bubbles
        // Candles (CANDLBRA, TALLCAND, CANDLE): in fours, the first of each unlit (their use
        // lights it, the next frame, and puts it out; their anim flickers the other three).
        (452..=454, f) if f % 4 == 0 => return None,
        (452, _) => (55.0, CANDLE, true, 0.15),   // candelabra
        (453, 5..=7) => (50.0, BLUE, true, 0.05), // tall candle, the blue-flamed one
        (453, _) => (50.0, CANDLE, true, 0.05),
        (454, 13..=15) => (40.0, BLUE, true, 0.1), // candle, the blue-flamed one
        (454, _) => (40.0, CANDLE, true, 0.1),
        (314 | 317, _) => (80.0, LAMP, false, 0.3), // wall lamps
        (67, 0 | 5) => (130.0, LAMP, false, 0.6),   // street lamp (facing either way): down its post
        (805, _) => (45.0, RUBY, false, 0.42),      // the Skull of Quakes' niche: its red stone
        // Sorcery and blasts: the effects sheet (a fireball's burst, a blast, the Explosion
        // spell's ring before its smoke), the flames of a ring of fire, a fireball, the blue gate.
        (578, 0..=17) => (130.0, FIRE, true, 0.5),
        (578, 20..=34) => (110.0, FIRE, true, 0.5),
        (578, 40..=52) => (120.0, FIRE, true, 0.5),
        (230 | 569, _) => (40.0, FIRE, true, 0.6),
        (260, 4) => (60.0, FIRE, true, 0.5),
        (703, 2..) => (100.0, BLUE, false, 0.5),
        // The glitter of magic (healing, Restoration, the Blackrock stones, Mordea's match):
        // blue, red and yellow-green twinkles.
        (587, 0..=9) => (40.0, BLUE, true, 0.5),
        (587, 10..=19) => (40.0, SPARK_RED, true, 0.5),
        (587, 20..=29) => (40.0, SPARK_GOLD, true, 0.5),
        _ => return None,
    })
}

/// Lava and flames glow by themselves: drawn as they are, however dark it is (lamps and the
/// skull's stone light round them, but their posts and niches don't glow).
pub fn glows(shape: u32, frame: u32) -> bool {
    lava(shape) || of(shape, frame).is_some_and(|l| ![LAMP, RUBY].contains(&l.1))
}

/// Lava (the pools, their edges, bubbles, the sinking rock): only its hot pixels glow (the
/// edges' and the rock's stone doesn't).
pub fn lava(shape: u32) -> bool {
    matches!(shape, 111 | 409 | 479 | 603 | 755)
}

/// A lava pixel: red, orange or yellow (not stone grey, nor the near-black cracks).
pub fn hot([r, g, b, _]: [u8; 4]) -> bool {
    r >= g && r as i32 >= b as i32 + 60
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
        for (shape, top) in [(452, 11), (453, 11), (454, 15)] {
            for f in 0..=top {
                assert_eq!(
                    super::of(shape, f).is_some(),
                    f % 4 != 0,
                    "{shape} frame {f}: lit unless the first of four"
                );
            }
        }
        assert!(super::of(145, 0).is_none(), "a wall");
        assert!(super::of(805, 0).is_some() && !super::glows(805, 0), "the skull's niche: a red light round it");
        assert!(
            super::glows(578, 45) && super::glows(569, 3) && super::of(578, 60).is_none(),
            "a blast, not its smoke"
        );
        let reach = (0..1000).flat_map(|s| (0..32).filter_map(move |f| super::of(s, f))).map(|l| l.0 as i32).max();
        assert_eq!(reach, Some(super::REACH), "REACH is the furthest");
    }

    /// Lava and fires glow; a lamp's post and a wall don't.
    #[test]
    fn what_glows() {
        assert!(super::glows(409, 3) && super::glows(267, 0) && super::glows(454, 1));
        assert!(!super::glows(67, 0) && !super::glows(145, 0) && !super::glows(454, 8));
        assert!(
            super::glows(479, 4) && super::glows(603, 0) && super::glows(755, 8),
            "lava's edges, bubbles, the rock"
        );
        let spark = |f| super::of(587, f).map(|l| l.1);
        assert_eq!(
            (spark(3), spark(13), spark(23)),
            (Some(super::BLUE), Some(super::SPARK_RED), Some(super::SPARK_GOLD))
        );
        assert!(super::glows(587, 0) && super::glows(587, 29), "magic's glitter");
    }

    /// Of lava, the hot pixels glow (orange, yellow, red), not stone or the near-black cracks.
    #[test]
    fn lava_pixels() {
        for c in [[255, 158, 0], [255, 243, 166], [121, 24, 0], [227, 121, 0]] {
            assert!(super::hot([c[0], c[1], c[2], 255]), "{c:?}");
        }
        for c in [[60, 60, 81], [77, 77, 56], [130, 130, 130], [40, 0, 0], [16, 16, 16]] {
            assert!(!super::hot([c[0], c[1], c[2], 255]), "{c:?}");
        }
    }
}
