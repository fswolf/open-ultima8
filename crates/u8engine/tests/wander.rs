//! People stay near home, as in DOS (claude/npc-wander.md): loitering walks of at most twelve
//! steps by the scripts' walker (LOITER.C, PATHFIND.C), steps tested as ANIMPRIM.C tests them,
//! scripts' walks giving up after the steps they ask, eggs hatching by chance (MONEGG.C).
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;

/// Map 41's stone hall, its two doors standing open, a peasant (707) loitering in it and the
/// Avatar out in the street at `avatar`. None without the game.
fn hall_from(avatar: (i32, i32, i32)) -> Option<(Game, u16)> {
    let mut g = saved(1)?;
    assert!(g.put_avatar(41, avatar));
    g.update(1.0 / 30.0, &Input::default());
    // (Both stand open, along their own length north and south beside the doorways.)
    for at in [(19135, 13823), (19263, 13279)] {
        let door = g.world.objects().find(|&o| g.world.get(o).is_some_and(|i| (i.x, i.y, i.shape) == (at.0, at.1, 68)));
        let b = g.world.entry(g.world.index(door.expect("the hall's doors")).unwrap()).bounds();
        assert!(b.y1 - b.y0 > b.x1 - b.x0, "the door at {at:?} open");
    }
    let egg = u8data::map::Item { x: 19300, y: 13500, z: 48, quality: 707, ..Default::default() };
    let peasant = g.hatch_monster(egg).expect("a peasant");
    Some((g, peasant))
}

fn hall() -> Option<(Game, u16)> {
    hall_from((18100, 13374, 48))
}

/// Ten minutes watched five times a second: farthest east, time on the move, ground covered a
/// second, his x each time he crossed the hall's south wall (y 13830, west of its east end at
/// x 20095). Panics if he's put away.
fn watch(g: &mut Game, p: u16) -> (i32, u32, i32, Vec<i32>) {
    let (mut east, mut moving, mut ground, mut crossed) = (i32::MIN, 0, 0, vec![]);
    let mut last = g.world.get(p).map(|i| (i.x, i.y)).unwrap();
    for _ in 0..600 * 5 {
        for _ in 0..6 {
            g.update(1.0 / 30.0, &Input::default());
            g.take_events();
        }
        let it = g.world.get(p).filter(|_| !g.world.is_void(p)).expect("never put away");
        let at = (it.x, it.y);
        east = east.max(at.0);
        moving += (at != last) as u32;
        ground += (at.0 - last.0).abs().max((at.1 - last.1).abs());
        if (last.1 < 13830) != (at.1 < 13830) && at.0 < 20095 {
            crossed.push(at.0);
        }
        last = at;
    }
    (east, moving / 30, ground / 600, crossed)
}

/// T1. The peasant in the hall goes where DOS's does: never out of the fast area (MOTRAK.C:
/// with the Avatar at 18100, 13374 it ends at x 19968; at 18100, 12918, at x 20480), never put
/// away, on the move half to two thirds of the time at 70 to 100 a second, and through the
/// south doorway only where his steps line him up with it.
#[test]
#[ignore]
fn a_peasant_loitering_in_a_hall_goes_as_in_dos() {
    let mut runs = vec![];
    for (avatar, edge) in [((18100, 13374, 48), 19968), ((18100, 12918, 48), 20480)] {
        let Some((mut g, p)) = hall_from(avatar) else { return };
        let (east, moving, ground, crossed) = watch(&mut g, p);
        println!(
            "Avatar at {avatar:?}: east to {east}, on the move {moving}%, {ground} a second, south door at {crossed:?}"
        );
        runs.push((edge, east, moving, ground, crossed));
    }
    for (edge, east, moving, ground, crossed) in runs {
        assert!(east < edge, "east to {east}");
        assert!((45..=70).contains(&moving), "on the move {moving}%");
        assert!((70..=100).contains(&ground), "{ground} a second");
        assert!(crossed.iter().all(|x| (19200..=19231).contains(x)), "through the south wall at {crossed:?}");
    }
}

/// pathfindToPoint(x, y, z, steps) for `id`: its process.
fn walk_to(g: &mut Game, id: u16, (x, y, z): (i32, i32, i32), steps: u16) -> u16 {
    let mut a = (0x8000_0000u32 | id as u32).to_le_bytes().to_vec();
    [x as u16, y as u16, z as u16, steps].iter().for_each(|v| a.extend(v.to_le_bytes()));
    g.call_intrinsic(0xA1, &a) as u16
}

/// T2. A script's walk at a point behind the hall's long north wall follows the wall and gives
/// up once it has taken the steps the script allowed, not getting there.
#[test]
#[ignore]
fn a_scripts_walk_gives_up_after_its_steps() {
    let Some((mut g, p)) = hall() else { return };
    let (start, to) = (g.world.get(p).map(|i| (i.x, i.y)).unwrap(), (19700, 12900, 48));
    let pid = walk_to(&mut g, p, to, 6);
    let ended = (0..30 * 30).find(|_| {
        g.update(1.0 / 30.0, &Input::default());
        g.take_events();
        !g.vm().unwrap().alive(pid)
    });
    let at = g.world.get(p).map(|i| (i.x, i.y)).unwrap();
    assert!(ended.is_some(), "the walk ends");
    assert!((at.0 - to.0).abs().max((at.1 - to.1).abs()) > 64, "not there: {at:?}");
    assert!((at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 6 * 120, "six steps at most: {start:?} to {at:?}");
}

/// T3. Loitering, each walk is twelve steps at most: between stands, no more than about 1570 of
/// ground covered.
#[test]
#[ignore]
fn a_loiter_walk_is_twelve_steps_at_most() {
    let Some((mut g, p)) = hall() else { return };
    let (mut walked, mut most, mut still, mut last) = (0, 0, 0, g.world.get(p).map(|i| (i.x, i.y)).unwrap());
    for _ in 0..30 * 300 {
        g.update(1.0 / 30.0, &Input::default());
        g.take_events();
        let Some(at) = g.world.get(p).map(|i| (i.x, i.y)) else { break };
        let moved = (at.0 - last.0).abs().max((at.1 - last.1).abs());
        (walked, still) = if moved > 0 { (walked + moved, 0) } else { (walked, still + 1) };
        if still == 6 {
            walked = 0; // (a stand: the walk's over)
        }
        most = most.max(walked);
        last = at;
    }
    println!("longest walk {most}");
    assert!(most <= 1570, "a walk covered {most}");
}

/// T4. A script's hatching goes by the egg's chance: 4 (50 in a hundred) about half the time
/// over 200 tries, 7 (100) always.
#[test]
#[ignore]
fn eggs_hatch_by_chance() {
    let Some((mut g, _)) = hall() else { return };
    let hatched = |g: &mut Game, chance: u16| {
        let egg = u8data::map::Item { x: 19500, y: 13600, z: 48, quality: chance << 11 | 707, ..Default::default() };
        (0..200)
            .filter(|_| match g.hatch_by_chance(egg) {
                Some(id) => {
                    g.world.remove(id);
                    true
                }
                None => false,
            })
            .count()
    };
    let half = hatched(&mut g, 4);
    assert!((70..=130).contains(&half), "chance 4: {half} of 200");
    assert_eq!(hatched(&mut g, 7), 200, "chance 7: always");
}
