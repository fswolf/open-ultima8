//! Enhanced lighting's pools.
use u8data::map::Item;
use u8engine::world::World;
use u8render::{project, Canvas, DrawOpts, Painter, SpriteCache};

/// The lights drawn round (x, y, z) on `world`.
fn lights(gd: &u8data::GameData, world: &mut World, (x, y, z): (i32, i32, i32)) -> Vec<u8render::Light> {
    let (sx, sy) = project(x, y, z);
    let (w, h) = (320u32, 240u32);
    let mut cache = SpriteCache::new(1, Box::new(u8render::upscale::Smooth::None.up()));
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let mut p = Painter::new();
    let o = DrawOpts { lights: true, ..Default::default() };
    p.draw(gd, world, &mut cache, (sx - 160, sy - 120), &mut Canvas::new(&mut buf, w, h), o);
    p.lights
}

/// A street lamp on map 39 at night lights the same with the Avatar, a guard and a barrel by it
/// as with nobody there: who stands by a light changes nothing of its pool.
#[test]
#[ignore] // needs U8 data
fn people_and_things_by_a_lamp_leave_its_pool_alone() {
    let Ok(dir) = std::env::var("U8_DATA") else { return };
    let gd = u8data::GameData::load_fixed(std::path::Path::new(&dir)).unwrap();
    let mut world = World::build(&gd, 39);
    let lamp = (19359, 13855, 48);
    let before = lights(&gd, &mut world, lamp);
    assert!(before.iter().any(|l| l.r > 100.0), "the lamp's light");
    for (shape, dx, dy) in [(1, -40, 0), (574, 0, -40), (115, -40, -40)] {
        world.add(&gd, Item { shape, x: lamp.0 + dx, y: lamp.1 + dy, z: lamp.2, ..Default::default() }, true);
    }
    assert_eq!(lights(&gd, &mut world, lamp), before);
}
