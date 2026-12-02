//! Bloon tiers and moving bloons along a map's route.
//!
//! Tier data comes from the "Bloons" tab of the BTD1 Reference sheet.
//! Each tier pops into exactly one bloon of the tier below it, so a bloon's
//! layer count (RBE) is its position in the chain: Red = 1 ... White = 9.

use crate::map::{GridPos, Map};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BloonTier {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Indigo,
    Violet,
    Black,
    White,
}

impl BloonTier {
    pub const ALL: [BloonTier; 9] = [
        BloonTier::Red,
        BloonTier::Orange,
        BloonTier::Yellow,
        BloonTier::Green,
        BloonTier::Blue,
        BloonTier::Indigo,
        BloonTier::Violet,
        BloonTier::Black,
        BloonTier::White,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BloonTier::Red => "Red",
            BloonTier::Orange => "Orange",
            BloonTier::Yellow => "Yellow",
            BloonTier::Green => "Green",
            BloonTier::Blue => "Blue",
            BloonTier::Indigo => "Indigo",
            BloonTier::Violet => "Violet",
            BloonTier::Black => "Black",
            BloonTier::White => "White",
        }
    }

    /// What this bloon turns into when popped. `None` means it's gone.
    pub fn child(self) -> Option<BloonTier> {
        use BloonTier::*;
        match self {
            Red => None,
            Orange => Some(Red),
            Yellow => Some(Orange),
            Green => Some(Yellow),
            Blue => Some(Green),
            Indigo => Some(Blue),
            Violet => Some(Indigo),
            Black => Some(Violet),
            White => Some(Black),
        }
    }

    /// The tier that pops into this one (what a Regrow bloon grows back to).
    pub fn parent(self) -> Option<BloonTier> {
        BloonTier::ALL.into_iter().find(|t| t.child() == Some(self))
    }

    /// Total layers: hits needed to fully pop it, money earned, and lives
    /// lost if it escapes.
    pub fn layers(self) -> u32 {
        1 + self.child().map_or(0, BloonTier::layers)
    }

    /// Black bloons shrug off Bomb Cat blasts (BTD1 rule).
    pub fn immune_to_bombs(self) -> bool {
        self == BloonTier::Black
    }

    /// White bloons can't be frozen by the Ice Cat's sneeze.
    pub fn immune_to_freeze(self) -> bool {
        self == BloonTier::White
    }

    /// Speed in grid cells per second, from the Bloons tab of the design
    /// sheet. A longer map takes longer to cross.
    pub fn speed(self) -> f32 {
        use BloonTier::*;
        match self {
            Red => 3.92,
            Orange => 4.45,
            Yellow => 5.16,
            Green => 6.13,
            Blue => 7.54,
            Indigo => 9.80,
            Violet => 14.00,
            Black => 6.13,
            White => 6.13,
        }
    }
}

/// Seconds a Regrow bloon must go unpopped to grow back one layer (BTD6).
pub const REGROW_S: f32 = 3.0;

/// A bloon on the track.
#[derive(Debug, Clone, PartialEq)]
pub struct Bloon {
    pub id: u32,
    pub tier: BloonTier,
    /// Distance travelled along the route, in cells. 0 = entrance.
    pub distance: f32,
    /// Seconds of freeze left. Frozen bloons don't move.
    pub frozen: f32,
    /// Regrow bloons (heart-shaped) grow back popped layers, up to this tier.
    pub regrow_to: Option<BloonTier>,
    /// Seconds since this Regrow bloon was last popped or grew.
    pub regrow_t: f32,
    /// Lowest tier this bloon has been. Layers above it grew back, so
    /// popping them again pays nothing.
    pub lowest: BloonTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    OnTrack,
    Escaped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popped {
    /// Bloon became its child tier; the same bloon keeps moving.
    BecameChild,
    /// Last layer gone.
    Destroyed,
}

impl Bloon {
    pub fn new(id: u32, tier: BloonTier) -> Self {
        Self { id, tier, distance: 0.0, frozen: 0.0, regrow_to: None, regrow_t: 0.0, lowest: tier }
    }

    pub fn new_regrow(id: u32, tier: BloonTier) -> Self {
        Self { regrow_to: Some(tier), ..Self::new(id, tier) }
    }

    pub fn is_regrow(&self) -> bool {
        self.regrow_to.is_some()
    }

    /// Regrow bloons grow back one layer every REGROW_S seconds without
    /// being popped, up to the tier they started as. Not while frozen.
    /// Returns true if it grew this step.
    pub fn regrow(&mut self, dt: f32) -> bool {
        let Some(max) = self.regrow_to else { return false };
        if self.tier >= max || self.frozen > 0.0 {
            self.regrow_t = 0.0;
            return false;
        }
        self.regrow_t += dt;
        if self.regrow_t < REGROW_S {
            return false;
        }
        self.regrow_t = 0.0;
        if let Some(p) = self.tier.parent() {
            self.tier = p;
        }
        true
    }

    /// Whether popping the current layer earns money: only layers that
    /// haven't grown back.
    pub fn pop_pays(&self) -> bool {
        self.tier <= self.lowest
    }

    pub fn advance(&mut self, dt: f32, map: &Map) -> Moved {
        self.distance += self.tier.speed() * dt;
        if self.distance >= map.route_length() {
            Moved::Escaped
        } else {
            Moved::OnTrack
        }
    }

    /// Pop one layer. Returns what happened; the caller awards $1 per pop.
    pub fn pop(&mut self) -> Popped {
        self.regrow_t = 0.0;
        match self.tier.child() {
            Some(child) => {
                self.tier = child;
                self.lowest = self.lowest.min(child);
                Popped::BecameChild
            }
            None => Popped::Destroyed,
        }
    }

    /// Position in cell units (cell centres are at x + 0.5, y + 0.5).
    pub fn position(&self, map: &Map) -> (f32, f32) {
        map.point_at(self.distance)
    }
}

impl Map {
    /// Length of the route in cells: distance from the entrance cell's centre
    /// to the exit cell's centre, plus half a cell each end so bloons enter
    /// and leave at the map edge.
    pub fn route_length(&self) -> f32 {
        self.route.len() as f32
    }

    /// Point along the route `d` cells from the entrance edge.
    pub fn point_at(&self, d: f32) -> (f32, f32) {
        let centre = |p: GridPos| (p.x as f32 + 0.5, p.y as f32 + 0.5);
        let n = self.route.len();
        if n == 1 {
            return centre(self.route[0]);
        }
        // Shift so that d = 0.5 lands on the first cell's centre.
        let t = (d - 0.5).clamp(0.0, (n - 1) as f32);
        let i = (t.floor() as usize).min(n - 2);
        let f = t - i as f32;
        let (ax, ay) = centre(self.route[i]);
        let (bx, by) = centre(self.route[i + 1]);
        (ax + (bx - ax) * f, ay + (by - ay) * f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::TRACK_1;

    #[test]
    fn layers_follow_the_chain() {
        let expected = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        for (tier, want) in BloonTier::ALL.iter().zip(expected) {
            assert_eq!(tier.layers(), want, "{}", tier.name());
        }
    }

    #[test]
    fn popping_white_takes_nine_hits() {
        let mut b = Bloon::new(0, BloonTier::White);
        let mut hits = 1;
        while b.pop() == Popped::BecameChild {
            hits += 1;
        }
        assert_eq!(hits, 9);
    }

    #[test]
    fn red_crosses_in_25_seconds() {
        let map = Map::from_ascii(TRACK_1).unwrap();
        let mut b = Bloon::new(0, BloonTier::Red);
        let dt = 1.0 / 60.0;
        let mut ticks = 0;
        while b.advance(dt, &map) == Moved::OnTrack {
            ticks += 1;
        }
        let secs = (ticks + 1) as f32 * dt;
        assert!((secs - 25.0).abs() < 0.05, "took {secs}s");
    }

    #[test]
    fn position_follows_route() {
        let map = Map::from_ascii(TRACK_1).unwrap();
        assert_eq!(map.point_at(0.5), (0.5, 9.5)); // entrance centre
        let end = map.route_length() - 0.5;
        assert_eq!(map.point_at(end), (14.5, 0.5)); // exit centre
    }

    #[test]
    fn regrow_grows_back_and_pays_once() {
        use BloonTier::*;
        let mut b = Bloon::new_regrow(1, Green);
        // Pop Green -> Yellow: paid.
        assert!(b.pop_pays());
        b.pop();
        assert_eq!(b.tier, Yellow);
        // Not long enough yet.
        assert!(!b.regrow(REGROW_S - 0.1));
        // A pop resets the timer.
        assert!(b.pop_pays());
        b.pop();
        assert_eq!(b.tier, Orange);
        assert!(!b.regrow(REGROW_S - 0.1));
        assert!(b.regrow(0.2));
        assert_eq!(b.tier, Yellow);
        // That Yellow layer grew back: popping it again pays nothing.
        assert!(!b.pop_pays());
        b.pop();
        assert!(b.pop_pays()); // Orange has never been popped, so it pays
    }

    #[test]
    fn regrow_stops_at_start_tier_and_while_frozen() {
        use BloonTier::*;
        let mut b = Bloon::new_regrow(1, Yellow);
        b.pop();
        b.frozen = 1.0;
        assert!(!b.regrow(10.0));
        b.frozen = 0.0;
        assert!(b.regrow(REGROW_S));
        assert_eq!(b.tier, Yellow);
        assert!(!b.regrow(10.0)); // already back to Yellow
        assert_eq!(BloonTier::Red.parent(), Some(Orange));
        assert_eq!(BloonTier::White.parent(), None);
    }
}
