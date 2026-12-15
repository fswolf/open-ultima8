//! Mending saves that hold a thing frozen halfway (made before scripts going for things were
//! finished on leaving a map and on saving: see `Vm::finish_things`). Two kinds, worked out
//! from the scripts:
//! - A door's swing (DOOR_NS and DOOR_EW, the function their use spawns) swaps the door for a
//!   swinging door (shape 114, or 341 for tower doors), shows two more frames, then swaps in
//!   the open or shut door, moved by a step if it hangs that way, and flips quality bit 0x100.
//!   A swinging door has no script: left so, it can't be used again. The door it was is in its
//!   frame and quality; it's mended to how its swing would have ended.
//! - A sliding wall (SLIDER) steps its shut shape through frames 1 to 4 before swapping in the
//!   open one, and back down to 0 when shutting. What starts it looks for frame 0 or the open
//!   shape: one left at frames 1 to 3 goes back to 0.
use u8data::map::Item;

/// Sliding walls' shut shapes.
const SLIDERS: [u32; 6] = [194, 135, 515, 516, 790, 789];

/// `it` as it should be if a save left it frozen halfway, else as it is.
pub fn mend(it: Item) -> Item {
    match it.shape {
        114 | 0x155 => was(&it).map_or(it, |w| swung(&it, &w)),
        s if SLIDERS.contains(&s) && (1..=3).contains(&it.frame) => Item { frame: 0, ..it },
        _ => it,
    }
}

/// The door a swinging door `it` was before its swing (None if its frame and quality fit no
/// swing: map 223 ships two that way, left alone).
fn was(it: &Item) -> Option<Item> {
    let (k, g) = (it.frame / 9, it.frame % 9 / 3);
    let (h, o) = (it.quality & 0x200 != 0, it.quality & 0x100 != 0);
    let ns = match (h, o, g) {
        (true, true, 0) | (false, false, 1) | (true, false, 2) | (false, true, 2) => true,
        (true, false, 0) | (false, true, 1) | (true, true, 2) | (false, false, 2) => false,
        _ => return None,
    };
    let tower = it.shape == 0x155;
    let shape = match (ns, tower) {
        (true, false) => 68,
        (false, false) => 69,
        (true, true) => 0x154,
        (false, true) => 0x156,
    };
    // (Where it swings from; the frame's low bit isn't kept: as most shipped doors have it.)
    let (x, y) = match (ns, h, o) {
        (true, true, true) => (it.x - 0x60, it.y),
        (false, false, true) => (it.x, it.y - 0x60),
        _ => (it.x, it.y),
    };
    let low = if o { !ns } else { !h };
    Some(Item { shape, frame: k * 2 + low as u32, x, y, ..*it })
}

/// `now` (mid-swing) as the swing of `was` (the door before it) leaves it.
fn swung(now: &Item, was: &Item) -> Item {
    let (hinge, open) = (was.quality & 0x200 != 0, was.quality & 0x100 != 0);
    let tower = was.shape >= 0x154;
    let (mut x, mut y, mut frame) = (was.x, was.y, was.frame);
    let shape = if matches!(was.shape, 68 | 0x154) {
        frame += (hinge != open) as u32;
        match (hinge, open) {
            (true, true) => x += 0x60,
            (false, false) => y -= 0x60,
            _ => {}
        }
        if tower {
            0x156
        } else {
            69
        }
    } else {
        frame = (frame as u16).wrapping_sub((hinge == open) as u16) as u32; // (a word in the script)
        match (hinge, open) {
            (true, false) => x -= 0x60,
            (false, true) => y += 0x60,
            _ => {}
        }
        if tower {
            0x154
        } else {
            68
        }
    };
    Item { shape, frame, x, y, z: was.z, quality: was.quality ^ 0x100, ..*now }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ryan's slots 2 and 6: the castle dining hall's double door, frozen one step into
    /// shutting, mends to how it ships.
    #[test]
    fn frozen_doors_and_walls_mend() {
        let at = |shape, frame, x, quality| Item { shape, frame, x, y: 9215, z: 48, quality, ..Default::default() };
        let key = |it: Item| (it.shape, it.frame, it.x, it.y, it.z, it.quality);
        assert_eq!(key(mend(at(114, 16, 13183, 0x100))), (69, 3, 13183, 9215, 48, 0));
        assert_eq!(key(mend(at(114, 10, 13055, 0x300))), (69, 2, 13055, 9215, 48, 0x200));
        assert_eq!(key(mend(at(114, 0, 13055, 0))), (114, 0, 13055, 9215, 48, 0), "map 223's, as shipped");
        assert_eq!(key(mend(at(790, 2, 2879, 0))).1, 0, "a wall halfway");
        assert_eq!(key(mend(at(790, 4, 2879, 0))).1, 4, "(4: the last step before it opens)");
        // Every swing ends where the mend puts it: a door, swung, frozen at each step, mends.
        for (shape, h, o) in
            [68, 69, 0x154, 0x156].into_iter().flat_map(|s| [(s, 0, 0), (s, 0, 1), (s, 1, 0), (s, 1, 1)])
        {
            let quality = (h << 9 | o << 8) as u16;
            let low = if o == 1 { matches!(shape, 69 | 0x156) } else { h == 0 };
            let door = Item { shape, frame: 2 + low as u32, x: 5000, y: 5000, quality, ..Default::default() };
            let end = swung(&door, &door);
            let ns = matches!(shape, 68 | 0x154);
            let (stage, dir) = match (ns, h == 1, o == 1) {
                (true, true, true) => (0, 1),
                (true, false, false) => (1, -1),
                (true, ..) => (2, -1),
                (false, true, false) => (0, -1),
                (false, false, true) => (1, 1),
                (false, ..) => (2, 1),
            };
            let first = 9 + stage * 3 + if dir < 0 { 2 } else { 0 };
            let (dx, dy) = match (ns, h == 1, o == 1) {
                (true, true, true) => (0x60, 0),
                (false, false, true) => (0, 0x60),
                _ => (0, 0),
            };
            for step in 0..3 {
                let mid = Item {
                    shape: if shape >= 0x154 { 0x155 } else { 114 },
                    frame: (first + step * dir) as u32,
                    x: door.x + dx,
                    y: door.y + dy,
                    ..door
                };
                assert_eq!(key(mend(mid)), key(end), "{shape} h{h} o{o} step {step}");
            }
        }
    }
}
