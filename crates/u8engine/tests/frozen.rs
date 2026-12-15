//! Things a script moves in steps (doors, sliding walls, stairs, platforms) caught halfway by a
//! map change or a save: finished as their script would have left them, never frozen.
mod common;
use common::*;

type State = (u32, u32, i32, i32, i32, u16);

fn state(g: &Game, id: u16) -> Option<State> {
    g.world.get(id).map(|d| (d.shape, d.frame, d.x, d.y, d.z, d.quality))
}

fn tick(g: &mut Game, n: usize) {
    (0..n).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
}

/// The test save, the Avatar put on `map` beside (x, y, z).
fn at(map: u16, (x, y, z): (i32, i32, i32)) -> Option<Game> {
    let mut g = (3..80).find_map(|m| game(m).filter(|g| g.world.get(AVATAR).is_some()))?;
    g.put_avatar(map, (2000, 2000, 0));
    g.put_avatar(map, (x - 150, y - 8, z));
    tick(&mut g, 5);
    Some(g)
}

/// What a save of `g` (as saving makes it) loads as on its map.
fn reloaded(g: &Game) -> Game {
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let snap = g.finished_snapshot();
    Game::new(GameData::load_save(&dir, Some(&snap)).unwrap(), None, Some(g.map())).unwrap()
}

/// Something `go` starts on `map`, near `near`, moving `watch` (found by `find`): let run to its
/// end, cut short `cut` ticks in by a save, and by leaving the map. Both end as the whole run.
fn cut_short(
    map: u16,
    near: (i32, i32, i32),
    prep: &dyn Fn(&mut Game),
    go: &dyn Fn(&mut Game),
    find: &dyn Fn(&Game) -> u16,
    cut: usize,
    what: &str,
) {
    let Some(mut g) = at(map, near) else { return };
    prep(&mut g);
    let w = find(&g);
    let start = state(&g, w);
    go(&mut g);
    tick(&mut g, 400);
    let whole = state(&g, w);
    assert_ne!(whole, start, "{what} moved");
    let ends = |g: &Game| g.world.objects().any(|i| state(g, i) == whole);
    // A save made halfway.
    let mut g = at(map, near).unwrap();
    prep(&mut g);
    go(&mut g);
    tick(&mut g, cut);
    let mid = state(&g, w);
    assert!(mid != start && mid != whole, "{what} halfway: {mid:?}");
    assert!(ends(&reloaded(&g)), "{what} saved halfway loads as {whole:?}");
    assert_eq!(state(&g, w), mid, "(the game goes on as it was)");
    // The map left halfway.
    let mut g = at(map, near).unwrap();
    prep(&mut g);
    go(&mut g);
    tick(&mut g, cut);
    g.put_avatar(if map == 39 { 40 } else { 39 }, (12000, 12000, 0));
    g.put_avatar(map, (near.0 - 150, near.1 - 8, near.2));
    assert_eq!(state(&g, w), whole, "{what}, its map left halfway");
}

/// T1: the wall switch on the castle map (shut first: the test save has it open). Its wall
/// steps frames 0 to 4, then is the open wall (791).
#[test]
#[ignore]
fn a_sliding_wall_cut_short_ends_open() {
    let wall = |g: &Game| {
        g.world
            .objects()
            .find(|&i| g.world.get(i).is_some_and(|it| (it.x, it.y) == (2879, 4639) && it.shape / 2 == 395))
            .unwrap()
    };
    let switch = |g: &mut Game| _ = g.trigger(4386, u8engine::usecode::event::USE);
    let shut = |g: &mut Game| {
        if g.world.get(wall(g)).is_some_and(|it| it.shape == 791) {
            switch(g);
            tick(g, 60);
        }
        assert_eq!(state(g, wall(g)).map(|s| (s.0, s.1)), Some((790, 0)), "shut");
    };
    cut_short(40, (2719, 4671, 16), &shut, &switch, &wall, 16, "sliding wall");
    let Some(mut g) = at(40, (2719, 4671, 16)) else { return };
    shut(&mut g);
    switch(&mut g);
    tick(&mut g, 60);
    assert_eq!(state(&g, wall(&g)).map(|s| (s.0, s.1)), Some((791, 0)));
}

/// T2: a stair the catacombs' plate 5025 lowers (in steps of 2, a wait of 5 between), and a
/// platform used (sinking 2 at a time to 16).
#[test]
#[ignore]
fn a_stair_and_a_platform_cut_short_end_where_their_scripts_leave_them() {
    let press = |g: &mut Game| _ = g.trigger_with(5025, u8engine::usecode::event::GOT_HIT, &[1, 0]);
    cut_short(54, (14751, 5567, 16), &|_| {}, &press, &|_| 18057, 7, "stair");
    let ride = |g: &mut Game| _ = g.trigger(18140, u8engine::usecode::event::USE);
    cut_short(54, (13567, 7423, 56), &|_| {}, &ride, &|_| 18140, 20, "platform");
}

/// T3: every kind of door on the castle map, and tower doors (maps 37 and 44), left halfway
/// through their swing: the swing ends; and the door works again.
#[test]
#[ignore]
fn a_door_left_mid_swing_ends_its_swing() {
    let use_it = |g: &mut Game, d| _ = g.trigger(d, u8engine::usecode::event::USE);
    let Some(mut g) = at(40, (2000, 2000, 0)) else { return };
    let mut doors: Vec<(u16, u16)> = vec![(37, 32738), (37, 32760), (44, 18970), (44, 18971)];
    let mut kinds = std::collections::BTreeMap::new();
    for d in g.world.objects() {
        let it = g.world.get(d).unwrap();
        if [68, 69].contains(&it.shape) && it.quality & 0x400 == 0 {
            kinds.entry((it.shape, it.quality & 0x300)).or_insert(d);
        }
    }
    assert!(kinds.len() >= 6, "the castle's kinds of door: {kinds:?}");
    doors.extend(kinds.into_values().map(|d| (40, d)));
    for (map, d) in doors {
        g.put_avatar(map, (2000, 2000, 0));
        let s = g.world.get(d).unwrap();
        assert!([68, 69, 340, 342].contains(&s.shape), "door {d} on map {map}");
        g.put_avatar(map, (s.x - 400, s.y - 8, s.z)); // (out of its swing)
        let start = state(&g, d);
        use_it(&mut g, d);
        tick(&mut g, 90);
        let swung = state(&g, d);
        assert_ne!(swung, start, "{d} swung");
        use_it(&mut g, d);
        tick(&mut g, 90);
        assert_eq!(state(&g, d), start, "{d} and back");
        use_it(&mut g, d);
        tick(&mut g, 8);
        assert!(state(&g, d).is_some_and(|s| s.0 == 114 || s.0 == 341), "{d} mid-swing");
        g.put_avatar(if map == 39 { 40 } else { 39 }, (12000, 12000, 0));
        g.put_avatar(map, (s.x - 400, s.y - 8, s.z)); // (out of its swing)
        assert_eq!(state(&g, d), swung, "{d} ended its swing");
        use_it(&mut g, d);
        tick(&mut g, 90);
        assert_eq!(state(&g, d), start, "{d} works again");
    }
}

/// T4: the test save is Ryan's, with the castle dining hall's double door frozen one step
/// into shutting (two swinging doors, no script). It loads shut, and opens.
#[test]
#[ignore]
fn a_save_with_doors_frozen_loads_them_shut() {
    let Some(mut g) = at(40, (13183 - 250, 9215, 48)) else { return };
    let door =
        |g: &Game, x| g.world.objects().find(|&i| g.world.get(i).is_some_and(|it| (it.x, it.y, it.z) == (x, 9215, 48)));
    let (a, b) = (door(&g, 13183).unwrap(), door(&g, 13055).unwrap());
    assert_eq!(
        (state(&g, a), state(&g, b)),
        (Some((69, 3, 13183, 9215, 48, 0)), Some((69, 2, 13055, 9215, 48, 0x200)))
    );
    g.trigger(a, u8engine::usecode::event::USE);
    tick(&mut g, 90);
    assert_eq!(state(&g, a).map(|s| (s.0, s.5)), Some((68, 0x100)), "and opens");
}

/// T5: what goes on for good (fires and lava here are only their ambient sound: the endless
/// script found is a missile trap's, MISSTRAP, in the catacombs) isn't finished: leaving its
/// map drops it at the cap, and coming back starts it again.
#[test]
#[ignore]
fn an_endless_script_starts_again_when_its_map_is_come_back_to() {
    let Some(mut g) = at(54, (13855, 5503, 32)) else { return };
    let trap = g.world.objects().find(|&i| g.world.get(i).is_some_and(|it| it.shape == 696 && it.x == 13855)).unwrap();
    let going = |g: &mut Game| g.vm().unwrap().describe().iter().any(|l| l.contains(&format!("item {trap} ")));
    tick(&mut g, 30);
    assert!(going(&mut g), "it goes");
    let _ = g.finished_snapshot();
    assert!(going(&mut g), "a save doesn't stop it");
    assert!(g.finish_things().contains(&696), "its script never ends");
    g.put_avatar(40, (12000, 12000, 0));
    assert!(!going(&mut g), "dropped with the map");
    g.put_avatar(54, (13855 - 150, 5503 - 8, 32));
    tick(&mut g, 30);
    assert!(going(&mut g), "and goes again");
}
