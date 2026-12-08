//! Cat upgrades: two paths of three tiers per cat, BTD5 style.
//!
//! Any mix up to 2-2 is allowed; then only one path can go on to tier 3
//! (3-2 or 2-3). Upgrades live in `data/upgrades.csv` (synced from the
//! design sheet). Tier 3 "special" effects are built into the game and
//! looked up with [`Effective::special`].

use crate::tower::{CatKind, CatStats, SELL_RATE};

const UPGRADES_CSV: &str = include_str!("../../../data/upgrades.csv");

/// Base values for stats that aren't on the Towers tab.
pub const BASE_PIERCE: u32 = 1;
/// Highest tier on a path.
pub const MAX_TIER: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Pierce,
    Range,
    AttackInterval,
    Freeze,
    BlastRadius,
    Damage,
    /// Layers the Ice Cat's sneeze pops off what it freezes.
    FreezeDamage,
    /// A tier 3 effect built into the game (see `Special`).
    Special,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Set(f32),
    Multiply(f32),
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Upgrade {
    pub kind: CatKind,
    /// 1 = the damage path, 2 = the range / speed path.
    pub path: u8,
    pub tier: u8,
    pub name: String,
    pub cost: u32,
    pub stat: Stat,
    pub change: Change,
    /// Short player-facing description from the sheet.
    pub blurb: String,
}

impl Upgrade {
    pub fn describe(&self) -> String {
        self.blurb.clone()
    }
}

impl Change {
    fn apply(self, v: f32) -> f32 {
        match self {
            Change::Set(x) => x,
            Change::Multiply(x) => v * x,
            Change::None => v,
        }
    }
}

/// All upgrades, parsed once; the game looks them up every frame.
pub fn upgrades() -> &'static [Upgrade] {
    static ALL: std::sync::OnceLock<Vec<Upgrade>> = std::sync::OnceLock::new();
    ALL.get_or_init(all_upgrades)
}

/// The upgrade at this path and tier, if there is one.
pub fn find(kind: CatKind, path: u8, tier: u8) -> Option<&'static Upgrade> {
    upgrades().iter().find(|u| u.kind == kind && u.path == path && u.tier == tier)
}

pub fn all_upgrades() -> Vec<Upgrade> {
    UPGRADES_CSV
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("tower,"))
        .map(|line| {
            let f: Vec<&str> = line.splitn(9, ',').map(str::trim).collect();
            let bad = |what: &str| -> ! { panic!("bad {what} in upgrades.csv: {line}") };
            let kind = match f[0] {
                "Dart" => CatKind::Dart,
                "Tack" => CatKind::Tack,
                "Ice" => CatKind::Ice,
                "Bomb" => CatKind::Bomb,
                "Super" => CatKind::Super,
                "Sniper" => CatKind::Sniper,
                "Yarn" => CatKind::Yarn,
                "Whip" => CatKind::Whip,
                _ => bad("cat"),
            };
            let stat = match f[5] {
                "pierce" => Stat::Pierce,
                "range" => Stat::Range,
                "attack_interval" => Stat::AttackInterval,
                "freeze" => Stat::Freeze,
                "blast_radius" => Stat::BlastRadius,
                "damage" => Stat::Damage,
                "freeze_damage" => Stat::FreezeDamage,
                "special" => Stat::Special,
                _ => bad("stat"),
            };
            let change = match f[6] {
                "set" => Change::Set(f[7].parse().unwrap_or_else(|_| bad("value"))),
                "multiply" => Change::Multiply(f[7].parse().unwrap_or_else(|_| bad("value"))),
                "-" | "" => Change::None,
                _ => bad("change"),
            };
            Upgrade {
                kind,
                path: f[1].parse().unwrap_or_else(|_| bad("path")),
                tier: f[2].parse().unwrap_or_else(|_| bad("tier")),
                name: f[3].to_string(),
                cost: f[4].parse().unwrap_or_else(|_| bad("cost")),
                stat,
                change,
                blurb: f.get(8).unwrap_or(&"").to_string(),
            }
        })
        .collect()
}

/// How far a cat has upgraded each path (0 to 3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bought {
    pub p1: u8,
    pub p2: u8,
}

impl Bought {
    pub fn tier(&self, path: u8) -> u8 {
        match path {
            1 => self.p1,
            2 => self.p2,
            _ => 0,
        }
    }
    pub fn has(&self, path: u8, tier: u8) -> bool {
        self.tier(path) >= tier
    }
    fn set(&mut self, path: u8, tier: u8) {
        match path {
            1 => self.p1 = tier,
            2 => self.p2 = tier,
            _ => {}
        }
    }
    /// Why the next tier on this path can't be bought, if it can't.
    pub fn blocked(&self, path: u8) -> Option<BuyError> {
        let next = self.tier(path) + 1;
        let other = self.tier(3 - path);
        if !(1..=2).contains(&path) {
            Some(BuyError::NoSuchSlot)
        } else if next > MAX_TIER {
            Some(BuyError::AlreadyBought)
        } else if next == MAX_TIER && other == MAX_TIER {
            Some(BuyError::OtherPathChosen)
        } else {
            None
        }
    }
}

/// The tier 3 effects that need code, not just a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    TripleDarts,
    HissyFit,
    ScaredyCat,
    Shatter,
    Permafrost,
    Fireworks,
    RocketPaws,
    Lasers,
    SuperGoose,
    SuperWoodpecker,
    /// Whip Cat: the crack jumps like lightning to more bloons.
    LightningLash,
    ThunderCrack,
    DoubleWhip,
    /// Yarn Ball Cat tier 3s.
    Furocious,
    CatnipParty,
}

/// A cat's stats after its bought upgrades are applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effective {
    pub kind: CatKind,
    pub bought: Bought,
    pub range_cells: f32,
    pub attack_interval_s: f32,
    pub pierce: u32,
    pub freeze_s: Option<f32>,
    pub blast_radius: Option<f32>,
    pub damage: u32,
    pub freeze_damage: u32,
    /// Boosted by a Yarn Ball Cat with Fur-ocious: can pop frozen bloons,
    /// and its bombs pop Black bloons.
    pub fur: bool,
}

impl Effective {
    pub fn special(&self, s: Special) -> bool {
        let (p1, p2, k) = (self.bought.p1, self.bought.p2, self.kind);
        use CatKind::*;
        match s {
            Special::TripleDarts => k == Dart && p2 == 3,
            Special::HissyFit => k == Tack && p1 == 3,
            Special::ScaredyCat => k == Tack && p2 == 3,
            Special::Shatter => k == Ice && p1 == 3,
            Special::Permafrost => k == Ice && p2 == 3,
            Special::Fireworks => k == Bomb && p1 == 3,
            Special::RocketPaws => k == Bomb && p2 == 3,
            Special::Lasers => k == Super && p1 >= 2,
            Special::SuperGoose => k == Super && p1 == 3,
            Special::SuperWoodpecker => k == Super && p2 == 3,
            Special::LightningLash => k == Whip && p1 >= 2,
            Special::ThunderCrack => k == Whip && p1 == 3,
            Special::DoubleWhip => k == Whip && p2 == 3,
            Special::Furocious => k == Yarn && p1 == 3,
            Special::CatnipParty => k == Yarn && p2 == 3,
        }
    }
}

pub fn effective(base: &CatStats, bought: Bought) -> Effective {
    let mut e = Effective {
        kind: base.kind,
        bought,
        range_cells: base.range_cells,
        attack_interval_s: base.attack_interval_s,
        pierce: base.pierce.max(BASE_PIERCE),
        freeze_s: base.freeze_s,
        blast_radius: base.blast_radius_cells,
        damage: base.damage,
        freeze_damage: 0,
        fur: false,
    };
    if !base.upgradable {
        return e;
    }
    // Apply tier by tier, path 1 then path 2.
    for u in upgrades().iter().filter(|u| u.kind == base.kind && bought.has(u.path, u.tier)) {
        match u.stat {
            Stat::Range => e.range_cells = u.change.apply(e.range_cells),
            Stat::AttackInterval => e.attack_interval_s = u.change.apply(e.attack_interval_s),
            Stat::Pierce => e.pierce = u.change.apply(e.pierce as f32).round() as u32,
            Stat::Freeze => e.freeze_s = e.freeze_s.map(|v| u.change.apply(v)),
            Stat::BlastRadius => e.blast_radius = e.blast_radius.map(|v| u.change.apply(v)),
            Stat::Damage => e.damage = u.change.apply(e.damage as f32).round() as u32,
            Stat::FreezeDamage => e.freeze_damage = u.change.apply(e.freeze_damage as f32).round() as u32,
            Stat::Special => {}
        }
    }
    e
}

#[derive(Debug, PartialEq, Eq)]
pub enum BuyError {
    NotUpgradable,
    /// This path is already at tier 3.
    AlreadyBought,
    /// The other path already went to tier 3.
    OtherPathChosen,
    NoSuchSlot,
    NotEnoughMoney { need: u32 },
}

/// Try to buy the next tier on a path. On success, deducts the cost.
pub fn buy(base: &CatStats, bought: &mut Bought, path: u8, money: &mut u32) -> Result<(), BuyError> {
    if !base.upgradable {
        return Err(BuyError::NotUpgradable);
    }
    if let Some(e) = bought.blocked(path) {
        return Err(e);
    }
    let tier = bought.tier(path) + 1;
    let up = find(base.kind, path, tier).ok_or(BuyError::NoSuchSlot)?;
    if *money < up.cost {
        return Err(BuyError::NotEnoughMoney { need: up.cost });
    }
    *money -= up.cost;
    bought.set(path, tier);
    Ok(())
}

/// Sell value: 100% (Easy mode) of the cat's cost plus everything spent on upgrades.
pub fn sell_value(base: &CatStats, bought: Bought) -> u32 {
    let spent: u32 = base.cost
        + upgrades()
            .iter()
            .filter(|u| u.kind == base.kind && bought.has(u.path, u.tier))
            .map(|u| u.cost)
            .sum::<u32>();
    (spent as f32 * SELL_RATE).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cat_has_two_paths_of_three() {
        for kind in CatKind::ALL {
            for path in 1..=2 {
                for tier in 1..=3 {
                    assert!(find(kind, path, tier).is_some(), "{kind:?} path {path} tier {tier}");
                }
            }
        }
    }

    #[test]
    fn two_two_then_only_one_path_to_three() {
        let base = CatKind::Dart.stats();
        let mut b = Bought::default();
        let mut money = 1_000_000;
        for _ in 0..2 {
            buy(&base, &mut b, 1, &mut money).unwrap();
            buy(&base, &mut b, 2, &mut money).unwrap();
        }
        assert_eq!(b, Bought { p1: 2, p2: 2 });
        buy(&base, &mut b, 2, &mut money).unwrap(); // 2-3
        assert_eq!(buy(&base, &mut b, 1, &mut money), Err(BuyError::OtherPathChosen));
        assert_eq!(buy(&base, &mut b, 2, &mut money), Err(BuyError::AlreadyBought));
        // 3-0 is fine too
        let mut c = Bought::default();
        for _ in 0..3 {
            buy(&base, &mut c, 1, &mut money).unwrap();
        }
        assert_eq!(c.p1, 3);
    }

    #[test]
    fn stats_stack_up_a_path() {
        let dart = effective(&CatKind::Dart.stats(), Bought { p1: 3, p2: 1 });
        assert_eq!((dart.pierce, dart.damage), (3, 2));
        assert!((dart.range_cells - 7.0).abs() < 1e-4);
        assert!(effective(&CatKind::Dart.stats(), Bought { p1: 0, p2: 3 }).special(Special::TripleDarts));
        let ice = effective(&CatKind::Ice.stats(), Bought { p1: 2, p2: 0 });
        assert_eq!(ice.freeze_damage, 2);
        let cookie = effective(&CatKind::Sniper.stats(), Bought { p1: 3, p2: 2 });
        assert_eq!(cookie.damage, 18);
    }

    #[test]
    fn buying_and_selling() {
        let base = CatKind::Bomb.stats();
        let mut bought = Bought::default();
        let first = find(CatKind::Bomb, 1, 1).unwrap().cost;
        let mut money = first;
        assert_eq!(buy(&base, &mut bought, 1, &mut money), Ok(()));
        assert_eq!(money, 0);
        let next = find(CatKind::Bomb, 1, 2).unwrap().cost;
        assert_eq!(buy(&base, &mut bought, 1, &mut money), Err(BuyError::NotEnoughMoney { need: next }));
        assert_eq!(sell_value(&base, bought), ((base.cost + first) as f32 * SELL_RATE).round() as u32);
    }
}
