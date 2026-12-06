//! Cat upgrades: two independent slots per cat, bought in any order.
//!
//! Upgrades live in `data/upgrades.csv` (synced from the design sheet).
//! A cat can only buy upgrades if its `upgradable` flag is set on the
//! Towers tab.

use crate::tower::{CatKind, CatStats, SELL_RATE};

const UPGRADES_CSV: &str = include_str!("../../../data/upgrades.csv");

/// Base values for stats that aren't on the Towers tab.
pub const BASE_PIERCE: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Pierce,
    Range,
    AttackInterval,
    Freeze,
    BlastRadius,
    Damage,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Set(f32),
    Multiply(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Upgrade {
    pub kind: CatKind,
    pub slot: u8,
    pub name: String,
    pub cost: u32,
    pub stat: Stat,
    pub change: Change,
}

impl Upgrade {
    /// Short player-facing description, e.g. "+40% range".
    pub fn describe(&self) -> String {
        let what = match self.stat {
            Stat::Pierce => "pierce",
            Stat::Range => "range",
            Stat::AttackInterval => "attack speed",
            Stat::Freeze => "freeze time",
            Stat::BlastRadius => "blast size",
            Stat::Damage => "layers per shot",
        };
        match (self.stat, self.change) {
            (Stat::Pierce, Change::Set(v)) => format!("Pops {} bloons", v as i32),
            (Stat::Damage, Change::Set(v)) => format!("Pops {} layers, even frozen", v as i32),
            (Stat::AttackInterval, Change::Multiply(v)) => {
                format!("+{}% attack speed", ((1.0 / v - 1.0) * 100.0).round() as i32)
            }
            (_, Change::Multiply(v)) => format!("+{}% {what}", ((v - 1.0) * 100.0).round() as i32),
            (_, Change::Set(v)) => format!("{what} {v}"),
        }
    }
}

impl Change {
    fn apply(self, v: f32) -> f32 {
        match self {
            Change::Set(x) => x,
            Change::Multiply(x) => v * x,
        }
    }
}

/// All upgrades, parsed once; the game looks them up every frame.
pub fn upgrades() -> &'static [Upgrade] {
    static ALL: std::sync::OnceLock<Vec<Upgrade>> = std::sync::OnceLock::new();
    ALL.get_or_init(all_upgrades)
}

pub fn all_upgrades() -> Vec<Upgrade> {
    UPGRADES_CSV
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("tower,"))
        .map(|line| {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            let bad = |what: &str| -> ! { panic!("bad {what} in upgrades.csv: {line}") };
            let kind = match f[0] {
                "Dart" => CatKind::Dart,
                "Tack" => CatKind::Tack,
                "Ice" => CatKind::Ice,
                "Bomb" => CatKind::Bomb,
                "Sniper" => CatKind::Sniper,
                "Super" => CatKind::Super,
                _ => bad("cat"),
            };
            let stat = match f[4] {
                "pierce" => Stat::Pierce,
                "range" => Stat::Range,
                "attack_interval" => Stat::AttackInterval,
                "freeze" => Stat::Freeze,
                "blast_radius" => Stat::BlastRadius,
                "damage" => Stat::Damage,
                _ => bad("stat"),
            };
            let value: f32 = f[6].parse().unwrap_or_else(|_| bad("value"));
            let change = match f[5] {
                "set" => Change::Set(value),
                "multiply" => Change::Multiply(value),
                _ => bad("change"),
            };
            Upgrade {
                kind,
                slot: f[1].parse().unwrap_or_else(|_| bad("slot")),
                name: f[2].to_string(),
                cost: f[3].parse().unwrap_or_else(|_| bad("cost")),
                stat,
                change,
            }
        })
        .collect()
}

/// Which upgrade slots a cat has bought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bought {
    pub slot1: bool,
    pub slot2: bool,
}

impl Bought {
    pub fn has(&self, slot: u8) -> bool {
        match slot {
            1 => self.slot1,
            2 => self.slot2,
            _ => false,
        }
    }
    fn set(&mut self, slot: u8) {
        match slot {
            1 => self.slot1 = true,
            2 => self.slot2 = true,
            _ => {}
        }
    }
}

/// A cat's stats after its bought upgrades are applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effective {
    pub range_cells: f32,
    pub attack_interval_s: f32,
    pub pierce: u32,
    pub freeze_s: Option<f32>,
    pub blast_radius: Option<f32>,
    pub damage: u32,
}

pub fn effective(base: &CatStats, bought: Bought) -> Effective {
    let mut e = Effective {
        range_cells: base.range_cells,
        attack_interval_s: base.attack_interval_s,
        pierce: BASE_PIERCE,
        freeze_s: base.freeze_s,
        blast_radius: base.blast_radius_cells,
        damage: base.damage,
    };
    if !base.upgradable {
        return e;
    }
    for u in upgrades().iter().filter(|u| u.kind == base.kind && bought.has(u.slot)) {
        match u.stat {
            Stat::Range => e.range_cells = u.change.apply(e.range_cells),
            Stat::AttackInterval => e.attack_interval_s = u.change.apply(e.attack_interval_s),
            Stat::Pierce => e.pierce = u.change.apply(e.pierce as f32).round() as u32,
            Stat::Freeze => e.freeze_s = e.freeze_s.map(|v| u.change.apply(v)),
            Stat::BlastRadius => e.blast_radius = e.blast_radius.map(|v| u.change.apply(v)),
            Stat::Damage => e.damage = u.change.apply(e.damage as f32).round() as u32,
        }
    }
    e
}

#[derive(Debug, PartialEq, Eq)]
pub enum BuyError {
    NotUpgradable,
    AlreadyBought,
    NoSuchSlot,
    NotEnoughMoney { need: u32 },
}

/// Try to buy an upgrade slot. On success, deducts the cost from `money`.
pub fn buy(base: &CatStats, bought: &mut Bought, slot: u8, money: &mut u32) -> Result<(), BuyError> {
    if !base.upgradable {
        return Err(BuyError::NotUpgradable);
    }
    if bought.has(slot) {
        return Err(BuyError::AlreadyBought);
    }
    let up = upgrades()
        .iter()
        .find(|u| u.kind == base.kind && u.slot == slot)
        .ok_or(BuyError::NoSuchSlot)?;
    if *money < up.cost {
        return Err(BuyError::NotEnoughMoney { need: up.cost });
    }
    *money -= up.cost;
    bought.set(slot);
    Ok(())
}

/// Sell value: 80% of the cat's cost plus everything spent on upgrades.
pub fn sell_value(base: &CatStats, bought: Bought) -> u32 {
    let spent: u32 = base.cost
        + upgrades()
            .iter()
            .filter(|u| u.kind == base.kind && bought.has(u.slot))
            .map(|u| u.cost)
            .sum::<u32>();
    (spent as f32 * SELL_RATE).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Bought = Bought { slot1: true, slot2: true };

    #[test]
    fn every_upgradable_cat_has_its_slots() {
        let ups = all_upgrades();
        for kind in CatKind::ALL {
            if kind.stats().upgradable {
                // the Super Cat has one upgrade (Super Goose), the rest two
                let slots: &[u8] = if kind == CatKind::Super { &[1] } else { &[1, 2] };
                for &slot in slots {
                    assert!(ups.iter().any(|u| u.kind == kind && u.slot == slot), "{kind:?} slot {slot}");
                }
            }
        }
    }

    #[test]
    fn dart_upgrades_apply() {
        let base = CatKind::Dart.stats();
        let e = effective(&base, BOTH);
        assert_eq!(e.pierce, 2);
        assert!((e.range_cells - 7.0).abs() < 1e-4);
        assert_eq!(e.attack_interval_s, base.attack_interval_s);
    }

    #[test]
    fn ice_and_bomb_upgrades_apply() {
        let ice = effective(&CatKind::Ice.stats(), Bought { slot1: true, slot2: false });
        assert!((ice.freeze_s.unwrap() - 2.0).abs() < 1e-4); // 1.25 * 1.6
        let bomb = effective(&CatKind::Bomb.stats(), Bought { slot1: true, slot2: false });
        assert!((bomb.blast_radius.unwrap() - 2.25).abs() < 1e-4); // 1.5 * 1.5
    }

    #[test]
    fn super_cat_is_locked_while_not_upgradable() {
        let base = CatKind::Super.stats();
        let mut money = 100_000;
        let mut bought = Bought::default();
        if !base.upgradable {
            assert_eq!(buy(&base, &mut bought, 1, &mut money), Err(BuyError::NotUpgradable));
            assert_eq!(effective(&base, BOTH).pierce, 1);
        }
    }

    #[test]
    fn buying_and_selling() {
        let base = CatKind::Bomb.stats();
        let mut bought = Bought::default();
        let mut money = 1100;
        assert_eq!(buy(&base, &mut bought, 1, &mut money), Ok(()));
        assert_eq!(money, 100);
        assert_eq!(buy(&base, &mut bought, 1, &mut money), Err(BuyError::AlreadyBought));
        assert_eq!(buy(&base, &mut bought, 2, &mut money), Err(BuyError::NotEnoughMoney { need: 1000 }));
        // (1000 + 1000) * 0.8
        assert_eq!(sell_value(&base, bought), 1600);
    }
}
