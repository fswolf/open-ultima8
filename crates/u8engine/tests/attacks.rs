//! Striking people, as the original answers it (claude/attack-compare.md): each one struck, and
//! each of the same alignment nearby, runs its going-into-combat script.
mod common;
use common::*;
use u8engine::combat::dmg;

/// Slot 1 at 10:00, the Avatar beside `npc` on `map` with 200 hit points.
fn beside(map: u16, npc: u16) -> Option<Game> {
    let mut g = saved(1)?;
    g.put_avatar(map, (0, 0, 0));
    g.set_minutes(600);
    g.put_avatar(map, (0, 0, 0));
    let n = g.world.get(npc)?;
    let at = [96, 112, 128, 160]
        .iter()
        .flat_map(|r| [(0, 1), (1, 0), (0, -1), (-1, 0)].map(|(dx, dy)| (n.x + dx * r, n.y + dy * r, n.z)))
        .find(|&p| g.world.fits(&g.data, AVATAR, p))?;
    g.put_avatar(map, at);
    g.stats.get_mut(AVATAR)?.hp = 200;
    Some(g)
}

fn at(g: &Game, id: u16) -> (i32, i32) {
    g.world.get(id).map(|it| (it.x, it.y)).unwrap()
}

/// Jenna struck at the tavern: she cries for Beren, Orlok at the bar cries out too and goes for the
/// Avatar (round the counter as the original's pathfinder takes him: claude/out-of-reach.md), Beren
/// comes, questions her, finds the Avatar guilty of assault and burns it. Salkind's scene too:
/// there the arm that ends it lands on a leg it lay beside when thrown, after a bounce off the
/// ceiling (each tick of a flight is its own move, as ScummVM's GravityProcess has it).
#[test]
#[ignore]
fn struck_townsfolk_bring_beren() {
    for (map, npc, also) in [(39, 24, Some(10)), (39, 10, Some(24)), (41, 3, None)] {
        let Some(mut g) = beside(map, npc) else { return };
        let other = also.map(|o| at(&g, o));
        g.receive_hit(npc, AVATAR, 0, 1, dmg::NORMAL);
        let mut said = play(&mut g, 12);
        // (While the Avatar lives: once it's dead there's nobody to fight, and they wander.)
        let moved = also.zip(other).map(|(o, was)| {
            let now = at(&g, o);
            (now.0 - was.0).abs().max((now.1 - was.1).abs())
        });
        said.extend(play(&mut g, 60));
        let by = |who: u16, line: &str| said.iter().any(|(i, t)| *i == who && t.contains(line));
        assert!(by(npc, "Beren") || by(npc, "Sorcerer") || by(npc, "hurt me"), "{npc} cries out: {said:?}");
        assert!(by(32, "What seems to be the problem?") && by(npc, "attacked me!"), "{npc}'s complaint: {said:?}");
        assert!(by(32, "Knave, I find you guilty of assault."), "{said:?}");
        assert!(g.avatar_dead(), "map {map}: burned");
        if let (Some(o), Some(d)) = (also, moved) {
            assert!(by(o, "Beren") || by(o, "Sorcerer"), "{o} standing by cries out too: {said:?}");
            println!("map {map}, {npc} struck: {o} moved {d} in 12 s");
        }
    }
}

/// Bentic struck as he reads in his chair (DOS, a frame every tenth of a second): thrown back in
/// it, then reading again the way he faced; no standing up, no talking hands (only someone
/// standing gestures as they speak). Beren arrives in a flash beside him and stays there for the
/// questioning: his arriving starts his walk back to his post, which the script stops at once.
/// The Avatar, burnt to pieces, is left unseen as an empty frame (BODYPART cuts the death fall
/// short), not drawn falling as a pale outline.
#[test]
#[ignore]
fn bentic_keeps_his_seat_and_beren_his_place() {
    use u8data::anim::action;
    let Some(mut g) = beside(41, 12) else { return };
    g.receive_hit(12, AVATAR, 0, 5, dmg::NORMAL);
    assert_eq!(g.world.acting(12).map(|a| a.0), Some(action::STUMBLE), "thrown back in his chair");
    let mut beren = None;
    let said = play_with(&mut g, 60, |g| {
        assert!(!matches!(g.world.last_anim(12), action::STAND | action::TALK), "Bentic stood up");
        let shown = |id| g.world.index(id).is_some_and(|i| g.world.entry(i).shown());
        let (b, a) = (g.world.get(32).filter(|_| shown(32)), g.world.get(12).unwrap());
        if let Some(b) = b.filter(|b| (b.x - a.x).abs().max((b.y - a.y).abs()) < 512 && !g.avatar_dead()) {
            let was = *beren.get_or_insert((b.x, b.y));
            assert!(
                (b.x - was.0).abs().max((b.y - was.1).abs()) < 16,
                "Beren walked off from {was:?} to {:?}",
                (b.x, b.y)
            );
        }
    });
    assert_eq!(g.world.facing(&g.data, 12), Some(2), "back to his book, east (his readBook)");
    assert!(said.iter().any(|(i, t)| *i == 32 && t.contains("guilty of assault")), "{said:?}");
    assert!(beren.is_some(), "Beren came");
    assert!(g.avatar_dead(), "burnt");
    let a = g.world.get(AVATAR).unwrap();
    assert!(a.frame == 8 && !g.world.is_acting(AVATAR), "the dead Avatar shows frame {}", a.frame);
}

/// A guard struck shouts "Guardsmen, to arms!" and fights; a hatched peasant 640 off, on the
/// guards' side but with other enemies (1/2 against the guard's 1/e), isn't called in (DOS: no
/// scene, the guard fights on alone).
#[test]
#[ignore]
fn only_their_own_kind_come() {
    let Some(mut g) = beside(41, 65) else { return };
    g.receive_hit(65, AVATAR, 0, 1, dmg::NORMAL);
    let said = play(&mut g, 4);
    assert!(said.iter().any(|(i, t)| *i == 65 && t.contains("Guardsmen, to arms!")), "{said:?}");
    assert!(g.world.in_combat(65) && !g.world.in_combat(66), "66 stays out");
    assert!(!said.iter().any(|(i, _)| *i == 66 || *i == 32), "{said:?}");
}

/// A Theurgist struck calls on Stratos and is gone: his script sends him to a random spot on map
/// 0 (DOS: (7325, 552) each time, its random numbers starting alike after a load), taken for
/// dead, hit points untouched, as all three end in DOS.
#[test]
#[ignore]
fn theurgists_flee() {
    let Some(mut g) = beside(37, 22) else { return };
    let hp = g.stats.get(22).unwrap().hp;
    g.receive_hit(22, AVATAR, 0, 0, dmg::NORMAL);
    let said = play(&mut g, 20);
    assert!(said.iter().any(|(i, t)| *i == 22 && t.contains("Stratos")), "{said:?}");
    let s = g.stats.get(22).unwrap();
    assert!(g.world.is_void(22) && s.dead && s.hp == hp, "gone, dead, unhurt");
}

/// Each tick of a flight is its own move (ScummVM's GravityProcess: a collideMove a tick): a
/// rock lying on a rat, thrown up, comes back down on it and squashes it. Its landing was only
/// matched against what it touched when thrown, so this hit was lost (and with it the arm that
/// ends Beren's burning when it fell on a leg it lay by).
#[test]
#[ignore]
fn what_comes_down_on_what_it_left_hits_it() {
    let Some(mut g) = saved(3) else { return };
    g.put_avatar(3, (9808, 2760, 48));
    let a = g.world.get(AVATAR).unwrap();
    let at = (a.x + 192, a.y, a.z);
    let egg = u8data::map::Item { x: at.0, y: at.1, z: at.2, quality: 806, mapnum: 2, ..Default::default() };
    let rat = g.hatch_monster(egg).expect("a rat");
    let r = g.world.get(rat).unwrap();
    let top = r.z + 8;
    let shape = (1..1024u32)
        .find(|&s| {
            let t = g.data.typeflags.get(s);
            t.weight > 3 && t.family == 0 && !t.has(u8data::typeflag::flag::FIXED) && t.x <= 2 && t.y <= 2 && t.z > 0
        })
        .unwrap();
    let rock = g.world.add(&g.data, u8data::map::Item { shape, x: r.x, y: r.y, z: top, ..Default::default() }, true);
    assert!(g.world.contacts(rock).contains(&rat), "lying on the rat");
    g.hurl(rock, (0, 0, 8), 4, None);
    for _ in 0..60 {
        g.update(1.0 / 30.0, &Input::default());
    }
    assert!(g.stats.get(rat).is_some_and(|s| s.dead), "squashed by what came down on it");
}

/// Mythran struck speaks the death spell: "Kal Vas Grav Corp!" strikes the Avatar for all its
/// hit points (receiveHit, then setDead in the same turn), and it dies.
#[test]
#[ignore]
fn mythrans_death_spell_kills() {
    let Some(mut g) = beside(8, 33) else { return };
    g.receive_hit(33, AVATAR, 0, 1, dmg::NORMAL);
    let said = play(&mut g, 20);
    assert!(said.iter().any(|(i, t)| *i == 33 && t.contains("Kal Vas Grav Corp!")), "{said:?}");
    assert!(g.avatar_dead(), "the Avatar dies of it");
}

/// Going into combat runs the script once: a guard struck twice shouts once; saved and loaded,
/// he fights on without shouting again (nor on coming back to the map, the fight over).
#[test]
#[ignore]
fn the_shout_comes_once() {
    let Some(mut g) = beside(41, 65) else { return };
    let shouts = |said: &[(u16, String)]| said.iter().filter(|(i, t)| *i == 65 && t.contains("to arms")).count();
    g.receive_hit(65, AVATAR, 0, 1, dmg::NORMAL);
    g.receive_hit(65, AVATAR, 0, 1, dmg::NORMAL);
    assert_eq!(shouts(&play(&mut g, 3)), 1);
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let gd = GameData::load_save(&dir, Some(&g.snapshot())).unwrap();
    let scripts = Scripts::load(&dir, &gd).ok();
    let mut back = Game::new(gd, scripts, None).unwrap();
    assert!(back.world.in_combat(65), "still fighting after a load");
    assert_eq!(shouts(&play(&mut back, 3)), 0, "no second shout on loading");
    back.load_map(40);
    back.load_map(41);
    assert_eq!(shouts(&play(&mut back, 3)), 0, "nor on coming back");
}

/// A sorcerer killed casts no more: dying ends all his processes but his acting (ITEM.C
/// receiveHit, killAllButDeathAnim), his spell combat (SPELCMBT, type 0x238) with them. Tester:
/// "the deceased Bane" went on casting.
#[test]
#[ignore]
fn a_dead_sorcerer_casts_no_more() {
    const BANE: u16 = 29;
    let Some(mut g) = beside(12, BANE) else { return };
    let mine = |g: &mut Game| g.vm().unwrap().describe().iter().filter(|d| d.contains("item 29 ")).count();
    g.receive_hit(BANE, AVATAR, 0, 1, dmg::NORMAL);
    play(&mut g, 3);
    assert!(g.vm().unwrap().describe().iter().any(|d| d.contains("item 29 type 0x238")), "casting");
    let s = g.stats.get_mut(BANE).unwrap();
    (s.hp, s.immortal, s.invincible, s.withstand_death) = (1, false, false, false);
    g.receive_hit(BANE, AVATAR, 50, 1, dmg::NORMAL);
    assert!(g.stats.get(BANE).unwrap().dead);
    assert_eq!(mine(&mut g), 0, "his processes end as he dies");
    play(&mut g, 10);
    assert_eq!(mine(&mut g), 0, "and nothing of his starts again");
}

/// An unseen Avatar (Fade from Sight's 0x10) isn't followed: a guard set on him from across the
/// room wanders where he is instead of closing in (COMBATBR.C: only ghosts and their skulls go
/// after the unseen); seen again, he comes. Tester: "they are able to get you if you are
/// invisible".
#[test]
#[ignore]
fn the_unseen_avatar_isnt_followed() {
    use u8engine::world::item_flag::INVISIBLE;
    let Some(mut g) = beside(41, 65) else { return };
    // (Across the room from him.)
    let n = g.world.get(65).unwrap();
    let off = [(320, 0), (0, 320), (-320, 0), (0, -320), (256, 256), (-256, 256), (256, -256), (-256, -256)];
    let at = off.iter().map(|(dx, dy)| (n.x + dx, n.y + dy, n.z)).find(|&p| g.world.fits(&g.data, AVATAR, p));
    g.put_avatar(41, at.expect("room across from him"));
    let a = g.world.get(AVATAR).unwrap();
    let gap = |g: &Game| {
        let (a, n) = (g.world.get(AVATAR).unwrap(), g.world.get(65).unwrap());
        (a.x - n.x).abs().max((a.y - n.y).abs())
    };
    g.world.set(&g.data, AVATAR, u8data::map::Item { flags: a.flags | INVISIBLE, ..a });
    g.receive_hit(65, AVATAR, 0, 1, dmg::NORMAL);
    let (from, mut nearest) = (gap(&g), i32::MAX);
    play_with(&mut g, 8, |g| nearest = nearest.min(gap(g)));
    assert!(g.world.in_combat(65), "still after him");
    assert!(nearest + 64 >= from, "not followed: {from} to {nearest}");
    let a = g.world.get(AVATAR).unwrap();
    g.world.set(&g.data, AVATAR, u8data::map::Item { flags: a.flags & !INVISIBLE, ..a });
    play_with(&mut g, 8, |g| nearest = nearest.min(gap(g)));
    assert!(nearest < from - 64, "seen, he comes: {from} to {nearest}");
}

/// A guard struck by a creature, not the Avatar, calls the guards about too (NPC.C callForHelp,
/// for whoever struck): guard 47 nearby goes after the creature, not the Avatar.
#[test]
#[ignore]
fn a_guard_struck_by_a_creature_calls_the_guards() {
    let Some(mut g) = beside(40, 46) else { return };
    let guard = g.world.get(46).unwrap();
    let egg = |x: i32, y: i32| u8data::map::Item {
        x: guard.x + x,
        y: guard.y + y,
        z: guard.z,
        quality: 142,
        mapnum: 2 << 3 | 2,
        ..Default::default()
    };
    let near = (-4i32..=4).flat_map(|x| (-4i32..=4).map(move |y| (x * 64, y * 64)));
    let ghoul = near.filter(|&(x, y)| x.abs().max(y.abs()) >= 128).find_map(|(x, y)| g.hatch_monster(egg(x, y)));
    let ghoul = ghoul.expect("room by the guard");
    g.receive_hit(46, ghoul, 0, 1, dmg::NORMAL);
    assert_eq!(g.world.target(46).now, ghoul, "the guard turns on it");
    assert_eq!(g.world.target(47).now, ghoul, "and calls guard 47");
    assert!(g.world.in_combat(47));
}
