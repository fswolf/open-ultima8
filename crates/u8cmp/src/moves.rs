//! `moves`: the Avatar's moves frame by frame for a held facing, from a spot, to lay beside
//! the original's (a DOS recording, or where DOS ends).
use crate::{arg, open};
use std::path::Path;
use u8engine::{avatar::Input, world::AVATAR, Game};

/// at=x,y,z,map dir=D [run|careful] [first=1|0] [ticks=N]: each frame (tick, action, facing,
/// place), then where he ends once he's stood still for a second.
pub fn moves(root: &Path, slot: Option<u32>, args: &[String]) {
    let mut g = open(root, slot);
    let n = |s: &str| s.split(',').map(|v| v.parse::<i32>().unwrap()).collect::<Vec<_>>();
    let at = n(arg(args, "at").expect("at=x,y,z,map"));
    let dir: usize = arg(args, "dir").expect("dir=0..7").parse().unwrap();
    g.put_avatar(at.get(3).map_or(g.map(), |&m| m as u16), (at[0], at[1], at[2]));
    if let Some(a) = g.avatar.as_mut() {
        a.dir = dir;
        a.set_first_step(arg(args, "first") != Some("0"));
    }
    let has = |k: &str| args.iter().any(|a| a == k);
    let input = Input { dir: Some(dir), run: has("run"), careful: has("careful"), ..Input::default() };
    let ticks: u32 = arg(args, "ticks").map_or(900, |v| v.parse().unwrap());
    let (mut last, mut still) = (None, 0);
    for t in 0..ticks {
        g.update(1.0 / 30.0, &input);
        let a = g.avatar.as_ref().unwrap();
        let now = (a.action(), a.dir, place(&g));
        if last != Some(now) {
            println!("[t{t}] action {} facing {} at {:?}", now.0, now.1, now.2);
            still = 0;
        }
        still += 1;
        last = Some(now);
        if still >= 30 && !a.busy() {
            break;
        }
    }
    println!("ends {:?}", place(&g));
}

fn place(g: &Game) -> (i32, i32, i32) {
    g.world.get(AVATAR).map_or((0, 0, 0), |a| (a.x, a.y, a.z))
}
