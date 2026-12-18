//! The tester's kit (`Game::give_test_kit`), and every school's magic used from it: no script
//! errors or missing intrinsics, and what each item says or does (printed with --nocapture).
//! Run against a real install: U8_DATA=/path/to/U8 cargo test -- --ignored
mod common;
use common::*;
use u8engine::usecode::{event, UiEvent};

/// The kit's sorcery focus of `frame` holding `spell` (9 charges).
fn sorcery(g: &mut Game, frame: u32, spell: u16) -> u16 {
    let bag = g.give_test_kit().expect("a bag");
    let want = (397, frame, spell << 8 | 9);
    let found = g
        .world
        .contents(bag)
        .into_iter()
        .find(|&o| g.world.get(o).is_some_and(|i| (i.shape, i.frame, i.quality) == want));
    found.expect("the focus")
}

/// The kit's sorcery focus holding `spell`, whatever its frame.
fn sorcery_with(g: &mut Game, spell: u16) -> u16 {
    let bag = g.give_test_kit().expect("a bag");
    let found = g
        .world
        .contents(bag)
        .into_iter()
        .find(|&o| g.world.get(o).is_some_and(|i| i.shape == 397 && i.quality >> 8 == spell));
    found.expect("the focus")
}

/// Use `id` and play on for `secs`, pointing the target cursor at `at`. What was said.
fn use_and_watch_target(g: &mut Game, id: u16, at: u16, secs: f32) -> Vec<String> {
    let mut said = vec![];
    g.trigger(id, event::USE);
    for _ in 0..(secs * 30.0) as usize {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            match e {
                UiEvent::Bark { pid, text, .. } => {
                    said.push(text);
                    g.vm().unwrap().finish(pid, 0)
                }
                UiEvent::Target { pid } => g.vm().unwrap().finish(pid, at as u32),
                _ => {}
            }
        }
    }
    said
}

/// Use `id` and play on for `secs`, answering questions with the first choice and pointing the
/// target cursor at the Avatar. What was said.
fn use_and_watch(g: &mut Game, id: u16, secs: f32) -> Vec<String> {
    let mut said = vec![];
    g.trigger(id, event::USE);
    for _ in 0..(secs * 30.0) as usize {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            let vm = g.vm().unwrap();
            match e {
                UiEvent::Bark { pid, text, .. } => {
                    said.push(text);
                    vm.finish(pid, 0)
                }
                UiEvent::Ask { pid, options, .. } => {
                    said.push(format!("[asks {options:?}]"));
                    vm.answer(pid, &options, 0)
                }
                UiEvent::Read { pid, text, .. } => {
                    said.push(format!("[reads {:?}]", text.chars().take(40).collect::<String>()));
                    vm.finish(pid, 0)
                }
                UiEvent::Target { pid } => {
                    said.push("[target: the Avatar]".into());
                    vm.finish(pid, AVATAR as u32)
                }
                _ => {}
            }
        }
    }
    said
}

#[test]
#[ignore]
fn every_school_from_the_test_kit() {
    let Some(mut g) = game(40) else { return };
    let bag = g.give_test_kit().expect("a bag");
    let items = g.world.contents(bag);
    assert!(items.len() >= 60, "{} things", items.len());
    let s = g.stats.get(AVATAR).unwrap();
    assert_eq!((s.str, s.int, s.mana), (25, 25, 50));
    for id in items {
        let Some(it) = g.world.get(id) else { continue }; // (used up)
        let said = use_and_watch(&mut g, id, 3.0);
        let mana = g.stats.get(AVATAR).map_or(0, |s| s.mana);
        let after = g.world.get(id).map_or("used up".to_string(), |i| format!("q{}", i.quality));
        println!(
            "{:>3}/{:<2} q{:<5} → {after:<8} mana {mana:>2}: {}",
            it.shape,
            it.frame,
            it.quality,
            said.join(" | ")
        );
        let vm = g.vm().unwrap();
        assert_eq!((vm.errors, vm.missing.len()), (0, 0), "shape {} frame {}: {:?}", it.shape, it.frame, vm.missing);
        g.stats.get_mut(AVATAR).unwrap().mana = 50; // (each from full)
    }
}

#[test]
#[ignore]
fn the_kit_goes_everywhere_the_recall_does() {
    let Some(mut g) = game(40) else { return };
    for (place, map) in u8engine::kit::PLACES {
        assert!(g.go_to(place), "{place}");
        for _ in 0..30 {
            g.update(1.0 / 30.0, &Input::default());
        }
        assert_eq!(g.map(), map, "{place}");
        let vm = g.vm().unwrap();
        assert_eq!((vm.errors, vm.missing.len()), (0, 0), "{place}: {:?}", vm.missing);
    }
}

/// Extinguish puts a lit candle out: its script destroys the candle, then makes the unlit one
/// from the frame it had (FIRESPEL), which the destroyed candle still answers with.
#[test]
#[ignore]
fn extinguish_puts_candles_out() {
    for (shape, lit, out) in [(454, 1, 0), (452, 2, 0), (453, 6, 4), (454, 9, 8), (454, 15, 12)] {
        let Some(mut g) = saved(10) else { return };
        g.update(1.0 / 30.0, &Input::default());
        let focus = sorcery_with(&mut g, 2);
        let a = g.world.get(AVATAR).unwrap();
        let spot = (a.x + 64, a.y, a.z);
        let candle = u8data::map::Item { shape, frame: lit, x: spot.0, y: spot.1, z: spot.2, ..Default::default() };
        let candle = g.world.add(&g.data, candle, true);
        let said = use_and_watch_target(&mut g, focus, candle, 5.0);
        let there: Vec<_> = g
            .world
            .objects()
            .filter_map(|o| g.world.get(o))
            .filter(|i| (i.x, i.y, i.z) == spot)
            .map(|i| (i.shape, i.frame))
            .collect();
        assert!(g.world.get(candle).is_none() && there == [(shape, out)], "{shape}/{lit}: {there:?} {said:?}");
    }
}

/// Grant Peace (GRANTPEA.C): cast at one of the undead, every one of its kind nearby is struck
/// with its own hit points and thrown back, with lightning and thunder; other undead and the
/// living are left alone.
#[test]
#[ignore]
fn grant_peace_lays_the_undead_to_rest() {
    let dir = PathBuf::from(std::env::var("U8_DATA").unwrap());
    let Ok(mut g) = Game::open(&dir, Some(0), Some(3)) else { return };
    g.update(1.0 / 30.0, &Input::default());
    let a = g.world.get(AVATAR).unwrap();
    let mut spots = (-5..=5).flat_map(|x| (-5..=5).map(move |y| (x * 64, y * 64))).filter(|&p| p != (0, 0));
    let mut hatch = |g: &mut Game, shape: u32| {
        spots.find_map(|(x, y)| {
            let egg = u8data::map::Item {
                x: a.x + x,
                y: a.y + y,
                z: a.z,
                quality: shape as u16,
                mapnum: 2 << 3 | 2,
                ..Default::default()
            };
            g.hatch_monster(egg)
        })
    };
    let (bones, more) = (hatch(&mut g, 119).unwrap(), hatch(&mut g, 119).unwrap());
    let (ghoul, torax) = (hatch(&mut g, 142).unwrap(), hatch(&mut g, 120).unwrap());
    let hp = |g: &Game, id| g.stats.get(id).unwrap().hp;
    let (gh0, t0) = (hp(&g, ghoul), hp(&g, torax));
    let at = |g: &Game, id| g.world.get(id).map(|it| (it.x, it.y));
    let more0 = at(&g, more);
    g.take_events();
    assert_eq!(g.call_intrinsic(0xB8, &[]), 0);
    let (mut picked, mut lightning, mut thunder) = (false, false, false);
    for _ in 0..30 * 6 {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            match e {
                UiEvent::Target { pid } => {
                    picked = true;
                    g.vm().unwrap().finish(pid, bones as u32);
                }
                UiEvent::Sfx { sfx: 91 | 94 | 96, item: AVATAR, .. } => thunder = true,
                _ => {}
            }
        }
        let fade = &g.vm().unwrap().fade;
        lightning |= fade.matrix() != fade.settled();
    }
    assert!(picked, "the target cursor comes up");
    assert!(
        g.stats.get(bones).unwrap().dead && g.stats.get(more).unwrap().dead,
        "its kind, each with its own hit points"
    );
    assert_ne!(at(&g, more), more0, "thrown back");
    assert_eq!(hp(&g, ghoul), gh0, "other undead aren't touched");
    assert_eq!(hp(&g, torax), t0, "nor the living");
    assert!(thunder && lightning);
}

/// Casting closes every item window, as in DOS: the spell's own script does it (FREE @0x36f3:
/// closeGump on everything nearby with a window open, `use` on a person's to put the
/// paperdoll away, then the Avatar's), before the spell goes on.
#[test]
#[ignore]
fn casting_closes_every_item_window() {
    let Some(mut g) = game(40) else { return };
    let bag = g.give_test_kit().expect("a bag");
    let pack = g.backpack().unwrap();
    for id in [AVATAR, pack, bag] {
        g.trigger(id, event::USE);
        for _ in 0..5 {
            g.update(1.0 / 30.0, &Input::default());
        }
    }
    let opened: Vec<_> = g
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            UiEvent::OpenGump { item, .. } => Some(item),
            _ => None,
        })
        .collect();
    assert_eq!(opened, [AVATAR, pack, bag]);
    let divination =
        g.world.contents(bag).into_iter().find(|&i| g.world.get(i).is_some_and(|it| (it.shape, it.frame) == (396, 8)));
    let said = use_and_watch(&mut g, divination.expect("the Divination focus"), 5.0);
    assert!(said.iter().any(|s| s.contains("The focus reads")), "{said:?}");
    let open = |g: &Game, id| g.world.get(id).unwrap().flags & u8engine::world::item_flag::GUMP_OPEN != 0;
    assert!(![AVATAR, pack, bag].iter().any(|&id| open(&g, id)), "every window closed");
}

/// Fire Shield's ring of flames (Sorcery's focus at spell 6) where the original puts them: the
/// DOS game's flames (x, y, z, read from its saves after the same cast; Claude outputs/
/// magic-overlap). Its script tries each spot at the height of the last, down by 8 to 24 under
/// the feet, then up to 24 over, and canExistAt(…, 1, 0, 0) wants something solid with land to
/// stand on as well as room: none under a floor, hanging in the air or on the plaza's pool.
#[test]
#[ignore]
fn fire_shield_flames_land_where_the_originals_do() {
    // (place, where the Avatar stands: x, y, z, map, and the original's flames)
    type Spot = (&'static str, (i32, i32, i32, u16), &'static str);
    const DOS: [Spot; 4] = [
        ("castle", (12774, 9010, 48, 40), "12614,8850,48 12646,8818,48 12678,8818,48 12678,9170,48 12710,8786,48 12742,8786,48 12774,8786,48 12806,8786,48 12838,8818,48 12838,9170,48 12870,8818,48 12902,8850,48 12934,8882,48 12934,8914,48 12934,9074,48 12934,9106,48 12966,8946,48 12966,8978,48 12966,9010,48 12966,9042,48"),
        ("docks", (11728, 6288, 48, 3), "11600,6096,48 11600,6448,48 11632,6096,48 11632,6448,48 11664,6064,48 11664,6480,48 11696,6064,48 11696,6480,48 11728,6064,48 11728,6480,48 11760,6064,48 11760,6480,48 11792,6096,48 11792,6448,48 11824,6096,48 11824,6448,48 11856,6128,48 11856,6416,48 11888,6160,48 11888,6192,48 11888,6352,48 11888,6384,48 11920,6224,48 11920,6256,48 11920,6288,48 11920,6320,48 11536,6160,72 11536,6192,72 11536,6352,72 11536,6384,72 11568,6128,72 11568,6416,72"),
        ("plaza", (20396, 14716, 48, 41), "20172,14652,48 20172,14684,48 20172,14716,48 20172,14748,48 20204,14588,48 20204,14620,48 20204,14780,48 20204,14812,48 20236,14556,48 20268,14524,48 20300,14524,48 20332,14492,48 20364,14492,48 20396,14492,48 20428,14492,48 20460,14524,48 20492,14524,48 20524,14556,48 20556,14588,48 20556,14620,48 20556,14780,48 20556,14812,48 20588,14652,48 20588,14684,48 20588,14716,48 20588,14748,48 20236,14844,64 20268,14876,64 20300,14876,64 20460,14876,64"),
        ("rug", (13044, 8820, 48, 40), "12820,8756,48 12820,8788,48 12820,8820,48 12820,8852,48 12852,8692,48 12852,8724,48 12852,8884,48 12852,8916,48 12884,8660,48 12884,8948,48 12916,8628,48 12916,8980,48 12948,8628,48 12948,8980,48 12980,8596,48 12980,9012,48 13012,8596,48 13012,9012,48 13044,8596,48 13044,9012,48 13076,8596,48 13076,9012,48 13108,8628,48 13108,8980,48 13140,8628,48 13140,8980,48 13172,8660,48 13172,8948,48 13204,8692,48 13204,8724,48 13204,8884,48 13204,8916,48 13236,8756,48 13236,8788,48 13236,8820,48 13236,8852,48"),
    ];
    for (place, (x, y, z, map), dos) in DOS {
        let Some(mut g) = saved(2) else { return };
        g.put_avatar(map, (x, y, z));
        let shield = sorcery(&mut g, 3, 6);
        use_and_watch(&mut g, shield, 9.0);
        let mut ours: Vec<(i32, i32, i32)> = (0..g.world.len())
            .map(|i| g.world.id(i))
            .filter_map(|o| g.world.get(o).filter(|i| i.shape == 569 && !g.world.is_void(o)))
            .map(|i| (i.x, i.y, i.z))
            .collect();
        let mut want: Vec<(i32, i32, i32)> = dos
            .split(' ')
            .map(|p| p.split(',').map(|v| v.parse().unwrap()).collect::<Vec<i32>>())
            .map(|v| (v[0], v[1], v[2]))
            .collect();
        ours.sort();
        want.sort();
        assert_eq!(ours, want, "{place}");
    }
}

/// canExistAt's flags and mover (MOTRAK.C): water bears only what may stand on water, a land
/// surface refuses what may not, flags 4 needs nothing underneath, and the mover doesn't count
/// as in its own way.
#[test]
#[ignore]
fn can_exist_at_follows_its_flags() {
    use u8engine::world::exist::{FLOATS, LAND, SEA};
    let Some(mut g) = saved(2) else { return };
    g.put_avatar(41, (20396, 14716, 48));
    let (w, gd) = (&g.world, &g.data);
    let pool = (20364, 14908, 48);
    assert!(!w.can_exist_at(gd, 398, pool, LAND, None), "the pool's water bears nothing walking");
    assert!(w.can_exist_at(gd, 398, pool, SEA, None), "but bears what may stand on water");
    assert!(w.can_exist_at(gd, 398, (20300, 14524, 48), LAND, None), "the plaza's paving");
    assert!(!w.can_exist_at(gd, 398, (20300, 14524, 48), SEA, None), "land refuses a swimmer");
    assert!(!w.can_exist_at(gd, 398, (20300, 14524, 80), LAND, None), "in the air");
    assert!(w.can_exist_at(gd, 398, (20300, 14524, 80), FLOATS, None), "unless it floats");
    let a = w.get(AVATAR).unwrap();
    assert!(!w.can_exist_at(gd, a.shape, (a.x, a.y, a.z), LAND, None), "the Avatar is in its own way");
    assert!(w.can_exist_at(gd, a.shape, (a.x, a.y, a.z), LAND, Some(AVATAR)), "unless it's the mover");
}

/// A scene that takes the camera off the Avatar and scrolls it over another building leaves the
/// roof cut as it was over the Avatar (CAMERA.C); centred on him again, it follows him as before.
#[test]
#[ignore]
fn the_roof_stays_while_a_scene_has_the_camera() {
    let Some(mut g) = saved(2) else { return };
    let roof = g.roof();
    assert!(roof.is_some(), "indoors");
    // Someone under another roof than the Avatar's: the camera goes over them.
    let other = (2..256).find_map(|n| {
        let r = g.world.ceiling(n)?;
        (Some(r - 1) != roof).then(|| g.world.get(n)).flatten()
    });
    let other = other.expect("someone under another roof");
    // (A scroll being read keeps a script running, so the camera isn't handed back meanwhile.)
    let bag = g.give_test_kit().expect("a bag");
    let scroll = g.world.contents(bag).into_iter().find(|&o| g.world.get(o).is_some_and(|i| i.shape == 827));
    g.trigger(scroll.expect("a scroll"), event::USE);
    let tick = |g: &mut Game| {
        g.update(1.0 / 30.0, &Input::default());
        g.take_events();
    };
    (0..10).for_each(|_| tick(&mut g));
    g.call_intrinsic(0xBE, &[0, 0]); // setCenterOn(0)
    let [x0, x1] = (other.x as u16).to_le_bytes();
    let [y0, y1] = (other.y as u16).to_le_bytes();
    g.call_intrinsic(0xBF, &[x0, x1, y0, y1, other.z as u8 + 20, 0, 40, 0]); // moveTo
    for _ in 0..30 {
        tick(&mut g);
        assert_eq!(g.camera(), Some((other.x, other.y, other.z + 20)), "the scene has the camera");
        assert_eq!(g.roof(), roof, "the cut stays over the Avatar");
    }
    g.call_intrinsic(0xBE, &[1, 0]); // back on the Avatar
    g.put_avatar(40, (other.x, other.y + 64, other.z));
    tick(&mut g);
    assert_eq!(g.roof(), g.world.ceiling(AVATAR).map(|z| z - 1), "and follows him again");
}

/// Flash parks the Avatar at the map's corner (0, 0, 0) for a moment before it lands. The view
/// stays on the room, and so does the roof cut (DOS keeps the room in view throughout): its
/// script takes the camera off the Avatar first, and the original only looks the roof up again
/// while the camera is centred on him.
#[test]
#[ignore]
fn flash_keeps_the_roof_cut_while_the_avatar_is_away() {
    let Some(mut g) = saved(2) else { return };
    let flash = sorcery(&mut g, 0, 3);
    let a = g.world.get(AVATAR).unwrap();
    let (px, py) = (a.x + 200, a.y - 100);
    let floor = (0..g.world.len()).map(|i| g.world.id(i)).find(|&c| {
        g.world.abs_box(c).is_some_and(|b| b.z1 == a.z && b.x0 < px && px <= b.x1 && b.y0 < py && py <= b.y1)
    });
    let roof = g.roof();
    assert!(roof.is_some(), "indoors");
    g.trigger(flash, event::USE);
    let mut away = 0;
    for t in 0..8 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            match e {
                UiEvent::Target { pid } => g.vm().unwrap().finish(pid, floor.expect("a floor spot") as u32),
                UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                _ => {}
            }
        }
        away += g.world.get(AVATAR).is_some_and(|a| (a.x, a.y, a.z) == (0, 0, 0)) as u32;
        assert_eq!(g.roof(), roof, "tick {t}");
    }
    assert!(away > 10, "the Avatar was away {away} ticks");
    assert!(g.world.get(AVATAR).is_some_and(|b| (b.x, b.y) != (a.x, a.y)), "and landed elsewhere");
}

/// Flash parks the Avatar at the map's origin with the camera taken off him first, then sends
/// him to the spot. The original's item cache goes where the camera looks (CAMERA.C move_to,
/// ITEMCACH.C goTo), so nothing round where he was leaves the fast area: Fire Shield's flames
/// stay, hatched guards and creatures aren't put away and made again, the dead stay dead.
/// (Ours moved it with him: everything round left and came back, the original's leave-and-come-
/// back reset.)
#[test]
#[ignore]
fn flash_leaves_the_world_round_him_as_it_was() {
    let Some(mut g) = saved(10) else { return };
    g.put_avatar(41, (20396, 14716, 48));
    let flames = |g: &Game| g.world.objects().filter(|&o| g.world.get(o).is_some_and(|i| i.shape == 569)).count();
    let shield = sorcery(&mut g, 3, 6);
    use_and_watch(&mut g, shield, 6.0); // (the ring done)
    let lit = flames(&g);
    assert!(lit > 10, "a ring of flames");
    let a = g.world.get(AVATAR).unwrap();
    let (px, py) = (a.x + 160, a.y);
    let floor = g.world.objects().find(|&c| {
        g.world.abs_box(c).is_some_and(|b| b.z1 == a.z && b.x0 < px && px <= b.x1 && b.y0 < py && py <= b.y1)
    });
    let fast: Vec<u16> = g.world.objects().filter(|&o| o != AVATAR && g.world.is_fast(o)).collect();
    let flash = sorcery(&mut g, 0, 3);
    g.trigger(flash, event::USE);
    let mut away = 0;
    for t in 0..8 * 30 {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            match e {
                UiEvent::Target { pid } => g.vm().unwrap().finish(pid, floor.expect("a floor spot") as u32),
                UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                _ => {}
            }
        }
        let parked = g.world.get(AVATAR).is_some_and(|a| (a.x, a.y, a.z) == (0, 0, 0));
        away += parked as u32;
        // (Once he's down at the spot, 160 on, its edge may move on with him, as it does walking.)
        let left = fast.iter().filter(|&&o| g.world.get(o).is_some() && !g.world.is_fast(o)).count();
        assert!(!parked || left == 0, "tick {t}: {left} things left the fast area while he was away");
    }
    assert!(away > 10, "the Avatar was away {away} ticks");
    assert!(g.world.get(AVATAR).is_some_and(|b| (b.x, b.y) != (a.x, a.y)), "and landed elsewhere");
    assert_eq!(flames(&g), lit, "the flames stay");
}

/// The Skull of Quakes (SKULLHEA) as the original has it, checked against DOS: used on its socket
/// (805) in the Catacombs it goes there, shakes the ground (strength 5) with sounds 48 and 49,
/// sets postEarthQuake, and the Avatar's teleport away and back makes the Catacombs' swapped
/// rooms (GLOBSWAP) again from their after-the-quake pattern: the same things as DOS's save.
/// Only then do the catacomb pads (CATAPORT) carry the Avatar.
#[test]
#[ignore]
fn the_skull_of_quakes_opens_the_catacombs() {
    const POST_EARTHQUAKE: usize = 0x12;
    let Some(mut g) = saved(1) else { return };
    g.put_avatar(50, (15583, 6143, 48));
    let find = |g: &Game, shape: u32| g.world.objects().find(|&id| g.world.get(id).unwrap().shape == shape).unwrap();
    let (skull, socket) = (find(&g, 814), find(&g, 805));
    let it = g.world.get(skull).unwrap();
    g.world.set(&g.data, skull, u8data::map::Item { x: 15647, y: 6143, z: 48, ..it });
    let things = |g: &Game, (cx, cy): (i32, i32)| -> Vec<(u32, u32, i32, i32, i32)> {
        let mut v: Vec<_> = g
            .world
            .objects()
            .filter_map(|id| g.world.get(id).filter(|_| !g.world.is_void(id)))
            .filter(|it| (it.x & !511, it.y & !511) == (cx, cy) && it.shape != 73)
            .map(|it| (it.shape, it.frame, it.x, it.y, it.z))
            .collect();
        v.sort();
        v
    };
    // The pads do nothing yet.
    let pad = |g: &mut Game| {
        g.put_avatar(50, (16063, 6079, 0));
        for _ in 0..60 {
            g.update(1.0 / 30.0, &Input::default());
            answer(g);
        }
        let a = g.world.get(AVATAR).unwrap();
        (a.x, a.y)
    };
    let mut h = saved(1).unwrap();
    h.put_avatar(50, (0, 0, 0));
    assert_eq!(pad(&mut h), (16063, 6079), "no pads before the quake");
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input::default());
    }
    assert!(things(&g, (15872, 6144)).contains(&(233, 3, 16031, 6303, 48)), "before: the old room");
    g.trigger(skull, event::USE);
    let (mut strongest, mut sounds) = (0, vec![]);
    for _ in 0..300 {
        g.update(1.0 / 30.0, &Input::default());
        for e in g.take_events() {
            match e {
                UiEvent::Target { pid } => g.vm().unwrap().finish(pid, socket as u32),
                UiEvent::Sfx { sfx, .. } => sounds.push(sfx),
                UiEvent::Bark { pid, .. } => g.vm().unwrap().finish(pid, 0),
                _ => {}
            }
        }
        strongest = strongest.max(g.vm().unwrap().quake);
    }
    let s = g.world.get(skull).unwrap();
    assert_eq!(((s.x, s.y, s.z), s.quality), ((15519, 6135, 64), 1), "in its socket, spent");
    assert!(strongest == 5 && g.vm().unwrap().quake == 0 && g.shake.at == (0, 0));
    assert!(sounds.contains(&48) && sounds.contains(&49), "{sounds:?}");
    assert_eq!(g.vm().unwrap().global_bits(POST_EARTHQUAKE, 1), 1);
    let a = g.world.get(AVATAR).unwrap();
    assert_eq!((a.x, a.y, a.z), (15583, 6143, 48), "back where it stood");
    // The swapped rooms as DOS's save has them: the after pattern, and of what a glob egg holds
    // there only the egg (the original expands them only round the Avatar).
    let room = things(&g, (15872, 6144));
    assert!(room.contains(&(246, 7, 15903, 6303, 0)) && !room.contains(&(233, 3, 16031, 6303, 48)), "{room:?}");
    let other = things(&g, (13824, 3584));
    assert!(other.contains(&(352, 6, 14335, 3839, 48)) && !other.contains(&(352, 6, 14079, 3839, 40)), "{other:?}");
    assert_eq!(pad(&mut g), (21503, 11167), "the pad carries the Avatar");
}

/// Summon Daemon, then Banish Daemon on it (DAEMSPEL): the Avatar is let go after (its inline
/// part clears the stasis through `this`, a pointer into the spell's own stack, read once the
/// spell has ended: the copy's own).
#[test]
#[ignore]
fn banishing_a_summoned_daemon_lets_the_avatar_go() {
    let Some(mut g) = game(40) else { return };
    let (summon, banish) = (sorcery(&mut g, 9, 0x0a), sorcery(&mut g, 9, 0x0b));
    let play = |g: &mut Game, target: Option<u16>, secs: f32| {
        for _ in 0..(secs * 30.0) as usize {
            g.update(1.0 / 30.0, &Input::default());
            g.stats.get_mut(AVATAR).unwrap().hp = 60;
            for e in g.take_events() {
                let vm = g.vm().unwrap();
                match e {
                    UiEvent::Bark { pid, .. } => vm.finish(pid, 0),
                    UiEvent::Ask { pid, options, .. } => vm.answer(pid, &options, 0),
                    UiEvent::Target { pid } => vm.finish(pid, target.unwrap_or(AVATAR) as u32),
                    _ => {}
                }
            }
        }
    };
    let daemons =
        |g: &Game| -> Vec<u16> { (2..256).filter(|&i| g.world.get(i).is_some_and(|x| x.shape == 96)).collect() };
    let before = daemons(&g);
    g.trigger(summon, event::USE);
    play(&mut g, None, 20.0);
    let daemon = *daemons(&g).iter().find(|d| !before.contains(d)).expect("a daemon summoned");
    g.trigger(banish, event::USE);
    play(&mut g, Some(daemon), 30.0);
    assert!(g.world.get(daemon).is_none(), "banished");
    assert!(!g.in_stasis(), "the Avatar let go");
    let at = g.world.get(AVATAR).map(|a| (a.x, a.y));
    for _ in 0..30 {
        g.update(1.0 / 30.0, &Input { dir: Some(2), ..Default::default() });
    }
    assert_ne!(g.world.get(AVATAR).map(|a| (a.x, a.y)), at, "and walks");
}
