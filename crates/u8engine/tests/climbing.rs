//! Climbing, Classic (as DOS: only what's solid and land carries the Avatar) or Enhanced (ours):
//! the climb, catching a ledge in a fall and the pull-up, walking over low things that aren't
//! land, resting and sliding off. Every place measured in the DOS game (claude/climbing.md).
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;

const N: usize = 0;
const S: usize = 4;
const W: usize = 6;

/// A place (x, y, z).
type At = (i32, i32, i32);

/// Save 2, the Avatar put at `at` on `map` facing `dir`, climbing as `classic` says.
fn put(classic: bool, map: u16, at: (i32, i32, i32), dir: usize) -> Option<Game> {
    let mut g = saved(2)?;
    g.set_classic_climbing(classic);
    g.put_avatar(map, at); // (as arriving: a teleporter he's put by doesn't fire at once)
    let it = g.world.get(AVATAR)?;
    g.world.set(&g.data, AVATAR, u8data::map::Item { x: at.0, y: at.1, z: at.2, ..it });
    g.avatar.as_mut()?.dir = dir;
    Some(g)
}

fn tick(g: &mut Game, input: Input) {
    g.update(1.0 / 30.0, &input);
}

fn here(g: &Game) -> (i32, i32, i32) {
    g.world.get(AVATAR).map(|it| (it.x, it.y, it.z)).unwrap()
}

fn hanging(g: &Game) -> bool {
    g.avatar.as_ref().is_some_and(|a| a.hanging())
}

/// Both buttons, standing, then `n` ticks with nothing pressed: where he ends.
fn climb(g: &mut Game, dir: usize, n: usize) -> (i32, i32, i32) {
    tick(g, Input { jump: true, dir: Some(dir), ..Default::default() });
    (0..n).for_each(|_| tick(g, Input::default()));
    here(g)
}

/// Dropped from where he was put, the move button held towards `dir`: where he hangs (Some),
/// or where he ends after landing (None, and that place).
fn fall_holding(g: &mut Game, dir: usize) -> (Option<At>, At) {
    g.fall(AVATAR);
    for _ in 0..90 {
        tick(g, Input { dir: Some(dir), ..Default::default() });
        if hanging(g) {
            return (Some(here(g)), here(g));
        }
    }
    (0..30).for_each(|_| tick(g, Input::default()));
    (None, here(g))
}

/// Where he goes, each place he moves to, walking `dir` for `n` ticks.
fn walk(g: &mut Game, dir: usize, n: usize) -> Vec<(i32, i32, i32)> {
    let mut v = vec![];
    for _ in 0..n {
        tick(g, Input { dir: Some(dir), ..Default::default() });
        let p = here(g);
        if v.last() != Some(&p) && p != v.first().copied().unwrap_or((0, 0, 0)) {
            v.push(p);
        }
    }
    v
}

/// A1 to A6: the climb (ANIM.C jumpAvatar): in Classic only onto a top that's solid and land
/// under two opposite corners of his footprint. (Where he ends in Classic: None, where he
/// stood; in Enhanced, the end or only its height.)
#[test]
#[ignore]
fn the_climb_classic_and_enhanced() {
    type End = (Option<(i32, i32)>, i32);
    let cases: [(At, usize, Option<At>, End); 6] = [
        ((16383, 7967, 48), N, Some((16383, 7903, 64)), (Some((16383, 7903)), 64)), // log, land
        ((11247, 4223, 48), N, None, (None, 88)),                                   // iron fence
        ((14447, 8191, 48), N, None, (None, 64)),                                   // mushroom
        ((10831, 13855, 48), N, None, (None, 88)),                                  // railing
        ((12879, 7807, 96), N, None, (Some((12879, 7751)), 136)),                   // battlement, land one edge
        ((11903, 9711, 96), W, None, (Some((11847, 9711)), 136)),                   // the same
    ];
    for (at, dir, classic, (xy, z)) in cases {
        let Some(mut g) = put(true, 40, at, dir) else { return };
        assert_eq!(climb(&mut g, dir, 90), classic.unwrap_or(at), "Classic from {at:?}");
        let mut g = put(false, 40, at, dir).unwrap();
        let end = climb(&mut g, dir, 90);
        assert_eq!(end.2, z, "Enhanced from {at:?}: {end:?}");
        if let Some((x, y)) = xy {
            assert_eq!((end.0, end.1), (x, y), "Enhanced from {at:?}");
        }
    }
}

/// B1 to B4: catching a ledge falling with the move button held (GRAVITY.C's clinging fall):
/// Classic as DOS, Enhanced as ours was.
#[test]
#[ignore]
fn catching_a_ledge_classic_and_enhanced() {
    let cases = [
        ((10767, 2447, 72), S, Ok((10767, 2447, 56)), Ok((10767, 2463, 56))),
        ((14111, 1839, 104), N, Ok((14111, 1775, 88)), Ok((14111, 1823, 88))),
        ((13919, 1455, 96), S, Err(48), Ok((13919, 1471, 80))), // the top isn't land
        ((10591, 3439, 72), S, Ok((10591, 3471, 56)), Err(48)),
    ];
    for (at, dir, classic, enhanced) in cases {
        for (mode, want) in [(true, classic), (false, enhanced)] {
            let Some(mut g) = put(mode, 40, at, dir) else { return };
            let (hung, end) = fall_holding(&mut g, dir);
            match want {
                Ok(p) => assert_eq!(hung, Some(p), "Classic {mode}, from {at:?}: ended {end:?}"),
                Err(z) => assert_eq!((hung, end.2), (None, z), "Classic {mode}, from {at:?}"),
            }
        }
    }
}

/// B5: the pull-up from the hang. Classic: played without a test, up 40 and 48 on; the button
/// let go, he stands half over the edge, so he slides off and falls (B6). Enhanced: he stands
/// there.
#[test]
#[ignore]
fn the_pull_up_classic_and_enhanced() {
    for classic in [true, false] {
        let Some(mut g) = put(classic, 40, (10767, 2447, 72), S) else { return };
        let (hung, _) = fall_holding(&mut g, S);
        assert!(hung.is_some(), "Classic {classic}: hangs");
        tick(&mut g, Input { jump: true, dir: Some(S), ..Default::default() });
        let mut seen = vec![];
        for _ in 0..150 {
            tick(&mut g, Input::default());
            seen.push(here(&g));
        }
        let end = here(&g);
        if classic {
            assert!(seen.contains(&(10767, 2495, 96)), "up and on: {seen:?}");
            assert!(end.2 < 96, "then off and down: {end:?}");
        } else {
            assert_eq!(end, (10767, 2511, 96), "standing on top");
        }
    }
}

/// B6: after the pull-up, Classic. It always ends half over the edge, unsupported, and DOS tests
/// nothing there (GRAVITY.C, ANIMPRIM.C): with the move button still held he walks straight on,
/// and that walk's first step puts him on the top; let go as the pull-up starts, he stands, the
/// stand's test fails, and he slides back off. Enhanced: he stands on the top either way. New
/// game data, each place measured in DOS (claude/climbing.md, 2026-12-09).
#[test]
#[ignore]
fn after_the_pull_up_held_he_walks_on() {
    // (put at, facing: hangs at, the pull-up ends at, then the first three places on (y))
    let cases = [
        (7, (13791, 16487, 88), N, (13791, 16471, 72), (13791, 16415, 112), [16383, 16359, 16343]),
        (31, (11167, 1495, 72), S, (11167, 1511, 56), (11167, 1559, 96), [1599, 1623, 1647]),
    ];
    let start = |classic: bool, map: u16, at: At, dir: usize| {
        let mut g = game(40)?; // (a new game, moved there)
        g.set_classic_climbing(classic);
        g.put_avatar(map, at);
        let it = g.world.get(AVATAR)?;
        g.world.set(&g.data, AVATAR, u8data::map::Item { x: at.0, y: at.1, z: at.2, ..it });
        g.avatar.as_mut()?.dir = dir;
        Some(g)
    };
    for &(map, at, dir, hang, up, step) in &cases {
        for classic in [true, false] {
            for held in [true, false] {
                let mut g = start(classic, map, at, dir).expect("game");
                let (hung, _) = fall_holding(&mut g, dir);
                // (Enhanced catches where ours always has, not where DOS does.)
                assert!(hung.is_some_and(|h| !classic || h == hang), "map {map}, Classic {classic}: hangs {hung:?}");
                let hold = Input { dir: Some(dir), ..Default::default() };
                tick(&mut g, Input { jump: true, ..hold });
                let mut seen = vec![];
                for _ in 0..120 {
                    tick(&mut g, if held { hold } else { Input::default() });
                    assert!(!hanging(&g), "map {map}, Classic {classic}, held {held}: never hangs again");
                    if seen.last() != Some(&here(&g)) {
                        seen.push(here(&g));
                    }
                }
                let end = here(&g);
                if !classic {
                    assert!(end.2 == up.2, "map {map}, Enhanced, held {held}: on the top: {seen:?}");
                    continue;
                }
                let at_up = seen.iter().position(|&p| p == up);
                assert!(at_up.is_some(), "map {map}, held {held}: up at {up:?}: {seen:?}");
                let after = &seen[at_up.unwrap()..];
                match held {
                    true => {
                        let on: Vec<i32> = after.iter().skip(1).take(3).map(|p| p.1).collect();
                        assert_eq!(on, step, "map {map}: the first steps on: {seen:?}");
                        assert!(after.iter().all(|p| p.2 == up.2), "map {map}: on along the top: {seen:?}");
                        let gone = (end.1 - up.1) * crate_dir(dir);
                        assert!(gone > 64, "map {map}: kept going: {seen:?}");
                    }
                    false => {
                        assert!(end.2 < up.2, "map {map}: let go, slid back and fell: {seen:?}");
                        if map == 7 {
                            // (Measured: back by 16423, 16439, 16455, down to z 8, dead.)
                            let back: Vec<i32> = after.iter().skip(1).take(3).map(|p| p.1).collect();
                            assert_eq!(back, [16423, 16439, 16455], "map 7: slid back: {seen:?}");
                            assert!(seen.iter().any(|p| p.2 == 8) && g.avatar_dead(), "map 7: a 104 fall: {seen:?}");
                        }
                    }
                }
            }
        }
    }
}

/// How far a move north (-1) or south (1) goes along y.
fn crate_dir(dir: usize) -> i32 {
    if dir == N {
        -1
    } else {
        1
    }
}

/// C1, C2: walking over low things that aren't land (MOTRAK.C tryMove, MOTCHECK.ASM): he
/// clears them stepping up and comes down to the floor in them, in both modes.
#[test]
#[ignore]
fn walking_through_low_plants() {
    let cases = [
        (4, (12303, 21327, 48), vec![21295, 21271, 21255, 21223, 21191, 21175, 21159], 12303),
        (40, (10927, 6767, 8), vec![6735, 6711, 6695, 6663, 6631, 6615, 6599], 10943),
    ];
    for classic in [true, false] {
        for (map, at, ys, x) in &cases {
            let Some(mut g) = put(classic, *map, *at, N) else { return };
            let v = walk(&mut g, N, 60);
            let got: Vec<i32> = v.iter().take(ys.len()).map(|p| p.1).collect();
            assert_eq!(&got, ys, "Classic {classic}, map {map}: {v:?}");
            assert!(v.iter().take(ys.len()).all(|p| p.0 == *x && p.2 == at.2), "Classic {classic}, map {map}: {v:?}");
        }
    }
}

/// D1 to D4: resting (ANIMPRIM.C checkGravity, GRAVITY.C's slide). Classic: on what isn't land
/// he slides off and falls (at his first action, or landing on it); on land he stays. Enhanced:
/// he stays on anything.
#[test]
#[ignore]
fn resting_and_sliding_off() {
    // D1: on the fence, then a turn (his first action).
    for classic in [true, false] {
        let Some(mut g) = put(classic, 40, (11247, 4167, 88), N) else { return };
        tick(&mut g, Input { dir: Some(S), ..Default::default() });
        (0..150).for_each(|_| tick(&mut g, Input::default()));
        let end = here(&g);
        match classic {
            true => assert!(end.2 == 48 && (end.0, end.1) != (11247, 4167), "slid off the fence: {end:?}"),
            false => assert_eq!(end, (11247, 4167, 88), "stays on the fence"),
        }
    }
    // D2, D3: dropped 40 onto the fence, the mushroom.
    for (at, top) in [((11247, 4167, 128), 88), ((14447, 8127, 104), 64)] {
        for classic in [true, false] {
            let Some(mut g) = put(classic, 40, at, N) else { return };
            g.fall(AVATAR);
            let mut lowest = at.2;
            for _ in 0..240 {
                tick(&mut g, Input::default());
                lowest = lowest.min(here(&g).2);
            }
            let end = here(&g);
            match classic {
                true => assert_eq!(end.2, 48, "from {at:?}: slid off and down ({end:?})"),
                false => assert_eq!((end.0, end.1, end.2, lowest), (at.0, at.1, top, top), "from {at:?}: stays on it"),
            }
        }
    }
    // D4: the log (land): on it, and dropped onto it.
    for z in [64, 104] {
        for classic in [true, false] {
            let Some(mut g) = put(classic, 40, (16383, 7903, z), N) else { return };
            g.fall(AVATAR);
            tick(&mut g, Input { dir: Some(S), ..Default::default() });
            (0..150).for_each(|_| tick(&mut g, Input::default()));
            assert_eq!(here(&g), (16383, 7903, 64), "Classic {classic}, from z {z}: stays on the log");
        }
    }
}

/// B6: hanging where DOS hangs with a floor just under him (B2, half in the tree stump), he
/// stays hanging, and both buttons pull him up onto the top (WORLD.C: no test first).
#[test]
#[ignore]
fn hanging_over_a_floor_pulls_up() {
    let Some(mut g) = put(true, 40, (14111, 1839, 104), N) else { return };
    let (hung, _) = fall_holding(&mut g, N);
    assert_eq!(hung, Some((14111, 1775, 88)));
    let hold = Input { dir: Some(N), ..Default::default() };
    (0..30).for_each(|_| tick(&mut g, hold));
    assert!(hanging(&g), "still hanging");
    tick(&mut g, Input { jump: true, ..hold });
    let top = (0..60).map(|_| (tick(&mut g, Input::default()), here(&g).2).1).max();
    assert_eq!(top, Some(128), "up on top");
}

/// Climbing Classic, sliding off the top of a cabbage patch (map 7) into the gap between it and
/// the next, the width of his footprint: turned right back from each in turn (GRAVITY.C) he
/// never moved again, standing in the air, his moves ignored as he was still falling. Now he
/// drops down between them, onto the ground.
#[test]
#[ignore]
fn wedged_while_sliding_he_drops() {
    let Some(mut g) = put(true, 7, (11391, 20872, 18), 0) else { return };
    g.hurl(AVATAR, (0, 0, 0), 2, None);
    for _ in 0..150 {
        tick(&mut g, Input::default());
    }
    let p = here(&g);
    assert_eq!((p, g.world.floor_under(AVATAR)), ((11455, 20808, 8), Some(8)), "down on the ground");
    tick(&mut g, Input { dir: Some(4), ..Input::default() });
    for _ in 0..30 {
        tick(&mut g, Input { dir: Some(4), ..Input::default() });
    }
    assert_ne!(here(&g), p, "and walks away");
}

/// Jumps into the castle's outer wall (map 40, its south side), both modes: a standing jump
/// aimed up at the wall walk (as the mouse sends it: north-east, the pointer far, on the walk's
/// floor at 136), stopped by the wall a frame after take-off, plays on in the air where it
/// stopped only until its first frame on the ground, and there he falls (ANIMPRIM.C: stopMoving,
/// checkGravity); a running jump into it comes down at once. Down on the floor within 2 seconds,
/// and the held move button walks him away.
#[test]
#[ignore]
fn a_jump_into_the_castle_wall_comes_down() {
    use u8engine::avatar::Aim;
    const NE: usize = 1;
    const NW: usize = 7;
    for classic in [true, false] {
        for running in [false, true] {
            let at = if running { (12295, 16033, 48) } else { (12319, 15993, 48) };
            let Some(mut g) = put(classic, 40, at, if running { NW } else { NE }) else { return };
            let walk = g.world.objects().find(|&id| {
                g.world.get(id).is_some_and(|it| it.shape == 564 && (it.x, it.y, it.z) == (12799, 15871, 136))
            });
            let aim = Some(Aim { at: (12730, 15638, 136), on: walk.expect("the wall walk's floor") });
            if running {
                for t in 0..15 {
                    tick(&mut g, Input { dir: Some(NW), run: true, jump: t == 14, ..Input::default() });
                }
            } else {
                tick(&mut g, Input { dir: Some(NE), run: true, jump: true, aim, ..Input::default() });
            }
            let mut up = 0;
            for _ in 0..60 {
                tick(&mut g, Input::default());
                let p = here(&g);
                up = if p.2 > 48 || hanging(&g) { up + 1 } else { 0 };
                let landing = g.world.get(AVATAR).is_some_and(|it| matches!(it.frame, 188 | 189));
                assert!(!(landing && p.2 > 48), "classic {classic}, running {running}: landing in the air at {p:?}");
            }
            let p = here(&g);
            assert_eq!((p.2, up), (48, 0), "classic {classic}, running {running}: down on the floor at {p:?}");
            for _ in 0..30 {
                tick(&mut g, Input { dir: Some(4), ..Input::default() });
            }
            assert_ne!(here(&g), p, "classic {classic}, running {running}: and walks away");
        }
    }
}

/// Map 7, a standing jump north into the cliff: up to 24 at y 16456 (its face), then down to 8,
/// and he walks on.
#[test]
#[ignore]
fn a_standing_jump_into_a_cliff_comes_down() {
    for classic in [true, false] {
        let Some(mut g) = put(classic, 7, (13791, 16560, 8), N) else { return };
        tick(&mut g, Input { dir: Some(N), jump: true, ..Input::default() });
        let mut seen = vec![];
        for _ in 0..60 {
            tick(&mut g, Input::default());
            seen.push(here(&g));
        }
        let top = *seen.iter().max_by_key(|p| p.2).unwrap();
        assert_eq!((top.1, top.2), (16456, 24), "classic {classic}: up to the cliff's face");
        assert_eq!(seen.last().unwrap().2, 8, "classic {classic}: down again");
        let p = here(&g);
        for _ in 0..30 {
            tick(&mut g, Input { dir: Some(S), ..Input::default() });
        }
        assert_ne!(here(&g), p, "classic {classic}: and walks on");
    }
}

/// Random runs, walks and jumps (aimed at tops nearby, as the mouse aims them) along the castle's
/// outer wall (map 40), 20,000 ticks in each mode: never left up off a floor without falling or
/// hanging. Still and up off the floor more than 10 ticks fails; but for a standing jump stopped
/// in the air, whose frames play on there until the first on the ground (ANIMPRIM.C): its ten
/// frames in the air, so up to 24 ticks inside a jump (playing on to its end, it was 30).
#[test]
#[ignore]
fn random_play_by_the_castle_wall_never_leaves_him_up() {
    use u8data::typeflag::flag;
    use u8engine::avatar::Aim;
    for classic in [true, false] {
        let Some(mut g) = put(classic, 40, (12319, 15993, 48), N) else { return };
        let tops: Vec<_> = g
            .world
            .objects()
            .filter_map(|id| Some((id, g.world.get(id)?)))
            .filter(|(_, it)| it.z > 0 && g.data.typeflags.get(it.shape).has(flag::LAND | flag::SOLID))
            .map(|(id, it)| {
                let (xd, yd, zd) = g.data.typeflags.get(it.shape).dims();
                (id, (it.x - xd / 2, it.y - yd / 2, it.z + zd))
            })
            .collect();
        // Spots on the grass by the outer wall's south and north sides, facing it.
        let spots = [
            (12319, 15993, 48, N),
            (13151, 15993, 48, N),
            (14495, 15993, 48, N),
            (10271, 2039, 48, S),
            (11231, 1975, 48, S),
            (12159, 2039, 48, S),
        ];
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut t, mut still, mut in_jump, mut last) = (0, 0, 0, (0, 0, 0));
        while t < 20_000 {
            if t % 1500 == 0 {
                let (x, y, z, d) = spots[rnd(spots.len() as u64) as usize];
                g.put_avatar(40, (x, y, z));
                g.avatar.as_mut().unwrap().dir = d;
            }
            let dir = rnd(8) as usize;
            let (run, careful) = (rnd(2) == 0, rnd(5) == 0);
            let (len, jump_at) = (5 + rnd(40) as i32, rnd(30) as i32);
            let p = here(&g);
            let near: Vec<_> =
                tops.iter().filter(|(_, a)| (a.0 - p.0).abs() < 300 && (a.1 - p.1).abs() < 300 && a.2 > p.2).collect();
            let aim = (!near.is_empty() && rnd(2) == 0).then(|| {
                let (on, at) = *near[rnd(near.len() as u64) as usize];
                Aim { at, on }
            });
            let held = rnd(2) == 0;
            // Half the time a standing jump: still first, then one the way he faces.
            let standing = rnd(2) == 0;
            let facing = g.avatar.as_ref().unwrap().dir;
            for k in 0..len + 60 {
                let moving = !standing && (k < len || (held && k < len + 30));
                let jump = if standing { k == len } else { k == jump_at };
                let way = if standing && (k == len || (held && k > len && k < len + 30)) { Some(facing) } else { None };
                let i = Input { dir: way.or(moving.then_some(dir)), run, careful, jump, aim, ..Input::default() };
                tick(&mut g, i);
                t += 1;
                let (it, a) = (g.world.get(AVATAR).unwrap(), g.avatar.as_ref().unwrap());
                let q = (it.x, it.y, it.z);
                let up = q.2 > 0 && g.world.floor_under(AVATAR) != Some(q.2) && !a.hanging();
                let jumping = a.busy() && a.action() == u8data::anim::action::JUMP;
                still = if q == last && up && !jumping { still + 1 } else { 0 };
                in_jump = if jumping && up { in_jump + 1 } else { 0 };
                assert!(
                    still <= 10 && in_jump <= 24,
                    "classic {classic}, tick {t}: left up at {q:?}, floor {:?}",
                    g.world.floor_under(AVATAR)
                );
                last = q;
            }
        }
    }
}

/// The Avatar's hanging status (0x1000) as his actions have it (ANIMPRIM.C): Stratos's scene
/// sets it on him and nothing takes it off, so a standing jump stopped by the tomb's wall on
/// map 50 left him in the air for good (the tester's save after Stratos: 0x1401). His next
/// action takes it off: he's down within 2 seconds and walks; without it, as before.
#[test]
#[ignore]
fn after_stratos_a_jump_stopped_by_a_wall_comes_down() {
    const NW: usize = 7;
    for flags in [0x1401u16, 0x0401] {
        let Some(mut g) = saved(0) else { return };
        g.put_avatar(50, (15664, 6092, 48));
        let it = g.world.get(AVATAR).unwrap();
        g.world.set(&g.data, AVATAR, u8data::map::Item { x: 15664, y: 6092, z: 48, flags, ..it });
        g.avatar.as_mut().unwrap().dir = NW;
        tick(&mut g, Input { jump: true, dir: Some(NW), ..Default::default() });
        (0..60).for_each(|_| tick(&mut g, Input::default()));
        assert_eq!(here(&g), (15592, 6020, 48), "down ({flags:#x})");
        assert_eq!(g.world.get(AVATAR).unwrap().flags & 0x1000, 0, "not hanging");
        let p = here(&g);
        (0..30).for_each(|_| tick(&mut g, Input { dir: Some(4), ..Default::default() }));
        assert_ne!(here(&g), p, "and walks ({flags:#x})");
    }
}

/// Hanging from a ledge (B6), the status is on. Let go (onto the stump just under him), it's off. Pulled up, it stays
/// on through the pull-up (an action marked hanging too) and after, as nothing more plays
/// (WORLD.C plays only the pull-up), until his next move.
#[test]
#[ignore]
fn hanging_status_while_he_hangs() {
    let bit = |g: &Game| g.world.get(AVATAR).unwrap().flags & 0x1000 != 0;
    for pull in [true, false] {
        let Some(mut g) = put(true, 40, (14111, 1839, 104), N) else { return };
        let (hung, _) = fall_holding(&mut g, N);
        assert!(hung.is_some() && bit(&g), "on while hanging");
        let hold = Input { dir: Some(N), ..Default::default() };
        tick(&mut g, if pull { Input { jump: true, ..hold } } else { Input::default() });
        let top = (0..60).map(|_| (tick(&mut g, Input::default()), here(&g).2).1).max();
        assert!(!hanging(&g), "not hanging");
        if pull {
            assert_eq!(top, Some(128), "up on top");
            (0..30).for_each(|_| tick(&mut g, hold));
        }
        assert!(!bit(&g), "off once he's moved on ({})", if pull { "up" } else { "down" });
    }
}
