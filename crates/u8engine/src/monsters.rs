//! What kinds of creature (and some kinds of people) are like in a fight, by shape: hit points
//! and dexterity for new ones, how hard they hit and with what, their armour and what they're
//! proof against, whose side they're on, whether they fidget in a fight and how rich they die.
//! The original's own records, the same shapes and numbers (MONDATA.C: 13 bytes each, read as
//! NPC.C, ITEM.C, COMBATBR.C and ANIMCALL.C use them). Anyone else (Malchir, Orlok, Beren...) has
//! none: 1 a blow, no armour, no defence, no fidget, nothing to leave.
use crate::combat::dmg;

/// The ghost, and the skull it pulls off and sends after you (ANIMCALL.C).
pub const GHOST: u32 = 411;
pub const SKULL: u32 = 413;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monster {
    pub name: &'static str,
    pub shape: u32,
    pub hp: (u16, u16),
    pub dex: (u8, u8),
    pub damage: (u8, u8),
    pub armour: u8,
    /// Own sides (low nibble) and enemies (high nibble), as NPCDATA's alignment byte.
    pub alignment: u8,
    pub damage_type: u16,
    pub defence: u16,
    /// Gets up again a while after dying (unless burnt).
    pub resurrects: bool,
    /// Changes shape while waiting (changeling).
    pub shifter: bool,
    /// Blows apart into pieces of this shape on dying (seeker: ANIMCALL.C).
    pub bursts_into: Option<u32>,
    /// Now and then fidgets mid-fight (the record's flag 1; COMBATBR.C process, one turn in ten).
    pub fidgets: bool,
}

impl Monster {
    /// How rich it dies (the record's first byte, which is also its least hit points).
    pub fn wealth(&self) -> u32 {
        self.hp.0 as u32
    }
}

/// Damage type bit beyond the weapon table's eight (the ghost's): carried, unused.
const EXTRA: u16 = 0x200;

#[rustfmt::skip]
const MONSTERS: &[Monster] = &[
    Monster { name: "ghoul", shape: 142, hp: (35, 50), dex: (14, 16), damage: (6, 12), armour: 15, alignment: 0x68, damage_type: dmg::NORMAL, defence: dmg::UNDEAD | dmg::SLAYER, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "ghost", shape: 411, hp: (80, 95), dex: (15, 21), damage: (0, 0), armour: 16, alignment: 0x68, damage_type: dmg::NORMAL | EXTRA, defence: dmg::UNDEAD | dmg::MAGIC | dmg::SLAYER, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "skeleton", shape: 119, hp: (35, 45), dex: (15, 20), damage: (7, 13), armour: 17, alignment: 0x68, damage_type: dmg::BLADE, defence: dmg::UNDEAD | dmg::SLAYER, resurrects: true, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "torax", shape: 120, hp: (40, 55), dex: (8, 12), damage: (7, 14), armour: 28, alignment: 0x24, damage_type: dmg::NORMAL, defence: dmg::BLADE | dmg::PIERCE, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "troll", shape: 83, hp: (150, 225), dex: (7, 10), damage: (10, 28), armour: 18, alignment: 0xE8, damage_type: dmg::BLUNT, defence: dmg::PIERCE, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "demon", shape: 96, hp: (80, 100), dex: (14, 21), damage: (12, 18), armour: 19, alignment: 0xA4, damage_type: dmg::NORMAL | dmg::FIRE | dmg::MAGIC, defence: dmg::FIRE | dmg::PIERCE, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "golem", shape: 214, hp: (150, 175), dex: (7, 8), damage: (15, 25), armour: 18, alignment: 0x24, damage_type: dmg::BLUNT, defence: dmg::BLADE | dmg::FIRE | dmg::PIERCE, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "seeker", shape: 509, hp: (75, 100), dex: (17, 25), damage: (12, 16), armour: 14, alignment: 0x68, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: Some(458), fidgets: true },
    Monster { name: "fireskull", shape: 413, hp: (2, 5), dex: (12, 15), damage: (1, 3), armour: 0, alignment: 0xA4, damage_type: dmg::NORMAL | dmg::PIERCE, defence: dmg::UNDEAD, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "changeling", shape: 357, hp: (30, 45), dex: (12, 16), damage: (7, 10), armour: 11, alignment: 0x24, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: true, bursts_into: None, fidgets: true },
    Monster { name: "guard", shape: 574, hp: (35, 65), dex: (15, 25), damage: (8, 15), armour: 25, alignment: 0xE1, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "smallspider", shape: 807, hp: (2, 6), dex: (8, 12), damage: (1, 1), armour: 0, alignment: 0x24, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "smalllizard", shape: 806, hp: (2, 7), dex: (8, 12), damage: (1, 2), armour: 0, alignment: 0x24, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "peasant1", shape: 707, hp: (10, 20), dex: (10, 15), damage: (2, 5), armour: 10, alignment: 0x21, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "kith", shape: 76, hp: (85, 105), dex: (14, 18), damage: (12, 16), armour: 17, alignment: 0x28, damage_type: dmg::BLUNT, defence: dmg::PIERCE, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "unused861", shape: 861, hp: (90, 130), dex: (14, 18), damage: (8, 15), armour: 25, alignment: 0x24, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "invisible", shape: 808, hp: (15, 25), dex: (8, 12), damage: (4, 6), armour: 5, alignment: 0x24, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "smallinsect", shape: 824, hp: (18, 22), dex: (15, 23), damage: (3, 5), armour: 3, alignment: 0x24, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: true },
    Monster { name: "peasant2", shape: 835, hp: (15, 25), dex: (10, 15), damage: (2, 5), armour: 10, alignment: 0x21, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "peasant3", shape: 836, hp: (15, 25), dex: (10, 15), damage: (2, 5), armour: 10, alignment: 0x21, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "child", shape: 708, hp: (7, 14), dex: (10, 15), damage: (1, 1), armour: 5, alignment: 0x21, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "sorcerer", shape: 200, hp: (17, 24), dex: (12, 16), damage: (5, 10), armour: 12, alignment: 0x24, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "theurgist", shape: 269, hp: (17, 24), dex: (12, 16), damage: (5, 10), armour: 12, alignment: 0x24, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "airservant", shape: 377, hp: (40, 60), dex: (15, 22), damage: (6, 12), armour: 5, alignment: 0x24, damage_type: dmg::NORMAL, defence: dmg::MAGIC, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "unused860", shape: 860, hp: (40, 60), dex: (18, 18), damage: (6, 12), armour: 17, alignment: 0x24, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "avatar", shape: 1, hp: (1, 1), dex: (5, 10), damage: (7, 15), armour: 15, alignment: 0x24, damage_type: dmg::NORMAL, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "darion", shape: 401, hp: (1, 1), dex: (5, 10), damage: (6, 10), armour: 13, alignment: 0x21, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "shaana", shape: 144, hp: (1, 1), dex: (5, 10), damage: (9, 15), armour: 10, alignment: 0x21, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
    Monster { name: "tarna", shape: 405, hp: (1, 1), dex: (5, 10), damage: (6, 10), armour: 13, alignment: 0x21, damage_type: dmg::BLADE, defence: 0, resurrects: false, shifter: false, bursts_into: None, fidgets: false },
];

/// The fighting numbers for actors of shape `shape`, if it has any.
pub fn get(shape: u32) -> Option<&'static Monster> {
    MONSTERS.iter().find(|m| m.shape == shape)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ghouls_are_undead() {
        let g = super::get(142).unwrap();
        assert_eq!((g.name, g.hp, g.armour), ("ghoul", (35, 50), 15));
        assert_ne!(g.defence & super::dmg::UNDEAD, 0);
    }

    /// The shapes with a record are the original's, in its order (MONDATA.C), and no others:
    /// Malchir's 187 has none.
    #[test]
    fn the_records_are_the_originals() {
        let dos = [
            142, 411, 119, 120, 83, 96, 214, 509, 413, 357, 574, 807, 806, 707, 76, 861, 808, 824, 835, 836, 708, 200,
            269, 377, 860, 1, 401, 144, 405,
        ];
        assert_eq!(super::MONSTERS.iter().map(|m| m.shape).collect::<Vec<_>>(), dos);
        assert!(super::get(187).is_none());
        let fidgety: Vec<_> = super::MONSTERS.iter().filter(|m| m.fidgets).map(|m| m.shape).collect();
        assert_eq!(fidgety, [142, 411, 119, 120, 83, 96, 214, 509, 357, 807, 806, 76, 808, 824]);
    }
}
