//! The whole game simulation: rounds, bloons, cats, projectiles, money and
//! lives. Rendering engines call `step()` on a fixed timestep and draw from
//! the public state plus the `events` drained each step.

use crate::bloon::{Bloon, BloonTier, Moved};
use crate::map::{GridPos, Map};
use crate::maps::TRACK_1;
use crate::rounds::{all_rounds, Round};
use crate::settings::SETTINGS;
use crate::tower::{can_hit, can_place, Cat, CatKind, PlaceError};
use crate::upgrade::{self, Bought, BuyError, Effective};

/// Simulation step, seconds. Callers step this many times per frame.
pub const DT: f32 = 1.0 / 60.0;

/// Projectile speeds in cells per second.
const DART_SPEED: f32 = 24.0;
const STAR_SPEED: f32 = 32.0;
const FUR_SPEED: f32 = 15.0;
const BOMB_FLIGHT_S: f32 = 0.55;
/// How close a projectile has to get to a bloon to hit it, in cells.
const HIT_RADIUS: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Between rounds: waiting for Start round.
    Idle,
    Playing,
    Won,
    Lost,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCat {
    pub id: u32,
    pub cat: Cat,
    pub bought: Bought,
    /// Angle (radians) the cat last aimed at, for drawing arms.
    pub aim: f32,
}

impl PlacedCat {
    pub fn stats(&self) -> Effective {
        upgrade::effective(&self.cat.kind.stats(), self.bought)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProjectileKind {
    Dart,
    Star,
    Fur,
    Bomb,
    /// The Sniper Cookie's shot: it hits at once, so this is only the
    /// tracer line, from `start` (the cookie) to `land` (the bloon).
    Bullet,
}

/// How long the Sniper Cookie's tracer line stays on screen.
pub const BULLET_FLASH_S: f32 = 0.12;

#[derive(Debug, Clone, PartialEq)]
pub struct Projectile {
    pub id: u32,
    pub kind: ProjectileKind,
    pub from_cat: u32,
    pub x: f32,
    pub y: f32,
    /// Fur: direction. Dart/Star: last direction travelled.
    pub dx: f32,
    pub dy: f32,
    /// Dart/Star: bloon being chased.
    target: Option<u32>,
    /// Fur: seconds left to fly. Bomb: seconds flown.
    t: f32,
    /// Bomb: start and landing points.
    start: (f32, f32),
    land: (f32, f32),
    pierce_left: u32,
    hit: Vec<u32>,
}

impl Projectile {
    /// Bomb arc progress 0..1 (for drawing the lob height).
    pub fn bomb_progress(&self) -> f32 {
        if self.kind == ProjectileKind::Bomb {
            (self.t / BOMB_FLIGHT_S).min(1.0)
        } else if self.kind == ProjectileKind::Bullet {
            (self.t / BULLET_FLASH_S).min(1.0)
        } else {
            0.0
        }
    }
}

/// Things that happened during a step, for sounds and effects.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    RoundStarted { round: u32, comment: Option<String> },
    RoundCleared { round: u32, bonus: u32 },
    Attacked { cat: u32, kind: CatKind },
    Popped { x: f32, y: f32, tier: BloonTier },
    Froze { x: f32, y: f32, radius: f32 },
    Blast { x: f32, y: f32, radius: f32 },
    Escaped { tier: BloonTier, lives_lost: u32 },
    Won,
    Lost,
}

#[derive(Debug, Clone)]
struct Spawn {
    at: f32,
    tier: BloonTier,
    regrow: bool,
}

/// Cloneable so the balance bot can try a round on a copy of the game.
#[derive(Clone)]
pub struct Game {
    pub map: Map,
    pub rounds: Vec<Round>,
    /// 1-based number of the round being played, or the next one when idle.
    pub round: u32,
    pub phase: Phase,
    pub money: u32,
    pub lives: u32,
    pub bloons: Vec<Bloon>,
    pub cats: Vec<PlacedCat>,
    pub projectiles: Vec<Projectile>,
    pub events: Vec<Event>,
    spawns: Vec<Spawn>,
    round_time: f32,
    next_id: u32,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    pub fn new() -> Self {
        Game {
            map: Map::from_ascii(TRACK_1).expect("Track 1 is valid"),
            rounds: all_rounds(),
            round: 1,
            phase: Phase::Idle,
            money: SETTINGS.starting_money,
            lives: SETTINGS.starting_lives,
            bloons: Vec::new(),
            cats: Vec::new(),
            projectiles: Vec::new(),
            events: Vec::new(),
            spawns: Vec::new(),
            round_time: 0.0,
            next_id: 1,
        }
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn total_rounds(&self) -> u32 {
        self.rounds.len() as u32
    }

    /// The round shown in "Upcoming": the one playing, or the next one.
    pub fn upcoming(&self) -> Option<&Round> {
        self.rounds.get(self.round as usize - 1)
    }

    // ---- Player actions -------------------------------------------------

    pub fn start_round(&mut self) -> bool {
        if self.phase != Phase::Idle {
            return false;
        }
        let Some(r) = self.upcoming().cloned() else { return false };
        let mut t = 0.0;
        self.spawns.clear();
        for g in &r.groups {
            t += g.delay_s;
            for i in 0..g.count {
                self.spawns.push(Spawn { at: t + i as f32 * g.gap_s, tier: g.tier_at(i as u32), regrow: g.regrow });
            }
            t += (g.count.saturating_sub(1)) as f32 * g.gap_s;
        }
        self.spawns.sort_by(|a, b| b.at.total_cmp(&a.at)); // pop from the end
        self.round_time = 0.0;
        self.phase = Phase::Playing;
        self.events.push(Event::RoundStarted { round: r.number, comment: r.comment });
        true
    }

    pub fn can_place(&self, kind: CatKind, at: GridPos) -> Result<(), PlaceError> {
        let cats: Vec<Cat> = self.cats.iter().map(|c| c.cat.clone()).collect();
        let _ = kind;
        can_place(&self.map, &cats, at)
    }

    pub fn affordable(&self, kind: CatKind) -> bool {
        self.money >= kind.stats().cost
    }

    /// Place a cat with its tile's top-left at `at`. Returns its id.
    pub fn place(&mut self, kind: CatKind, at: GridPos) -> Option<u32> {
        if !self.affordable(kind) || self.can_place(kind, at).is_err() || self.is_over() {
            return None;
        }
        self.money -= kind.stats().cost;
        let id = self.id();
        self.cats.push(PlacedCat {
            id,
            cat: Cat { kind, at, cooldown: 0.0 },
            bought: Bought::default(),
            aim: -0.6,
        });
        Some(id)
    }

    pub fn cat(&self, id: u32) -> Option<&PlacedCat> {
        self.cats.iter().find(|c| c.id == id)
    }

    /// The cat covering grid cell `cell`, if any.
    pub fn cat_at(&self, cell: GridPos) -> Option<u32> {
        self.cats
            .iter()
            .find(|c| Cat::cells(c.cat.at).any(|p| p == cell))
            .map(|c| c.id)
    }

    pub fn upgrade(&mut self, id: u32, slot: u8) -> Result<(), BuyError> {
        let money = &mut self.money;
        let c = self.cats.iter_mut().find(|c| c.id == id).ok_or(BuyError::NoSuchSlot)?;
        upgrade::buy(&c.cat.kind.stats(), &mut c.bought, slot, money)
    }

    pub fn sell_value(&self, id: u32) -> u32 {
        self.cat(id)
            .map(|c| upgrade::sell_value(&c.cat.kind.stats(), c.bought))
            .unwrap_or(0)
    }

    pub fn sell(&mut self, id: u32) -> bool {
        let v = self.sell_value(id);
        let before = self.cats.len();
        self.cats.retain(|c| c.id != id);
        if self.cats.len() < before {
            self.money += v;
            true
        } else {
            false
        }
    }

    pub fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Won | Phase::Lost)
    }

    // ---- Simulation -----------------------------------------------------

    pub fn step(&mut self) {
        if self.phase != Phase::Playing {
            return;
        }
        self.round_time += DT;
        self.spawn_due();
        self.move_bloons();
        if self.phase != Phase::Playing {
            return;
        }
        self.cats_attack();
        self.move_projectiles();
        self.check_round_end();
    }

    fn spawn_due(&mut self) {
        while self.spawns.last().is_some_and(|s| s.at <= self.round_time) {
            let s = self.spawns.pop().unwrap();
            let id = self.id();
            let b = if s.regrow { Bloon::new_regrow(id, s.tier) } else { Bloon::new(id, s.tier) };
            self.bloons.push(b);
        }
    }

    fn move_bloons(&mut self) {
        let map = &self.map;
        let mut escaped = Vec::new();
        for b in &mut self.bloons {
            b.regrow(DT);
            if b.frozen > 0.0 {
                b.frozen = (b.frozen - DT).max(0.0);
                continue;
            }
            if b.advance(DT, map) == Moved::Escaped {
                escaped.push(b.id);
            }
        }
        for id in escaped {
            if let Some(i) = self.bloons.iter().position(|b| b.id == id) {
                let b = self.bloons.remove(i);
                let lost = b.tier.lives_cost().min(self.lives);
                self.lives -= lost;
                self.events.push(Event::Escaped { tier: b.tier, lives_lost: lost });
            }
        }
        if self.lives == 0 {
            self.phase = Phase::Lost;
            self.events.push(Event::Lost);
        }
    }

    fn pos(&self, b: &Bloon) -> (f32, f32) {
        b.position(&self.map)
    }

    fn cats_attack(&mut self) {
        for ci in 0..self.cats.len() {
            let (kind, centre, eff) = {
                let c = &self.cats[ci];
                (c.cat.kind, c.cat.centre(), c.stats())
            };
            let r2 = eff.range_cells * eff.range_cells;
            // BTD's Full Metal Jacket rule: a Sniper Cookie that pops 4+
            // layers can also pop frozen bloons.
            let pops_frozen = kind == CatKind::Sniper && eff.damage >= 4;
            // Furthest-along bloon in range that this cat can affect.
            let target = self
                .bloons
                .iter()
                .filter(|b| {
                    let (x, y) = self.pos(b);
                    (x - centre.0).powi(2) + (y - centre.1).powi(2) <= r2
                        && (can_hit(kind, b.tier, b.frozen > 0.0) || pops_frozen)
                })
                .max_by(|a, b| a.distance.total_cmp(&b.distance))
                .map(|b| (b.id, self.pos(b)));

            let c = &mut self.cats[ci];
            c.cat.cooldown = (c.cat.cooldown - DT).max(0.0);
            if let Some((_, (tx, ty))) = target {
                c.aim = (ty - centre.1).atan2(tx - centre.0);
            }
            let Some((tid, (tx, ty))) = target else { continue };
            if c.cat.cooldown > 0.0 {
                continue;
            }
            c.cat.cooldown = eff.attack_interval_s;
            let cat_id = c.id;
            self.events.push(Event::Attacked { cat: cat_id, kind });

            match kind {
                CatKind::Dart | CatKind::Super => {
                    let id = self.id();
                    let (k, _) = if kind == CatKind::Dart {
                        (ProjectileKind::Dart, DART_SPEED)
                    } else {
                        (ProjectileKind::Star, STAR_SPEED)
                    };
                    self.projectiles.push(Projectile {
                        id,
                        kind: k,
                        from_cat: cat_id,
                        x: centre.0,
                        y: centre.1,
                        dx: 0.0,
                        dy: 0.0,
                        target: Some(tid),
                        t: 0.0,
                        start: centre,
                        land: (tx, ty),
                        pierce_left: eff.pierce,
                        hit: Vec::new(),
                    });
                }
                CatKind::Tack => {
                    for i in 0..8 {
                        let a = i as f32 / 8.0 * std::f32::consts::TAU;
                        let id = self.id();
                        self.projectiles.push(Projectile {
                            id,
                            kind: ProjectileKind::Fur,
                            from_cat: cat_id,
                            x: centre.0,
                            y: centre.1,
                            dx: a.cos(),
                            dy: a.sin(),
                            target: None,
                            t: eff.range_cells / FUR_SPEED,
                            start: centre,
                            land: centre,
                            pierce_left: eff.pierce,
                            hit: Vec::new(),
                        });
                    }
                }
                CatKind::Bomb => {
                    let id = self.id();
                    self.projectiles.push(Projectile {
                        id,
                        kind: ProjectileKind::Bomb,
                        from_cat: cat_id,
                        x: centre.0,
                        y: centre.1,
                        dx: 0.0,
                        dy: 0.0,
                        target: None,
                        t: 0.0,
                        start: centre,
                        land: (tx, ty),
                        pierce_left: u32::MAX,
                        hit: Vec::new(),
                    });
                }
                CatKind::Sniper => {
                    // Instant hit: pop `damage` layers off the target, the
                    // way a BTD sniper's bullet goes through layers.
                    let id = self.id();
                    self.projectiles.push(Projectile {
                        id,
                        kind: ProjectileKind::Bullet,
                        from_cat: cat_id,
                        x: tx,
                        y: ty,
                        // For a tracer, dx/dy hold where it was fired from,
                        // so the front ends can draw the line.
                        dx: centre.0,
                        dy: centre.1,
                        target: None,
                        t: 0.0,
                        start: centre,
                        land: (tx, ty),
                        pierce_left: 0,
                        hit: Vec::new(),
                    });
                    for _ in 0..eff.damage {
                        let Some(b) = self.bloons.iter_mut().find(|b| b.id == tid) else { break };
                        b.frozen = 0.0; // the shot cracks the ice
                        self.pop(tid);
                    }
                }
                CatKind::Ice => {
                    let freeze = eff.freeze_s.unwrap_or(0.0);
                    let map = &self.map;
                    for b in &mut self.bloons {
                        let (x, y) = b.position(map);
                        if (x - centre.0).powi(2) + (y - centre.1).powi(2) <= r2
                            && !b.tier.immune_to_freeze()
                        {
                            b.frozen = b.frozen.max(freeze);
                        }
                    }
                    self.events.push(Event::Froze {
                        x: centre.0,
                        y: centre.1,
                        radius: eff.range_cells,
                    });
                }
            }
        }
    }

    /// Pop one layer off a bloon. Pays $1, unless that layer grew back.
    fn pop(&mut self, id: u32) {
        let Some(i) = self.bloons.iter().position(|b| b.id == id) else { return };
        let (x, y) = self.pos(&self.bloons[i]);
        let tier = self.bloons[i].tier;
        let pays = self.bloons[i].pop_pays();
        self.events.push(Event::Popped { x, y, tier });
        let popped = self.bloons[i].pop();
        // $1 per layer. A Ceramic's shell or a Fish Blimp pays its $1 only
        // when it finally breaks, not for each hit.
        if pays && !matches!(popped, crate::bloon::Popped::Damaged) {
            self.money += 1;
        }
        match popped {
            crate::bloon::Popped::Destroyed => {
                self.bloons.remove(i);
            }
            crate::bloon::Popped::BecameChild { extra } => {
                // Big bloons split: release the rest just behind it.
                for (k, &t) in extra.iter().enumerate() {
                    let id = self.id();
                    let child = self.bloons[i].split_child(id, t, k);
                    self.bloons.push(child);
                }
            }
            crate::bloon::Popped::Damaged => {}
        }
    }

    fn move_projectiles(&mut self) {
        let mut done = Vec::new();
        let mut pops: Vec<u32> = Vec::new();
        let mut blasts: Vec<(f32, f32, f32, CatKind)> = Vec::new();
        let positions: Vec<(u32, f32, f32, BloonTier, bool)> = self
            .bloons
            .iter()
            .map(|b| {
                let (x, y) = b.position(&self.map);
                (b.id, x, y, b.tier, b.frozen > 0.0)
            })
            .collect();

        for p in &mut self.projectiles {
            match p.kind {
                ProjectileKind::Dart | ProjectileKind::Star => {
                    let kind = if p.kind == ProjectileKind::Dart { CatKind::Dart } else { CatKind::Super };
                    let speed = if p.kind == ProjectileKind::Dart { DART_SPEED } else { STAR_SPEED };
                    let tgt = p.target.and_then(|t| positions.iter().find(|b| b.0 == t));
                    let (tx, ty) = match tgt {
                        Some(b) => (b.1, b.2),
                        None => {
                            // Target gone: keep flying straight a little, then vanish.
                            p.t += DT;
                            if p.t > 0.25 {
                                done.push(p.id);
                            }
                            (p.x + p.dx, p.y + p.dy)
                        }
                    };
                    let (vx, vy) = (tx - p.x, ty - p.y);
                    let d = (vx * vx + vy * vy).sqrt().max(1e-4);
                    p.dx = vx / d;
                    p.dy = vy / d;
                    let step = speed * DT;
                    p.x += p.dx * step.min(d);
                    p.y += p.dy * step.min(d);
                    if tgt.is_some() && d <= step + HIT_RADIUS {
                        // Hit the target, plus extra bloons nearby if it pierces.
                        let first = p.target.unwrap();
                        let mut hits = vec![first];
                        let extra = p.pierce_left.saturating_sub(1) as usize;
                        hits.extend(
                            positions
                                .iter()
                                .filter(|b| b.0 != first && can_hit(kind, b.3, b.4))
                                .filter(|b| (b.1 - tx).powi(2) + (b.2 - ty).powi(2) <= 0.75 * 0.75)
                                .take(extra)
                                .map(|b| b.0),
                        );
                        pops.extend(hits);
                        done.push(p.id);
                    }
                }
                ProjectileKind::Fur => {
                    p.x += p.dx * FUR_SPEED * DT;
                    p.y += p.dy * FUR_SPEED * DT;
                    p.t -= DT;
                    if let Some(b) = positions.iter().find(|b| {
                        !p.hit.contains(&b.0)
                            && can_hit(CatKind::Tack, b.3, b.4)
                            && (b.1 - p.x).powi(2) + (b.2 - p.y).powi(2) <= HIT_RADIUS * HIT_RADIUS
                    }) {
                        pops.push(b.0);
                        p.hit.push(b.0);
                        p.pierce_left = p.pierce_left.saturating_sub(1);
                        if p.pierce_left == 0 {
                            done.push(p.id);
                        }
                    }
                    if p.t <= 0.0 {
                        done.push(p.id);
                    }
                }
                ProjectileKind::Bullet => {
                    p.t += DT;
                    if p.t >= BULLET_FLASH_S {
                        done.push(p.id);
                    }
                }
                ProjectileKind::Bomb => {
                    p.t += DT;
                    let f = (p.t / BOMB_FLIGHT_S).min(1.0);
                    p.x = p.start.0 + (p.land.0 - p.start.0) * f;
                    p.y = p.start.1 + (p.land.1 - p.start.1) * f;
                    if f >= 1.0 {
                        blasts.push((p.land.0, p.land.1, 0.0, CatKind::Bomb));
                        if let Some(r) = blast_radius_for(p.from_cat, &self.cats) {
                            blasts.last_mut().unwrap().2 = r;
                        }
                        done.push(p.id);
                    }
                }
            }
        }
        self.projectiles.retain(|p| !done.contains(&p.id));

        for (x, y, r, kind) in blasts {
            self.events.push(Event::Blast { x, y, radius: r });
            let ids: Vec<u32> = positions
                .iter()
                .filter(|b| can_hit(kind, b.3, b.4))
                .filter(|b| (b.1 - x).powi(2) + (b.2 - y).powi(2) <= r * r)
                .map(|b| b.0)
                .collect();
            pops.extend(ids);
        }
        for id in pops {
            // A frozen bloon hit by a blast thaws as it pops.
            if let Some(b) = self.bloons.iter_mut().find(|b| b.id == id) {
                b.frozen = 0.0;
            }
            self.pop(id);
        }
    }

    fn check_round_end(&mut self) {
        if self.spawns.is_empty() && self.bloons.is_empty() {
            let bonus = SETTINGS.round_bonus(self.round);
            self.money += bonus;
            self.events.push(Event::RoundCleared { round: self.round, bonus });
            self.projectiles.clear();
            self.round += 1;
            if self.round > self.total_rounds() {
                self.phase = Phase::Won;
                self.events.push(Event::Won);
            } else {
                self.phase = Phase::Idle;
            }
        }
    }
}

fn blast_radius_for(cat_id: u32, cats: &[PlacedCat]) -> Option<f32> {
    cats.iter().find(|c| c.id == cat_id).and_then(|c| c.stats().blast_radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_round(g: &mut Game) {
        assert!(g.start_round());
        let mut n = 0;
        while g.phase == Phase::Playing {
            g.step();
            n += 1;
            assert!(n < 60 * 600, "round never ended");
        }
    }

    #[test]
    fn empty_board_loses_lives() {
        let mut g = Game::new();
        run_round(&mut g);
        assert_eq!(g.lives, 2323 - 12); // 12 reds escape
        assert_eq!(g.round, 2);
        assert_eq!(g.money, 650 + 100); // round bonus only
    }

    #[test]
    fn dart_cats_clear_round_one() {
        let mut g = Game::new();
        assert!(g.place(CatKind::Dart, GridPos::new(2, 2)).is_some());
        assert!(g.place(CatKind::Dart, GridPos::new(2, 9)).is_some());
        assert_eq!(g.money, 150);
        run_round(&mut g);
        assert_eq!(g.lives, 2323, "no reds should escape");
        // 150 left + 12 pops + 100 bonus
        assert_eq!(g.money, 150 + 12 + 100);
    }

    #[test]
    fn cannot_place_on_path_or_overlap_or_broke() {
        let mut g = Game::new();
        assert!(g.place(CatKind::Dart, GridPos::new(1, 5)).is_none()); // on path
        assert!(g.place(CatKind::Dart, GridPos::new(2, 2)).is_some());
        assert!(g.place(CatKind::Dart, GridPos::new(3, 3)).is_none()); // overlaps
        assert!(g.place(CatKind::Super, GridPos::new(24, 14)).is_none()); // too expensive
    }

    #[test]
    fn upgrade_and_sell() {
        let mut g = Game::new();
        let id = g.place(CatKind::Dart, GridPos::new(2, 2)).unwrap();
        assert_eq!(g.upgrade(id, 1), Ok(()));
        assert_eq!(g.money, 650 - 250 - 250);
        assert_eq!(g.sell_value(id), 400);
        assert!(g.sell(id));
        assert_eq!(g.money, 150 + 400);
        assert!(g.cats.is_empty());
    }

    #[test]
    fn tack_bomb_ice_and_super_all_fire() {
        let mut g = Game::new();
        g.money = 100_000;
        g.place(CatKind::Tack, GridPos::new(2, 2)).unwrap();
        g.place(CatKind::Ice, GridPos::new(5, 3)).unwrap();
        g.place(CatKind::Bomb, GridPos::new(2, 9)).unwrap();
        g.place(CatKind::Super, GridPos::new(27, 3)).unwrap();
        let mut kinds = std::collections::HashSet::new();
        for _ in 0..8 {
            if g.phase != Phase::Idle {
                break;
            }
            g.start_round();
            while g.phase == Phase::Playing {
                g.step();
                for e in g.events.drain(..) {
                    if let Event::Attacked { kind, .. } = e {
                        kinds.insert(format!("{kind:?}"));
                    }
                }
            }
        }
        for k in ["Tack", "Ice", "Bomb", "Super"] {
            assert!(kinds.contains(k), "{k} never attacked: {kinds:?}");
        }
        assert_eq!(g.lives, 2323);
    }

    #[test]
    fn sniper_cookie_hits_anywhere_through_layers() {
        use crate::bloon::{Bloon, BloonTier};
        let mut g = Game::new();
        g.money = 100_000;
        let id = g.place(CatKind::Sniper, GridPos::new(25, 14)).unwrap();
        // A Ceramic far away at the start of the track: 2 hits per shot.
        let mut b = Bloon::new(900, BloonTier::Ceramic);
        b.distance = 3.0;
        g.bloons.push(b);
        g.cats_attack();
        assert_eq!(g.bloons[0].hp, 8, "two layers off the clay shell");
        // A frozen Red: plain shots bounce off the ice...
        g.bloons.clear();
        let mut r = Bloon::new(901, BloonTier::Red);
        r.distance = 3.0;
        r.frozen = 5.0;
        g.bloons.push(r);
        for _ in 0..200 {
            g.cats_attack();
        }
        assert_eq!(g.bloons.len(), 1);
        // ...but Choc-Chip Rounds (4 layers) pop frozen bloons.
        g.upgrade(id, 1).unwrap();
        for _ in 0..200 {
            g.cats_attack();
        }
        assert!(g.bloons.is_empty());
    }
}
