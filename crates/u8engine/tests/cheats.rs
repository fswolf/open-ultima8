//! The original's debugging cheats (WORLD.C CheatWindow, ANIM.C's F-keys) as the cheat panel
//! uses them.
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;
use u8engine::cheats::{Hardiness, MONSTERS};
use u8engine::Place;

fn tick(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.update(1.0 / 30.0, &Input::default());
    }
}

/// Teleports: to someone (on this map or another), to a spot, nowhere that isn't one.
#[test]
#[ignore]
fn teleports_go_where_asked() {
    let Some(mut g) = saved(1) else { return };
    let (map, at) = g.whereabouts(32).expect("Beren is somewhere");
    assert!(g.cheat_teleport(map, at));
    assert_eq!(g.map(), map);
    let a = g.world.get(AVATAR).unwrap();
    assert_eq!((a.x, a.y, a.z), at);
    assert!(!g.cheat_teleport(map, (100, 100, 250)), "too high");
    assert!(!g.cheat_teleport(0, (100, 100, 0)), "no map 0");
    assert!(!g.cheat_teleport(254, (100, 100, 0)), "nothing on map 254");
    // (The original's Happy Hunting Ground, map 61, and Gift Shop, map 1: not in the game as
    // shipped, so nowhere to go.)
    assert!(!g.cheat_teleport(61, (0x143f, 0x191f, 0x30)) && !g.cheat_teleport(1, (0x2744, 0xd94, 0)));
    assert_eq!(g.whereabouts(0), None);
}

/// F4 and F5: one person set on another fights them; one sent to a spot walks there.
#[test]
#[ignore]
fn people_set_on_each_other_and_sent_about() {
    let Some(mut g) = game(40) else { return };
    tick(&mut g, 10);
    let a = g.world.get(AVATAR).unwrap();
    let off = |g: &Game, i: u16| g.world.get(i).map_or(i32::MAX, |p| (p.x - a.x).abs() + (p.y - a.y).abs());
    // (The nearest person: someone in the fast area, who moves.)
    let guard = (2..256u16)
        .filter(|&i| g.world.is_fast(i) && !g.world.is_void(i) && g.world.get(i).is_some())
        .min_by_key(|&i| off(&g, i))
        .unwrap();
    let mordea = 7;
    // A spot a few steps off that he fits.
    let p = g.world.get(guard).unwrap();
    let to = [(128, 0), (-128, 0), (0, 128), (0, -128)]
        .map(|(dx, dy)| (p.x + dx, p.y + dy, p.z))
        .into_iter()
        .find(|&t| g.world.fits(&g.data, guard, t))
        .expect("room by him");
    assert!(g.send_to(guard, Err(to)));
    tick(&mut g, 120);
    let q = g.world.get(guard).unwrap();
    assert!((q.x - to.0).abs().max((q.y - to.1).abs()) < 48, "walked there: {:?} for {to:?}", (q.x, q.y));
    assert!(!g.set_on(AVATAR, mordea), "not the Avatar");
    assert!(g.set_on(guard, mordea));
    g.stats.get_mut(mordea).unwrap().dead = true;
    assert!(!g.set_on(guard, mordea), "not the dead");
    assert!(g.world.in_combat(guard) && g.world.target(guard).now == mordea);
}

/// Shift-F1 to F5, Alt-F4, Ctrl-F4: monsters made, kit scattered, the Avatar made hardier and
/// restored, fights ended.
#[test]
#[ignore]
fn monsters_kit_and_the_avatar() {
    let Some(mut g) = game(40) else { return };
    let ghoul = g.create_monster(MONSTERS[0].0).expect("a ghoul");
    assert_eq!(g.world.get(ghoul).unwrap().shape, 142);
    assert!(g.drop_weapons() >= 10, "most weapons down");
    assert!(g.drop_bombs() >= 3);
    assert!(g.drop_armour() >= 10);
    for h in [Hardiness::Immortal, Hardiness::Invincible, Hardiness::Normal] {
        g.set_hardiness(h);
        assert_eq!(g.hardiness(), h);
    }
    g.stats.get_mut(AVATAR).unwrap().hp = 1;
    g.restore_avatar();
    let s = g.stats.get(AVATAR).unwrap();
    assert_eq!((s.hp, s.mana), (2 * s.str as i16, 2 * s.int as i16));
    assert!(g.set_on(ghoul, 7));
    assert_eq!(g.end_fights_near(), 1);
    assert!(!g.world.in_combat(ghoul));
    g.set_hours(30);
    assert_eq!(g.hours(), 30);
}

/// The Hackmover: something far off is put down where it's dropped (no throw), and anything
/// can be picked up, someone alive too.
#[test]
#[ignore]
fn the_hackmover_moves_anything_anywhere() {
    let Some(mut g) = game(40) else { return };
    let a = g.world.get(AVATAR).unwrap();
    let mordea = 7;
    assert!(g.can_pick_up(mordea).is_err());
    g.hackmover = true;
    assert!(g.can_pick_up(mordea).is_ok());
    assert!(g.can_use(mordea));
    let to = (a.x + 64, a.y + 64, a.z);
    if g.world.fits(&g.data, mordea, to) {
        g.move_item(mordea, Place::Map(to)).unwrap();
        let m = g.world.get(mordea).unwrap();
        assert_eq!((m.x, m.y, m.z), to);
    }
    let pack = g.backpack().unwrap();
    assert!(g.move_item(mordea, Place::Into { container: pack, at: (20, 20) }).is_err(), "never into anything");
    let far = (2..u16::MAX)
        .find(|&i| g.world.get(i).is_some_and(|it| it.npc == 0 && (it.x - a.x).abs() > 600) && g.can_pick_up(i).is_ok())
        .expect("something far off");
    assert!(g.can_use(far));
    g.hackmover = false;
    assert!(g.can_pick_up(far).is_err(), "out of reach without it");
}

/// The original developers' menu (the Avatar's look script, behind avatarCanCheat) opens only
/// when the cheat panel asks for it, once: clicking the Avatar is an ordinary look.
#[test]
#[ignore]
fn the_developers_menu_opens_only_from_the_panel() {
    use u8engine::usecode::UiEvent;
    let Some(mut g) = saved(10) else { return };
    let menu = |g: &mut Game| {
        g.look(AVATAR);
        let mut asked = None;
        for _ in 0..30 {
            g.update(1.0 / 30.0, &Input::default());
            for e in g.take_events() {
                match e {
                    UiEvent::Ask { pid, options, .. } => {
                        asked = Some(options.clone());
                        g.vm().unwrap().answer(pid, &options, options.len() - 1);
                        // (Done)
                    }
                    UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                    _ => {}
                }
            }
        }
        asked
    };
    assert_eq!(menu(&mut g), None, "an ordinary look");
    g.vm().unwrap().dev_menu = true;
    let options = menu(&mut g).expect("the developers' menu");
    assert!(options.first().is_some_and(|o| o.starts_with("Demo")), "{options:?}");
    assert!(!g.vm().unwrap().dev_menu, "asked once");
    assert_eq!(menu(&mut g), None, "and then an ordinary look again");
}

/// With the Hackmover on, things in a bag can still be taken out (WORLD.C preDragItem: a
/// contained item is dragged from its window as any other).
#[test]
#[ignore]
fn the_hackmover_takes_things_out_of_bags() {
    let Some(mut g) = saved(2) else { return };
    let pack = g.backpack().unwrap();
    let inside = g.world.contents(pack)[0];
    assert!(g.can_pick_up(inside).is_ok(), "without it");
    g.hackmover = true;
    assert_eq!(g.can_pick_up(inside), Ok(()), "with it");
    let a = g.world.get(AVATAR).unwrap();
    let to = (a.x + 64, a.y, a.z);
    if g.world.fits(&g.data, inside, to) {
        g.move_item(inside, Place::Map(to)).unwrap();
        assert_eq!(g.world.container(inside), None, "out on the map");
    }
}
