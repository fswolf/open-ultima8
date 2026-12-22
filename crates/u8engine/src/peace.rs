//! Grant Peace (ERTHSPEL's castGrantPeace; GRANTPEA.C). The Avatar raises its hands, casts, and
//! lowers them while the player picks someone (the game waits meanwhile). Someone undead lays
//! every undead of its kind within 768 (a square round the Avatar) to rest, each struck with its
//! own hit points and thrown back; by Khumash-Gor's throne his ghosts are thrown harder, the
//! throne changes and flares. Anyone else dies one time in ten. A blow brings lightning and
//! thunder.
use crate::combat::dmg;
use crate::game::Game;
use crate::geom::DIRS;
use crate::usecode::{Pid, UiEvent};
use crate::world::{ObjId, AVATAR};
use u8data::anim::action;

/// Its process type, which scripts can count.
const PROCESS: u16 = 0x21D;
const UNDEAD_RANGE: i32 = 768;
/// Khumash-Gor's throne, near enough to matter; his ghosts; the throne's flare (shape, frames).
const THRONE: (u32, i32) = (289, 2048);
const GHOST: u32 = 411;
const FLARE: (u32, (u32, u32)) = (480, (0, 9));
const THUNDER: [u16; 3] = [91, 94, 96];

#[derive(Clone, Copy, Debug)]
pub(crate) struct GrantPeace {
    pid: Pid,
    /// 0 raising hands, 1 casting, 2 waiting for the player's pick.
    stage: u8,
    wait: u32,
}

impl Game {
    pub(crate) fn cast_grant_peace(&mut self) {
        let Some(vm) = self.vm() else { return };
        let pid = vm.spawn_external(AVATAR, PROCESS);
        let wait = self.cast_anim(action::CAST1);
        self.peace = Some(GrantPeace { pid, stage: 0, wait });
    }

    /// Waiting for the player's pick (the original stops the game meanwhile: GRANTPEA.C picks
    /// with a modal target pointer).
    pub fn picking_peace(&self) -> bool {
        self.peace.is_some_and(|p| p.stage == 2)
    }

    /// Play a casting move facing the way the Avatar faces; its length in ticks.
    fn cast_anim(&mut self, act: usize) -> u32 {
        let dir = self.world.get(AVATAR).and_then(|it| crate::avatar::facing(&self.data, &it)).unwrap_or(0);
        self.world.play(&self.data, AVATAR, act, dir).unwrap_or(1)
    }

    /// One tick of a Grant Peace being cast.
    pub(crate) fn grant_peace(&mut self) {
        let Some(mut p) = self.peace.take() else { return };
        if !self.vm().is_some_and(|vm| vm.alive(p.pid)) {
            return; // (a new map ends every process)
        }
        if p.wait > 0 {
            p.wait -= 1;
        } else if p.stage == 0 {
            (p.stage, p.wait) = (1, self.cast_anim(action::CAST3));
        } else if p.stage == 1 {
            self.cast_anim(action::CAST2);
            let target = self.call_intrinsic(0x00, &[]) as Pid; // TargetGump::target
            self.vm().unwrap().wait_on(p.pid, target);
            p.stage = 2;
        } else if let Some(picked) = self.vm().unwrap().woken(p.pid) {
            self.grant_peace_on(picked as ObjId);
            self.vm().unwrap().finish(p.pid, 0);
            return;
        }
        self.peace = Some(p);
    }

    fn grant_peace_on(&mut self, target: ObjId) {
        let Some(t) = self.stats.get(target).filter(|_| target != AVATAR && self.is_person(target)) else { return };
        let (Some(av), Some(shape)) = (self.world.get(AVATAR), self.world.get(target).map(|it| it.shape)) else {
            return;
        };
        let kind = dmg::MAGIC | dmg::PIERCE | dmg::FIRE;
        let mut hit = false;
        if self.defence_type(target) & dmg::UNDEAD != 0 {
            // (Things on the map whose origin is in the square `r` round the Avatar's.)
            let near = |g: &Game, r: i32| -> Vec<ObjId> {
                let w = &g.world;
                let inside = |id| w.container(id).is_none() && !w.is_void(id);
                let at = |id| w.get(id).filter(|it| (it.x - av.x).abs() <= r && (it.y - av.y).abs() <= r);
                w.objects().filter(|&id| inside(id) && at(id).is_some()).collect()
            };
            let throne =
                near(self, THRONE.1).into_iter().find(|&i| self.world.get(i).is_some_and(|it| it.shape == THRONE.0));
            for id in near(self, UNDEAD_RANGE) {
                let same = self.is_person(id) && self.world.get(id).is_some_and(|it| it.shape == shape);
                if id == AVATAR || !same || self.stats.get(id).is_none_or(|s| s.dead) {
                    continue;
                }
                // Struck with its own hit points, from the Avatar's side; thrown away from him.
                let (dir, hp) = (self.dir_to(AVATAR, id), self.stats.get(id).map_or(0, |s| s.hp as i32));
                self.receive_hit(id, AVATAR, self.dir_to(id, AVATAR), hp, kind);
                hit = true;
                let (dx, dy) = DIRS[dir];
                let mut roll = |lo: u32, hi: u32| (lo + self.world.roll(hi - lo + 1)) as i32;
                let throne = throne.filter(|_| shape == GHOST);
                let v = match throne {
                    Some(_) => (dx * roll(5, 25), dy * roll(5, 25), roll(10, 25)),
                    None => (dx * roll(5, 10), dy * roll(5, 10), roll(5, 10)),
                };
                if let Some((th, mut it)) = throne.and_then(|th| Some((th, self.world.get(th)?))) {
                    it.frame = 1;
                    self.world.set(&self.data, th, it);
                    self.start_sprite(0, FLARE.0, FLARE.1, 1, 1, (it.x + 14, it.y + 14, it.z + 8));
                }
                self.hurl(id, v, 2, None);
            }
        } else if !(t.dead || t.immortal || t.invincible) && self.world.roll(10) == 0 {
            self.receive_hit(target, AVATAR, self.dir_to(target, AVATAR), t.hp as i32, kind);
            hit = true;
        }
        if hit {
            self.call_intrinsic(0xE1, &[]); // lightningBolt
            let sfx = THUNDER[self.world.roll(3) as usize];
            if let Some(vm) = self.vm() {
                vm.events.push_back(UiEvent::Sfx { sfx, item: AVATAR, looping: false, bg: false });
            }
        }
    }
}
