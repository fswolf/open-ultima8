//! Lava and mushrooms as the original has them (checked against two reports from another U8
//! project; claude/lava-and-mushrooms.md). Lava (CLRLAVA, shape 409) is floor 8 below the rock on
//! map 12: walking onto it is an ordinary step down, and its own script hurts (frame 32 or less)
//! or kills (over 32). Holding a direction never makes a path, so a walk along the shore stays on
//! the rock (ANIMPRIM.C's sideways tries apart). A mushroom (LITLMUSH, class 465) takes 3 hit
//! points once, at the bite, and starts the colour trip (global bit 234), which ends by itself
//! (MOREFOOD's trip): nothing drains while it runs.
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;

const LAVA: u32 = 409;
const TRIP: usize = 234;

fn at(g: &Game) -> (i32, i32, i32) {
    g.world.get(AVATAR).map(|a| (a.x, a.y, a.z)).unwrap()
}

fn hp(g: &Game) -> i16 {
    g.stats.get(AVATAR).unwrap().hp
}

/// The lava floor tiles on the map: (far corner x, y, top z, frame). A tile covers the 128
/// by 128 back from its corner.
fn lava(g: &Game) -> Vec<(i32, i32, i32, u32)> {
    let it = |id| g.world.get(id).filter(|i| i.shape == LAVA);
    g.world.objects().filter_map(it).map(|i| (i.x, i.y, i.z, i.frame)).collect()
}

fn on(tiles: &[(i32, i32, i32, u32)], (x, y, z): (i32, i32, i32)) -> bool {
    tiles.iter().any(|&(tx, ty, tz, _)| x > tx - 128 && x <= tx && y > ty - 128 && y <= ty && z == tz)
}

/// Facing `d` (0 north, 2 east…): a unit step.
fn step(d: usize) -> (i32, i32) {
    [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)][d]
}

fn lava_map() -> Option<Game> {
    let mut g = saved(10)?;
    assert!(g.put_avatar(12, (15680, 24768, 8)));
    Some(g)
}

/// T1. Walking east off the rock he steps down onto the lava, is hurt 2 to 4 and staggers. Held
/// along the shore (a way that stays on rock), he never gets onto it.
#[test]
#[ignore]
fn lava_hurts_and_a_walk_along_the_shore_stays_off_it() {
    let Some(mut g) = lava_map() else { return };
    let tiles = lava(&g);
    let (before, east, still) = (hp(&g), Input { dir: Some(2), ..Input::default() }, Input::default());
    let (mut stood, mut staggered) = (false, false);
    for _ in 0..60 {
        g.update(1.0 / 30.0, if stood { &still } else { &east });
        stood |= on(&tiles, at(&g));
        staggered |= stood && g.avatar.as_ref().unwrap().action() == u8data::anim::action::STUMBLE;
    }
    assert!(stood, "he stepped down onto the lava");
    let lost = before - hp(&g);
    assert!((2..=4).contains(&lost), "hurt 2 to 4 once: {lost}");
    assert!(staggered, "and staggered");

    // The shore: rock spots beside the lava (on the rock, 8 up), each walked for 45 ticks (about
    // 600 units) every way whose straight line keeps clear of the lava by his width.
    let near = |(x, y): (i32, i32), r: i32| {
        tiles.iter().any(|&(tx, ty, ..)| x > tx - 128 - r && x <= tx + r && y > ty - 128 - r && y <= ty + r)
    };
    let mut spots = vec![];
    for y in (23700..25000).step_by(96) {
        for x in (14900..16400).step_by(96) {
            if !near((x, y), 0)
                && near((x, y), 64)
                && g.put_avatar(12, (x, y, 8))
                && g.world.floor_under(AVATAR) == Some(8)
            {
                spots.push((x, y));
            }
        }
    }
    let mut walks = 0;
    for &(sx, sy) in &spots {
        for d in 0..8 {
            let (dx, dy) = step(d);
            if (0..=20).any(|k| near((sx + dx * 30 * k, sy + dy * 30 * k), 32)) {
                continue; // (heads for the lava)
            }
            let Some(mut g) = saved(10) else { return };
            if !g.put_avatar(12, (sx, sy, 8)) {
                continue;
            }
            walks += 1;
            for _ in 0..45 {
                g.update(1.0 / 30.0, &Input { dir: Some(d), ..Input::default() });
                assert!(!on(&tiles, at(&g)), "from {:?} facing {d}: on the lava at {:?}", (sx, sy), at(&g));
            }
        }
    }
    assert!(walks >= 6, "enough walks along the shore: {walks}");
}

/// T2. Deep lava kills: a walk north-east ends on lava there, and kept on it he dies.
#[test]
#[ignore]
fn deep_lava_kills() {
    let Some(mut g) = lava_map() else { return };
    let tiles = lava(&g);
    for _ in 0..40 {
        g.update(1.0 / 30.0, &Input { dir: Some(1), ..Input::default() });
    }
    assert!(on(&tiles, at(&g)), "on the lava at {:?}", at(&g));
    for _ in 0..200 {
        g.update(1.0 / 30.0, &Input::default());
    }
    assert!(g.stats.get(AVATAR).unwrap().dead, "dead");
}

/// The mushroom map (40): the Avatar by the first mushroom, at 30 hit points, the trip off.
/// The mushrooms in reach, nearest first.
fn by_mushrooms() -> Option<(Game, Vec<u16>)> {
    let mut g = saved(10)?;
    g.put_avatar(40, (11583 - 64, 12639, 48));
    let mut shrooms: Vec<u16> =
        g.world.objects().filter(|&id| g.world.get(id).is_some_and(|i| i.shape == 465)).collect();
    shrooms.sort_by_key(|&id| g.world.get(id).map(|i| (i.x - 11583).abs() + (i.y - 12639).abs()));
    g.stats.get_mut(AVATAR)?.hp = 30;
    g.vm()?.set_global_bits(TRIP, 1, 0);
    Some((g, shrooms))
}

/// Eat mushrooms until one starts the trip (12 times in 16): each bite takes 3 or nothing.
fn eat_till_trip(g: &mut Game, shrooms: &[u16]) -> bool {
    for &m in shrooms {
        let before = hp(g);
        assert!(g.trigger(m, u8engine::usecode::event::USE));
        g.update(1.0 / 30.0, &Input::default());
        let tripping = g.vm().unwrap().global_bits(TRIP, 1) == 1;
        assert_eq!(before - hp(g), if tripping { 3 } else { 0 }, "a bite takes 3, with the trip");
        if tripping {
            return true;
        }
    }
    false
}

/// T3. Eaten at 30 he has 27 the next tick and the trip is on; it ends by itself, and nothing
/// else is lost while it runs (4,000 ticks, no fighting).
#[test]
#[ignore]
fn a_mushroom_bites_once_and_the_trip_ends() {
    let Some((mut g, shrooms)) = by_mushrooms() else { return };
    assert!(eat_till_trip(&mut g, &shrooms), "one of them started the trip");
    assert_eq!(hp(&g), 27);
    let mut ended = None;
    for t in 0..4000 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
        assert!(hp(&g) >= 27, "nothing drains: {} at tick {t}", hp(&g));
        if ended.is_none() && g.vm().unwrap().global_bits(TRIP, 1) == 0 {
            ended = Some(t);
        }
    }
    assert!(ended.is_some(), "the trip ended by itself");
}

/// T4. Known fault: saved during a trip and loaded, the trip's script isn't kept (our saves don't
/// keep running scripts; DOS keeps them in KERNEL.DAT), so bit 234 stays set for good and no
/// mushroom starts a trip again. Not fixed here: it waits on the decision about keeping running
/// scripts in saves (the same fault as claude/door-freeze.md).
#[test]
#[ignore = "known fault: running scripts aren't saved (bit 234 stays set after a load)"]
fn a_trip_saved_and_loaded_still_ends() {
    use u8data::save::Save;
    let Some((mut g, shrooms)) = by_mushrooms() else { return };
    assert!(eat_till_trip(&mut g, &shrooms));
    for _ in 0..60 {
        g.update(1.0 / 30.0, &Input::default());
    }
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let back = Save::parse(&g.snapshot().to_bytes()).unwrap();
    let gd = GameData::load_save(&dir, Some(&back)).unwrap();
    let scripts = Scripts::load(&dir, &gd).ok();
    let mut g = Game::new(gd, scripts, None).unwrap();
    let ended = (0..6000).any(|_| {
        g.update(1.0 / 30.0, &Input::default());
        g.vm().unwrap().global_bits(TRIP, 1) == 0
    });
    assert!(ended, "the trip ends after a load too");
}
