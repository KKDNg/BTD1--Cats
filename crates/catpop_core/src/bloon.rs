//! Bloon tiers and moving bloons along a map's route.
//!
//! Tier data comes from the "Bloons" tab of the BTD1 Reference sheet.
//! Red to White each pop into one bloon of the tier below. The big bloons
//! split: a Rainbow bursts into one of each colour from Violet down to Red,
//! a Ceramic (10-hit clay shell) cracks into 2 Rainbows, and a Fish Blimp
//! (200 hits) drops 4 Ceramics. The Dino Nugget boss (700 hits) bursts into
//! 4 Fish Blimps in a splat of ketchup.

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
    Rainbow,
    Ceramic,
    FishBlimp,
    /// The boss: a giant T-rex chicken nugget.
    DinoNugget,
}

impl BloonTier {
    pub const ALL: [BloonTier; 13] = [
        BloonTier::Red,
        BloonTier::Orange,
        BloonTier::Yellow,
        BloonTier::Green,
        BloonTier::Blue,
        BloonTier::Indigo,
        BloonTier::Violet,
        BloonTier::Black,
        BloonTier::White,
        BloonTier::Rainbow,
        BloonTier::Ceramic,
        BloonTier::FishBlimp,
        BloonTier::DinoNugget,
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
            BloonTier::Rainbow => "Rainbow",
            BloonTier::Ceramic => "Ceramic",
            BloonTier::FishBlimp => "Fish Blimp",
            BloonTier::DinoNugget => "Dino Nugget",
        }
    }

    /// What this bloon turns into when its last hit lands. Empty = gone.
    /// The first child carries on as the same bloon; the rest are new
    /// bloons released just behind it.
    pub fn children(self) -> &'static [BloonTier] {
        use BloonTier::*;
        match self {
            Red => &[],
            Orange => &[Red],
            Yellow => &[Orange],
            Green => &[Yellow],
            Blue => &[Green],
            Indigo => &[Blue],
            Violet => &[Indigo],
            Black => &[Violet],
            White => &[Black],
            Rainbow => &[Violet, Indigo, Blue, Green, Yellow, Orange, Red],
            Ceramic => &[Rainbow, Rainbow],
            FishBlimp => &[Ceramic, Ceramic, Ceramic, Ceramic],
            DinoNugget => &[FishBlimp, FishBlimp, FishBlimp, FishBlimp],
        }
    }

    /// Hits this tier takes before it pops into its children.
    pub fn hits(self) -> u32 {
        match self {
            BloonTier::Ceramic => 10,
            BloonTier::FishBlimp => 200,
            BloonTier::DinoNugget => 700,
            _ => 1,
        }
    }

    /// What a Regrow bloon grows back into, one step at a time. The Fish
    /// Blimp never regrows.
    pub fn grows_into(self) -> Option<BloonTier> {
        use BloonTier::*;
        match self {
            Red => Some(Orange),
            Orange => Some(Yellow),
            Yellow => Some(Green),
            Green => Some(Blue),
            Blue => Some(Indigo),
            Indigo => Some(Violet),
            Violet => Some(Black),
            Black => Some(White),
            White => Some(Rainbow),
            Rainbow => Some(Ceramic),
            Ceramic | FishBlimp | DinoNugget => None,
        }
    }

    /// Total hits to clear it completely, which is also the money it pays.
    pub fn layers(self) -> u32 {
        self.hits() + self.children().iter().map(|c| c.layers()).sum::<u32>()
    }

    /// Money for popping it and everything inside: $1 per layer, and a
    /// Ceramic shell or Fish Blimp pays $1 however many hits it takes.
    pub fn cash(self) -> u32 {
        1 + self.children().iter().map(|c| c.cash()).sum::<u32>()
    }

    /// Lives lost if it reaches the exit. Small bloons cost their layers;
    /// big ones are capped (numbers from the sheet's Bloons tab).
    pub fn lives_cost(self) -> u32 {
        match self {
            BloonTier::Rainbow => 10,
            BloonTier::Ceramic => 50,
            BloonTier::FishBlimp => 500,
            BloonTier::DinoNugget => 1500,
            t => t.layers(),
        }
    }

    /// Black bloons shrug off Bomb Cat blasts (BTD1 rule).
    pub fn immune_to_bombs(self) -> bool {
        self == BloonTier::Black
    }

    /// White bloons and Fish Blimps can't be frozen by the Ice Cat's sneeze.
    pub fn immune_to_freeze(self) -> bool {
        matches!(self, BloonTier::White | BloonTier::FishBlimp | BloonTier::DinoNugget)
    }

    /// Speed in grid cells per second, from the Bloons tab of the design
    /// sheet. A longer map takes longer to cross.
    pub fn speed(self) -> f32 {
        use BloonTier::*;
        match self {
            Red => 4.0,
            Orange => 4.5,
            Yellow => 5.0,
            Green => 5.5,
            Blue => 6.0,
            Indigo => 6.5,
            Violet => 7.0,
            Black => 7.5,
            White => 7.5,
            Rainbow => 8.0,
            Ceramic => 6.0,
            FishBlimp => 4.0,
            DinoNugget => 3.0,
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
    /// Seconds after thawing when it can't be frozen again, so a bloon
    /// always creeps forward between sneezes (like BTD).
    pub thaw_guard: f32,
    /// Regrow bloons (heart-shaped) grow back popped layers, up to this tier.
    pub regrow_to: Option<BloonTier>,
    /// Seconds since this Regrow bloon was last popped or grew.
    pub regrow_t: f32,
    /// Lowest tier this bloon has been. Layers above it grew back, so
    /// popping them again pays nothing.
    pub lowest: BloonTier,
    /// Hits left before the current tier pops (Ceramic 10, Fish Blimp 200).
    pub hp: u32,
    /// Seconds of half speed left (the Ice Cat's Permafrost). Counts down
    /// only while the bloon moves.
    pub slow: f32,
    /// Frozen by an Ice Cat with Shatter: popping it while frozen pops the
    /// bloons around it too.
    pub shatter: bool,
    /// Seconds of 1.5x speed left (a Dino Nugget's roar).
    pub rush: f32,
    /// Dino Nugget only: seconds since it last roared / stomped.
    pub roar_t: f32,
    pub stomp_t: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    OnTrack,
    Escaped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popped {
    /// A hit on a tough shell (Ceramic, Fish Blimp) that didn't break it.
    Damaged,
    /// Bloon became its (first) child tier; the same bloon keeps moving.
    /// `extra` are more bloons to release just behind it (big bloons split).
    BecameChild { extra: &'static [BloonTier] },
    /// Last layer gone.
    Destroyed,
}

impl Bloon {
    pub fn new(id: u32, tier: BloonTier) -> Self {
        Self { id, tier, distance: 0.0, frozen: 0.0, thaw_guard: 0.0, regrow_to: None, regrow_t: 0.0, lowest: tier, hp: tier.hits(), slow: 0.0, shatter: false, rush: 0.0, roar_t: 0.0, stomp_t: 0.0 }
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
        if let Some(p) = self.tier.grows_into() {
            self.tier = p;
            self.hp = p.hits();
        }
        true
    }

    /// Whether popping the current layer earns money: only layers that
    /// haven't grown back.
    pub fn pop_pays(&self) -> bool {
        self.tier <= self.lowest
    }

    pub fn advance(&mut self, dt: f32, map: &Map) -> Moved {
        let speed = if self.slow > 0.0 { 0.5 } else { 1.0 } * if self.rush > 0.0 { 1.5 } else { 1.0 } * self.tier.speed();
        self.slow = (self.slow - dt).max(0.0);
        self.rush = (self.rush - dt).max(0.0);
        self.distance += speed * dt;
        if self.distance >= map.route_length() {
            Moved::Escaped
        } else {
            Moved::OnTrack
        }
    }

    /// Pop one layer. Returns what happened; the caller awards $1 per pop.
    pub fn pop(&mut self) -> Popped {
        self.regrow_t = 0.0;
        if self.hp > 1 {
            self.hp -= 1;
            return Popped::Damaged;
        }
        match self.tier.children() {
            [] => Popped::Destroyed,
            [first, extra @ ..] => {
                self.tier = *first;
                self.hp = first.hits();
                self.lowest = self.lowest.min(*first);
                Popped::BecameChild { extra }
            }
        }
    }

    /// One of the extra bloons released when this one split, `k` places
    /// behind it.
    pub fn split_child(&self, id: u32, tier: BloonTier, k: usize) -> Bloon {
        Bloon {
            id,
            tier,
            distance: (self.distance - 0.18 * (k + 1) as f32).max(0.0),
            frozen: self.frozen,
            thaw_guard: self.thaw_guard,
            regrow_to: self.regrow_to,
            regrow_t: 0.0,
            lowest: self.lowest.min(tier),
            hp: tier.hits(),
            slow: self.slow,
            shatter: self.shatter,
            rush: self.rush,
            roar_t: 0.0,
            stomp_t: 0.0,
        }
    }

    /// Fraction of the current shell left (1.0 for one-hit bloons).
    pub fn hp_fraction(&self) -> f32 {
        self.hp as f32 / self.tier.hits() as f32
    }

    /// Direction of travel in radians (0 = right, pi/2 = down), so a Fish
    /// Blimp can face the way it swims.
    pub fn heading(&self, map: &Map) -> f32 {
        let (ax, ay) = map.point_at((self.distance - 0.3).max(0.0));
        let (bx, by) = map.point_at(self.distance + 0.3);
        (by - ay).atan2(bx - ax)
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
        let expected = [1, 2, 3, 4, 5, 6, 7, 8, 9, 29, 68, 472];
        for (tier, want) in BloonTier::ALL.iter().zip(expected) {
            assert_eq!(tier.layers(), want, "{}", tier.name());
        }
    }

    #[test]
    fn popping_white_takes_nine_hits() {
        let mut b = Bloon::new(0, BloonTier::White);
        let mut hits = 1;
        while matches!(b.pop(), Popped::BecameChild { .. }) {
            hits += 1;
        }
        assert_eq!(hits, 9);
    }

    #[test]
    fn red_crosses_at_4_cells_per_second() {
        let map = Map::from_ascii(TRACK_1).unwrap();
        let mut b = Bloon::new(0, BloonTier::Red);
        let dt = 1.0 / 60.0;
        let mut ticks = 0;
        while b.advance(dt, &map) == Moved::OnTrack {
            ticks += 1;
        }
        let secs = (ticks + 1) as f32 * dt;
        assert!((secs - 160.0 / 4.0).abs() < 0.05, "took {secs}s");
    }

    #[test]
    fn position_follows_route() {
        let map = Map::from_ascii(TRACK_1).unwrap();
        assert_eq!(map.point_at(0.5), (5.5, 0.5)); // entrance centre
        let end = map.route_length() - 0.5;
        assert_eq!(map.point_at(end), (31.5, 1.5)); // exit centre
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
        assert_eq!(BloonTier::Red.grows_into(), Some(Orange));
        assert_eq!(BloonTier::FishBlimp.grows_into(), None);
    }

    #[test]
    fn ceramic_takes_ten_hits_then_splits_into_two_rainbows() {
        use BloonTier::*;
        let mut b = Bloon::new(1, Ceramic);
        for _ in 0..9 {
            assert_eq!(b.pop(), Popped::Damaged);
        }
        assert_eq!(b.pop(), Popped::BecameChild { extra: &[Rainbow] });
        assert_eq!(b.tier, Rainbow);
        assert_eq!(b.pop(), Popped::BecameChild { extra: &[Indigo, Blue, Green, Yellow, Orange, Red] });
        assert_eq!(b.tier, Violet);
    }

    #[test]
    fn big_bloons_cost_capped_lives() {
        use BloonTier::*;
        assert_eq!(Violet.lives_cost(), 7);
        assert_eq!((Rainbow.cash(), Ceramic.cash(), FishBlimp.cash()), (29, 59, 237));
        assert_eq!(Rainbow.lives_cost(), 10);
        assert_eq!(Ceramic.lives_cost(), 50);
        assert_eq!(FishBlimp.lives_cost(), 500);
        assert_eq!((DinoNugget.layers(), DinoNugget.cash(), DinoNugget.lives_cost()), (2588, 949, 1500));
        assert!(FishBlimp.immune_to_freeze());
    }
}
