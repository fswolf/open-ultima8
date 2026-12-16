//! The Avatar moved as the original moves him (WORLD.C, ANIM.C, ANIMPRIM.C): every move an
//! animation at its own pace, so a walk covers about 390 units a second and a run about 680;
//! turning about looks over the shoulder; a run into a wall stops short, a leap into one hurts one
//! time in three; moves follow each other on time at any frame rate; a running
//! leap is long; a standing jump goes to the pointer when it can.
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;
use u8data::anim::action;
use u8data::{map::Item, typeflag::flag};
use u8engine::avatar::Aim;

const EAST: usize = 2;

/// The plateau (map 8), with 1900 units clear to the east.
fn plateau(facing: usize) -> Option<Game> {
    let mut g = saved(10)?;
    g.put_avatar(8, (109, 895, 0));
    g.avatar.as_mut()?.dir = facing;
    Some(g)
}

fn at(g: &Game) -> (i32, i32, i32) {
    g.world.get(AVATAR).map(|a| (a.x, a.y, a.z)).unwrap()
}

/// Play `ticks` with `input`: the (action, facing) shown each tick.
fn play(g: &mut Game, input: Input, ticks: usize) -> Vec<(usize, usize)> {
    (0..ticks)
        .map(|_| {
            g.update(1.0 / 30.0, &input);
            let a = g.avatar.as_ref().unwrap();
            (a.action(), a.dir)
        })
        .collect()
}

/// The footsteps heard since last asked.
/// (Footsteps come apart from other sounds: the host plays them quieter, or not at all.)
fn steps(g: &mut Game) -> Vec<u16> {
    let steps = g.take_events().into_iter().filter_map(|e| match e {
        u8engine::usecode::UiEvent::Step { sfx, item: AVATAR, run } => Some((sfx, run)),
        u8engine::usecode::UiEvent::Sfx { sfx, .. } if [0x90, 0x97].contains(&sfx) => panic!("a step as an effect"),
        _ => None,
    });
    steps
        .map(|(s, run)| {
            assert_eq!(run, s == 0x90, "running or walking");
            s
        })
        .collect()
}

#[test]
#[ignore]
fn walking_and_running_go_at_the_originals_pace() {
    let Some(mut g) = plateau(EAST) else { return };
    let x = at(&g).0;
    play(&mut g, Input { dir: Some(EAST), ..Input::default() }, 60);
    let walked = at(&g).0 - x;
    assert!((740..=820).contains(&walked), "a walk: 208 every 16 ticks ({walked} in 2 s)");
    // Footsteps (ANIMCALL.C): on the plateau's ground, a walk's; then a run's.
    let walk = steps(&mut g);
    assert!((7..=8).contains(&walk.len()) && walk.iter().all(|&s| s == 0x97), "two a cycle: {walk:?}");
    // A run (after a walk's first step): 408 every 18 ticks.
    let Some(mut g) = plateau(EAST) else { return };
    let run = Input { dir: Some(EAST), run: true, ..Input::default() };
    let acts = play(&mut g, run, 16);
    assert_eq!((acts[0].0, acts[15].0), (action::WALK, action::RUN), "walks off, then runs");
    let x = at(&g).0;
    play(&mut g, run, 36);
    let ran = at(&g).0 - x;
    assert!((760..=870).contains(&ran), "two runs' cycles, 9 frames each: {ran} in 36 ticks");
    assert!(steps(&mut g).ends_with(&[0x90; 4]));
    // Let go: a walking step, then he stands.
    let stop = play(&mut g, Input::default(), 30);
    let first = stop.iter().find(|a| a.0 != action::RUN).unwrap().0;
    assert_eq!((first, stop[29].0), (action::WALK, action::STAND));
}

#[test]
#[ignore]
fn turning_about_looks_over_the_shoulder() {
    let Some(mut g) = plateau(6) else { return };
    let here = at(&g);
    let acts = play(&mut g, Input { dir: Some(EAST), ..Input::default() }, 40);
    // West to east, clockwise: a look right facing 6, 7, 0 and 1 (3 ticks each), standing east.
    let mut shown: Vec<_> = acts.clone();
    shown.dedup();
    assert_eq!(shown[..5], [(33, 6), (33, 7), (33, 0), (33, 1), (action::STAND, EAST)], "looking round: {shown:?}");
    let moved = acts.iter().position(|a| a.0 == action::WALK).unwrap();
    assert!(moved >= 12, "no step till turned, four looks of three ticks ({moved})");
    assert_ne!(at(&g), here);
    // Moving, one way round is no turn: the step goes that way at once.
    let acts = play(&mut g, Input { dir: Some(3), ..Input::default() }, 10);
    assert!(acts.iter().all(|a| a.0 == action::WALK), "{acts:?}");
    // The combat stance turns about in the stance.
    g.world.set_in_combat(AVATAR, true);
    play(&mut g, Input::default(), 30);
    let facing = g.avatar.as_ref().unwrap().dir;
    let acts = play(&mut g, Input { dir: Some((facing + 2) % 8), ..Input::default() }, 20);
    assert!(acts[..6].iter().all(|a| a.0 == action::COMBAT_STAND), "{acts:?}");
    assert_eq!(acts[19].0, action::ADVANCE);
    // Pointing behind, fighting, he backs off.
    let acts = play(&mut g, Input { dir: Some((facing + 6) % 8), ..Input::default() }, 10);
    assert!(acts.iter().any(|a| a.0 == action::RETREAT), "{acts:?}");
}

/// Running into a wall (ANIMPRIM.C's initialize): a run that can't go is tried as a walk, then a
/// careful step, each a little to either side and a way to either side; none can, so he
/// stands: no hurt. A running leap into it hurts one time
/// in three. A careful step at the wall the same: no move, and again, only standing.
#[test]
#[ignore]
fn running_into_a_wall_doesnt_hurt_but_leaping_into_it_does() {
    // Mythran's house, north of the plateau: its wall at y 2132.
    let Some(mut g) = saved(10) else { return };
    let (mut hurt, trials) = (0, 18);
    for leap in [false, true] {
        for k in 0..trials {
            g.put_avatar(8, (2805, 2420, 0));
            g.avatar.as_mut().unwrap().dir = 0;
            let hp = g.stats.get(AVATAR).unwrap().hp;
            let run = Input { dir: Some(0), run: true, ..Input::default() };
            let acts: Vec<_> =
                (0..60).flat_map(|t| play(&mut g, Input { jump: leap && t >= 8 + k % 4, ..run }, 1)).collect();
            assert!((2100..=2150).contains(&at(&g).1), "by the wall: {}", at(&g).1);
            if !leap {
                assert_eq!(acts[59].0, action::STAND, "held on, he stands");
            }
            hurt += (g.stats.get(AVATAR).unwrap().hp < hp) as usize;
            g.stats.get_mut(AVATAR).unwrap().hp = hp;
            play(&mut g, Input::default(), 30);
        }
        if !leap {
            assert_eq!(hurt, 0, "running into it never hurts");
        }
    }
    assert!((2..=12).contains(&hurt), "leaping into it: {hurt} of {trials}");
    // A careful step where the run stopped: nowhere, and held on, standing.
    g.put_avatar(8, (2805, 2420, 0));
    g.avatar.as_mut().unwrap().dir = 0;
    play(&mut g, Input { dir: Some(0), run: true, ..Input::default() }, 60);
    play(&mut g, Input::default(), 30);
    let here = at(&g);
    let acts = play(&mut g, Input { dir: Some(0), careful: true, ..Input::default() }, 60);
    assert_eq!(at(&g), here);
    assert!(acts[30..].iter().all(|a| a.0 == action::STAND), "{acts:?}");
}

/// Held, one move follows another on time, whatever the frame rate: a run's frames come every
/// two ticks (its first frame, standing still, as in the original), the same at 45, 60 or 144
/// updates a second.
#[test]
#[ignore]
fn moves_follow_on_time_at_any_frame_rate() {
    for fps in [45.0f32, 60.0, 144.0] {
        let Some(mut g) = plateau(EAST) else { return };
        let run = Input { dir: Some(EAST), run: true, ..Input::default() };
        let (mut last, mut was, mut gaps) = (0.0, at(&g).0, vec![]);
        for n in 1..(fps * 3.0) as usize {
            g.update(1.0 / fps, &run);
            let now = n as f32 / fps;
            if at(&g).0 != was {
                (gaps, last, was) = ([gaps, vec![now - last]].concat(), now, at(&g).0);
            }
        }
        let gaps = &gaps[gaps.len() - 16..];
        assert!(gaps.iter().all(|&t| (0.06..0.073).contains(&t) || (0.125..0.14).contains(&t)), "{fps}: {gaps:?}");
    }
}

/// Where a jump from the plateau lands (how far east, how high), `run_up` ticks of running before
/// it (0: standing); from a box to the top of another `aim` units east if any, aimed at its
/// middle. And whether he shrugged first.
fn jump(run_up: usize, aim: Option<i32>, strength: Option<u8>) -> Option<(i32, i32, bool)> {
    let mut g = plateau(EAST)?;
    if let Some(s) = strength {
        g.stats.get_mut(AVATAR)?.str = s;
    }
    let (x, y, _) = at(&g);
    let aim = aim.map(|d| {
        let shape = (0..2048)
            .find(|&s| {
                let t = g.data.typeflags.get(s);
                t.has(flag::SOLID) && t.has(flag::LAND) && t.dims() == (64, 64, 24)
            })
            .expect("a box");
        let put = |g: &mut Game, x| g.world.add(&g.data, Item { shape, x, y: y + 16, z: 0, ..Item::default() }, true);
        put(&mut g, x + 16);
        let on = put(&mut g, x + d + 32);
        g.put_avatar(8, (x, y, 24));
        Aim { at: (x + d, y - 16, 24), on }
    });
    let run = Input { dir: Some(EAST), run: true, ..Input::default() };
    play(&mut g, run, run_up);
    let (x, _, _) = at(&g);
    let acts = play(&mut g, Input { jump: true, aim, ..run }, 1);
    let acts = [acts, play(&mut g, Input::default(), 90)].concat();
    let j = if run_up > 0 { action::RUNNING_JUMP } else { action::JUMP };
    let shrug = acts.iter().any(|a| a.0 == 32);
    assert!(shrug || acts.iter().any(|a| a.0 == j), "jumped");
    let (to, _, z) = at(&g);
    Some((to - x, z, shrug))
}

/// The point under the pointer (CAMERA.C ScreenToWorldCoords): on a box's top, that point at
/// its height; on its front side (past its front corner at the top's height), back along the
/// line of sight onto the side, and not on the top.
#[test]
#[ignore]
fn the_pointer_is_on_a_top_or_a_side() {
    let Some(mut g) = plateau(EAST) else { return };
    let shape = (0..2048)
        .find(|&s| {
            let t = g.data.typeflags.get(s);
            t.has(flag::SOLID) && t.has(flag::LAND) && t.dims() == (64, 64, 24)
        })
        .expect("a box");
    let (x, y, _) = at(&g);
    let b = g.world.add(&g.data, Item { shape, x: x + 200, y, z: 0, ..Item::default() }, true);
    // (To the screen's whole pixels and back: within a few units.)
    let screen = |(x, y, z): (i32, i32, i32)| ((x - y) / 4, (x + y) / 8 - z);
    let near = |p: Option<((i32, i32, i32), bool)>, want: (i32, i32, i32), top: bool| {
        p.is_some_and(|((x, y, z), t)| {
            (x - want.0).abs() < 8 && (y - want.1).abs() < 8 && (z - want.2).abs() <= 2 && t == top
        })
    };
    let mid = (x + 168, y - 32, 24); // (the top's middle)
    let (sx, sy) = screen(mid);
    assert!(near(g.world.point_on(b, sx, sy), mid, true), "{:?}", g.world.point_on(b, sx, sy));
    let side = (x + 200, y, 12); // (its front corner, half way down)
    let (sx, sy) = screen(side);
    assert!(near(g.world.point_on(b, sx, sy), side, false), "{:?}", g.world.point_on(b, sx, sy));
}

#[test]
#[ignore]
fn a_running_leap_is_long_and_a_jump_goes_to_the_pointer() {
    // A running leap: half of ANIM 10, 648 forward, on from the run's step it's queued behind.
    let Some((leap, ..)) = jump(30, None, None) else { return };
    assert!((648..=1100).contains(&leap), "{leap}");
    // Standing: 384 forward; to the pointer, on something to land on, if he's strong enough (32
    // a point of STR); else only a shrug.
    assert_eq!(jump(0, None, None), Some((384, 0, false)));
    // His corner lands 32 past the point (ANIM.C jumpAvatar); each frame's share rounded down,
    // as the original's: a little short.
    let (to, z, shrug) = jump(0, Some(200), None).unwrap();
    assert!((224..=232).contains(&to) && z == 24 && !shrug, "box to box: {to}, {z}");
    // Too weak for it: only a shrug (ANIM.C: the jump's doAnim finds him busy shrugging).
    assert_eq!(jump(0, Some(200), Some(3)), Some((0, 24, true)), "too weak for it");
}

#[test]
#[ignore]
fn swings_queue_two_at_most_and_a_blow_in_the_air_brings_him_down() {
    let Some(mut g) = plateau(EAST) else { return };
    // Five clicks at once in the stance: the swing playing and one more (ANIM.C avatarSwing).
    g.world.set_in_combat(AVATAR, true);
    play(&mut g, Input::default(), 40);
    let mut acts = vec![];
    for _ in 0..5 {
        acts.extend(play(&mut g, Input { attack: true, ..Input::default() }, 1));
    }
    acts.extend(play(&mut g, Input::default(), 120));
    let mut runs: Vec<_> = acts.iter().map(|a| a.0).collect();
    runs.dedup();
    let swings = runs.iter().filter(|&&a| a == action::ATTACK).count();
    assert_eq!(swings, 2, "{acts:?}");
    // Struck hard at the top of a jump straight up: no stagger, and down he comes.
    let Some(mut g) = plateau(EAST) else { return };
    play(&mut g, Input { jump: true, ..Input::default() }, 1);
    play(&mut g, Input::default(), 14);
    assert!(at(&g).2 > 8, "up");
    g.receive_hit(AVATAR, 0, 0, 8, 0x80);
    play(&mut g, Input::default(), 60);
    assert_eq!(at(&g).2, 0, "back down");
}

/// His steady pace, for a view that keeps its own: a held run east is the whole cycle's 408
/// units (both steps and the still frame) over its 18 ticks, a walk 208 over 16; none standing,
/// turning about, or once the button's let go.
#[test]
#[ignore]
fn the_steady_pace_of_a_walk_and_a_run() {
    let Some(mut g) = plateau(EAST) else { return };
    let pace = |g: &Game| g.avatar.as_ref().unwrap().pace(&g.data, &g.world);
    assert_eq!(pace(&g), None, "standing");
    play(&mut g, Input { dir: Some(EAST), run: true, ..Default::default() }, 20);
    let ((vx, vy), cycle) = pace(&g).expect("running");
    assert!((vx - 680.0).abs() < 0.5 && vy == 0.0 && (cycle - 0.6).abs() < 1e-4, "{vx} {vy} {cycle}");
    play(&mut g, Input::default(), 30);
    assert_eq!(pace(&g), None, "let go");
    play(&mut g, Input { dir: Some(EAST), ..Default::default() }, 12);
    let ((vx, _), cycle) = pace(&g).expect("walking");
    assert!((vx - 390.0).abs() < 0.5 && (cycle - 16.0 / 30.0).abs() < 1e-4, "{vx} {cycle}");
    play(&mut g, Input::default(), 30);
    let turns = play(&mut g, Input { dir: Some(6), ..Default::default() }, 2);
    assert!(turns.iter().all(|&(a, _)| a != action::WALK), "turning about first: {turns:?}");
    assert_eq!(pace(&g), None, "turning");
}

/// Held one way from a spot until he stands still, he ends where DOS ends (both started on the
/// first foot): from the hall of the red brick house on map 41 and the castle archway on map 40,
/// walking and running (DOS's ends read from its saves after the same holds; ANIMPRIM.C's
/// choice of move: as asked, a careful step turned, shifted 16 or 32 at once, a walk or run
/// turned, shifted 48; a walk's second step tested a frame further; nothing fits: he stands).
/// Not yet: castle walk 1 (DOS 13466, 8526: 8 units unexplained) and walk 3 (DOS 13158, 9162:
/// the swept ground step).
#[test]
#[ignore]
fn walks_and_runs_end_where_the_originals_do() {
    let held = |map: u16, start: (i32, i32, i32), dir: usize, run: bool| {
        let mut g = saved(2)?;
        g.put_avatar(map, start);
        let a = g.avatar.as_mut()?;
        a.dir = dir;
        a.set_first_step(true);
        let input = Input { dir: Some(dir), run, ..Input::default() };
        let (mut was, mut still) = (at(&g), 0);
        for _ in 0..900 {
            g.update(1.0 / 30.0, &input);
            still = if at(&g) == was { still + 1 } else { 0 };
            was = at(&g);
            if still >= 30 && !g.avatar.as_ref()?.busy() {
                break;
            }
        }
        Some(was)
    };
    let house = (19850, 6450, 48);
    let walks = [(19922, 6242, 48), (20430, 6254, 0), (20434, 6450, 48), (19918, 6582, 48)];
    let walks = walks.into_iter().chain([(19878, 7126, 48), (19042, 7130, 48), (19682, 6450, 48), (19718, 6254, 48)]);
    let runs = [(19922, 6242, 48), (20430, 6254, 0), (20446, 6494, 48)];
    let castle = (12774, 9010, 48);
    let castle_walks =
        [(0, (12854, 8530)), (2, (13534, 9010)), (5, (12718, 9162)), (6, (12714, 8950)), (7, (12642, 8814))];
    let castle_runs = [(12774, 8522), (13458, 8534), (13526, 9010)];
    type Place = (i32, i32, i32);
    let mut cases: Vec<(u16, Place, usize, bool, Place)> = vec![];
    cases.extend(walks.enumerate().map(|(d, end)| (41, house, d, false, end)));
    cases.extend(runs.into_iter().enumerate().map(|(d, end)| (41, house, d, true, end)));
    cases.extend(castle_walks.map(|(d, e)| (40, castle, d, false, (e.0, e.1, 48))));
    cases.extend(castle_runs.into_iter().enumerate().map(|(d, e)| (40, castle, d, true, (e.0, e.1, 48))));
    for (map, start, dir, run, end) in cases {
        let Some(got) = held(map, start, dir, run) else { return };
        assert_eq!(got, end, "map {map} {} {dir}", if run { "run" } else { "walk" });
    }
}

/// Which foot leads is kept in a save (NPCDATA 0x2F bit 0x04, as the original keeps it).
#[test]
#[ignore]
fn the_leading_foot_is_saved() {
    for first in [true, false] {
        let Some(mut g) = saved(2) else { return };
        g.avatar.as_mut().unwrap().set_first_step(first);
        let save = g.snapshot();
        let f = u8data::flex::Flex::parse(save.get("NPCDATA.DAT").unwrap().to_vec()).unwrap();
        let s = u8data::map::npc_stats(f.get(0).unwrap(), AVATAR as usize).unwrap();
        assert_eq!(s.flags[1] & 0x04 != 0, first);
        g.data.npcdata = Some(f.get(0).unwrap().to_vec());
        assert_eq!(u8engine::avatar::Avatar::new(&g.data, &g.world).unwrap().first_step(), first, "and read back");
    }
}

/// Walking on air (ANIM.C jumpAvatar, NPC.C doAnim): a jump forward is the long leap (action
/// 18), nothing climbed. From the west end of Windy Point (Argentrock) it carries him to the
/// first floating rock, as in DOS; without it the jump falls short. The leap of faith is the
/// same leap: the point's egg (LEAPFAIT) lets him walk on air once Stellos has allowed it.
#[test]
#[ignore]
fn walking_on_air_leaps_to_the_floating_rocks() {
    let leap = |airwalk: bool| {
        let mut g = saved(2)?;
        g.put_avatar(37, (13023, 18943, 112));
        g.update(1.0 / 30.0, &Input::default());
        g.stats.get_mut(AVATAR)?.airwalk = airwalk;
        g.avatar.as_mut()?.dir = 6;
        g.update(1.0 / 30.0, &Input { jump: true, dir: Some(6), ..Default::default() });
        (0..150).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
        g.world.get(AVATAR).map(|a| (a.x, a.y, a.z))
    };
    let Some(on_rock) = leap(true) else { return };
    assert!(on_rock.0 < 12200 && on_rock.2 == 112, "on the rock: {on_rock:?}");
    let short = leap(false).unwrap();
    assert!(short.0 > 12600 || short.2 < 112, "short: {short:?}");
    // The point's egg: allowed (permissionToAirWalk), not yet met Stratos.
    let mut g = saved(2).unwrap();
    g.vm().unwrap().set_global_bits(0x85, 1, 1);
    g.put_avatar(37, (13054, 18866, 112));
    (0..10).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
    assert!(g.stats.get(AVATAR).unwrap().airwalk, "walking on air");
}

/// A script turns the Avatar, then he falls and lands: he lands facing the way it turned him
/// (the original keeps one facing on him). Ours kept the controls' own, so landing turned him
/// back (Stratos's knock back then threw him the wrong way, off where DOS puts him).
#[test]
#[ignore]
fn a_script_s_turn_holds_when_he_lands() {
    let Some(mut g) = game(40) else { return };
    let a = g.world.get(AVATAR).unwrap();
    let dir = (g.world.facing(&g.data, AVATAR).unwrap() + 4) % 8;
    g.world.play(&g.data, AVATAR, action::STAND, dir);
    for _ in 0..10 {
        g.update(1.0 / 30.0, &Input::default());
    }
    g.world.set(&g.data, AVATAR, Item { z: a.z + 24, ..g.world.get(AVATAR).unwrap() });
    g.fall(AVATAR);
    for _ in 0..60 {
        g.update(1.0 / 30.0, &Input::default());
    }
    assert_eq!(g.world.get(AVATAR).unwrap().z, a.z, "landed");
    // (As his frame shows it: the way his controls hold it.)
    assert_eq!(u8engine::avatar::facing(&g.data, &g.world.get(AVATAR).unwrap()), Some(dir));
}

/// Steps in the shallows splash at the feet, steps on stone don't (ANIMCALL.C generalAnimCall).
#[test]
#[ignore]
fn a_step_in_the_shallows_splashes() {
    let Some(mut g) = game(40) else { return };
    let it = g.world.get(5426).unwrap();
    assert_eq!(it.shape, 126, "the shore by the docks");
    let top = g.data.typeflags.get(126).dims().2;
    g.put_avatar(40, (it.x - 40, it.y - 40, it.z + top));
    let splashing = |g: &u8engine::Game| g.world.objects().any(|i| g.world.get(i).is_some_and(|x| x.shape == 475));
    let (mut wet, mut dry, mut seen) = (0, 0, false);
    for _ in 0..90 {
        g.update(1.0 / 30.0, &Input { dir: Some(2), ..Default::default() });
        for e in g.take_events() {
            if let u8engine::usecode::UiEvent::Step { sfx, .. } = e {
                if sfx == 0xcd {
                    wet += 1
                } else {
                    dry += 1
                }
            }
        }
        if wet == 0 {
            assert!(!splashing(&g), "no splash before a wet step");
        }
        seen |= splashing(&g);
    }
    assert!(seen, "a wet step splashes");
    assert!(wet >= 2 && dry >= 1, "walked off the shore onto stone: {wet} wet, {dry} dry");
    // Off the shore the last splash runs out, and stone steps start none.
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input::default());
    }
    assert!(!splashing(&g), "a splash lasts its eight frames");
}

/// Someone sent the other way turns before the first step (ANIM.C turnToFace, PATHFIND.C
/// process): a look over the shoulder for each way passed (only the Avatar has those: others
/// pass them over), then a stand facing the step, then the walk; once there it turns to face
/// the spot and stands (PATHFIND.C end).
#[test]
#[ignore]
fn a_walker_turns_before_stepping_and_stands_at_the_end() {
    let Some(mut g) = game(40) else { return };
    for _ in 0..10 {
        g.update(1.0 / 30.0, &Input::default());
    }
    let ways = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
    // Someone in the fast area, with room 224 straight behind him.
    let (who, face, to) = (2..256u16)
        .filter(|&i| g.world.is_fast(i) && !g.world.is_void(i))
        .filter_map(|i| {
            let (it, f) = (g.world.get(i)?, g.world.facing(&g.data, i)?);
            let (dx, dy) = ways[(f + 4) % 8];
            let clear = (1..=7).all(|k| g.world.fits(&g.data, i, (it.x + dx * 32 * k, it.y + dy * 32 * k, it.z)));
            clear.then_some((i, f, (it.x + dx * 224, it.y + dy * 224, it.z)))
        })
        .next()
        .expect("someone to send");
    assert!(g.data.anims.get(g.world.get(who).unwrap().shape, action::LOOK_RIGHT).is_none());
    assert!(g.send_to(who, Err(to)));
    let mut seen: Vec<(usize, usize)> = vec![];
    for _ in 0..30 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        if let Some((a, d, _)) = g.world.acting(who) {
            if seen.last() != Some(&(a, d)) {
                seen.push((a, d));
            }
        }
    }
    // Turned, a step; the step that gets there after a stand (a forced turn already facing:
    // PATHFIND.C, the arriving step); at the end a stand facing the spot.
    let (back, (stand, walk)) = ((face + 4) % 8, (action::STAND, action::WALK));
    assert_eq!(seen[..4], [(stand, back), (walk, back), (stand, back), (walk, back)], "{seen:?}");
    let it = g.world.get(who).unwrap();
    let spot = u8engine::geom::dir_towards(to.0 - it.x, to.1 - it.y) as usize;
    assert_eq!(seen[4..], [(stand, spot)], "stands at the end facing the spot: {seen:?}");
}

/// In combat, advancing into a wall (Mythran's house, its wall at y 2132): the advance is
/// unstoppable, so it plays on where he is, every frame of it, weapon and all, and he stays put
/// (ANIMPRIM.C: an unstoppable frame that can't move still shows). DOS, seen in DOSBox at this
/// wall: he steps on the spot. Before, each advance failed at its first blocked frame and only
/// the weapon bobbed, between the advance's first frame and the stance.
#[test]
#[ignore]
fn advancing_into_a_wall_steps_on_the_spot() {
    let Some(mut g) = saved(10) else { return };
    g.put_avatar(8, (2805, 2200, 0));
    g.avatar.as_mut().unwrap().dir = 0;
    g.update(1.0 / 30.0, &Input { combat: true, ..Input::default() });
    play(&mut g, Input::default(), 60);
    play(&mut g, Input { dir: Some(0), ..Input::default() }, 30); // (up to the wall)
    let p = at(&g);
    assert!((2100..=2150).contains(&p.1), "by the wall: {p:?}");
    let mut frames = std::collections::BTreeSet::new();
    for _ in 0..60 {
        play(&mut g, Input { dir: Some(0), ..Input::default() }, 1);
        assert_eq!(at(&g), p, "stays put");
        assert_eq!(g.avatar.as_ref().unwrap().action(), action::ADVANCE, "advancing, not standing");
        frames.insert(g.world.get(AVATAR).unwrap().frame);
    }
    assert!(frames.len() >= 5, "every frame of it: {frames:?}");
}

/// Knocked down by a hard fall, then dropping a little further before he's up (slid off where
/// he landed): the short drop lands him on his feet (GRAVITY.C: his actions are ended and he
/// lands), and he can walk on, not left lying there for good.
#[test]
#[ignore]
fn knocked_down_then_dropping_again_he_gets_up() {
    let Some(mut g) = saved(2) else { return };
    let a = g.world.get(AVATAR).unwrap();
    g.put_avatar(g.map(), (a.x, a.y, a.z + 40));
    g.avatar.as_mut().unwrap().knock_down(false);
    g.fall(AVATAR);
    for _ in 0..200 {
        g.update(1.0 / 30.0, &Input::default());
    }
    let at = g.world.get(AVATAR).map(|it| (it.x, it.y, it.z)).unwrap();
    assert_eq!(at.2, a.z, "down on the floor");
    let moved = (0..8).any(|d| {
        for _ in 0..30 {
            g.update(1.0 / 30.0, &Input { dir: Some(d), ..Default::default() });
        }
        g.world.get(AVATAR).map(|it| (it.x, it.y, it.z)) != Some(at)
    });
    assert!(moved, "he walks on");
}
