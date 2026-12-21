//! Fighting: the Avatar's stance, swings, kicks and blocks; people and monsters fighting back,
//! dying, loot and the risen.
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;

#[test]
#[ignore]
fn the_avatar_draws_its_weapon_and_fights() {
    use u8data::anim::action;
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input, secs: f32| {
        for _ in 0..(secs * 30.0) as usize {
            g.update(1.0 / 30.0, &input);
        }
    };
    let frame = |g: &Game, act: usize| {
        let a = g.world.get(AVATAR).unwrap();
        let dir = g.avatar.as_ref().unwrap().dir;
        u8engine::avatar::anim_frame(&g.data, a.shape, act, dir, 0).map(|f| f.0) == Some(a.frame)
    };
    assert!(!g.in_combat() && g.world.overlay(AVATAR).is_none(), "at ease the dagger is put away");
    step(&mut g, Input { combat: true, ..Default::default() }, 1.0 / 30.0);
    assert!(g.in_combat());
    step(&mut g, Input::default(), 1.5);
    assert!(frame(&g, action::COMBAT_STAND), "readied, in combat stance");
    let o = g.world.overlay(AVATAR).expect("the dagger drawn over the Avatar");
    assert_eq!(o.shape, 245);
    // A swing, then back in stance.
    step(&mut g, Input { attack: true, ..Default::default() }, 1.0 / 30.0);
    assert!(g.avatar.as_ref().unwrap().busy());
    step(&mut g, Input::default(), 1.0);
    assert!(frame(&g, action::COMBAT_STAND));
    // Stepping forward keeps the stance; running puts the weapon away.
    let dir = g.avatar.as_ref().unwrap().dir;
    step(&mut g, Input { dir: Some(dir), ..Default::default() }, 0.3);
    assert!(g.in_combat());
    step(&mut g, Input { dir: Some(dir), run: true, ..Default::default() }, 0.6);
    assert!(!g.in_combat() && g.world.overlay(AVATAR).is_none());
    // Scripts can start and end it too (conversations do).
    step(&mut g, Input::default(), 1.0);
    g.world.set_in_combat(AVATAR, true);
    step(&mut g, Input::default(), 0.1);
    assert!(frame(&g, action::COMBAT_STAND) && g.world.overlay(AVATAR).is_some());
    // A frame set by a script isn't the stance: no dagger floating beside it.
    let mut a = g.world.get(AVATAR).unwrap();
    a.frame += 1;
    g.world.set(&g.data, AVATAR, a);
    step(&mut g, Input::default(), 0.1);
    assert!(g.world.overlay(AVATAR).is_none());
}

/// Running out of a fight (WORLD.C): the weapon goes away, then he runs, out of the stance (the
/// run has its own music); let go, it's drawn again and he's back in the stance.
#[test]
#[ignore]
fn running_puts_the_weapon_away_till_he_stops() {
    use u8data::anim::action;
    let Some(mut g) = saved(2) else { return };
    assert!(g.put_avatar(41, (19850, 6450, 48))); // (the red brick house: room to run north-east)
    let acts = |g: &mut Game, input: Input, secs: f32| {
        (0..(secs * 30.0) as usize)
            .map(|_| {
                g.update(1.0 / 30.0, &input);
                g.take_events();
                g.avatar.as_ref().unwrap().action()
            })
            .collect::<Vec<_>>()
    };
    acts(&mut g, Input { combat: true, ..Default::default() }, 1.0 / 30.0);
    acts(&mut g, Input::default(), 1.5);
    let seen = acts(&mut g, Input { dir: Some(1), run: true, ..Default::default() }, 2.0);
    assert!(seen.contains(&action::UNREADY_WEAPON) && seen.contains(&action::RUN), "{seen:?}");
    assert!(!g.in_combat() && g.avatar.as_ref().unwrap().combat_pending());
    let seen = acts(&mut g, Input::default(), 2.0);
    assert!(seen.contains(&action::READY_WEAPON) && g.in_combat(), "{seen:?}");
    assert!(!g.avatar.as_ref().unwrap().combat_pending());
}

#[test]
#[ignore]
fn swings_hurt_people_until_they_die() {
    use u8data::anim::action;
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input, secs: f32| {
        for _ in 0..(secs * 30.0).ceil() as usize {
            g.update(1.0 / 30.0, &input);
        }
    };
    // Stand the Avatar right behind Mordea (NPC 7), facing her (+x is facing 2). She's one of
    // those the game keeps alive (NPCDATA's immortal flag); a script could lift that.
    let m = 7;
    assert!(g.stats.get(m).unwrap().immortal);
    g.receive_hit(m, 0, 2, 999, u8engine::combat::dmg::PIERCE);
    assert!(!g.stats.get(m).unwrap().dead, "immortal");
    g.stats.get_mut(m).unwrap().immortal = false;
    let her = g.world.get(m).unwrap();
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (her.x - 64, her.y, her.z);
    g.world.set(&g.data, AVATAR, a);
    g.avatar.as_mut().unwrap().dir = 2;
    assert_eq!(g.swing_target(AVATAR, 2, 1), Some(m), "she's within a step");
    step(&mut g, Input { combat: true, ..Default::default() }, 1.0 / 30.0);
    step(&mut g, Input::default(), 1.5);
    let full = g.stats.get(m).unwrap().hp;
    for _ in 0..60 {
        step(&mut g, Input { attack: true, ..Default::default() }, 1.0 / 30.0);
        step(&mut g, Input::default(), 0.6);
        if g.stats.get(m).unwrap().dead {
            break;
        }
    }
    let s = g.stats.get(m).unwrap();
    assert!(s.dead && s.hp == 0, "dead after enough swings (had {full} hit points)");
    step(&mut g, Input::default(), 2.0);
    let dir = 6; // facing the Avatar (facing 2) back
    let last = g.data.anims.get(her.shape, action::DIE).unwrap().frames[dir].len() - 1;
    let fallen = u8engine::avatar::anim_frame(&g.data, her.shape, action::DIE, dir, last).unwrap().0;
    assert_eq!(g.world.get(m).unwrap().frame, fallen, "she lies where she fell");
    assert_eq!(g.swing_target(AVATAR, 2, 1), None, "the dead aren't struck again");
    // Saved: no hit points left.
    let save = g.snapshot();
    let f = u8data::flex::Flex::parse(save.get("NPCDATA.DAT").unwrap().to_vec()).unwrap();
    assert_eq!(u8data::map::npc_stats(f.get(0).unwrap(), m as usize).unwrap().hit_points, 0);
}

#[test]
#[ignore]
fn the_avatar_staggers_and_can_die() {
    let Some(mut g) = game(40) else { return };
    let hp = g.stats.get(AVATAR).unwrap().hp;
    // A trap's piercing blow: no armour, no dodging.
    use u8engine::combat::dmg;
    g.receive_hit(AVATAR, 0, 2, 5, dmg::PIERCE);
    assert_eq!(g.stats.get(AVATAR).unwrap().hp, hp - 5);
    assert!(g.avatar.as_ref().unwrap().busy(), "staggering");
    // A plain one: armour class 7 takes 21% off, the fraction kept by chance.
    g.receive_hit(AVATAR, 0, 2, 10, dmg::NORMAL);
    let took = hp - 5 - g.stats.get(AVATAR).unwrap().hp;
    assert!(took == 7 || took == 8, "{took}");
    g.receive_hit(AVATAR, 0, 2, 999, dmg::PIERCE);
    assert!(g.avatar_dead());
    (0..60).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default())); // falling back
    let at = g.world.get(AVATAR).map(|a| (a.x, a.y));
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input { dir: Some(2), ..Default::default() });
    }
    assert_eq!(g.world.get(AVATAR).map(|a| (a.x, a.y)), at, "the dead don't walk");
}

#[test]
#[ignore]
fn people_fight_back() {
    let Some(mut g) = game(40) else { return };
    let tick = |g: &mut Game, secs: f32| {
        for _ in 0..(secs * 30.0) as usize {
            g.update(1.0 / 30.0, &Input::default());
        }
    };
    // A castle guard (NPC 50, a few steps off) struck by the Avatar comes after it.
    let guard = 50;
    let far = |g: &Game| {
        let (a, b) = (g.world.get(AVATAR).unwrap(), g.world.get(guard).unwrap());
        (a.x - b.x).abs().max((a.y - b.y).abs())
    };
    // The double door between them shuts as the map starts (its LOCKDOOR egg); open it again.
    tick(&mut g, 4.0);
    let door = g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == 69 && it.y == 9215));
    assert!(g.trigger(door.expect("the shut door"), u8engine::usecode::event::USE));
    tick(&mut g, 2.0);
    let start = far(&g);
    assert!(start > 200, "starts {start} away");
    // A fall of its own blames nobody: no fight, no call for help.
    g.receive_hit(guard, 0, 0, 1, u8engine::combat::dmg::FALLING);
    assert!(!g.world.in_combat(guard) && !g.world.in_combat(51), "a fall starts no fight");
    g.receive_hit(guard, AVATAR, 0, 1, u8engine::combat::dmg::PIERCE);
    assert_eq!(g.world.target(guard).now, AVATAR);
    assert!(g.world.in_combat(guard));
    // Struck, he cries "Guardsmen, to arms!" (his going-into-combat script, as DOS shows it),
    // once, and the guards nearby come: the next one (NPC 51) is running in within a second or
    // two in DOS.
    g.receive_hit(guard, AVATAR, 0, 1, u8engine::combat::dmg::PIERCE);
    g.update(1.0 / 30.0, &Input::default());
    let barks = format!("{:?}", g.vm().unwrap().events.drain(..).collect::<Vec<_>>());
    assert_eq!(barks.matches("to arms").count(), 3, "50 once, and 51 and 61 called in: {barks}");
    assert!(g.world.in_combat(51) && g.world.target(51).now == AVATAR, "the next guard comes too");
    assert!(!g.world.in_combat(7), "Mordea (no quarrel with the Avatar) stays out of it");
    let d51 = |g: &Game| {
        let (a, b) = (g.world.get(AVATAR).unwrap(), g.world.get(51).unwrap());
        (a.x - b.x).abs().max((a.y - b.y).abs())
    };
    let (from, was) = (d51(&g), g.world.get(guard).map(|it| (it.x, it.y)));
    let hp = g.stats.get(AVATAR).unwrap().hp;
    for _ in 0..40 {
        tick(&mut g, 0.5);
        if g.stats.get(AVATAR).unwrap().hp < hp {
            break;
        }
    }
    // (Guard 50, the wall between them, goes off along it: the original's pathfinder plans no
    // way round, COMBATBR.C gotoTarget. He keeps after the Avatar.)
    assert!(
        g.world.get(guard).map(|it| (it.x, it.y)) != was && g.world.target(guard).now == AVATAR,
        "50 goes after it"
    );
    assert!(d51(&g) < from, "NPC 51 closed in too ({} from {from})", d51(&g));
    let left = g.stats.get(AVATAR).unwrap().hp;
    assert!(left < hp, "a guard's blade gets through armour class 7 ({left} of {hp})");
    // Out of combat, it stands down.
    g.world.set_in_combat(guard, false);
    tick(&mut g, 1.0);
    assert!(!g.world.in_combat(guard));
}

/// Struck by anyone, whatever side they're on, someone not fighting yet turns on them (ITEM.C
/// receiveHit; a tester: Raff, struck by the Avatar's summoned skeleton, stood there and could
/// still be talked to). Fighting, he won't talk. Already after someone, a stray blow from
/// another doesn't turn him (COMBATBR.C: only a brain with nobody to fight takes the striker).
#[test]
#[ignore]
fn struck_by_anyone_they_fight_back() {
    use u8engine::combat::dmg;
    let Some(mut g) = game(40) else { return };
    g.update(1.0 / 30.0, &Input::default()); // (the fast area: where people fight)
    let (guard, other) = (50, 51); // (two guards: no enemies of each other)
    let (a, b) = (g.stats.get(guard).unwrap(), g.stats.get(other).unwrap());
    assert!(!a.is_enemy(&b) && !g.world.in_combat(guard));
    g.receive_hit(guard, other, 0, 1, dmg::PIERCE);
    assert!(g.world.in_combat(guard) && g.world.target(guard).now == other, "after whoever struck him");
    assert!(!g.use_item(guard), "no talking while he fights");
    // Already after 51, the Avatar's blow doesn't turn him.
    g.receive_hit(guard, AVATAR, 0, 1, dmg::PIERCE);
    assert_eq!(g.world.target(guard).now, other, "keeps to his quarry");
}

/// Killed by a blow, someone acts out nothing more, whatever a script asks (ITEM.C receiveHit's
/// anim lock, NPC.C doAnim): the guard of Tenebrae's interrogation (egg FIGHT) lies still, and
/// stays so through a save.
#[test]
#[ignore]
fn the_dead_act_out_nothing_more() {
    let Some(mut g) = game(40) else { return };
    g.put_avatar(40, (11664, 14608, 48));
    g.update(1.0 / 30.0, &Input::default());
    let before: Vec<u16> = g.world.objects().filter(|&id| id < 256).collect();
    let made = |g: &Game| {
        g.world.objects().find(|&id| id < 256 && !before.contains(&id) && g.world.get(id).unwrap().shape == 574)
    };
    for _ in 0..200 {
        if made(&g).is_some() {
            break;
        }
        g.trigger(18930, u8engine::usecode::event::ENTER_FAST_AREA); // (it starts about one time in six)
        g.update(1.0 / 30.0, &Input::default());
    }
    let guard = made(&g).expect("the scene");
    for _ in 0..90 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    g.receive_hit(guard, AVATAR, 0, 500, 0);
    let mut acted = 0;
    for t in 0..600 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
        acted += (t > 60 && g.world.is_acting(guard)) as u32;
    }
    assert_eq!(acted, 0, "lies still");
    let back = u8data::save::Save::parse(&g.snapshot().to_bytes()).unwrap();
    let g2 = Game::new(
        u8data::GameData::load_save(&std::path::PathBuf::from(std::env::var("U8_DATA").unwrap()), Some(&back)).unwrap(),
        None,
        None,
    )
    .unwrap();
    assert!(g2.stats.get(guard).unwrap().anim_lock, "kept");
}

#[test]
#[ignore]
fn monsters_hit_by_their_kind() {
    use u8engine::combat::dmg;
    let m = u8engine::monsters::get(574).unwrap();
    assert_eq!((m.name, m.damage, m.armour, m.damage_type), ("guard", (8, 15), 25, dmg::BLADE));
    let Some(mut g) = game(40) else { return };
    // A guard's armour 25 takes 75% off a plain blow; piercing gets through whole.
    let hp = g.stats.get(50).unwrap().hp;
    g.receive_hit(50, 0, 0, 8, dmg::NORMAL);
    assert_eq!(g.stats.get(50).unwrap().hp, hp - 2);
    // Alignments: guards (side 1) count the Avatar (2) an enemy; it isn't theirs.
    let (guard, av) = (g.stats.get(50).unwrap(), g.stats.get(AVATAR).unwrap());
    assert!(guard.is_enemy(&av) && !av.is_enemy(&guard));
}

#[test]
#[ignore]
fn monster_eggs_hatch_into_free_npc_slots() {
    use u8engine::world::item_flag::{ETHEREAL, FAST_ONLY};
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let Ok(mut g) = Game::open(&dir, Some(0), Some(3)) else { return };
    let tick = |g: &mut Game, secs: f32| {
        for _ in 0..(secs * 30.0) as usize {
            g.update(1.0 / 30.0, &Input::default());
        }
    };
    let place = |g: &mut Game, (x, y, z): (i32, i32, i32)| {
        let mut a = g.world.get(AVATAR).unwrap();
        (a.x, a.y, a.z) = (x, y, z);
        g.world.set(&g.data, AVATAR, a);
    };
    skip_opening(&mut g);
    // Into the range of a MONEGG usecode egg (id 1) on the shore: its monster eggs hatch a child
    // and a torax into the first free NPC slots (62 on, as the original's free list has them).
    // (Made sure to: each egg hatches by its chance, tests/wander.rs.)
    let monster_egg = |g: &Game, id| {
        let it = g.world.get(id).unwrap();
        g.data.typeflags.get(it.shape).family == u8data::typeflag::family::MONSTEREGG
    };
    for id in g.world.objects().filter(|&id| monster_egg(&g, id)).collect::<Vec<_>>() {
        let mut e = g.world.get(id).unwrap();
        e.quality |= 7 << 11;
        g.world.set(&g.data, id, e);
    }
    place(&mut g, (14207, 2783, 48));
    tick(&mut g, 1.0);
    let hatched: Vec<u16> =
        (2..256u16).filter(|&id| g.world.get(id).is_some_and(|it| it.flags & FAST_ONLY != 0)).collect();
    assert_eq!(hatched, [62, 63]);
    let torax = g.world.get(63).unwrap();
    assert_eq!(torax.shape, 120);
    let s = g.stats.get(63).unwrap();
    assert!((40..=55).contains(&s.hp) && (8..=12).contains(&s.dex), "rolled from the torax's ranges: {s:?}");
    assert_eq!((s.alignment, s.enemies, s.str), (4, 2, 0));
    // Loitering (activity 0): it wanders off within a few seconds (near the Avatar).
    place(&mut g, (torax.x - 600, torax.y, torax.z));
    tick(&mut g, 10.0);
    let moved = g.world.get(63).unwrap();
    assert_ne!((moved.x, moved.y), (torax.x, torax.y), "loitering");
    // Out of the fast area: put away, the slot free again; saved as the original does.
    place(&mut g, (11494, 2330 + 4000, 48));
    tick(&mut g, 1.0);
    assert!(g.world.is_void(63));
    let save = g.snapshot();
    let f = u8data::flex::Flex::parse(save.get("ITEMCACH.DAT").unwrap().to_vec()).unwrap();
    let (_, row) = u8data::map::actor_row(f.get(0).unwrap(), 63).unwrap();
    assert_eq!((row.shape, row.flags & (ETHEREAL | FAST_ONLY)), (120, ETHEREAL | FAST_ONLY));
}

#[test]
#[ignore]
fn the_dead_leave_loot_and_skeletons_rise() {
    use u8engine::combat::dmg;
    use u8engine::usecode::UiEvent;
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let Ok(mut g) = Game::open(&dir, Some(0), Some(3)) else { return };
    let tick = |g: &mut Game, secs: f32| {
        for _ in 0..(secs * 30.0) as usize {
            g.update(1.0 / 30.0, &Input::default());
        }
    };
    tick(&mut g, 0.2);
    let a = g.world.get(AVATAR).unwrap();
    let egg = |shape: u32, x: i32, y: i32| u8data::map::Item {
        x: a.x + x,
        y: a.y + y,
        z: a.z,
        quality: shape as u16,
        mapnum: 2 << 3 | 2,
        ..Default::default()
    };
    // Somewhere with room, a few steps off.
    let hatch = |g: &mut Game, shape: u32| {
        let near = (-6..=6).flat_map(|x| (-6..=6).map(move |y| (x * 64, y * 64))).filter(|&(x, y)| (x, y) != (0, 0));
        near.into_iter().find_map(|(x, y)| g.hatch_monster(egg(shape, x, y)))
    };
    // A torax always leaves meat; its body opens for searching.
    let torax = hatch(&mut g, 120).expect("room by the Avatar");
    g.receive_hit(torax, AVATAR, 2, 999, dmg::PIERCE);
    assert!(g.stats.get(torax).unwrap().dead);
    let loot: Vec<u32> = g.world.contents(torax).iter().filter_map(|&i| g.world.get(i)).map(|it| it.shape).collect();
    assert_eq!(loot, [537]);
    g.vm().unwrap().events.clear();
    assert!(g.use_item(torax));
    let ev: Vec<UiEvent> = g.vm().unwrap().events.drain(..).collect();
    assert!(ev.iter().any(|e| matches!(e, UiEvent::OpenGump { gump: 12, .. })), "{ev:?}");
    // A skeleton gets up again within 30 seconds, fresh and fighting; burnt, it stays down.
    let bones = hatch(&mut g, 119).expect("room by the Avatar");
    g.receive_hit(bones, AVATAR, 2, 999, dmg::PIERCE);
    assert!(g.stats.get(bones).unwrap().dead);
    // (As it gets up: after that the fight wears it down.)
    for _ in 0..31 * 30 {
        if !g.stats.get(bones).unwrap().dead {
            break;
        }
        tick(&mut g, 1.0 / 30.0);
    }
    let s = g.stats.get(bones).unwrap();
    assert!(!s.dead && (35..=45).contains(&s.hp), "risen: {s:?}");
    assert!(g.world.in_combat(bones));
}

#[test]
#[ignore]
fn kicks_land_and_blocks_soften_blows() {
    use u8engine::combat::dmg;
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input, secs: f32| {
        for _ in 0..(secs * 30.0).ceil() as usize {
            g.update(1.0 / 30.0, &input);
        }
    };
    let hp = |g: &Game, id| g.stats.get(id).unwrap().hp;
    // A blow taken standing, then the same one caught while blocking.
    let before = hp(&g, AVATAR);
    g.receive_hit(AVATAR, 0, 6, 20, dmg::BLUNT);
    let open = before - hp(&g, AVATAR);
    step(&mut g, Input::default(), 1.0);
    step(&mut g, Input { combat: true, ..Default::default() }, 1.0 / 30.0);
    step(&mut g, Input::default(), 1.5);
    step(&mut g, Input { block: true, ..Default::default() }, 0.5);
    assert!(g.avatar.as_ref().unwrap().blocking());
    let before = hp(&g, AVATAR);
    g.receive_hit(AVATAR, 0, 6, 20, dmg::BLUNT);
    let blocked = before - hp(&g, AVATAR);
    assert!(blocked < open, "blocking took some off ({blocked} vs {open})");
    step(&mut g, Input { block: true, dir: Some(2), ..Default::default() }, 0.5);
    assert!(!g.avatar.as_ref().unwrap().blocking(), "stepping lets go");
    step(&mut g, Input { block: true, ..Default::default() }, 0.5);
    step(&mut g, Input::default(), 0.5);
    assert!(!g.avatar.as_ref().unwrap().blocking(), "let go");
    // Kicks at Mordea (NPC 7) right in front.
    let m = 7;
    g.stats.get_mut(m).unwrap().immortal = false;
    let her = g.world.get(m).unwrap();
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (her.x - 64, her.y, her.z);
    g.world.set(&g.data, AVATAR, a);
    g.avatar.as_mut().unwrap().dir = 2;
    let full = hp(&g, m);
    for _ in 0..30 {
        step(&mut g, Input { kick: true, ..Default::default() }, 1.0 / 30.0);
        step(&mut g, Input::default(), 1.0);
        if hp(&g, m) < full {
            break;
        }
    }
    assert!(hp(&g, m) < full, "a kick landed");
    let str = g.stats.get(AVATAR).unwrap().str as i16;
    assert!(full - hp(&g, m) <= str / 2 + 4, "kicks do 4 to 4 + half strength (no magic leggings here)");
    assert!(g.stats.get(m).unwrap().stunned > 0, "and stun");
    // Stunned, every blow lands.
    for _ in 0..20 {
        let before = hp(&g, m);
        g.stats.get_mut(m).unwrap().stunned = 10;
        g.stats.get_mut(m).unwrap().dex = 25;
        g.stats.get_mut(AVATAR).unwrap().dex = 1;
        g.receive_hit(m, AVATAR, 6, 1, dmg::NORMAL);
        assert_eq!(hp(&g, m), before - 1);
    }
    g.stats.get_mut(m).unwrap().stunned = 0;
    step(&mut g, Input::default(), 0.1);
}

/// Struck while fighting (ITEM.C receiveHit), a monster's swing or step is cut short and it
/// stumbles (a ghoul, every blow that hurts); a spiked kind (a troll: piercing-proof) only one
/// blow in ten.
#[test]
#[ignore]
fn struck_in_a_fight_they_stagger() {
    use u8data::anim::action;
    use u8engine::combat::dmg;
    let Some(mut g) = by_the_docks() else { return };
    // A ghoul coming for the Avatar: each blow, mid-walk or mid-swing, it stumbles.
    let ghoul = hatch_near(&mut g, 142).expect("room");
    g.world.set_target(ghoul, AVATAR);
    let mut staggered = 0;
    for _ in 0..10 {
        for _ in 0..300 {
            if g.world.acting(ghoul).is_some_and(|a| matches!(a.0, action::WALK | action::ATTACK | action::ADVANCE)) {
                break;
            }
            g.update(1.0 / 30.0, &Input::default());
        }
        g.stats.get_mut(ghoul).unwrap().hp = 50;
        g.receive_hit(ghoul, AVATAR, 2, 1, dmg::PIERCE);
        staggered += g.world.acting(ghoul).is_some_and(|a| a.0 == action::STUMBLE) as u32;
        g.stats.get_mut(AVATAR).unwrap().hp = 30;
    }
    assert_eq!(staggered, 10, "every time");
    g.receive_hit(ghoul, AVATAR, 2, 999, dmg::PIERCE);
    // A troll, the same way: about one blow in ten.
    let troll = hatch_near(&mut g, 83).expect("room");
    g.world.set_target(troll, AVATAR);
    let mut staggered = 0;
    for _ in 0..100 {
        for _ in 0..300 {
            if g.world.acting(troll).is_some_and(|a| a.0 != action::STUMBLE) {
                break;
            }
            g.update(1.0 / 30.0, &Input::default());
        }
        g.stats.get_mut(troll).unwrap().hp = 200;
        g.receive_hit(troll, AVATAR, 2, 1, dmg::PIERCE);
        staggered += g.world.acting(troll).is_some_and(|a| a.0 == action::STUMBLE) as u32;
        g.stats.get_mut(AVATAR).unwrap().hp = 30;
    }
    assert!((2..=25).contains(&staggered), "{staggered} of 100");
}

/// Every kind in the monster table (bar the Avatar, the invisible and the people put there by
/// name) staggers the same way when hurt in a fight: each blow, or one in ten for the spiked.
/// (Ghosts and air servants are hurt only by magic: struck here with magic too.)
#[test]
#[ignore]
fn every_kind_staggers_as_in_dos() {
    use u8data::anim::action;
    use u8engine::combat::dmg;
    let kinds = [142, 411, 119, 120, 83, 96, 214, 509, 357, 574, 807, 806, 76, 824, 708, 200, 187, 269, 377];
    let mut failed = vec![];
    for shape in kinds {
        let Some(mut g) = by_the_docks() else { return };
        let Some(m) = hatch_near(&mut g, shape) else {
            failed.push((shape, "no room"));
            continue;
        };
        g.world.set_target(m, AVATAR);
        let spiked = u8engine::monsters::get(shape).is_some_and(|k| k.defence & dmg::PIERCE != 0);
        let mut staggered = 0;
        for _ in 0..40 {
            for _ in 0..200 {
                if g.world.acting(m).is_some_and(|a| a.0 != action::STUMBLE) {
                    break;
                }
                g.update(1.0 / 30.0, &Input::default());
                answer(&mut g);
                g.stats.get_mut(AVATAR).unwrap().hp = 60;
            }
            g.stats.get_mut(m).unwrap().hp = 500;
            g.receive_hit(m, AVATAR, 2, 1, dmg::PIERCE | dmg::MAGIC);
            staggered += g.world.acting(m).is_some_and(|a| a.0 == action::STUMBLE) as u32;
        }
        let ok = if spiked { (1..=12).contains(&staggered) } else { staggered >= 38 };
        if !ok {
            failed.push((shape, if spiked { "spiked" } else { "plain" }));
            eprintln!("{shape}: staggered {staggered} of 40");
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// A new game by the docks, the opening played out, and a way to hatch a creature near.
fn by_the_docks() -> Option<Game> {
    let dir = PathBuf::from(std::env::var("U8_DATA").ok()?);
    let mut g = Game::open(&dir, Some(0), Some(3)).ok()?;
    for _ in 0..20 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    Some(g)
}
fn hatch_near(g: &mut Game, shape: u32) -> Option<u16> {
    let a = g.world.get(AVATAR)?;
    let egg = |x: i32, y: i32| u8data::map::Item {
        x: a.x + x,
        y: a.y + y,
        z: a.z,
        quality: shape as u16,
        mapnum: 2 << 3 | 2,
        ..Default::default()
    };
    let near = (-5i32..=5).flat_map(|x| (-5i32..=5).map(move |y| (x * 64, y * 64)));
    near.filter(|&(x, y)| x.abs() + y.abs() > 64).find_map(|(x, y)| g.hatch_monster(egg(x, y)))
}

/// Fighting, a kind given to it (MONDATA.C flag 1) fidgets now and then (COMBATBR.C: one turn
/// in ten); one that isn't, never.
#[test]
#[ignore]
fn some_kinds_fidget_mid_fight() {
    for (shape, fidgety) in [(142, true), (119, true), (96, true), (574, false)] {
        let Some(mut g) = by_the_docks() else { return };
        let m = hatch_near(&mut g, shape).expect("room");
        g.world.set_target(m, AVATAR);
        let mut fidgets = 0;
        for _ in 0..60 * 30 {
            let was = g.world.acting(m).map(|a| a.0);
            g.update(1.0 / 30.0, &Input::default());
            answer(&mut g);
            let now = g.world.acting(m).map(|a| a.0);
            fidgets += (now != was && matches!(now, Some(0x2f | 0x30))) as u32;
            g.stats.get_mut(AVATAR).unwrap().hp = 60;
            g.stats.get_mut(m).unwrap().hp = 200;
        }
        assert_eq!(fidgets > 0, fidgety, "shape {shape}: {fidgets} fidgets");
    }
}

/// A skeleton struck down rises 2 to 25 seconds later (ITEM.C receiveHit; not when burnt) and
/// goes back to whom it was fighting (its combat brain lives on), on its kind's side again
/// (NPC.C insertNpcData).
#[test]
#[ignore]
fn a_risen_skeleton_goes_back_to_its_quarry() {
    use u8engine::combat::dmg;
    let Some(mut g) = by_the_docks() else { return };
    let (bones, ghoul) = (hatch_near(&mut g, 119).expect("room"), hatch_near(&mut g, 142).expect("room"));
    g.stats.get_mut(bones).unwrap().alignment = g.stats.get(AVATAR).unwrap().alignment; // (summoned)
    g.world.set_target(bones, ghoul);
    g.receive_hit(bones, ghoul, 2, 999, dmg::PIERCE);
    assert!(g.stats.get(bones).unwrap().dead);
    let mut ticks = 0;
    while g.stats.get(bones).unwrap().dead && ticks < 26 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
        g.stats.get_mut(ghoul).unwrap().hp = 200;
        g.stats.get_mut(AVATAR).unwrap().hp = 60;
        ticks += 1;
    }
    assert!((2 * 30..=25 * 30 + 2).contains(&ticks), "up after {ticks} ticks");
    assert_eq!(g.world.target(bones).now, ghoul, "back after the ghoul");
    assert_eq!(g.stats.get(bones).unwrap().alignment, 8, "its kind's side again");
}

#[test]
#[ignore]
fn blows_land_as_often_as_the_originals() {
    // ITEM.C receiveHit: hit when 0..attack + 3 beats 0..defend; at 10 against 10 that's 72%.
    use u8engine::combat::dmg;
    let Some(mut g) = game(40) else { return };
    let m = 7;
    g.stats.get_mut(m).unwrap().immortal = false;
    let mut hits = 0;
    for _ in 0..2000 {
        g.stats.get_mut(m).unwrap().hp = 100;
        g.stats.get_mut(m).unwrap().dex = 10;
        g.stats.get_mut(AVATAR).unwrap().dex = 10;
        g.receive_hit(m, AVATAR, 6, 1, dmg::NORMAL);
        hits += (g.stats.get(m).unwrap().hp < 100) as u32;
    }
    assert!((1340..1540).contains(&hits), "{hits} of 2000");
}

#[test]
#[ignore]
fn blood_fanfares_and_bursting_seekers() {
    use u8engine::combat::dmg;
    use u8engine::usecode::UiEvent;
    let Some(mut g) = game(40) else { return };
    let shapes =
        |g: &Game, s: u32| g.world.objects().filter(|&id| g.world.get(id).is_some_and(|it| it.shape == s)).count();
    // A real blow bleeds (a blade's, not only piercing: ITEM.C's blockable).
    g.receive_hit(AVATAR, 50, 2, 6, dmg::PIERCE);
    assert_eq!(shapes(&g, 620), 0, "no blood");
    g.receive_hit(AVATAR, 50, 2, 6, dmg::PIERCE | dmg::BLADE);
    assert_eq!(shapes(&g, 620), 1, "blood");
    // A guard who's the Avatar's enemy falls while it fights: the fanfare.
    let guard = 50;
    let avatar_side = g.stats.get(AVATAR).unwrap().alignment;
    g.stats.get_mut(guard).unwrap().enemies |= avatar_side;
    g.world.set_in_combat(AVATAR, true);
    g.take_events();
    g.receive_hit(guard, AVATAR, 2, 999, dmg::PIERCE);
    assert!(g.take_events().iter().any(|e| matches!(e, UiEvent::Victory)), "fanfare");
    // A seeker blows apart into five pieces flung about.
    let other = 61;
    let mut s = g.world.get(other).unwrap();
    s.shape = 509;
    g.world.set(&g.data, other, s);
    g.stats.get_mut(other).unwrap().immortal = false;
    g.receive_hit(other, AVATAR, 2, 999, dmg::PIERCE);
    assert_eq!(shapes(&g, 458), 5, "pieces");
}

/// Walking off the end of the Docks' pier: deep water drowns the Avatar (the water's script puts
/// the body away at 0,0,0) and the view stays over the water, as the DOS game's, instead of
/// following the body to the map's corner. One splash, though he lands across several water
/// tiles (only what stops the fall is struck with force, MOTRAK.C), so four ripples, all at the
/// water's level (one a unit higher draws over the shore).
#[test]
#[ignore]
fn drowning_leaves_the_view_over_the_water() {
    let Some(dir) = std::env::var_os("U8_DATA") else { return };
    let mut g = Game::open(std::path::Path::new(&dir), Some(0), None).unwrap(); // the Docks

    // The opening played out first (he's held till Devon has greeted him).
    for _ in 0..20 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    assert!(!g.in_stasis(), "the opening over");
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (11720, 6450, 48); // on the pier, near its open end
    g.world.set(&g.data, AVATAR, a);
    let (mut last, mut rings, mut levels) = (None, std::collections::BTreeMap::new(), vec![]);
    for t in 0..240 {
        g.update(1.0 / 30.0, &Input { dir: Some(5), ..Default::default() });
        if !g.avatar_dead() {
            last = g.camera();
        }
        for id in g.world.objects().filter(|&id| g.world.get(id).is_some_and(|it| it.shape == 476)) {
            rings.entry(id).or_insert_with(|| {
                levels.push(g.world.get(id).unwrap().z);
                t
            });
        }
    }
    // Four ripples spread out over the body, one every 5/6 of a second (50 ticks of the scripts'
    // 60 Hz timer; the first with the splash).
    let starts: Vec<i32> = rings.values().copied().collect();
    assert_eq!(starts.len(), 4, "{starts:?}");
    assert_eq!(levels, [0; 4], "at the water's level");
    assert!(starts.windows(2).all(|w| (25..=27).contains(&(w[1] - w[0]))), "{starts:?}");
    assert!(g.avatar_dead(), "drowned");
    // The body put away at 0,0,0 (the water's script: no longer followed, moved there, struck
    // dead); his death's fall then plays there, which moves him a little.
    let body = g.world.get(AVATAR).map(|a| (a.x, a.y, a.z)).unwrap();
    assert!(body.0.abs() <= 256 && body.1.abs() <= 256 && body.2 == 0, "the body put away: {body:?}");
    let (at, was) = (g.camera().unwrap(), last.unwrap());
    assert!((at.0 - was.0).abs() < 64 && (at.1 - was.1).abs() < 64, "the view stays: {at:?} vs {was:?}");
}

/// Guards give chase round the castle: struck from the open ground south of the archway (slot
/// 2), with the Avatar running off south, east or west, guards 50 and 51 catch it, or stay after
/// it and keep moving (the original's pathfinder: walks of 12 steps at it, no planned way round,
/// so walls can keep them from closing in).
#[test]
#[ignore]
fn guards_give_chase() {
    for dir in [4, 2, 5] {
        let Some(mut g) = saved(2) else { return };
        g.put_avatar(40, (12799, 9400, 48));
        g.stats.get_mut(AVATAR).unwrap().hp = 250;
        let tick = |g: &mut Game, input: Input, n: usize| {
            for _ in 0..n {
                g.update(1.0 / 30.0, &input);
            }
        };
        let (gd, w) = (&g.data, &mut g.world);
        g.avatar.as_mut().unwrap().turn(gd, w, 0);
        tick(&mut g, Input { combat: true, ..Input::default() }, 1);
        tick(&mut g, Input::default(), 30);
        for _ in 0..3 {
            tick(&mut g, Input { dir: Some(0), attack: true, ..Input::default() }, 1);
            tick(&mut g, Input::default(), 25);
        }
        tick(&mut g, Input { combat: true, ..Input::default() }, 1);
        tick(&mut g, Input::default(), 30);
        tick(&mut g, Input { dir: Some(dir), run: true, ..Input::default() }, 90); // (staying in the fast area)
        tick(&mut g, Input::default(), 900);
        // Caught (killed, or up to it), or still after it and on the move.
        let near = |g: &Game, guard| {
            let (a, it) = (g.world.get(AVATAR).unwrap(), g.world.get(guard).unwrap());
            (it.x - a.x).abs().max((it.y - a.y).abs())
        };
        if g.avatar_dead() {
            assert!([50, 51].iter().any(|&guard| near(&g, guard) < 320), "running {dir}: killed by a guard by it");
            continue;
        }
        for guard in [50, 51] {
            let was = g.world.get(guard).map(|it| (it.x, it.y));
            tick(&mut g, Input::default(), 300);
            let it = g.world.get(guard).unwrap();
            let after = g.avatar_dead() || g.world.in_combat(guard) && g.world.target(guard).now == AVATAR;
            // (Out of the fast area nobody moves, as the original's.)
            let on = Some((it.x, it.y)) != was || near(&g, guard) < 320 || !g.world.is_fast(guard);
            assert!(after && on, "running {dir}: guard {guard} {} away and still", near(&g, guard));
        }
    }
}

/// Rats (806) are low and flagged as land: the Avatar walks onto one rather than into it, and
/// standing on it runs its gotHit, which finds the Avatar on top and squashes it (as in DOS).
/// Outdoors, by the docks' rat egg (indoors a ceiling at 88 leaves no room to step up 8).
#[test]
#[ignore]
fn walking_onto_a_rat_squashes_it() {
    let Some(mut g) = saved(3) else { return };
    g.put_avatar(3, (9808, 2760, 48));
    let a = g.world.get(AVATAR).unwrap();
    let (dir, at) = [(2usize, (96, 0)), (4, (0, 96)), (6, (-96, 0)), (0, (0, -96))]
        .into_iter()
        .map(|(d, (dx, dy))| (d, (a.x + dx, a.y + dy, a.z)))
        .find(|&(_, at)| g.world.clear_at(&g.data, 806, at))
        .expect("room for a rat");
    // (activity 2: it stands where it is)
    let egg = u8data::map::Item { x: at.0, y: at.1, z: at.2, quality: 806, mapnum: 2, ..Default::default() };
    let rat = g.hatch_monster(egg).expect("a rat");
    let mut squish = false;
    for _ in 0..60 {
        g.update(1.0 / 30.0, &Input { dir: Some(dir), ..Input::default() });
        for e in g.take_events() {
            squish |= matches!(e, u8engine::usecode::UiEvent::Sfx { sfx: 0x55, .. });
        }
        if g.stats.get(rat).is_some_and(|s| s.dead) {
            break;
        }
    }
    let av = g.world.get(AVATAR).unwrap();
    assert!(g.stats.get(rat).is_some_and(|s| s.dead), "squashed underfoot (avatar at z {})", av.z);
    assert!(squish, "with its squish");
}

/// The other creatures that squash: a spider (807, 8 high, like a skellot) walked onto, and an
/// insect (824, 16 high: too high to step onto, and the clue book doesn't list it as squished
/// underfoot) only when landed on.
#[test]
#[ignore]
fn spiders_and_insects_squash_too() {
    // (walk: walked into; else dropped on from above)
    let squashed = |shape: u16, walk: bool| {
        let mut g = saved(3)?;
        g.put_avatar(3, (9808, 2760, 48));
        let a = g.world.get(AVATAR).unwrap();
        let at = (a.x + 96, a.y, a.z);
        let egg = u8data::map::Item { x: at.0, y: at.1, z: at.2, quality: shape, mapnum: 2, ..Default::default() };
        let id = g.hatch_monster(egg).expect("a creature");
        g.stats.get_mut(id).unwrap().dex = 0; // (the squash is a blow it can dodge)
        if !walk {
            g.put_avatar(3, (at.0 + 16, at.1 + 16, at.2 + 60));
            g.fall(AVATAR);
        }
        g.avatar.as_mut().unwrap().dir = 2;
        for _ in 0..60 {
            let dir = walk.then_some(2);
            g.update(1.0 / 30.0, &Input { dir, ..Input::default() });
            if g.stats.get(id).is_some_and(|s| s.dead) {
                break;
            }
        }
        Some(g.stats.get(id).is_some_and(|s| s.dead))
    };
    let Some(spider) = squashed(807, true) else { return };
    assert!(spider, "a spider walked onto");
    assert_eq!(squashed(824, true), Some(false), "an insect isn't: too high a step");
    assert_eq!(squashed(824, false), Some(true), "an insect landed on");
}

/// Hurt at ease, the Avatar staggers with nothing in his hand (the original draws the weapon only
/// in combat, or while putting it away: DLITEM.C); in combat stance, with it.
#[test]
#[ignore]
fn the_weapon_shows_only_in_combat() {
    use u8data::anim::action;
    let Some(mut g) = game(40) else { return };
    for combat in [false, true] {
        g.world.set_in_combat(AVATAR, combat);
        (0..45).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
        g.receive_hit(AVATAR, 0, 0, 2, u8engine::combat::dmg::PIERCE);
        let mut seen = vec![];
        for _ in 0..20 {
            g.update(1.0 / 30.0, &Input::default());
            if g.avatar.as_ref().unwrap().action() == action::STUMBLE {
                seen.push(g.world.overlay(AVATAR).is_some());
            }
        }
        assert!(!seen.is_empty() && seen.iter().all(|&o| o == combat), "combat {combat}: {seen:?}");
    }
}

/// A fighter's pause between blows (3 ticks for each point of dex under 25) runs while it
/// swings, as COMBATBR.C attackTarget waits on both: at dex 10, a blow every 45 ticks.
#[test]
#[ignore]
fn the_pause_between_blows_runs_during_the_swing() {
    let Some(mut g) = game(40) else { return };
    let guard = 50;
    let a = g.world.get(AVATAR).unwrap();
    let mut it = g.world.get(guard).unwrap();
    (it.x, it.y, it.z) = (a.x + 64, a.y, a.z);
    g.world.set(&g.data, guard, it);
    g.stats.get_mut(AVATAR).unwrap().invincible = true;
    g.stats.get_mut(guard).unwrap().dex = 10;
    g.world.set_target(guard, AVATAR);
    let (mut starts, mut swing, mut was) = (vec![], 0, false);
    for t in 0..600 {
        g.update(1.0 / 30.0, &Input::default());
        let now = g.world.acting(guard).is_some_and(|(act, ..)| act == u8data::anim::action::ATTACK);
        if now && !was {
            starts.push(t);
        }
        swing += now as u32;
        was = now;
    }
    assert!(starts.len() > 4, "swung {starts:?}");
    let swing = swing / starts.len() as u32;
    let gaps: Vec<_> = starts.windows(2).map(|w| w[1] - w[0]).skip(1).collect();
    let most = gaps.iter().max().copied().unwrap_or(0) as u32;
    assert!(most <= swing.max(45) + 3, "a blow every {gaps:?} ticks, a swing {swing} long");
}

/// Someone fighting can't be talked to (ITEM.C Item::use: a living NPC in combat isn't used);
/// out of the fight, they can again.
#[test]
#[ignore]
fn no_talking_to_someone_fighting() {
    let Some(mut g) = game(40) else { return };
    let guard = 50;
    g.world.set_target(guard, AVATAR);
    assert!(g.world.in_combat(guard));
    assert!(!g.use_item(guard), "fighting: no talk");
    g.world.set_in_combat(guard, false);
    assert!(g.use_item(guard), "at peace: talks");
}

#[test]
#[ignore]
fn a_block_held_stays_up() {
    let Some(mut g) = game(40) else { return };
    let frames = |g: &mut Game, input: Input, n: usize| {
        (0..n).map(|_| (g.update(1.0 / 30.0, &input), g.world.get(AVATAR).unwrap().frame).1).collect::<Vec<_>>()
    };
    frames(&mut g, Input { combat: true, ..Default::default() }, 1);
    frames(&mut g, Input::default(), 45);
    // The weapon comes up once and stays (it went up again and again).
    let held = frames(&mut g, Input { block: true, ..Default::default() }, 60);
    assert!(g.avatar.as_ref().unwrap().blocking());
    assert!(held[10..].iter().all(|&f| f == held[59]), "{held:?}");
    frames(&mut g, Input::default(), 30);
    assert!(!g.avatar.as_ref().unwrap().blocking());
}

/// A ghost's swing pulls off a skull that goes for whoever the ghost fights (ANIMCALL.C), six
/// about at most; a skull reaching the Avatar bursts.
#[test]
#[ignore]
fn a_ghost_sends_skulls_that_burst() {
    use u8data::anim::action;
    use u8data::map::Item;
    use u8engine::monsters::{GHOST, SKULL};
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let Ok(mut g) = Game::open(&dir, Some(0), Some(3)) else { return };
    g.set_view(640.0, 400.0);
    for _ in 0..6 {
        g.update(1.0 / 30.0, &Input::default());
    }
    let a = g.world.get(AVATAR).unwrap();
    let spots = (-6i32..=6)
        .flat_map(|i| (-6i32..=6).map(move |j| (i * 64, j * 64)))
        .filter(|&(i, j)| i.abs().max(j.abs()) >= 192);
    let egg = |(dx, dy): (i32, i32)| Item {
        x: a.x + dx,
        y: a.y + dy,
        z: a.z,
        quality: GHOST as u16,
        mapnum: 1,
        ..Item::default()
    };
    let ghost = spots.into_iter().find_map(|d| g.hatch_monster(egg(d))).expect("a ghost");
    let home = g.world.get(ghost).unwrap();
    let skulls = |g: &Game| {
        let alive = |s: u16| !g.stats.get(s).is_some_and(|x| x.dead) && !g.world.is_void(s);
        g.world
            .objects()
            .filter(|&id| g.world.get(id).is_some_and(|it| it.shape == SKULL) && alive(id))
            .collect::<Vec<_>>()
    };
    // (He's kept alive, so the ghost goes on fighting him to the end.)
    let run = |g: &mut Game, n: usize| {
        (0..n)
            .map(|_| {
                (g.update(1.0 / 30.0, &Input::default()), g.stats.get_mut(AVATAR).unwrap().hp = 60, skulls(g).len()).2
            })
            .max()
    };
    // A swing pulls one off, sent after the ghost's quarry...
    g.world.set_target(ghost, AVATAR);
    g.world.play(&g.data, ghost, action::ATTACK, 6).expect("the ghost swings");
    let s = (0..75).find_map(|_| (run(&mut g, 1), skulls(&g).first().copied()).1).expect("a skull");
    // ...which flies after him, floating (its frames aren't on the ground: no gravity, ANIMPRIM.C)
    // down to his height, and bursts at him.
    // Each advance plays both its frames, the still one too (ANIMPRIM.C figureStartingPhase:
    // only a looping action skips its frame 0 when done again), so it comes no faster than its
    // longest stride, 48 in 4 ticks: slower than he runs.
    let (mut ticks, mut flown, mut at) = (0, 0, g.world.get(s).map(|it| (it.x, it.y)).unwrap());
    for _ in 0..8 * 30 {
        if g.world.is_void(s) {
            break;
        }
        let it = g.world.get(s).unwrap();
        assert!(it.z >= a.z, "it floats");
        (flown, at) = (flown + (it.x - at.0).abs().max((it.y - at.1).abs()), (it.x, it.y));
        ticks += 1;
        run(&mut g, 1);
    }
    assert!(g.world.is_void(s), "it came to him and burst");
    assert!(flown <= 12 * ticks, "flown {flown} in {ticks} ticks");
    // Left to itself it sends more (from afar one swing in ten, while fewer than three are
    // about: each try put back where it was hatched, so it has to come at him again; close by,
    // floating over him, its swings can't go down to him and fail); swinging over and over,
    // never more than six about.
    let sent = (0..10).any(|_| {
        g.world.set(&g.data, ghost, home);
        run(&mut g, 10 * 30).unwrap() > 0
    });
    assert!(sent, "the ghost sent skulls itself");
    let mut most = 0;
    for _ in 0..12 {
        g.world.play(&g.data, ghost, action::ATTACK, 6).expect("the ghost swings");
        most = most.max(run(&mut g, 75).unwrap());
    }
    assert!(most <= 6, "six at most ({most})");
    // Floating above him, it comes down towards his height, 1 a frame (ANIMPRIM.C
    // process: a hanging action in combat), till the ground stops it.
    let mut up = g.world.get(ghost).unwrap();
    up.z += 24;
    g.world.set(&g.data, ghost, up);
    for _ in 0..150 {
        if !g.world.is_acting(ghost) {
            g.world.play(&g.data, ghost, action::STAND, 3);
        }
        run(&mut g, 1);
    }
    assert!(g.world.get(ghost).unwrap().z < up.z && g.world.try_move_air(ghost, 0, 0, -1).is_none(), "came down");
}

/// The Flame Sting sets fire where its blows land (ANIMCALL.C hitAnimCall): a flare 96 ahead of
/// the Avatar, a fire field there 3 ticks on that burns whoever stands in it, gone after 90
/// ticks as it dies down, its crackle with it. A kick with it in hand sets nothing alight; a
/// blow at a loose thing does.
#[test]
#[ignore]
fn the_flame_sting_sets_fire_where_it_strikes() {
    use u8data::map::Item;
    use u8engine::equip::{worn, Slot};
    use u8engine::usecode::UiEvent;
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input, ticks: usize| {
        (0..ticks).for_each(|_| {
            g.update(1.0 / 30.0, &input);
        })
    };
    let find = |g: &Game, s: u32| g.world.objects().find(|&id| g.world.get(id).is_some_and(|it| it.shape == s));
    let Some(w) = worn(&g.data, &g.world, AVATAR, Slot::Weapon) else { panic!("a weapon in hand") };
    let mut it = g.world.get(w).unwrap();
    it.shape = 817;
    g.world.set(&g.data, w, it);
    let m = 7;
    let her = g.world.get(m).unwrap();
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (her.x - 64, her.y, her.z);
    g.world.set(&g.data, AVATAR, a);
    g.avatar.as_mut().unwrap().dir = 2;
    step(&mut g, Input { combat: true, ..Default::default() }, 1);
    step(&mut g, Input::default(), 45);
    // A kick lights nothing.
    step(&mut g, Input { kick: true, ..Default::default() }, 1);
    step(&mut g, Input::default(), 45);
    assert!(find(&g, 480).is_none() && find(&g, 400).is_none(), "no fire from a kick");
    // A blow does.
    step(&mut g, Input { attack: true, ..Default::default() }, 1);
    let flare = (0..30).find_map(|_| (step(&mut g, Input::default(), 1), find(&g, 480)).1).expect("a flare");
    let at = g.world.get(flare).map(|f| (f.x, f.y, f.z)).unwrap();
    assert_eq!(at, (a.x + 96, a.y, a.z), "96 ahead of him");
    step(&mut g, Input::default(), 3);
    let field = find(&g, 400).expect("a fire field");
    assert_eq!(g.world.get(field).map(|f| (f.x, f.y, f.z)), Some(at));
    // It burns whoever stands in it.
    let guard = 50;
    let mut p = g.world.get(guard).unwrap();
    (p.x, p.y, p.z) = at;
    g.world.set(&g.data, guard, p);
    let hp = g.stats.get(guard).unwrap().hp;
    step(&mut g, Input::default(), 80);
    assert!(g.stats.get(guard).unwrap().hp < hp, "the guard was burnt");
    // Then it dies down and is gone.
    step(&mut g, Input::default(), 10);
    assert!(find(&g, 400).is_none(), "the field's out after 90 ticks");
    assert!(find(&g, 381).is_some(), "dying down");
    step(&mut g, Input::default(), 30);
    assert!(find(&g, 381).is_none() && find(&g, 480).is_none(), "all gone");
    // Its crackle (FIREFELD's anim starts PENT's loop of sound 0x87 on it) ends with it: it
    // used to go on till the map changed.
    g.take_events();
    let crackle = (0..600).any(|_| {
        step(&mut g, Input::default(), 1);
        g.take_events().iter().any(|e| matches!(e, UiEvent::Sfx { sfx: 0x87, item, .. } if *item == field))
    });
    assert!(!crackle, "the crackle stopped");
    // A blow at a loose thing sets fire too (ANIMCALL.C hitAnimCall: whatever the blow reaches).
    g.world.set(&g.data, m, Item { x: her.x + 2000, ..g.world.get(m).unwrap() });
    let me = g.world.get(AVATAR).unwrap();
    let pot = g.world.add(&g.data, Item { shape: 333, x: me.x + 64, y: me.y, z: me.z, ..Default::default() }, true);
    assert_eq!(g.swing_target(AVATAR, 2, 1), Some(pot));
    step(&mut g, Input { attack: true, ..Default::default() }, 1);
    assert!((0..30).any(|_| (step(&mut g, Input::default(), 1), find(&g, 480).is_some()).1), "a flare");
}

/// Bone Crusher cracks on every blow; Slayer's killing blow brings lightning and thunder
/// (ANIMCALL.C hitAnimCall). Kicks do neither.
#[test]
#[ignore]
fn bone_crusher_cracks_and_slayer_brings_lightning() {
    use u8engine::equip::{worn, Slot};
    use u8engine::usecode::UiEvent;
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input, ticks: usize| {
        (0..ticks).for_each(|_| {
            g.update(1.0 / 30.0, &input);
        })
    };
    let sounds = |g: &mut Game| -> Vec<u16> {
        g.take_events()
            .into_iter()
            .filter_map(|e| if let UiEvent::Sfx { sfx, .. } = e { Some(sfx) } else { None })
            .collect()
    };
    let w = worn(&g.data, &g.world, AVATAR, Slot::Weapon).expect("a weapon in hand");
    let wield = |g: &mut Game, shape: u32| {
        let mut it = g.world.get(w).unwrap();
        it.shape = shape;
        g.world.set(&g.data, w, it);
    };
    let m = 7;
    g.stats.get_mut(m).unwrap().immortal = false;
    let her = g.world.get(m).unwrap();
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (her.x - 64, her.y, her.z);
    g.world.set(&g.data, AVATAR, a);
    g.avatar.as_mut().unwrap().dir = 2;
    step(&mut g, Input { combat: true, ..Default::default() }, 1);
    step(&mut g, Input::default(), 45);
    // The sounds a blow brings, and whether the screen flashed white.
    let blow = |g: &mut Game, input: Input| {
        sounds(g);
        g.stats.get_mut(m).unwrap().stunned = 999; // (every blow lands)
        step(g, input, 1);
        let (mut all, mut lit) = (vec![], false);
        for _ in 0..45 {
            step(g, Input::default(), 1);
            all.extend(sounds(g));
            lit |= g.vm().unwrap().fade.matrix()[3] > 0;
        }
        (all, lit)
    };
    wield(&mut g, 815);
    assert!(blow(&mut g, Input { attack: true, ..Default::default() }).0.contains(&0x17), "Bone Crusher cracks");
    assert!(!blow(&mut g, Input { kick: true, ..Default::default() }).0.contains(&0x17), "a kick doesn't");
    // Slayer: a blow that doesn't kill, then one that does.
    wield(&mut g, 816);
    g.stats.get_mut(m).unwrap().hp = 120;
    let thunder = |s: &[u16]| s.iter().any(|x| [0x5b, 0x5e, 0x60].contains(x));
    let (s, lit) = blow(&mut g, Input { attack: true, ..Default::default() });
    assert!(!thunder(&s) && !lit, "no lightning while she lives");
    g.stats.get_mut(m).unwrap().hp = 1;
    let (s, lit) = blow(&mut g, Input { attack: true, ..Default::default() });
    assert!(g.stats.get(m).unwrap().dead, "the blow killed her");
    assert!(thunder(&s) && lit, "thunder and lightning");
}

/// Khumash-Gor's ghost (TOMB's hatch makes a ghost, 411, by his throne on map 54) beaten: its
/// death animation ends with it gone (ANIM.DAT's destroy flag, ANIMPRIM.C), and what it held,
/// the scimitar its death gives it there (ANIMCALL.C deathAnimCall) with the rest, is left on
/// the ground where it was, kept as the original keeps it.
#[test]
#[ignore]
fn khumash_gors_ghost_vanishes_leaving_his_things() {
    use u8engine::combat::dmg;
    let Some(mut g) = saved(1) else { return };
    g.put_avatar(54, (10500, 2782, 8));
    g.stats.get_mut(AVATAR).unwrap().hp = 200;
    let egg = 18005;
    assert!(g.world.get(egg).is_some_and(|e| e.shape == 73 && e.quality == 6), "TOMB's egg");
    assert!(g.trigger(egg, u8engine::usecode::event::HATCH));
    play(&mut g, 12); // (his words)
    let ghost = (2..256).find(|&id| g.world.get(id).is_some_and(|i| i.shape == 411)).expect("the ghost");
    let s = g.stats.get_mut(ghost).unwrap();
    (s.hp, s.immortal) = (1, false);
    g.receive_hit(ghost, AVATAR, 2, 50, dmg::MAGIC);
    assert!(g.stats.get(ghost).unwrap().dead);
    let at = g.world.get(ghost).unwrap();
    let held = g.world.contents(ghost);
    assert!(held.iter().any(|&i| g.world.get(i).is_some_and(|t| t.shape == 821)), "the scimitar");
    (0..60).for_each(|_| _ = g.update(1.0 / 30.0, &Input::default()));
    assert!(g.world.is_void(ghost), "gone once it's done dying");
    for &i in &held {
        let t = g.world.get(i).unwrap();
        assert!(g.world.container(i).is_none() && (t.x, t.y, t.z) == (at.x, at.y, at.z), "{t:?} where it was");
    }
    let sword = held.into_iter().find(|&i| g.world.get(i).is_some_and(|t| t.shape == 821)).unwrap();
    assert_eq!(g.world.get(sword).unwrap().flags & u8engine::world::item_flag::DISPOSABLE, 0, "kept");
}

/// A blow with no one in reach strikes the first loose thing there (ANIMPRIM.C weaponCheck's
/// second pass): with weight, it's knocked off a little way at random (ITEM.C receiveHit).
/// Ours only struck things with a script for being hit.
#[test]
#[ignore]
fn a_blow_strikes_loose_things() {
    use u8data::{map::Item, typeflag::flag};
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input, ticks: usize| (0..ticks).for_each(|_| _ = g.update(1.0 / 30.0, &input));
    let m = 7; // (Mordea's spot, moved out of the way)
    let her = g.world.get(m).unwrap();
    g.world.set(&g.data, m, Item { x: her.x + 2000, ..her });
    let mut a = g.world.get(AVATAR).unwrap();
    (a.x, a.y, a.z) = (her.x - 64, her.y, her.z);
    g.world.set(&g.data, AVATAR, a);
    g.avatar.as_mut().unwrap().dir = 2;
    step(&mut g, Input { combat: true, ..Default::default() }, 1);
    step(&mut g, Input::default(), 45);
    // (A kind with weight and no script of its own for being hit.)
    let uc = &g.scripts.as_ref().unwrap().usecode;
    let plain = |s: u32| {
        let it = Item { shape: s, ..Default::default() };
        let class = u8engine::usecode::vm::event_class(uc, 0, &it, 0, u8data::usecode::event::GOT_HIT);
        uc.event(class, u8data::usecode::event::GOT_HIT).is_none()
    };
    let shape = (1..1024u32)
        .find(|&s| {
            let t = g.data.typeflags.get(s);
            t.family == 0 && t.weight > 3 && !t.has(flag::FIXED) && t.x == 2 && t.z > 0 && plain(s)
        })
        .unwrap();
    let at = (her.x, her.y, her.z);
    let id = g.world.add(&g.data, Item { shape, x: at.0, y: at.1, z: at.2, ..Default::default() }, true);
    assert_eq!(g.swing_target(AVATAR, 2, 1), Some(id), "shape {shape} in reach");
    // (Knocked any way at random, so it may come down where it was: a few blows.)
    let moved = (0..5).any(|_| {
        step(&mut g, Input { attack: true, ..Default::default() }, 1);
        step(&mut g, Input::default(), 45);
        g.world.get(id).map(|i| (i.x, i.y, i.z)) != Some(at)
    });
    assert!(moved, "shape {shape} knocked");
}

/// A dead creature's body opens from any distance, as any NPC is used (WORLD.C: no reach test for
/// an NPC; ITEM.C Item::use: dead, its gump opens), but what's in it can only be taken within
/// reach (WORLD.C preDragItem: canReach of the body it's in).
#[test]
#[ignore]
fn a_far_body_opens_but_gives_nothing_up() {
    let Some(mut g) = by_the_docks() else { return assert!(std::env::var("U8_DATA").is_err()) };
    let ghoul = hatch_near(&mut g, 142).expect("room");
    g.receive_hit(ghoul, 0, 2, 999, u8engine::combat::dmg::PIERCE);
    for _ in 0..60 {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
    }
    assert!(g.stats.get(ghoul).is_some_and(|s| s.dead), "dead");
    let a = g.world.get(AVATAR).unwrap();
    let mut it = g.world.get(ghoul).unwrap();
    (it.x, it.y) = (a.x + 640, a.y);
    g.world.set(&g.data, ghoul, it);
    let coin =
        g.world.add(&g.data, u8data::map::Item { shape: 143, x: it.x, y: it.y, z: it.z, ..Default::default() }, true);
    g.world.put_into(&g.data, coin, ghoul);
    assert!(g.can_use(ghoul), "used from afar");
    assert!(g.use_item(ghoul), "opened");
    assert!(g.world.get(ghoul).is_some_and(|i| i.flags & u8engine::world::item_flag::GUMP_OPEN != 0));
    assert_eq!(g.can_pick_up(coin), Err("You can't reach that."), "nothing taken from afar");
}

/// In combat a press away from where he faces turns him over a few frames, through each way
/// between (ANIM.C turnToFace: a combat stand for each), not at once; a swing one way round
/// steps round and swings, further round only turns him (WORLD.C).
#[test]
#[ignore]
fn in_combat_he_turns_over_a_few_frames() {
    let Some(mut g) = game(40) else { return };
    let step = |g: &mut Game, input: Input| {
        g.update(1.0 / 30.0, &input);
        g.avatar.as_ref().unwrap().dir
    };
    step(&mut g, Input { combat: true, ..Default::default() });
    (0..45).for_each(|_| _ = step(&mut g, Input::default()));
    let from = g.avatar.as_ref().unwrap().dir;
    let to = (from + 3) % 8;
    let first = step(&mut g, Input { face: Some(to), ..Default::default() });
    assert_ne!(first, to, "not at once");
    let mut seen = vec![first];
    for _ in 0..60 {
        let d = step(&mut g, Input::default());
        if seen.last() != Some(&d) {
            seen.push(d);
        }
    }
    assert_eq!(seen.last(), Some(&to), "turned: {seen:?}");
    assert!(seen.contains(&((from + 1) % 8)) && seen.contains(&((from + 2) % 8)), "through each way: {seen:?}");
    // A swing far round: a turn, no swing. One way round: steps round and swings.
    use u8data::anim::action::ATTACK;
    let swung = |g: &mut Game, face: usize| {
        step(g, Input { face: Some(face), attack: true, ..Default::default() });
        (0..60).any(|_| (step(g, Input::default()), g.avatar.as_ref().unwrap().action() == ATTACK).1)
    };
    assert!(!swung(&mut g, from), "far round, no swing");
    let d = (from + 1) % 8;
    assert!(swung(&mut g, d), "one way round, a swing");
    assert_eq!(g.avatar.as_ref().unwrap().dir, d);
}

/// A ghoul penned in by a ring of barrels, its quarry (the Avatar) outside: it never stops moving
/// (COMBATBR.C gotoTarget: walks of at most 12 steps by the original's pathfinder, a fidget
/// between), as measured in DOS (claude/out-of-reach.md); with no barrels it comes and fights.
#[test]
#[ignore]
fn a_penned_ghoul_keeps_moving() {
    for penned in [true, false] {
        let Some(mut g) = game(40) else { return };
        g.put_avatar(5, (4900, 11800, 48));
        let egg = g.world.objects().find_map(|i| g.world.get(i).filter(|it| (it.x, it.y, it.z) == (4415, 11999, 48)));
        let egg = egg.expect("the ghoul's egg");
        assert_eq!(egg.quality & 0x7ff, 142, "a ghoul");
        if penned {
            for k in 0..=10 {
                for (x, y) in
                    [(4079 + 64 * k, 11663), (4079 + 64 * k, 12303), (4079, 11663 + 64 * k), (4719, 11663 + 64 * k)]
                {
                    if g.world.objects().any(|i| g.world.get(i).is_some_and(|it| (it.x, it.y, it.shape) == (x, y, 115)))
                    {
                        continue;
                    }
                    g.world.add(&g.data, u8data::map::Item { shape: 115, x, y, z: 48, ..Default::default() }, true);
                }
            }
        }
        let ghoul = g.hatch_monster(egg).expect("hatched");
        let at = |g: &Game| g.world.get(ghoul).map(|it| (it.x, it.y)).unwrap();
        let (start, hp) = (at(&g), g.stats.get(AVATAR).unwrap().hp);
        let (mut still, mut longest, mut first_move, mut last) = (0, 0, None, start);
        let (mut lo, mut hi, mut way, mut legs) = (start, start, (0, 0), vec![]);
        for t in 0..70 * 30 {
            g.update(1.0 / 30.0, &Input::default());
            answer(&mut g);
            let p = at(&g);
            if p == last {
                still += 1;
                longest = longest.max(still);
            } else {
                let w = ((p.0 - last.0).signum(), (p.1 - last.1).signum());
                if w != way {
                    way = w;
                    legs.push(t);
                }
                (still, last) = (0, p);
                first_move.get_or_insert(t);
            }
            (lo, hi) = ((lo.0.min(p.0), lo.1.min(p.1)), (hi.0.max(p.0), hi.1.max(p.1)));
            if penned {
                assert!((4079..4719).contains(&p.0) && (11663..12303).contains(&p.1), "out of the ring at {p:?}");
            }
        }
        if penned {
            assert!(first_move.is_some_and(|t| t < 5 * 30), "sets off: {first_move:?}");
            assert!(longest < 10 * 30, "never still 10 s: {longest} ticks");
            // (DOS's own 70 s went over 480 across and 280 down: x 4167 to 4647, y 11727 to 12007.)
            assert!(hi.0 - lo.0 >= 300 && hi.1 - lo.1 >= 250, "goes about: {lo:?} to {hi:?}");
            // Round its small squares one advance a leg, turning to each (two ways round, in
            // combat stance) first: DOS's legs start 2.1 to 2.3 s apart.
            let gaps: Vec<_> = legs.windows(2).skip(2).take(8).map(|w| w[1] - w[0]).collect();
            assert!(gaps.iter().all(|g| (60..=72).contains(g)), "a leg every 2.2 s: {gaps:?} ticks");
        } else {
            let a = g.world.get(AVATAR).unwrap();
            let p = at(&g);
            let hurt = g.stats.get(AVATAR).unwrap().hp < hp;
            assert!(hurt || (p.0 - a.x).abs().max((p.1 - a.y).abs()) < 160, "came and fought: at {p:?}, hp {hp}");
        }
    }
}

/// Malchir (NPC 27, map 14) as the original has him: no monster record (MONDATA.C), so his
/// numbers are his NPC record's, and no armour or defence (NPC.C getArmorClass, ITEM.C).
fn malchir() -> Option<Game> {
    let mut g = game(40)?;
    g.put_avatar(14, (0, 0, 0));
    let m = g.world.get(27)?;
    let at = (1..8).map(|k| (m.x + 64 * k, m.y, m.z)).find(|&p| g.world.fits(&g.data, AVATAR, p))?;
    g.put_avatar(14, at);
    Some(g)
}

/// T2, T3: his own numbers (40 hit points, dexterity 22), no record; the Avatar's fists (STR 15)
/// take 1 to 8 a landed blow with nothing off for armour, and every blow that hurts staggers him.
#[test]
#[ignore]
fn malchir_has_no_record_and_staggers() {
    use u8data::anim::action;
    let Some(mut g) = malchir() else { return };
    assert!(u8engine::monsters::get(187).is_none());
    let s = g.stats.get(27).unwrap();
    assert_eq!((s.hp, s.dex, s.str), (40, 22, 20));
    g.stats.get_mut(AVATAR).unwrap().str = 15;
    if let Some(w) = u8engine::equip::worn(&g.data, &g.world, AVATAR, u8engine::equip::Slot::Weapon) {
        g.world.destroy(&g.data, w); // (fists)
    }
    let mut took = vec![];
    for _ in 0..300 {
        g.stats.get_mut(27).unwrap().hp = 40;
        g.stats.get_mut(AVATAR).unwrap().str = 15; // (his blows build it)
        g.receive_hit(27, AVATAR, 0, 0, 0);
        let lost = 40 - g.stats.get(27).unwrap().hp;
        if lost > 0 {
            took.push(lost);
            assert_eq!(g.world.acting(27).map(|a| a.0), Some(action::STUMBLE), "staggers when hurt");
        }
        for _ in 0..20 {
            g.update(1.0 / 30.0, &Input::default());
        }
    }
    assert!(took.iter().all(|&d| (1..=8).contains(&d)) && took.contains(&8), "{took:?}");
}

/// T6: a person with no record (Orlok, shape 403) lands 1 a blow on the Avatar, always (NPC.C
/// getDamageAmount).
#[test]
#[ignore]
fn one_with_no_record_strikes_for_one() {
    let Some(mut g) = game(40) else { return };
    g.put_avatar(39, (16095, 12575, 48));
    assert!(u8engine::monsters::get(g.world.get(10).unwrap().shape).is_none());
    let mut landed = 0;
    for _ in 0..200 {
        g.stats.get_mut(AVATAR).unwrap().hp = 30;
        g.receive_hit(AVATAR, 10, 0, 0, 0);
        let lost = 30 - g.stats.get(AVATAR).unwrap().hp;
        assert!(lost <= 1, "{lost}");
        landed += lost;
        for _ in 0..10 {
            g.update(1.0 / 30.0, &Input::default());
        }
    }
    assert!(landed > 20, "{landed}");
}

/// T4: with the Avatar as his quarry he fights by his spells alone (his going-into-combat script
/// runs SPELCMBT's loop, and his brain waits on it): never a swing; close by, the ring of fire;
/// 900 away, nothing but turning to face.
#[test]
#[ignore]
fn malchir_fights_with_spells_only() {
    use u8data::anim::action;
    for (far, ring) in [(150, Some(true)), (400, None), (900, Some(false))] {
        let Some(mut g) = malchir() else { return };
        let m = g.world.get(27).unwrap();
        let at = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)]
            .iter()
            .map(|&(dx, dy)| (m.x + dx * far, m.y + dy * far, m.z))
            .find(|&p| g.world.fits(&g.data, AVATAR, p))
            .expect("room");
        g.put_avatar(14, at);
        g.stats.get_mut(AVATAR).unwrap().immortal = true;
        g.world.set_in_combat(27, true);
        g.world.set_target(27, AVATAR);
        let (mut swung, mut fire, mut spells) = (false, false, 0);
        for _ in 0..60 * 30 {
            g.update(1.0 / 30.0, &Input::default());
            answer(&mut g);
            swung |= g.world.acting(27).is_some_and(|a| a.0 == action::ATTACK);
            fire |= g.world.objects().any(|i| g.world.get(i).is_some_and(|it| it.shape == 569));
            spells += g.world.acting(27).is_some_and(|a| a.2 == 0 && a.0 != action::ATTACK && a.0 >= 27) as u32;
        }
        assert!(!swung, "{far} away: no swing");
        if let Some(r) = ring {
            assert_eq!(fire, r, "{far} away: the ring of fire {}", if r { "comes" } else { "doesn't" });
        }
        println!("{far} away: ring {fire}, spell frames {spells}");
    }
}

/// T5: what he leaves (ANIMCALL.C, shape 187): never coins, oil or 579; always a focus (397);
/// a 766 about half the time.
#[test]
#[ignore]
fn malchir_dies_with_a_sorcerers_things() {
    use u8engine::combat::dmg;
    let Some(mut g) = malchir() else { return };
    let mut keepsakes = 0;
    for _ in 0..200 {
        for id in g.world.contents(27) {
            g.world.destroy(&g.data, id);
        }
        let s = g.stats.get_mut(27).unwrap();
        (s.dead, s.hp, s.anim_lock) = (false, 40, false);
        g.receive_hit(27, AVATAR, 0, 255, dmg::PIERCE);
        assert!(g.stats.get(27).unwrap().dead);
        let left: Vec<u32> = g.world.contents(27).iter().filter_map(|&i| g.world.get(i)).map(|it| it.shape).collect();
        assert!(!left.iter().any(|s| [143, 592, 579].contains(s)), "{left:?}");
        assert!(left.contains(&397), "{left:?}");
        keepsakes += left.contains(&766) as u32;
    }
    assert!((70..130).contains(&keepsakes), "766 in {keepsakes} of 200");
}

/// Tester: crossed (a theft), Mythran's bolt kills the Avatar, and he froze on his feet. His
/// script strikes him dead (receiveHit), stops his fall and plays it again (MYTHRAN @0x9ee2,
/// METHOD @0x15f3): ours landed the blow after the scripts' turn, so the replay came first and
/// the stop cut the fall at its first frame. He falls all the way now.
#[test]
#[ignore]
fn mythrans_bolt_lays_the_avatar_down() {
    let Some(mut g) = saved(2) else { return };
    let (map, at) = g.whereabouts(33).unwrap();
    g.put_avatar(map, (at.0 - 120, at.1, at.2));
    assert!(g.set_on(33, AVATAR));
    let (mut acting_dead, mut t) = (0, 0);
    while t < 30 * 40 && (acting_dead == 0 || g.world.is_acting(AVATAR)) {
        g.update(1.0 / 30.0, &Input::default());
        answer(&mut g);
        if g.avatar_dead() && g.world.is_acting(AVATAR) {
            acting_dead += 1;
        }
        t += 1;
    }
    assert!(g.avatar_dead(), "the bolt kills him");
    let frame = g.world.get(AVATAR).unwrap().frame;
    let lying = (0..8).any(|d| {
        g.data.anims.get(1, u8data::anim::action::DIE).and_then(|a| a.frames.get(d)?.last().map(|f| f.frame))
            == Some(frame)
    });
    assert!(acting_dead > 20 && lying, "he falls ({acting_dead} ticks), and lies there (frame {frame})");
}

/// Struck from the side, the Avatar staggers back from whoever struck him, turned to face
/// them, not back the way he faced (ITEM.C receiveHit: the stumble the way to the striker).
#[test]
#[ignore]
fn the_avatar_staggers_back_from_the_blow() {
    use u8data::anim::action;
    let Some(mut g) = saved(2) else { return };
    let (map, at) = g.whereabouts(33).unwrap();
    g.put_avatar(map, (at.0 - 120, at.1, at.2));
    g.update(1.0 / 30.0, &Input::default());
    let dir = |g: &Game| g.avatar.as_ref().unwrap().dir;
    assert_ne!(dir(&g), 2, "not already facing him");
    // Mythran, east of him, strikes west.
    g.receive_hit(AVATAR, 33, 6, 2, u8engine::combat::dmg::PIERCE);
    let mut stumbled = None;
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input::default());
        if g.world.last_anim(AVATAR) == action::STUMBLE {
            stumbled = Some(dir(&g));
            break;
        }
    }
    assert_eq!(stumbled, Some(2), "staggers facing east, towards Mythran");
}

/// Slot 0 (DOS-made, day 1): the Avatar by Devon's fire on map 3 with `hp` hit points.
fn by_devon(hp: i16) -> Option<Game> {
    let mut g = saved(0)?;
    g.stats.get_mut(AVATAR)?.hp = hp;
    Some(g)
}

/// The Avatar's hit points lost over `ticks`, standing still.
fn hp_lost(g: &mut Game, ticks: usize) -> i16 {
    let hp = |g: &Game| g.stats.get(AVATAR).map_or(0, |s| s.hp);
    let (was, mut least) = (hp(g), hp(g));
    for _ in 0..ticks {
        g.update(1.0 / 30.0, &Input::default());
        g.take_events();
        least = least.min(hp(g));
    }
    was - least
}

/// Devon struck (claude/devon-fights-back.md): he goes after the Avatar but his swing is a
/// stand-in with no reach that can never strike (ANIMPRIM.C weaponCheck), so he only walks up
/// to him and stays there (COMBATBR.C process: no strike, a walk at him).
#[test]
#[ignore]
fn devon_struck_follows_but_never_strikes() {
    let Some(mut g) = by_devon(30) else { return };
    g.receive_hit(2, AVATAR, 0, 1, u8engine::combat::dmg::NORMAL);
    assert!(g.world.in_combat(2) && g.world.target(2).now == AVATAR);
    let d = g.world.get(2).unwrap();
    assert!(g.put_avatar(3, (d.x + 350, d.y, d.z)), "room 350 east of Devon");
    assert_eq!(hp_lost(&mut g, 3600), 0, "Devon can't hurt him");
    let (d, a) = (g.world.get(2).unwrap(), g.world.get(AVATAR).unwrap());
    let gap = (d.x - a.x).abs().max((d.y - a.y).abs());
    assert!(gap <= 100, "Devon came up to him: {gap} away");
}

/// The others with that stand-in (a townsman, 403; Mythran, 190) can't hurt him either; a guard
/// (574) and a ghoul (119), whose swings reach, still do.
#[test]
#[ignore]
fn only_those_whose_swings_reach_strike() {
    for (shape, strikes) in [(403, false), (190, false), (574, true), (119, true)] {
        let Some(mut g) = by_devon(250) else { return };
        let a = g.world.get(AVATAR).unwrap();
        let egg = u8data::map::Item { x: a.x + 128, y: a.y, z: a.z, quality: shape, ..Default::default() };
        let id = g.hatch_monster(egg).unwrap_or_else(|| panic!("a {shape} beside him"));
        g.receive_hit(id, AVATAR, 0, 1, u8engine::combat::dmg::NORMAL);
        let lost = hp_lost(&mut g, 1800);
        assert_eq!(lost > 0, strikes, "shape {shape}: {lost} lost");
    }
}
