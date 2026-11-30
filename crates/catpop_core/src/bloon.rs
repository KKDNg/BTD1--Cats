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

    /// Seconds to travel the whole route, from the design sheet.
    pub fn crossing_secs(self) -> f32 {
        use BloonTier::*;
        match self {
            Red => 25.0,
            Orange => 22.0,
            Yellow => 19.0,
            Green => 16.0,
            Blue => 13.0,
            Indigo => 10.0,
            Violet => 7.0,
            Black => 16.0,
            White => 16.0,
        }
    }

    /// Speed in grid cells per second on a given map. Speeds are defined by
    /// crossing time, so the same tier crosses any map in the same time.
    pub fn speed_on(self, map: &Map) -> f32 {
        map.route_length() / self.crossing_secs()
    }
}

/// A bloon on the track.
#[derive(Debug, Clone, PartialEq)]
pub struct Bloon {
    pub id: u32,
    pub tier: BloonTier,
    /// Distance travelled along the route, in cells. 0 = entrance.
    pub distance: f32,
    /// Seconds of freeze left. Frozen bloons don't move.
    pub frozen: f32,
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
        Self { id, tier, distance: 0.0, frozen: 0.0 }
    }

    pub fn advance(&mut self, dt: f32, map: &Map) -> Moved {
        self.distance += self.tier.speed_on(map) * dt;
        if self.distance >= map.route_length() {
            Moved::Escaped
        } else {
            Moved::OnTrack
        }
    }

    /// Pop one layer. Returns what happened; the caller awards $1 per pop.
    pub fn pop(&mut self) -> Popped {
        match self.tier.child() {
            Some(child) => {
                self.tier = child;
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
        assert_eq!(map.point_at(0.5), (0.5, 11.5)); // entrance centre
        let end = map.route_length() - 0.5;
        assert_eq!(map.point_at(end), (13.5, 0.5)); // exit centre
    }
}
