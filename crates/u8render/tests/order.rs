//! Draw order checked against the DOS game.
use u8engine::world::World;
use u8render::{project, DrawOpts, Painter};

fn data() -> Option<u8data::GameData> {
    let dir = std::env::var("U8_DATA").ok()?;
    Some(u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap())
}

/// The thing of shape `s`, frame `f` at `at` on the map.
fn find(w: &World, s: u32, f: u32, (x, y, z): (i32, i32, i32)) -> u16 {
    let at = |it: u8data::map::Item| (it.shape, it.frame, it.x, it.y, it.z) == (s, f, x, y, z);
    w.objects().find(|&id| w.get(id).is_some_and(at)).unwrap_or_else(|| panic!("{s} f{f} at {x} {y} {z}"))
}

/// The cut the game makes inside the room over (x, y, z): just under the lowest roof piece
/// above it (as `Game::roof`).
fn cut_over(w: &World, (x, y, z): (i32, i32, i32)) -> Option<i32> {
    let e = w.entries().iter().filter(|e| e.present() && e.traits.roof && e.it.z > z);
    e.filter(|e| (e.x0..=e.it.x).contains(&x) && (e.y0..=e.it.y).contains(&y)).map(|e| e.it.z - 1).min()
}

/// Where things fall in the draw around (x, y, z) on map `m` as it starts (None: not drawn).
fn places(gd: &u8data::GameData, w: &mut World, (x, y, z): (i32, i32, i32), o: DrawOpts) -> Vec<u16> {
    let (sx, sy) = project(x, y, z);
    Painter::new().order(gd, w, [sx - 120, sy - 120, 240, 240], o)
}

/// Map 41: two tapestries (shape 329) side by side on one wall, overlapping; DOS draws the nearer
/// one (larger x: the unicorn, frame 4) over the other. Elsewhere ScummVM's screen-space rule
/// still decides (a wall and its edge, things flat in x). Seen from inside their room (from
/// outside the roof hides them).
#[test]
#[ignore] // needs U8 data
fn pictures_side_by_side_on_a_wall_draw_the_nearer_on_top() {
    let Some(gd) = data() else { return };
    let mut world = World::build(&gd, 41);
    let tapestry = |w: &World, x| {
        w.objects().find(|&id| w.get(id).is_some_and(|it| (it.shape, it.x, it.y) == (329, x, 13855))).unwrap()
    };
    let (far, near) = (tapestry(&world, 18751), tapestry(&world, 18815));
    let (sx, sy) = project(18800, 13855, 70);
    let cut = cut_over(&world, (18780, 13840, world.get(far).unwrap().z));
    assert!(cut.is_some(), "a room with a roof");
    let o = DrawOpts { max_z: cut, ..Default::default() };
    let order = Painter::new().order(&gd, &mut world, [sx - 80, sy - 60, 160, 120], o);
    let at = |id| order.iter().position(|&o| o == id).unwrap();
    assert!(at(far) < at(near), "the unicorn (x 18815) over the other");
}

/// The Avatar flagged unseen (0x10) is still drawn, as the original does it: every pixel his
/// frame covers shows what's behind him through XFORMPAL's first table; elsewhere nothing
/// changes. Anyone else so flagged isn't drawn at all.
#[test]
#[ignore] // needs U8 data
fn the_unseen_avatar_recolours_what_is_behind_him() {
    use u8engine::world::{item_flag::INVISIBLE, AVATAR};
    let Ok(dir) = std::env::var("U8_DATA") else { return };
    let g = u8engine::Game::open(std::path::Path::new(&dir), Some(2), None).unwrap();
    let opts = DrawOpts { max_z: g.roof(), ..Default::default() }; // (under the castle's roof)
    let (gd, mut world) = (g.data, g.world);
    let a = world.get(AVATAR).unwrap();
    let (sx, sy) = project(a.x, a.y, a.z);
    let (w, h) = (120u32, 140u32);
    let draw = |world: &mut u8engine::world::World| {
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut canvas = u8render::Canvas::new(&mut px, w, h);
        let mut cache = u8render::SpriteCache::unscaled();
        Painter::new().draw(&gd, world, &mut cache, (sx - 60, sy - 110), &mut canvas, opts);
        px
    };
    let seen = draw(&mut world);
    world.set(&gd, AVATAR, u8data::map::Item { flags: a.flags | INVISIBLE, ..a });
    let ghost = draw(&mut world);
    world.set_void(AVATAR, true);
    let behind = draw(&mut world);
    let (mut covered, mut changed) = (0, 0);
    for (k, ((g, b), s)) in ghost.chunks(4).zip(behind.chunks(4)).zip(seen.chunks(4)).enumerate() {
        let want = gd.xform.unseen(&gd.palette, [b[0], b[1], b[2]]);
        if s == b {
            // (Not his; or his, in the colour of what's behind.)
            assert!(g == b || g[..3] == want, "pixel {k}: not his, unchanged");
            continue;
        }
        covered += 1;
        assert_eq!(&g[..3], &want, "pixel {k}: what's behind, recoloured");
        changed += (g != b) as u32;
    }
    assert!(covered > 300 && changed > covered / 2, "his shape shows: {changed} of {covered} pixels");
    // Someone else unseen: not drawn.
    let other = (2..256).find(|&n| world.get(n).is_some_and(|it| it.flags & INVISIBLE == 0)).unwrap();
    let o = world.get(other).unwrap();
    world.set(&gd, other, u8data::map::Item { flags: o.flags | INVISIBLE, ..o });
    let (ox, oy) = project(o.x, o.y, o.z);
    let order = Painter::new().order(&gd, &mut world, [ox - 40, oy - 80, 80, 100], opts);
    assert!(!order.contains(&other), "others flagged unseen aren't drawn");
}

/// Map 12: Gorgrond's pentagram (shape 124 frame 4, flagged to go over: TYPEFLAG byte 5 bit
/// 0x40) lies on his floor at the floor's own height; DOS draws it over the floor tiles
/// (DLASM.ASM DL_ItemNode::compare).
#[test]
#[ignore] // needs U8 data
fn gorgronds_pentagram_lies_over_his_floor() {
    let Ok(dir) = std::env::var("U8_DATA") else { return };
    let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
    let mut world = u8engine::world::World::build(&gd, 12);
    let find = |w: &u8engine::world::World, s, x, y| {
        w.objects().find(|&id| w.get(id).is_some_and(|it| (it.shape, it.x, it.y) == (s, x, y))).unwrap()
    };
    let pent = find(&world, 124, 18783, 20543);
    let (sx, sy) = project(18783, 20543, 56);
    let order = Painter::new().order(&gd, &mut world, [sx - 120, sy - 70, 120, 70], DrawOpts::default());
    let at = |id| order.iter().position(|&o| o == id).unwrap();
    // (The floor tiles, 128 square, whose boxes meet the pentagram's, 288 square.)
    let under = |it: u8data::map::Item| {
        it.shape == 349 && it.x > 18783 - 288 && it.x - 128 < 18783 && it.y > 20543 - 288 && it.y - 128 < 20543
    };
    let floors: Vec<_> = order.iter().filter(|&&id| world.get(id).is_some_and(under)).collect();
    assert!(!floors.is_empty());
    assert!(floors.iter().all(|&&f| at(f) < at(pent)), "the pentagram over every floor tile under it");
}

/// Pairs our own rules had the wrong way round, as DOS draws them (each first over second): the
/// original's compare (DLASM.ASM DL_ItemNode::compare) is asked first. Water over a rock's foot,
/// a wall over vines, plants beside rocks; and a rail over a post that ours had right but lost
/// in a loop through other things.
#[test]
#[ignore] // needs U8 data
fn the_originals_compare_comes_first() {
    let Some(gd) = data() else { return };
    type Thing = (u32, u32, (i32, i32, i32));
    let pairs: [(u16, Thing, Thing); 7] = [
        (6, (347, 13, (17535, 29567, 8)), (72, 1, (17535, 29567, 0))),
        (3, (15, 0, (8191, 2047, 96)), (57, 3, (8095, 2079, 104))),
        (6, (466, 0, (17791, 25279, 112)), (66, 0, (17695, 25151, 112))),
        (57, (465, 8, (17631, 13951, 48)), (152, 0, (17631, 13951, 48))),
        (49, (465, 10, (26015, 7263, 48)), (66, 1, (26015, 7295, 48))),
        (28, (465, 9, (8575, 17055, 56)), (66, 3, (8575, 17087, 56))),
        (4, (575, 0, (12410, 27854, 48)), (61, 17, (12420, 27692, 48))),
    ];
    for (m, (s, f, at), (t, g, bt)) in pairs {
        let mut w = World::build(&gd, m);
        let (a, b) = (find(&w, s, f, at), find(&w, t, g, bt));
        let o = places(&gd, &mut w, at, DrawOpts::default());
        let pos = |id| o.iter().position(|&x| x == id).unwrap();
        assert!(pos(a) > pos(b), "map {m}: {s} f{f} over {t} f{g}");
    }
}

/// Off the grid, in the table in the jail cell (map 40): a loose thing with a 64x64x8 box (the
/// journal's shape) 4 units back goes over the table's side and the board behind it (ours had a
/// loop there and hid it); where the journal lies, the rail in front goes over it, as in DOS.
#[test]
#[ignore] // needs U8 data
fn a_thing_set_down_off_the_grid_sorts_as_the_originals() {
    let Some(gd) = data() else { return };
    let mut w = World::build(&gd, 40);
    let (side, board, rail) =
        (find(&w, 268, 1, (3775, 4703, 0)), find(&w, 414, 1, (3839, 4639, 16)), find(&w, 851, 0, (3903, 4735, 0)));
    let book = w.add(&gd, u8data::map::Item { shape: 607, x: 3839, y: 4699, z: 16, ..Default::default() }, true);
    let o = places(&gd, &mut w, (3839, 4699, 16), DrawOpts::default());
    let pos = |o: &Vec<u16>, id| o.iter().position(|&x| x == id).unwrap();
    assert!(pos(&o, book) > pos(&o, side) && pos(&o, book) > pos(&o, board), "over the side and the board");
    let it = w.get(book).unwrap();
    w.set(&gd, book, u8data::map::Item { y: 4703, ..it });
    let o = places(&gd, &mut w, (3839, 4703, 16), DrawOpts::default());
    assert!(pos(&o, rail) > pos(&o, book), "the rail over the journal");
}

/// From outside, what the roof hides isn't drawn at all (OCCLUDE.C, CAMERA.C
/// add_items_to_list): map 12's fire under its roof, map 41's man upstairs (ours drew him on the
/// roof tiles); from inside his room (the cut) he is. Of the things shown and not inside
/// anything, 3,509 on map 41 and 991 on map 12 are hidden from outside.
#[test]
#[ignore] // needs U8 data
fn the_roof_hides_what_is_under_it_from_outside() {
    let Some(gd) = data() else { return };
    let mut w = World::build(&gd, 12);
    let (fire, roof) = (find(&w, 400, 9, (16703, 16063, 40)), find(&w, 412, 23, (16767, 16127, 96)));
    let o = places(&gd, &mut w, (16703, 16063, 96), DrawOpts::default());
    assert!(!o.contains(&fire) && o.contains(&roof), "the fire hidden, the roof drawn");
    let mut w = World::build(&gd, 41);
    let man =
        w.objects().find(|&id| w.get(id).is_some_and(|it| (it.shape, it.x, it.y, it.z) == (404, 20191, 12639, 72)));
    let man = man.expect("the man upstairs");
    assert!(!places(&gd, &mut w, (20191, 12639, 72), DrawOpts::default()).contains(&man), "hidden from outside");
    let o = DrawOpts { max_z: cut_over(&w, (20191 - 16, 12639 - 16, 72)), ..Default::default() };
    assert!(o.max_z.is_some() && places(&gd, &mut w, (20191, 12639, 72), o).contains(&man), "seen inside");
    for (m, hidden) in [(41, 3509), (12, 991)] {
        let mut w = World::build(&gd, m);
        let mut p = Painter::new();
        p.sync(&gd, &mut w, [0, 0, 1, 1]);
        let b = p.bounds();
        let view = [b[0], b[1], b[2] - b[0], b[3] - b[1]];
        let drawn = p.order(&gd, &mut w, view, DrawOpts::default()).len();
        let all = p.order(&gd, &mut w, view, DrawOpts { editor: true, ..Default::default() });
        let shown = |id: &&u16| w.index(**id).is_some_and(|i| w.entry(i).shown() && w.entry(i).parent.is_none());
        assert_eq!(all.iter().filter(shown).count() - drawn, hidden, "map {m}");
    }
}

/// Walking: round a rock with plants at its foot (map 49) and about the castle's rooms and
/// doorways (map 40). Frame to frame no two still things that overlap change order, and the
/// Avatar doesn't flicker in front of and behind the same thing.
#[test]
#[ignore] // needs U8 data
fn walking_keeps_the_order_steady() {
    use std::collections::HashMap;
    use u8engine::{avatar::Input, world::AVATAR};
    let Ok(dir) = std::env::var("U8_DATA") else { return };
    type Walk<'a> = (u16, (i32, i32, i32), &'a [usize]);
    let walks: [Walk; 2] =
        [(49, (26015, 7263, 48), &[2, 3, 4, 5, 6, 7, 0, 1, 2]), (40, (0, 0, 0), &[2, 4, 6, 0, 3, 7])];
    for (m, near, ways) in walks {
        let mut g = u8engine::Game::open(std::path::Path::new(&dir), Some(2), None).unwrap();
        if near != (0, 0, 0) {
            let spot = (2..12)
                .flat_map(|r| {
                    [(1, 0), (0, 1), (-1, 0), (0, -1)].map(|(dx, dy)| (near.0 + dx * 32 * r, near.1 + dy * 32 * r))
                })
                .find(|&(x, y)| g.put_avatar(m, (x, y, near.2)) && g.world.fits(&g.data, AVATAR, (x, y, near.2)));
            assert!(spot.is_some(), "room by the rock");
        }
        let mut p = Painter::new();
        let mut pairs: HashMap<(u16, u16), bool> = HashMap::new();
        let mut avatar: HashMap<u16, Vec<(usize, bool)>> = HashMap::new();
        let mut tick = 0;
        for &d in ways {
            for _ in 0..40 {
                g.update(1.0 / 30.0, &Input { dir: Some(d), ..Default::default() });
                g.take_events();
                tick += 1;
                let (x, y, z) = g.camera().unwrap();
                let (sx, sy) = project(x, y, z);
                let opts = DrawOpts { max_z: g.roof(), ..Default::default() };
                let o = p.order(&g.data, &mut g.world, [sx - 160, sy - 100, 320, 200], opts);
                let still = |id: u16| {
                    g.world.index(id).is_some_and(|i| !g.world.entry(i).traits.actor && !g.world.entry(i).traits.anim)
                };
                let rects: Vec<_> = o.iter().map(|&id| p.rect(&g.world, id).unwrap_or_default()).collect();
                let meets = |a: [i32; 4], b: [i32; 4]| {
                    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
                };
                let me = o.iter().position(|&id| id == AVATAR);
                for i in 0..o.len() {
                    if let Some(k) = me.filter(|&k| k != i && meets(rects[k], rects[i])) {
                        avatar.entry(o[i]).or_default().push((tick, k > i));
                    }
                    for j in i + 1..o.len() {
                        // (Still things whose sprites meet and that the rules order: drawn so,
                        // the same way every frame; a loop through others could break that.)
                        let ordered = |a, b| Painter::draws_before(&g.data, &g.world, a, b);
                        if still(o[i])
                            && still(o[j])
                            && meets(rects[i], rects[j])
                            && ordered(o[i], o[j]) != ordered(o[j], o[i])
                        {
                            assert!(ordered(o[i], o[j]), "map {m}, tick {tick}: {} drawn under {}", o[j], o[i]);
                            let (a, b, over) = if o[i] < o[j] { (o[i], o[j], false) } else { (o[j], o[i], true) };
                            let was = *pairs.entry((a, b)).or_insert(over);
                            assert_eq!(was, over, "map {m}, tick {tick}: {a} and {b} changed order");
                        }
                    }
                }
            }
        }
        for (id, seen) in avatar {
            let flips: Vec<usize> =
                seen.windows(2).filter(|w| w[0].1 != w[1].1 && w[1].0 == w[0].0 + 1).map(|w| w[1].0).collect();
            assert!(flips.windows(2).all(|f| f[1] - f[0] > 6), "map {m}: the Avatar flickers against {id}: {flips:?}");
        }
    }
}
