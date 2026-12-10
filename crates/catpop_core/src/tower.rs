//! Cat towers: stats, placement on the grid, and targeting.
//!
//! Stats live in `data/towers.csv` (synced from the design sheet) and are
//! compiled in, so the game never ships without them.

use crate::bloon::Bloon;
use crate::map::{GridPos, Map};

const TOWERS_CSV: &str = include_str!("../../../data/towers.csv");

/// Every cat covers a square of this many cells per side.
pub const FOOTPRINT: i32 = 2;

/// Fraction of total spent returned when selling.
pub const SELL_RATE: f32 = 1.0; // Easy mode: selling gives back everything you spent

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatKind {
    Dart,
    Tack,
    Ice,
    Bomb,
    Super,
    /// The Sniper Cookie: a cookie with a sniper rifle. Hits the first
    /// bloon anywhere on the map instantly, popping several layers.
    Sniper,
    /// Support cat (like BTD5's Monkey Village): no attack; boosts the cats
    /// inside its circle.
    Yarn,
    /// Cracks a whip through a line of bloons (like BTD5's Monkey
    /// Apprentice); upgrades add lightning.
    Whip,
}

impl CatKind {
    pub const ALL: [CatKind; 8] = [
        CatKind::Dart,
        CatKind::Tack,
        CatKind::Ice,
        CatKind::Bomb,
        CatKind::Super,
        CatKind::Sniper,
        CatKind::Yarn,
        CatKind::Whip,
    ];
    /// The cats on sale. The Yarn Ball Cat and Whip Cat were taken out of
    /// the game (10 Dec 2026); their rules are kept so they can come back.
    pub const SHOP: [CatKind; 6] = [CatKind::Dart, CatKind::Tack, CatKind::Ice, CatKind::Bomb, CatKind::Super, CatKind::Sniper];

    fn from_name(s: &str) -> Option<Self> {
        Some(match s {
            "Dart" => CatKind::Dart,
            "Tack" => CatKind::Tack,
            "Ice" => CatKind::Ice,
            "Bomb" => CatKind::Bomb,
            "Super" => CatKind::Super,
            "Sniper" => CatKind::Sniper,
            "Yarn" => CatKind::Yarn,
            "Whip" => CatKind::Whip,
            _ => return None,
        })
    }

    pub fn stats(self) -> CatStats {
        // Parsed once; the game asks for stats every frame.
        static STATS: std::sync::OnceLock<Vec<CatStats>> = std::sync::OnceLock::new();
        *STATS
            .get_or_init(all_stats)
            .iter()
            .find(|s| s.kind == self)
            .expect("every cat kind has a row in data/towers.csv")
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CatStats {
    pub kind: CatKind,
    pub cost: u32,
    pub upgradable: bool,
    pub range_cells: f32,
    pub attack_interval_s: f32,
    /// Only the Ice Cat freezes.
    pub freeze_s: Option<f32>,
    /// Only the Bomb Cat's bombs have a blast.
    pub blast_radius_cells: Option<f32>,
    /// Layers popped per hit (only the Sniper Cookie has more than 1).
    pub damage: u32,
    /// Bloons popped per attack before upgrades (blank = 1).
    pub pierce: u32,
}

impl CatStats {
    pub fn sell_value(&self) -> u32 {
        (self.cost as f32 * SELL_RATE).round() as u32
    }
}

/// Parse the embedded CSV. Panics on a malformed file, which the tests catch.
pub fn all_stats() -> Vec<CatStats> {
    TOWERS_CSV
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("tower,"))
        .map(|line| {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            let num = |i: usize| -> f32 {
                f[i].parse().unwrap_or_else(|_| panic!("bad number in towers.csv: {line}"))
            };
            CatStats {
                kind: CatKind::from_name(f[0])
                    .unwrap_or_else(|| panic!("unknown cat in towers.csv: {}", f[0])),
                cost: num(1) as u32,
                upgradable: f[2] == "true",
                range_cells: num(3),
                attack_interval_s: num(4),
                freeze_s: f.get(5).filter(|s| !s.is_empty()).map(|_| num(5)),
                blast_radius_cells: f.get(6).filter(|s| !s.is_empty()).map(|_| num(6)),
                damage: f.get(7).filter(|s| !s.is_empty()).map_or(1, |_| num(7) as u32),
                pierce: f.get(8).filter(|s| !s.is_empty()).map_or(1, |_| num(8) as u32),
            }
        })
        .collect()
}

/// Which attacks can pop a frozen bloon: Bomb Cat blasts, and the Dart and
/// Tack Cats' darts and spikes (changed 10 Dec 2026 so the Ice Cat helps the
/// cats around it instead of shielding bloons from them). Stars still
/// bounce off the ice, and the Sniper Cookie needs Choc-Chip Rounds.
pub fn can_pop_frozen(kind: CatKind) -> bool {
    matches!(kind, CatKind::Bomb | CatKind::Dart | CatKind::Tack)
}

/// Can this cat's attack affect this bloon right now?
///
/// - Frozen bloons: Bomb, Dart and Tack Cats pop them; others bounce off.
/// - Black bloons: immune to Bomb Cat blasts.
/// - White bloons: immune to the Ice Cat's freeze.
///
/// Note: a frozen Black bloon can't be popped by anything until it thaws.
pub fn can_hit(kind: CatKind, tier: crate::bloon::BloonTier, frozen: bool) -> bool {
    match kind {
        CatKind::Ice => !tier.immune_to_freeze(),
        CatKind::Bomb => !tier.immune_to_bombs(),
        _ => !frozen || can_pop_frozen(kind),
    }
}

/// A placed cat. `at` is the top-left cell of its 2x2 tile.
#[derive(Debug, Clone, PartialEq)]
pub struct Cat {
    pub kind: CatKind,
    pub at: GridPos,
    pub cooldown: f32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlaceError {
    /// Part of the tile is off the map, on the path, or on scenery.
    NotGrass,
    /// Overlaps a cat that's already there.
    Occupied,
}

impl Cat {
    /// Centre of the 2x2 tile, in cell units (same space as bloon positions).
    pub fn centre(&self) -> (f32, f32) {
        let h = FOOTPRINT as f32 / 2.0;
        (self.at.x as f32 + h, self.at.y as f32 + h)
    }

    pub fn cells(at: GridPos) -> impl Iterator<Item = GridPos> {
        (0..FOOTPRINT).flat_map(move |dy| {
            (0..FOOTPRINT).map(move |dx| GridPos::new(at.x + dx, at.y + dy))
        })
    }

    fn overlaps(&self, at: GridPos) -> bool {
        (self.at.x - at.x).abs() < FOOTPRINT && (self.at.y - at.y).abs() < FOOTPRINT
    }

    /// The bloon furthest along the route that's within range, if any.
    pub fn target<'a>(&self, bloons: &'a [Bloon], map: &Map) -> Option<&'a Bloon> {
        let (cx, cy) = self.centre();
        let r = self.kind.stats().range_cells;
        bloons
            .iter()
            .filter(|b| {
                let (bx, by) = b.position(map);
                (bx - cx).powi(2) + (by - cy).powi(2) <= r * r
            })
            .max_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// Tick the cooldown. Returns true when the cat attacks this tick
    /// (there's a target and the cooldown has run out).
    pub fn ready(&mut self, dt: f32, has_target: bool) -> bool {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if has_target && self.cooldown == 0.0 {
            self.cooldown = self.kind.stats().attack_interval_s;
            true
        } else {
            false
        }
    }
}

/// Check a 2x2 tile can take a new cat.
pub fn can_place(map: &Map, cats: &[Cat], at: GridPos) -> Result<(), PlaceError> {
    if !Cat::cells(at).all(|c| map.is_buildable(c)) {
        return Err(PlaceError::NotGrass);
    }
    if cats.iter().any(|c| c.overlaps(at)) {
        return Err(PlaceError::Occupied);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bloon::BloonTier;
    use crate::maps::TRACK_1;

    #[test]
    fn csv_has_every_cat() {
        let stats = all_stats();
        for kind in CatKind::ALL {
            assert_eq!(stats.iter().filter(|s| s.kind == kind).count(), 1, "{kind:?}");
        }
        assert_eq!(CatKind::Dart.stats().sell_value(), 250);
        assert_eq!(CatKind::Ice.stats().freeze_s, Some(1.25));
        assert_eq!(CatKind::Dart.stats().freeze_s, None);
        assert_eq!(CatKind::Bomb.stats().blast_radius_cells, Some(1.5));
    }

    #[test]
    fn immunities_and_ice_rule() {
        use BloonTier::*;
        assert!(!can_hit(CatKind::Bomb, Black, false));
        assert!(can_hit(CatKind::Bomb, Indigo, true));
        assert!(!can_hit(CatKind::Ice, White, false));
        assert!(can_hit(CatKind::Ice, Black, false));
        assert!(can_hit(CatKind::Dart, Red, true));
        assert!(can_hit(CatKind::Tack, Red, true));
        assert!(!can_hit(CatKind::Super, Red, true));
        assert!(can_hit(CatKind::Dart, Red, false));
        // A frozen Black bloon: darts and spikes still pop it, bombs don't.
        assert!(can_hit(CatKind::Dart, Black, true));
        assert!(!can_hit(CatKind::Bomb, Black, true));
    }

    #[test]
    fn placement_rules() {
        let map = Map::from_ascii(TRACK_1).unwrap();
        let mut cats = vec![];
        assert_eq!(can_place(&map, &cats, GridPos::new(2, 2)), Ok(()));
        cats.push(Cat { kind: CatKind::Dart, at: GridPos::new(2, 2), cooldown: 0.0 });
        // Overlapping by one cell.
        assert_eq!(can_place(&map, &cats, GridPos::new(3, 3)), Err(PlaceError::Occupied));
        // Right next to it is fine.
        assert_eq!(can_place(&map, &cats, GridPos::new(4, 2)), Ok(()));
        // Touching the path (column 8 is path).
        assert_eq!(can_place(&map, &cats, GridPos::new(7, 2)), Err(PlaceError::NotGrass));
        // Hanging off the map edge.
        assert_eq!(can_place(&map, &cats, GridPos::new(31, 0)), Err(PlaceError::NotGrass));
    }

    #[test]
    fn targets_the_bloon_furthest_along() {
        let map = Map::from_ascii(TRACK_1).unwrap();
        let cat = Cat { kind: CatKind::Dart, at: GridPos::new(2, 2), cooldown: 0.0 };
        let mut near = Bloon::new(1, BloonTier::Red);
        near.distance = 10.0;
        let mut ahead = Bloon::new(2, BloonTier::Red);
        ahead.distance = 14.0;
        let mut far_away = Bloon::new(3, BloonTier::Red);
        far_away.distance = 90.0;
        let bloons = vec![near, ahead, far_away];
        assert_eq!(cat.target(&bloons, &map).map(|b| b.id), Some(2));
    }

    #[test]
    fn cooldown_matches_sheet() {
        let mut cat = Cat { kind: CatKind::Dart, at: GridPos::new(2, 2), cooldown: 0.0 };
        let dt = 1.0 / 60.0;
        let mut shots = 0;
        for _ in 0..(60 * 30) {
            if cat.ready(dt, true) {
                shots += 1;
            }
        }
        // 30 seconds at one throw per 0.75s = 40 throws.
        assert!((39..=41).contains(&shots), "{shots}");
    }
}
