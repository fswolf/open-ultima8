//! People's routines: scripted walks, schedules, routes, sleeping, made actors.
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;

#[test]
#[ignore]
fn scripted_walks_arrive_or_give_up() {
    use u8engine::npc::Walk;
    let Some(mut g) = game(40) else { return };
    let start = g.world.get(AVATAR).unwrap();
    // Somewhere the Avatar can reach (south-east, as in the walking test).
    let mut w = Walk::new(1, AVATAR, (start.x + 120, start.y + 90, start.z), 0);
    let done = (0..600).find_map(|_| {
        let r = w.step(&g.data, &mut g.world);
        g.world.tick_acting(&g.data, &[]);
        r
    });
    assert_eq!(done, Some(true));
    let end = g.world.get(AVATAR).unwrap();
    assert!((end.x - (start.x + 120)).abs() <= 48 && (end.y - (start.y + 90)).abs() <= 48);
    // Into a wall: gives up instead of walking forever.
    let mut w = Walk::new(2, AVATAR, (end.x - 4000, end.y - 4000, end.z), 0);
    assert_eq!(
        (0..2000).find_map(|_| {
            let r = w.step(&g.data, &mut g.world);
            g.world.tick_acting(&g.data, &[]);
            r
        }),
        Some(false)
    );
}

#[test]
#[ignore]
fn schedules_move_people_through_the_day() {
    let Some(mut g) = game(40) else { return };
    let mordea = g.world.get(7).expect("Mordea on map 40");
    let still = Input::default();
    // 09:00 → past 20:00 at 30 ticks per second.
    let ticks = (u8engine::game::DAY_SECONDS as f32 * 30.0 * 11.5 / 24.0) as usize;
    for _ in 0..ticks {
        g.update(1.0 / 30.0, &still);
    }
    let later = g.world.get(7).unwrap();
    assert_ne!((mordea.x, mordea.y), (later.x, later.y), "Mordea keeps a different place in the evening");
    assert_eq!(g.scripts.as_ref().unwrap().vm.errors, 0);
}

#[test]
#[ignore]
fn walkers_route_around_walls() {
    use u8data::anim::action;
    use u8engine::{npc::Walk, path, Game};
    let Some(mut g) = game(40) else { return };
    let s = g.world.get(AVATAR).unwrap();
    // Find a spot a straight walk can't reach but a route can (the other side of a wall).
    let straight = |g: &mut Game, to: (i32, i32)| {
        let home = g.world.get(AVATAR).unwrap();
        let mut w = home;
        for _ in 0..200 {
            let (dx, dy) = ((to.0 - w.x).clamp(-8, 8), (to.1 - w.y).clamp(-8, 8));
            match g.world.try_move(AVATAR, dx, dy) {
                Some(p) => {
                    (w.x, w.y, w.z) = p;
                    g.world.set(&g.data, AVATAR, w);
                }
                None => break,
            }
        }
        g.world.set(&g.data, AVATAR, home);
        (w.x - to.0).abs().max((w.y - to.1).abs()) <= 48
    };
    let mut found = None;
    'search: for r in [4, 6, 8, 10, 12] {
        for (dx, dy) in (-r..=r).flat_map(|x| [(x, -r), (x, r), (-r, x), (r, x)]) {
            let to = (s.x + dx * 64, s.y + dy * 64);
            // A route nobody's standing in.
            let route = path::find(&g.world, &g.data, AVATAR, action::WALK, to, 48, true);
            let ends_there = route.is_some_and(|r| (r.end.0 - to.0).abs().max((r.end.1 - to.1).abs()) <= 48);
            if ends_there && !straight(&mut g, to) {
                found = Some(to);
                break 'search;
            }
        }
    }
    let to = found.expect("a spot behind a wall near the start");
    let mut w = Walk::new(1, AVATAR, (to.0, to.1, s.z), 0);
    assert_eq!(
        (0..3000).find_map(|_| {
            let r = w.step(&g.data, &mut g.world);
            g.world.tick_acting(&g.data, &[]);
            r
        }),
        Some(true),
        "walked round to {to:?}"
    );
}

#[test]
#[ignore]
fn route_planning_is_cheap_even_when_hopeless() {
    let Some(g) = game(40) else { return };
    let s = g.world.get(AVATAR).unwrap();
    let t = std::time::Instant::now();
    let _ = u8engine::path::find(&g.world, &g.data, AVATAR, 0, (s.x - 6000, s.y - 6000), 48, false);
    let ms = t.elapsed().as_millis();
    eprintln!("hopeless route search: {ms} ms");
    let limit = if cfg!(debug_assertions) { 1500 } else { 60 };
    assert!(ms < limit, "took {ms} ms");
}

#[test]
#[ignore]
fn mordeas_bed_shows_her_only_while_she_sleeps() {
    // Her schedule moves her once the Avatar is 700 away (still in the fast area); her bed
    // (MORDEABE, 567) must follow, not keep its old look until the Avatar leaves altogether.
    let Some(mut g) = game(40) else { return };
    let bed = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 567)).unwrap();
    let b = g.world.get(bed).unwrap();
    let run = |g: &mut Game, s: f32| (0..(s * 30.0) as usize).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y) = (b.x + 900, b.y);
    g.world.set(&g.data, AVATAR, a);
    for (hour, asleep) in [(11, false), (2, true), (11, false)] {
        let day = g.minutes() / 1440;
        g.set_minutes((day + 1) * 1440 + hour * 60);
        run(&mut g, 3.0);
        let m = g.world.get(7).unwrap();
        let in_bed = (m.x, m.y, m.z) == (b.x, b.y, 0);
        assert_eq!(in_bed, asleep, "at {hour}:00 she's at ({}, {}, {})", m.x, m.y, m.z);
        assert_eq!(g.world.get(bed).unwrap().frame, if asleep { 10 } else { 11 }, "the bed at {hour}:00");
    }
}

#[test]
#[ignore]
fn the_ethereal_stack_and_made_actors() {
    use u8engine::usecode::{Host, Pop, WorldHost};
    let Some(mut g) = game(40) else { return };
    let pack = g.backpack().unwrap();
    let mut h = WorldHost { world: &mut g.world, data: &g.data, stats: &mut g.stats, others: None };
    // Made in the void, a script pops it into a bag: the top of the stack goes, whatever's named.
    let coin = h.create(u8data::map::Item { shape: 143, quality: 5, ..Default::default() }, false);
    assert_eq!(h.ethereal_top(), Some(coin));
    assert_eq!(h.pop_ethereal(Pop::Into(pack)), Some(coin));
    assert_eq!(h.ethereal_top(), None);
    assert_eq!(h.container(coin), Some(pack));
    // createActor: a person in slot 62 (the castle's first free one), off the map till popped.
    assert!(h.create_actor(62, 574, 0));
    assert_eq!(h.ethereal_top(), Some(62));
    assert!(h.world.is_void(62));
    let s = h.stats(62).unwrap();
    assert!((35..=65).contains(&s.hp) && (s.alignment, s.enemies) == (1, 0xE), "a guard's numbers: {s:?}");
    assert_eq!(h.pop_ethereal(Pop::At((12800, 9300, 48))), Some(62));
    assert!(!h.world.is_void(62));
    assert_eq!(g.world.get(62).map(|it| (it.x, it.y)), Some((12800, 9300)));
}

#[test]
#[ignore]
fn actions_carry_people_along() {
    // Scripts walk people with doAnim(walk): each frame steps them 4 × its forward amount, as
    // ScummVM's AnimationTracker does (the crowd leaving the execution walks off this way).
    use u8data::anim::action;
    let Some(mut g) = game(40) else { return };
    let guard = 50;
    let before = g.world.get(guard).unwrap();
    // A way that's open for a while.
    let dirs = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
    let dir = (0..8)
        .find(|&d| {
            (1..6).all(|k| {
                g.world
                    .step_from(
                        guard,
                        (before.x + dirs[d].0 * 32 * (k - 1), before.y + dirs[d].1 * 32 * (k - 1), before.z),
                        dirs[d].0 * 32,
                        dirs[d].1 * 32,
                        true,
                        (u8engine::world::WALK_STEP, u8engine::world::WALK_STEP),
                    )
                    .is_some()
            })
        })
        .expect("room to walk");
    let fwd: i32 =
        g.data.anims.get(before.shape, action::WALK).unwrap().frames[dir].iter().map(|f| 4 * f.ddir as i32).sum();
    assert!(fwd > 0, "a walk goes somewhere");
    g.scripts = None; // (his own routine would have him stand)
    g.world.play(&g.data, guard, action::WALK, dir);
    (0..20).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
    let after = g.world.get(guard).unwrap();
    let moved = (after.x - before.x).abs().max((after.y - before.y).abs());
    assert!(moved > 0 && moved <= fwd, "one walk cycle along facing {dir}: {moved} of {fwd}");
}

#[test]
#[ignore]
fn an_action_ending_in_mid_air_falls() {
    // Jumps (the Crag's acolytes) can end over lower ground: they come down (ScummVM falls an
    // actor whose animation leaves it unsupported).
    use u8data::anim::action;
    let Some(mut g) = game(40) else { return };
    g.scripts = None;
    // Someone with open air above.
    let (id, floor) = (2..256)
        .filter_map(|id| {
            let mut it = g.world.get(id).filter(|_| !g.world.is_void(id))?;
            let floor = it.z;
            it.z += 32;
            g.world.set(&g.data, id, it);
            let clear = g.world.floor_under(id) == Some(floor);
            it.z = floor;
            g.world.set(&g.data, id, it);
            clear.then_some((id, floor))
        })
        .next()
        .expect("someone under the sky");
    let mut it = g.world.get(id).unwrap();
    it.z += 32;
    g.world.set(&g.data, id, it);
    g.world.play(&g.data, id, action::STAND, 0);
    for _ in 0..90 {
        g.update(1.0 / 30.0, &Input::default());
    }
    assert_eq!(g.world.get(id).unwrap().z, floor);
}

#[test]
#[ignore]
fn the_avatar_doesnt_walk_up_onto_tables() {
    // Ryan: the Avatar could stand on a table by walking into it (it climbed 16 a step; ScummVM's
    // walk finds footing within 8). A table in Tenebrae (map 12), walked into from the east.
    let Some(mut g) = game(40) else { return };
    assert!(g.put_avatar(12, (16599 + 64, 15615 - 32, 40)));
    let t = g
        .world
        .objects()
        .find(|&id| g.world.get(id).is_some_and(|it| it.shape == 263 && (it.x, it.y) == (16543, 15647)))
        .unwrap();
    let top = g.world.index(t).map(|i| g.world.entry(i).z1).unwrap();
    for _ in 0..40 {
        if let Some((x, y, z)) = g.world.try_move(AVATAR, -8, 0) {
            let mut a = g.world.get(AVATAR).unwrap();
            (a.x, a.y, a.z) = (x, y, z);
            g.world.set(&g.data, AVATAR, a);
        }
    }
    assert!(g.world.get(AVATAR).unwrap().z < top, "still on the floor");
}

#[test]
#[ignore]
fn walkers_step_as_their_walk_animates() {
    // Ryan: the guards' walk looked off. A scripted walk is whole walk steps (ScummVM's
    // pathfinder: one doAnim a step, the animation moving them): the looping cycle's frame 0
    // (the start from standing) never shows on the way, each frame stays up its action's repeat +
    // 1 ticks, and they only move as a frame says.
    use u8data::anim::action;
    use u8engine::npc::Walk;
    let Some(mut g) = game(40) else { return };
    g.scripts = None;
    let mut walked = 0;
    for id in 2..256u16 {
        let Some(it) = g.world.get(id).filter(|_| !g.world.is_void(id)) else { continue };
        let Some(walk) = g.data.anims.get(it.shape, action::WALK) else { continue };
        let Some(to) = (0..8).find_map(|d| {
            let (dx, dy) = u8engine::geom::DIRS[d];
            let to = (it.x + dx * 256, it.y + dy * 256, it.z);
            u8engine::path::find(&g.world, &g.data, id, action::WALK, (to.0, to.1), 48, true)
                .filter(|r| (r.end.0 - to.0).abs().max((r.end.1 - to.1).abs()) <= 48)
                .map(|_| to)
        }) else {
            continue;
        };
        let mut w = Walk::new(0, id, to, 0);
        let (mut last, mut held, mut holds) = (None, 0, vec![]);
        let done = (0..900).find_map(|_| {
            let r = w.step(&g.data, &mut g.world);
            if let Some((act, _, k)) = g.world.acting(id) {
                assert!(act != action::WALK || k != 0, "shape {} showed frame 0 mid-walk", it.shape);
            }
            g.world.tick_acting(&g.data, &[]);
            let it = g.world.get(id).unwrap();
            if r.is_none() {
                if Some((it.frame, it.x, it.y)) == last {
                    held += 1;
                } else {
                    holds.push(held);
                    held = 1;
                }
                last = Some((it.frame, it.x, it.y));
            }
            r
        });
        assert_eq!(done, Some(true), "NPC {id} (shape {}) walked to {to:?}", it.shape);
        let per = walk.repeat as usize + 1;
        // (Frames, bar the first and the turn about, are up the whole time.)
        let typical = holds.iter().skip(1).filter(|&&h| h == per).count();
        assert!(typical * 2 >= holds.len().saturating_sub(1), "frames held {per} ticks: {holds:?}");
        walked += 1;
        if walked == 3 {
            break;
        }
    }
    assert!(walked > 0, "somebody to walk");
}

#[test]
#[ignore]
fn a_roof_keeps_floors_apart() {
    // Ryan: on the castle roof he could read the Queen's speech from the hall below and hear its
    // fire and clock. Things are on the same floor unless a roof lies between them.
    let Some(mut g) = game(40) else { return };
    let (below, roof) = g
        .world
        .objects()
        .filter(|&id| id != AVATAR && g.world.container(id).is_none())
        .find_map(|id| Some((id, g.world.ceiling(id)?)))
        .expect("something under a roof");
    let it = g.world.get(below).unwrap();
    let at = |z| u8data::map::Item { shape: 1, x: it.x, y: it.y, z, ..Default::default() };
    let up = g.world.add(&g.data, at(roof + 8), true);
    let beside = g.world.add(&g.data, at(it.z), true);
    assert!(!g.world.same_floor(below, up) && !g.world.same_floor(up, below), "the roof's between");
    assert!(g.world.same_floor(below, beside), "the same room");
}

#[test]
#[ignore]
fn people_stay_put_until_the_hour_turns() {
    // Ryan: Corinth (NPC 15, map 7) wasn't home. Arriving from a loaded game ran everyone's
    // schedule at once, so at 9 o'clock he was sent to his daytime spot; the original leaves
    // people where the save had them until the hour turns. A map whose people missed an hourly
    // run while we were away catches it up on arrival.
    let Ok(dir) = std::env::var("U8_DATA") else { return };
    let mut g = Game::open(std::path::Path::new(&dir), Some(2), None).expect("save 2");
    let corinth = 15;
    let home = (12671, 21791);
    let tick = |g: &mut Game, n: usize| (0..n).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
    let at = |g: &Game| g.world.get(corinth).map(|c| (c.x, c.y));
    let hour = g.minutes() / 60 % 24;
    assert_eq!(hour, 3, "the save is at 03:02 (KERNEL.DAT's clock)");
    // Somewhere on his map far (over 700) from both his home and his daytime spot.
    let far = [(14000, 20000), (10000, 20000), (14000, 23000), (10000, 22000), (15000, 21791)];
    let spot = |g: &mut Game| far.into_iter().find(|&(x, y)| g.put_avatar(7, (x, y, 8)) || g.put_avatar(7, (x, y, 0)));
    let s = spot(&mut g).expect("room for the Avatar on map 7");
    tick(&mut g, 30);
    assert_eq!(at(&g), Some(home), "still at home, as saved (Avatar at {s:?})");
    // Away until morning: on coming back, his schedule catches up.
    g.put_avatar(40, (12774, 9010, 48));
    g.set_minutes(g.minutes() / 1440 * 1440 + 9 * 60);
    tick(&mut g, 30);
    spot(&mut g);
    tick(&mut g, 30);
    assert_eq!(at(&g), Some((12255, 24831)), "off to his daytime spot");
}

#[test]
#[ignore]
fn loaded_people_are_where_the_save_put_them() {
    // Every NPC of saves 1 and 2, on every map: a few seconds after the game is loaded there
    // (the Avatar beside the first of them), each is still near where the save had it —
    // nobody sent off by a schedule run that the original wouldn't have made yet.
    let Ok(dir) = std::env::var("U8_DATA") else { return };
    let root = std::path::Path::new(&dir);
    for slot in [1, 2] {
        let save = u8data::save::Save::load(root, slot).unwrap();
        let gd = GameData::load_save(root, Some(&save)).unwrap();
        let ic = gd.itemcach.clone().unwrap();
        let mut maps: std::collections::BTreeMap<usize, Vec<(u16, u8data::map::Item)>> = Default::default();
        for n in 2..256 {
            // (Parked monster slots, z 254, wait off the map for eggs to hatch them.)
            if let Some((m, it)) = u8data::map::load_actor(&ic, n).filter(|(m, it)| *m > 0 && it.z < 250) {
                maps.entry(m).or_default().push((n as u16, it));
            }
        }
        for (&m, npcs) in &maps {
            let mut g = Game::open(root, Some(slot), Some(m as u16)).unwrap();
            let p = npcs[0].1;
            [(64, 0), (0, 64), (-64, 0), (0, -64)]
                .iter()
                .any(|&(dx, dy)| g.put_avatar(m as u16, (p.x + dx, p.y + dy, p.z)));
            (0..120).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
            for &(n, s) in npcs {
                let now = g.world.get(n).filter(|_| !g.world.is_void(n));
                let off = now.map(|i| (i.x - s.x).abs().max((i.y - s.y).abs()));
                // (Someone already walking can get a few steps on.)
                assert!(
                    off.is_some_and(|d| d <= 320),
                    "save {slot} map {m}: NPC {n} saved at {:?}, now {:?}",
                    (s.x, s.y, s.z),
                    now.map(|i| (i.x, i.y, i.z))
                );
            }
        }
    }
}

/// Orlok's `use` (class 1034) is over 32K: twenty of its relative jumps reach the far end by
/// wrapping round 16 bits. Asked his name, his list of replies comes back; and twenty talks,
/// each taking the replies taken least so far (goodbye after 30), end without a script error.
#[test]
#[ignore]
fn orloks_whole_conversation_runs() {
    use std::collections::HashMap;
    use u8engine::usecode::UiEvent;
    let mut taken: HashMap<(Vec<String>, usize), u32> = HashMap::new();
    let mut talk = |first_then_bye: bool| {
        let mut g = saved(1)?;
        g.set_minutes(600);
        g.put_avatar(39, (16095, 12575, 48));
        for _ in 0..30 {
            g.update(1.0 / 30.0, &Input::default());
        }
        assert!(g.use_item(10));
        let (mut asks, mut said) = (Vec::<String>::new(), vec![]);
        for _ in 0..60000 {
            g.update(1.0 / 30.0, &Input::default());
            for e in g.take_events() {
                let vm = g.vm().unwrap();
                match e {
                    UiEvent::Bark { pid, text, .. } => {
                        said.push(text);
                        vm.finish(pid, 0)
                    }
                    UiEvent::Ask { pid, options, .. } => {
                        let last = options.len() - 1;
                        let k = if first_then_bye {
                            if asks.is_empty() {
                                0
                            } else {
                                last
                            }
                        } else if asks.len() >= 30 || last == 0 {
                            last
                        } else {
                            let n = |k: usize| taken.get(&(options.clone(), k)).copied().unwrap_or(0);
                            (0..last).min_by_key(|&k| n(k)).unwrap()
                        };
                        *taken.entry((options.clone(), k)).or_default() += 1;
                        asks.push(options[k].clone());
                        vm.answer(pid, &options, k)
                    }
                    _ => {}
                }
            }
            if !g.in_stasis() && asks.last().is_some_and(|a| a.starts_with("Goodbye")) {
                break;
            }
        }
        let vm = g.vm().unwrap();
        assert_eq!((vm.errors, vm.missing.len()), (0, 0), "after {asks:?}");
        assert!(!g.in_stasis(), "the conversation ended: {asks:?}");
        Some((asks, said))
    };
    // His name, then the replies again.
    let Some((asks, said)) = talk(true) else { return };
    assert!(said.iter().any(|s| s.starts_with("Me name's Orlok")), "{said:?}");
    assert!(asks.len() >= 2, "the list came back: {asks:?}");
    // Everything he can be asked.
    for _ in 0..20 {
        talk(false).unwrap();
    }
    let lists: std::collections::HashSet<_> = taken.keys().map(|(o, _)| o.clone()).collect();
    println!("{} replies in {} lists", taken.len(), lists.len());
    assert!(taken.len() > 15, "{}", taken.len());
}

/// Woken (her bed used, at night in slot 2), Mordea gets up, zaps the Avatar and goes back to
/// bed. While she's up the bed shows itself empty (frame 11), never her asleep in it as well;
/// back in bed, it shows her again (10) and she's out of sight.
#[test]
#[ignore]
fn mordea_woken_isnt_in_her_bed_too() {
    let Some(mut g) = saved(2) else { return };
    g.put_avatar(40, (13151, 8100, 48));
    let bed = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 567)).unwrap();
    assert_eq!(g.world.get(bed).unwrap().frame, 10, "asleep");
    assert!(g.use_item(bed));
    let mut up = 0;
    for t in 0..900 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
        if g.world.get(7).unwrap().z == 48 {
            up += 1;
            assert_ne!(g.world.get(bed).unwrap().frame, 10, "tick {t}: she's up, and asleep in her bed too");
        }
    }
    assert!(up > 30, "she got up ({up} ticks)");
    assert_eq!((g.world.get(bed).unwrap().frame, g.world.get(7).unwrap().z), (10, 0), "back in bed");
}

/// An actor keeps the way its last action faced, even on a frame no standing or walking has:
/// Mordea, woken, lowers her hands facing east (CAST2, dir 2) before she's shown, and her turn
/// to the Avatar starts from there (not from south, which made her spin round through her back).
#[test]
#[ignore]
fn a_spell_pose_keeps_its_facing() {
    use u8data::anim::action::CAST2;
    let Some(mut g) = game(40) else { return };
    g.world.play(&g.data, 7, CAST2, 2).expect("Mordea has the pose");
    let it = g.world.get(7).unwrap();
    assert_eq!(u8engine::avatar::facing(&g.data, &it), None, "(a frame the guess doesn't know)");
    assert_eq!(g.world.facing(&g.data, 7), Some(2));
}

/// After the execution Tarna questions the newcomer, and her talk's end (NPC's exitConvo:
/// enterFastArea, which runs the event even for someone in the fast area already, ITEM.C) sets
/// her going again: she doesn't stand in her ready pose on the bridge for good.
#[test]
#[ignore]
fn tarna_goes_about_her_business_after_the_execution() {
    use u8data::anim::action;
    let Some(mut g) = saved(0) else { return };
    let egg = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 73 && it.quality == 4));
    g.put_avatar(3, (11732, 5900, 48));
    g.trigger(egg.expect("the execution's egg"), u8engine::usecode::event::HATCH);
    let mut talked = false;
    for _ in 0..90 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            use u8engine::usecode::UiEvent;
            match e {
                UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                UiEvent::Ask { pid, options, item } => {
                    talked |= item == 8;
                    g.vm().unwrap().answer(pid, &options, options.len() - 1);
                }
                _ => {}
            }
        }
    }
    assert!(talked, "she questioned the newcomer");
    let at = |g: &Game| g.world.get(8).map(|it| (it.x, it.y));
    let (was, mut moved) = (at(&g), false);
    for _ in 0..30 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
        moved |= at(&g) != was;
    }
    assert!(moved && g.world.last_anim(8) != action::READY_WEAPON, "she moves on");
}

/// The opening (PREAMBLE.C): the Avatar is held still while he lies, gets up and Devon greets
/// him, whatever the player presses (DOS: the walk button held throughout, he doesn't move); the
/// talk over, he walks.
#[test]
#[ignore]
fn the_opening_holds_the_avatar_till_devon_has_spoken() {
    use u8engine::usecode::UiEvent;
    let Some(mut g) = saved(0) else { return };
    let west = Input { dir: Some(6), ..Default::default() };
    let at = |g: &Game| g.world.get(AVATAR).map(|it| (it.x, it.y));
    let start = at(&g);
    let (mut greeted, mut done) = (false, false);
    for _ in 0..20 * 30 {
        g.update(1.0 / 30.0, &west);
        for e in g.take_events() {
            match e {
                UiEvent::Bark { pid, item, .. } => {
                    greeted |= item == 2; // (Devon)
                    g.vm().unwrap().finish(pid, 0);
                }
                UiEvent::Ask { pid, options, .. } => {
                    g.vm().unwrap().answer(pid, &options, options.len() - 1);
                    done = true;
                }
                _ => {}
            }
        }
        if !done {
            assert_eq!(at(&g), start, "held still (greeted {greeted})");
        } else if !g.in_stasis() {
            break;
        }
    }
    assert!(greeted && done && !g.in_stasis(), "the talk over, he's let go");
    for _ in 0..60 {
        g.update(1.0 / 30.0, &west);
        answer(&mut g);
    }
    assert_ne!(at(&g), start, "and walks");
}

/// Devon wandering into his campfire is burnt (its gotHit strikes him) and goes into combat, but
/// after nobody: a blow from a thing names no one to fight (ITEM.C receiveHit). He doesn't go
/// for the Avatar. Struck by nothing at all, he does (the Avatar did it).
#[test]
#[ignore]
fn devon_burnt_by_his_campfire_doesnt_go_for_the_avatar() {
    let Some(mut g) = saved(0) else { return };
    g.set_view(640.0, 400.0);
    g.put_avatar(3, (14527, 5600, 8));
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input::default());
    }
    let fire = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 0x10B)).expect("the campfire");
    let (Some(mut devon), Some(c)) = (g.world.get(2), g.world.get(fire)) else { return };
    (devon.x, devon.y, devon.z) = (c.x, c.y + 40, c.z);
    g.world.set(&g.data, 2, devon);
    let mine = g.stats.get(AVATAR).unwrap().hp;
    g.trigger_with(fire, u8engine::usecode::event::GOT_HIT, &[2u16.to_le_bytes(), 4i16.to_le_bytes()].concat());
    for _ in 0..30 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    assert!(g.world.in_combat(2), "burnt: into combat");
    assert_eq!(g.world.target(2), Default::default(), "after nobody");
    assert_eq!(g.stats.get(AVATAR).unwrap().hp, mine, "unharmed");
    g.receive_hit(2, 0, 0, 1, u8engine::combat::dmg::PIERCE);
    assert_eq!(g.world.target(2).now, AVATAR);
}

/// The gate guard (NPC 4, GUARD1) stops the newcomer (GUARDEGG), and every way the talk ends
/// (exitConvo: enterFastArea, ITEM.C) sends him back to his patrol between his two markers.
#[test]
#[ignore]
fn the_gate_guard_goes_back_to_his_patrol() {
    for replies in [&["I am the", "The Lurker"][..], &["I am the", "Open"], &["What is your", "I am the", "Bye"]] {
        let Some(mut g) = saved(0) else { return };
        g.set_view(640.0, 400.0);
        skip_opening(&mut g);
        let egg = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 73 && it.quality == 34));
        let e = g.world.get(egg.expect("the guard's egg")).unwrap();
        g.put_avatar(3, (e.x, e.y + 200, e.z));
        g.trigger(egg.unwrap(), u8engine::usecode::event::HATCH);
        let (mut said, mut done, mut spots) = (0, None, std::collections::BTreeSet::new());
        for t in 0..60 * 30 {
            g.update(1.0 / 30.0, &Input::default());
            for ev in g.take_events() {
                use u8engine::usecode::UiEvent;
                match ev {
                    UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                    UiEvent::Ask { pid, options, item } => {
                        let want = if item == 4 { replies.get(said).copied().unwrap_or("Bye") } else { "Goodbye" };
                        said += (item == 4) as usize;
                        let k = options.iter().position(|o| o.starts_with(want)).unwrap_or(options.len() - 1);
                        g.vm().unwrap().answer(pid, &options, k);
                        done = Some(t);
                    }
                    _ => {}
                }
            }
            if done.is_some_and(|d| t > d + 90) {
                let n = g.world.get(4).unwrap();
                spots.insert((n.x / 50, n.y / 50));
            }
        }
        assert!(said > 0 && spots.len() > 5, "{replies:?}: patrolling ({} spots)", spots.len());
    }
}

/// Talked to, Mythran stops loitering about his house (NPC's enterConvo kills his activity: the
/// original's Loiter is one, LOITER.C) and stays put for the whole talk; when it ends his
/// enterFastArea sets him loitering again.
#[test]
#[ignore]
fn people_stand_still_to_talk() {
    let Some(mut g) = game(40) else { return };
    assert!(g.go_to("plateau"));
    g.set_minutes(24 * 60 + 60); // in his upstairs room
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (1888, 1280, 48);
    g.world.set(&g.data, AVATAR, a);
    for _ in 0..30 * 10 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    let at = |g: &Game| g.world.get(33).map(|m| (m.x, m.y, m.z)).unwrap();
    g.use_item(33);
    let (mut asked, mut spots, mut after) = (0, std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for _ in 0..30 * 40 {
        g.update(1.0 / 30.0, &Input::default());
        for ev in g.take_events() {
            use u8engine::usecode::UiEvent;
            match ev {
                UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                UiEvent::Ask { pid, options, .. } => {
                    asked += 1;
                    // Some time over each question, then on; the fourth time, goodbye.
                    for _ in 0..90 {
                        g.update(1.0 / 30.0, &Input::default());
                        spots.insert(at(&g));
                    }
                    let k = if asked < 4 { 0 } else { options.len() - 1 };
                    g.vm().unwrap().answer(pid, &options, k);
                }
                _ => {}
            }
        }
        if asked >= 4 {
            after.insert(at(&g));
        }
    }
    assert!(asked >= 4 && spots.len() == 1, "still while talking: {} spots over {asked} questions", spots.len());
    assert!(after.len() > 1, "and about his house again after");
}

/// Leaving the map and coming back puts everyone into the fast area again (the original dumps
/// the map it leaves, ITEMCACH.C dumpMapLevel): guard 45 (GUARD2, south of the castle) walks his
/// rounds again instead of standing frozen mid-step where he was left.
#[test]
#[ignore]
fn a_guard_goes_back_on_his_rounds_after_a_trip_away() {
    let Some(mut g) = saved(2) else { return };
    let spot = (13237, 14485, 48);
    let steps = |g: &mut Game| {
        let (mut moves, mut at) = (0, None);
        for _ in 0..60 {
            (0..15).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
            g.take_events();
            let now = g.world.get(45).map(|it| (it.x, it.y));
            moves += (now != at) as u32;
            at = now;
        }
        moves
    };
    assert!(g.put_avatar(40, spot));
    assert!(steps(&mut g) > 20, "he walks");
    assert!(g.put_avatar(41, (19500, 14200, 48)));
    play(&mut g, 5);
    assert!(g.put_avatar(40, spot));
    let moves = steps(&mut g);
    assert!(moves > 20, "and walks again when the Avatar's back ({moves})");
}

/// Ryan: a peasant made guard remarks ("Boy, this weapon gets heavy..."). A hatched guard put
/// away as the Avatar went off kept his rounds running for his slot, and the peasant later
/// hatched into that slot spoke them. Leaving the fast area ends everything running for someone
/// (ITEM.C leaveFastArea), and a put-away creature takes nothing of its own with it.
#[test]
#[ignore]
fn nobody_leaves_the_fast_area_with_their_scripts_running() {
    let Some(mut g) = saved(2) else { return };
    assert!(g.put_avatar(39, (15135, 12100, 48)));
    play(&mut g, 3);
    let guard = (62..256u16)
        .find(|&n| g.world.get(n).is_some_and(|it| it.shape == 574) && !g.world.is_void(n))
        .expect("a guard from the post");
    let procs = |g: &mut Game, n: u16| {
        let mut a = n.to_le_bytes().to_vec();
        a.extend(6u16.to_le_bytes()); // (any type)
        g.call_intrinsic(0xCA, &a)
    };
    assert!(procs(&mut g, guard) > 0, "on his rounds");
    assert!(g.put_avatar(39, (14591, 5063, 48)));
    play(&mut g, 3);
    assert!(g.world.is_void(guard), "put away");
    assert_eq!(procs(&mut g, guard), 0, "with nothing of his left running");
}

/// After the execution Toran's body is marked disposable (EXCUTION's hatch): leaving the map,
/// or a save, throws it away (ITEMCACH.C dumpMapLevel). Hours spent on another map, Tarna's
/// schedule ran there with the Avatar away, so METHOD's way there put her straight at her post.
#[test]
#[ignore]
fn the_docks_are_cleared_after_the_execution() {
    use u8data::save::Save;
    let Some(mut g) = saved(0) else { return };
    g.set_view(640.0, 400.0);
    skip_opening(&mut g);
    let egg = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 73 && it.quality == 4));
    g.put_avatar(3, (11732, 5900, 48));
    g.trigger(egg.expect("the execution's egg"), u8engine::usecode::event::HATCH);
    for _ in 0..120 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    let toran = |g: &Game| g.world.objects().any(|id| g.world.get(id).is_some_and(|it| it.shape == 97));
    assert!(toran(&g), "Toran lies there");
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let back = Save::parse(&g.snapshot().to_bytes()).unwrap();
    let g2 = Game::new(GameData::load_save(&dir, Some(&back)).unwrap(), None, None).unwrap();
    assert!(!toran(&g2), "a save leaves him out");
    g.put_avatar(4, (13048, 15400, 48));
    g.update(1.0 / 30.0, &Input::default());
    g.set_minutes(14 * 60 + 10);
    g.update(1.0 / 30.0, &Input::default());
    g.put_avatar(3, (11732, 5900, 48));
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    assert!(!toran(&g), "gone");
    let t = g.world.get(8).unwrap();
    assert_eq!((t.x, t.y), (13055, 7135), "Tarna at her afternoon post");
}

/// Once the Ceremonial Dagger is stolen (LOGBOOK4 sets the flag) Devon's schedule has him in the
/// dungeon on map 40. The original schedules everyone on every map (ITEMCACH.C's Scheduler, also
/// started when a map loads), so going down there finds him in his cell.
#[test]
#[ignore]
fn devon_is_in_the_dungeon_after_the_dagger_is_stolen() {
    let Some(mut g) = saved(0) else { return };
    g.set_view(640.0, 400.0);
    for _ in 0..5 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    for flag in [0x5b, 0x57, 0x58] {
        g.vm().unwrap().set_global_bits(flag, 1, 1); // (the execution over, the dagger taken)
    }
    g.set_minutes(5 * 60 + 30); // (his early hours' cell)
    g.put_avatar(40, (12000, 9823, 48));
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    let devon = g.world.get(2).expect("Devon on map 40");
    assert!((devon.x - 13535).abs() < 300 && (devon.y - 9823).abs() < 300, "in his cell: {devon:?}");
    assert!(g.world.entry(g.world.index(2).unwrap()).present());
}

/// The Avatar's own schedule (AVATAR's, run with everyone's each hour and on each map load) keeps
/// a storm's tint to the outdoors: out under a rain storm the colours wash grey (transform 3),
/// and on an indoor or underground map they go back to normal.
#[test]
#[ignore]
fn the_storm_tint_stays_outdoors() {
    const RAIN: usize = 0xe7;
    const TINTED: usize = 0xeb;
    let Some(mut g) = saved(0) else { return };
    let run = |g: &mut Game, n: usize| {
        for _ in 0..n {
            g.update(1.0 / 30.0, &Input::default());
            answer(g);
        }
    };
    run(&mut g, 5);
    g.vm().unwrap().set_global_bits(RAIN, 1, 1);
    g.set_minutes(g.minutes() + 60);
    run(&mut g, 30);
    assert_eq!(g.vm().unwrap().fade.transform, 3, "out in the rain: grey");
    assert_eq!(g.vm().unwrap().global_bits(TINTED, 1), 1);
    // (Once the tint's done: the Avatar's processes go along to a new map, as in the original,
    // and his schedule for the new map would bow out to the one still fading.)
    run(&mut g, 30);
    g.put_avatar(50, (13000, 13000, 0)); // (underground)
    run(&mut g, 30);
    assert_eq!(g.vm().unwrap().fade.transform, 0, "indoors: as normal");
    assert_eq!(g.vm().unwrap().global_bits(TINTED, 1), 0);
}

/// Someone fighting far from the Avatar gives it up when the hour turns and goes about their
/// schedule (NPC.C Npc::schedule); someone fighting nearby keeps at it.
#[test]
#[ignore]
fn a_fighter_left_behind_gives_up_on_the_hour() {
    let Some(mut g) = saved(0) else { return };
    g.set_view(640.0, 400.0);
    let run = |g: &mut Game, n: usize| {
        for _ in 0..n {
            g.update(1.0 / 30.0, &Input::default());
            answer(g);
        }
    };
    run(&mut g, 5);
    let devon = g.world.get(2).unwrap();
    // Nearby: still fighting after the hour.
    g.put_avatar(3, (devon.x + 128, devon.y, devon.z));
    run(&mut g, 5);
    g.world.set_target(2, AVATAR);
    g.set_minutes(g.minutes() + 60);
    run(&mut g, 2);
    assert!(g.world.in_combat(2), "close by, he fights on");
    // Far off: he gives up.
    g.put_avatar(3, (devon.x - 4000, devon.y - 4000, devon.z));
    run(&mut g, 60);
    assert!(g.world.in_combat(2) && !g.world.entry(g.world.index(2).unwrap()).fast);
    g.set_minutes(g.minutes() + 60);
    run(&mut g, 2);
    assert!(!g.world.in_combat(2), "left behind, he gives up on the hour");
}

/// The mage (NPC 32) brought home by his schedule: save 2, the Avatar outside his door on map
/// 41, the clock a minute before the hour (as measured in DOS, claude/mage-walk.md).
fn the_mage_at_home() -> Option<Game> {
    let mut g = saved(2)?;
    g.put_avatar(41, (20170, 6800, 48));
    g.set_minutes(3119);
    let home =
        |g: &Game| g.world.get(MAGE).is_some_and(|m| (m.x, m.y, m.z) == (19265, 6411, 48)) && !g.world.is_void(MAGE);
    (0..1500).find(|_| {
        g.update(1.0 / 30.0, &Input::default());
        home(&g)
    })?;
    Some(g)
}

const MAGE: u16 = 32;

/// doAnim(action, dir) on the mage: its process.
fn mage_does(g: &mut Game, action: usize, dir: u16) -> u32 {
    let mut args = (0x8000_0000u32 | MAGE as u32).to_le_bytes().to_vec();
    args.extend([action as u16, dir, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
    g.call_intrinsic(0x9F, &args)
}

/// The mage stopped from going about his routine (once the fast area has taken him in, which
/// starts it), and put at `at`, his first step next.
fn mage_held_at(g: &mut Game, at: (i32, i32, i32)) {
    (0..10).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
    let a: Vec<u8> = [MAGE, 6].iter().flat_map(|v| v.to_le_bytes()).collect();
    g.call_intrinsic(0xCB, &a); // resetRef(mage, any)
    g.world.stop_acting(&g.data, MAGE);
    let mut m = g.world.get(MAGE).unwrap();
    (m.x, m.y, m.z) = at;
    g.world.set(&g.data, MAGE, m);
    g.world.set_first_step(MAGE, true);
}

/// (x, y, z, sprite) of the mage, and whether the doAnim's process still runs.
type Seen = ((i32, i32, i32, u32), bool);

/// The mage as [`Seen`] when an action begins, then after each of `n` ticks.
fn mage_track(g: &mut Game, pid: u32, n: usize) -> Vec<Seen> {
    let now = |g: &mut Game| {
        let m = g.world.get(MAGE).unwrap();
        ((m.x, m.y, m.z, m.frame), pid != 0 && g.vm().unwrap().alive(pid as u16))
    };
    let mut v = vec![now(g)];
    for _ in 0..n {
        g.update(1.0 / 30.0, &Input::default());
        v.push(now(g));
    }
    v
}

/// A blocked step ends the walk, as in DOS (ANIMPRIM.C process: a frame whose move hits
/// something fails the action; its frame isn't shown, the feet aren't switched, he stands, and
/// the script waiting on the doAnim goes on). The mage walking west into his wall, then north-
/// east, then east (measured in DOS).
#[test]
#[ignore]
fn a_blocked_step_ends_the_walk() {
    use u8data::anim::action::{STAND, WALK};
    let Some(mut g) = the_mage_at_home() else { return };
    mage_held_at(&mut g, (19265, 6347, 48));
    let spot = |v: &[Seen], k: usize| v[k].0;
    // a. A whole step west.
    let pid = mage_does(&mut g, WALK, 6);
    let v = mage_track(&mut g, pid, 12);
    let at = [(19225, 15), (19217, 16), (19209, 17), (19185, 18)];
    for (k, &(x, f)) in at.iter().enumerate() {
        assert_eq!(spot(&v, 3 * k), (x, 6347, 48, f), "step west, frame {k}");
    }
    assert!(v[11].1 && !v[12].1, "the walk takes 12 ticks: {v:?}");
    // b. The next: one frame, then the wall.
    let pid = mage_does(&mut g, WALK, 6);
    let v = mage_track(&mut g, pid, 3);
    assert_eq!(spot(&v, 0), (19169, 6347, 48, 19));
    assert!(v[2].1 && !v[3].1, "the walk fails on its second frame: {v:?}");
    assert_eq!(spot(&v, 3), (19169, 6347, 48, 57), "standing where he stopped");
    // c. North-east: the feet weren't switched, so the same half again; one frame, then blocked.
    let pid = mage_does(&mut g, STAND, 1);
    mage_track(&mut g, pid, 10);
    let pid = mage_does(&mut g, WALK, 1);
    let v = mage_track(&mut g, pid, 3);
    assert_eq!(spot(&v, 0), (19181, 6335, 48, 29));
    assert!(v[2].1 && !v[3].1, "fails: {v:?}");
    assert_eq!(spot(&v, 3), (19181, 6335, 48, 60));
    // d. East: still that half, all of it.
    let pid = mage_does(&mut g, STAND, 2);
    mage_track(&mut g, pid, 10);
    let pid = mage_does(&mut g, WALK, 2);
    let v = mage_track(&mut g, pid, 12);
    let at = [(19205, 39), (19229, 40), (19245, 41), (19277, 42)];
    for (k, &(x, f)) in at.iter().enumerate() {
        assert_eq!(spot(&v, 3 * k), (x, 6335, 48, f), "step east, frame {k}");
    }
    assert!(v[11].1 && !v[12].1, "ends normally: {v:?}");
}

/// A step blocked on its very first frame: nothing of it shows, he stands, and the doAnim's
/// process is over at once; the same foot leads next time.
#[test]
#[ignore]
fn a_step_blocked_at_once_never_starts() {
    use u8data::anim::action::WALK;
    let Some(mut g) = the_mage_at_home() else { return };
    mage_held_at(&mut g, (19225, 6371, 48));
    let pid = mage_does(&mut g, WALK, 0);
    let v = mage_track(&mut g, pid, 0);
    assert_eq!(v[0], ((19225, 6371, 48, 57), false), "unmoved, standing, the process over");
    assert!(g.world.first_step(MAGE), "the first step still next");
}

/// Followed about his house for 13000 ticks, the mage never shows a step of his walk without
/// taking it (608 such frames before blocked steps ended the walk; none in DOS).
#[test]
#[ignore]
fn the_mage_never_walks_on_the_spot() {
    use u8data::anim::action::WALK;
    let Some(mut g) = the_mage_at_home() else { return };
    let (mut last, mut moved, mut still) = (g.world.get(MAGE).unwrap(), 0, 0);
    for _ in 0..13000 {
        g.update(1.0 / 30.0, &Input::default());
        let m = g.world.get(MAGE).unwrap();
        if m.frame != last.frame && g.world.acting(MAGE).is_some_and(|a| a.0 == WALK) {
            match (m.x, m.y, m.z) == (last.x, last.y, last.z) {
                true => still += 1,
                false => moved += 1,
            }
        }
        last = m;
    }
    assert!(moved > 300, "he walks about: {moved} frames");
    assert_eq!(still, 0, "walk frames shown on the spot ({moved} moved)");
}

/// The game held in GAMEDAT (no save slot) is opened as a save is: its people stay where it put
/// them until the hour turns (ITEMCACH.C load starts no scheduler; GAMETIME.C does, each hour).
#[test]
#[ignore]
#[cfg(unix)] // (links the data in)
fn the_gamedat_game_keeps_its_people_till_the_hour() {
    let Some(dir) = std::env::var_os("U8_DATA").map(PathBuf::from) else { return };
    let root = std::env::temp_dir().join(format!("u8-gamedat-{}", std::process::id()));
    // (Map, place: as the game would save him, from whichever map.)
    let mage = |g: &Game| {
        let gd = GameData::load_save(&dir, Some(&g.snapshot())).unwrap();
        u8data::map::load_actor(gd.itemcach.as_ref().unwrap(), MAGE as usize).map(|(m, i)| (m, i.x, i.y, i.z))
    };
    for before_the_hour in [false, true] {
        let Some(mut g) = saved(2) else { return };
        g.put_avatar(41, (20170, 6800, 48));
        if before_the_hour {
            g.set_minutes(3119);
        }
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("GAMEDAT")).unwrap();
        for d in ["STATIC", "USECODE", "SOUND", "U8.EXE"] {
            if let Ok(p) = u8data::find_file(&dir, d) {
                std::os::unix::fs::symlink(p, root.join(d)).unwrap();
            }
        }
        for (name, d) in g.snapshot().files.iter().filter(|f| f.0 != u8data::save::EXTRA) {
            std::fs::write(root.join("GAMEDAT").join(name), d).unwrap();
        }
        let mut g = Game::open(&root, None, None).unwrap();
        assert_eq!(g.map(), 41);
        match before_the_hour {
            false => {
                (0..2700).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
                assert_eq!(mage(&g), Some((12, 19755, 18559, 56)), "still where the game had him");
            }
            true => {
                let here = |g: &Game| g.world.get(MAGE).is_some_and(|_| !g.world.is_void(MAGE));
                let home = (0..900).find(|_| {
                    g.update(1.0 / 30.0, &Input::default());
                    here(&g)
                });
                assert_eq!(g.minutes(), 3120, "not before the hour (04:00): {home:?}");
                assert_eq!(mage(&g), Some((41, 19265, 6411, 48)), "home when the hour turns");
            }
        }
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// A script's walk goes as the original's pathfinder (PATHFIND.C): a step at a time round the
/// rail, ending on bumping into a solid target or within 64 of a marker, facing it. The
/// Ceremony of Eternity (VIVIDOS): handed the dagger, the Avatar goes round to Vividos and
/// stands beside him, facing north-east as the script turns him; told to stand beside the
/// altar, he stops at its corner on the first step within 64 of the marker and kneels there
/// facing west. Both places as DOS shows them.
#[test]
#[ignore]
fn the_avatar_walks_to_the_altar_as_in_dos() {
    use u8engine::usecode::UiEvent;
    let Some(mut g) = saved(2) else { return };
    g.put_avatar(6, (7967, 25023, 8));
    g.update(1.0 / 30.0, &Input::default());
    // As the cemetery's egg leaves it once the dagger is found: Vividos by the altar, Lothian
    // on it, the dagger had (vividosMet, toldDagger, haveDagger, ceremonySoon).
    let vividos = 21;
    g.world.move_to_map(&g.data, vividos, (7839, 24831, 8));
    g.world.add(&g.data, u8data::map::Item { shape: 572, x: 7925, y: 24863, z: 8, ..Default::default() }, true);
    for b in [0xc1, 0xd6, 0xc5, 0xb6] {
        g.vm().unwrap().set_global_bits(b, 1, 1);
    }
    g.trigger(vividos, u8engine::usecode::event::USE);
    let (mut beside, mut knelt) = (None, None);
    for _ in 0..600 {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            match e {
                UiEvent::Bark { pid, text, .. } => {
                    if text.starts_with("Thank you, my friend") {
                        let bounds = |id| g.world.entry(g.world.index(id).unwrap()).bounds();
                        beside = Some((bounds(AVATAR), bounds(vividos), g.world.facing(&g.data, AVATAR)));
                    }
                    g.vm().unwrap().finish(pid, 0);
                }
                UiEvent::Ask { pid, options, .. } => {
                    let i = options.iter().position(|o| o.starts_with("I have the dagger")).expect("the dagger");
                    g.vm().unwrap().answer(pid, &options, i);
                }
                _ => {}
            }
        }
        if knelt.is_none() && g.world.last_anim(AVATAR) == 35 {
            knelt = g.world.get(AVATAR).map(|a| (a.x, a.y, g.world.facing(&g.data, AVATAR)));
        }
    }
    let (a, v, face) = beside.expect("thanked");
    let gap = (v.x0 - a.x1).max(a.x0 - v.x1).max(v.y0 - a.y1).max(a.y0 - v.y1);
    assert!(gap <= 32 && a.x1 <= v.x1, "beside him (within a frame's move), on his west: {a:?} {v:?}");
    assert_eq!(face, Some(1), "facing north-east");
    let (x, y, face) = knelt.expect("knelt");
    // (Path marker frame 20 is at (8063, 24863). DOS's screenshot has him kneeling here, to a
    // pixel or two.)
    assert!((x - 8059).abs() <= 16 && (y - 24907).abs() <= 16, "at the altar's corner: {:?}", (x, y));
    assert_eq!(face, Some(6), "facing west");
}

/// Stratos (her rock on map 37, her egg STRATHAT bringing him to her): she lifts the Avatar, talks and
/// sets him down. Her script's bobbing can leave him a few units into the rock, and the next
/// action on the ground steps him up onto it (ANIMPRIM.C superlegal_move); he used to drop
/// through it into the sky about two times in three. The turn she gives him (dir 7) holds, so
/// he's set down where DOS sets him: (10734, 17325, 112) every time in five DOS runs, whatever
/// the time taken to answer.
#[test]
#[ignore]
fn stratos_sets_the_avatar_down_on_her_rock() {
    use u8engine::usecode::UiEvent;
    for delay in [0, 60, 90, 150, 240] {
        let Some(mut g) = saved(2) else { return };
        g.put_avatar(37, (10700, 17260, 112)); // (on her rock, in her egg's reach)
        let mut asks: Vec<(usize, u16, Vec<String>)> = vec![];
        let mut held = 0;
        for t in 0..90 * 30 {
            g.update(1.0 / 30.0, &Input::default());
            if g.in_stasis() {
                held = held.max(g.world.get(AVATAR).unwrap().z);
            }
            for e in g.take_events() {
                match e {
                    UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                    UiEvent::Ask { pid, options, .. } => asks.push((t + delay, pid, options)),
                    _ => {}
                }
            }
            if let Some(i) = asks.iter().position(|a| a.0 <= t) {
                let (_, pid, o) = asks.remove(i);
                g.vm().unwrap().answer(pid, &o, o.len() - 1);
            }
        }
        let a = g.world.get(AVATAR).unwrap();
        assert_eq!((a.x, a.y, a.z), (10734, 17325, 112), "answering after {delay} ticks");
        assert!(!g.in_stasis() && !g.stats.get(AVATAR).unwrap().dead);
        assert!(held > 112 + 40, "held up while she has him: {held}");
        // (Her script leaves his hanging status on; his next move takes it off: ANIMPRIM.C.)
        for _ in 0..20 {
            g.update(1.0 / 30.0, &Input { dir: Some(3), ..Default::default() });
        }
        let a = g.world.get(AVATAR).unwrap();
        assert_eq!((a.flags & 0x1000, a.z), (0, 112), "on his way, on the rock");
    }
}
