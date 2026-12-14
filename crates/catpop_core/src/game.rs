//! The whole game simulation: rounds, bloons, cats, projectiles, money and
//! lives. Rendering engines call `step()` on a fixed timestep and draw from
//! the public state plus the `events` drained each step.

use crate::bloon::{Bloon, BloonTier, Moved};
use crate::map::{GridPos, Map};
use crate::maps::TRACK_1;
use crate::rounds::{all_rounds, Round};
use crate::settings::SETTINGS;
use crate::tower::{can_hit, can_place, Cat, CatKind, PlaceError};
use crate::upgrade::{self, Bought, BuyError, Effective, Special};

/// Simulation step, seconds. Callers step this many times per frame.
pub const DT: f32 = 1.0 / 60.0;

/// Projectile speeds in cells per second.
const DART_SPEED: f32 = 24.0;
const STAR_SPEED: f32 = 32.0;
const FUR_SPEED: f32 = 15.0;
const BOMB_FLIGHT_S: f32 = 0.55;
/// Bomb Toss throws harder, so the bomb lands before a far-off bloon has
/// moved on.
const BOMB_TOSS_FLIGHT_S: f32 = 0.3;
/// Rocket Paws' blasts are this much wider.
const ROCKET_BLAST: f32 = 1.4;
/// Rocket Paws: bombs fly this fast instead.
const ROCKET_FLIGHT_S: f32 = 0.12;
const LASER_SPEED: f32 = 48.0;
const SPARK_SPEED: f32 = 14.0;
/// How far a Fireworks spark flies, in cells.
const SPARK_RANGE: f32 = 2.5;
/// Scaredy Cat panics when a bloon is this close, in cells.
const SCARED_RANGE: f32 = 1.8;
/// Shatter pops bloons this close to the frozen one, in cells.
const SHATTER_RANGE: f32 = 1.2;
/// Permafrost: seconds of half speed after a bloon thaws.
const PERMAFROST_S: f32 = 3.0;
/// After a bloon thaws it can't be frozen again for this long, and a frozen
/// bloon's freeze isn't topped up by another sneeze, so Ice Cats alone can't
/// hold bloons in place forever.
pub const THAW_GUARD_S: f32 = 0.5;
/// Super Goose honks every this many throws, pushing bloons back.
const HONK_EVERY: u32 = 50;
const HONK_RANGE: f32 = 3.0;
const HONK_PUSH: f32 = 1.5;
/// Super Woodpecker pecks this often, seconds.
const PECK_INTERVAL_S: f32 = 0.025;
/// Whip Cat: how far a crack's extra pierce reaches from the target, and
/// how far each lightning jump goes, in cells.
const WHIP_SPREAD: f32 = 1.0;
const LIGHTNING_HOP: f32 = 2.5;
/// Yarn Ball Cat boosts (BTD5 Monkey Village style; they don't stack).
const YARN_RANGE: f32 = 1.10;
const LONG_YARN_RANGE: f32 = 1.10 * 1.15;
const ZOOMIES_SPEED: f32 = 1.15;
const CATNIP_SPEED: f32 = 1.40;
/// Dino Nugget boss tricks.
const ROAR_EVERY_S: f32 = 4.0;
const ROAR_RANGE: f32 = 3.0;
const ROAR_RUSH_S: f32 = 2.0;
const STOMP_EVERY_S: f32 = 3.0;
const STOMP_RANGE: f32 = 2.5;
/// Its ketchup splat stuns cats this close, and leaves a puddle that slows
/// bloons walking through it.
const SPLASH_RANGE: f32 = 2.0;
const SPLASH_STUN_S: f32 = 1.0;
pub const PUDDLE_S: f32 = 4.0;
const PUDDLE_RANGE: f32 = 1.2;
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

/// Which bloon in range a cat goes for, as in BTD5/BTD6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Targeting {
    /// Furthest along the track (the default).
    #[default]
    First,
    /// Least far along the track.
    Last,
    /// Nearest to the cat.
    Close,
    /// Toughest bloon; ties go to the one furthest along.
    Strong,
}

impl Targeting {
    pub const ALL: [Targeting; 4] = [Targeting::First, Targeting::Last, Targeting::Close, Targeting::Strong];
    pub fn name(self) -> &'static str {
        match self {
            Targeting::First => "First",
            Targeting::Last => "Last",
            Targeting::Close => "Close",
            Targeting::Strong => "Strong",
        }
    }
    pub fn index(self) -> usize {
        Targeting::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// Whether a cat aims at one bloon and so can change its targeting. The
/// Tack Cat sprays all round, the Ice Cat sneezes on everything nearby and
/// the Yarn Ball Cat doesn't attack, so they have no choice (like BTD).
pub fn has_targeting(kind: CatKind) -> bool {
    !matches!(kind, CatKind::Tack | CatKind::Ice | CatKind::Yarn)
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCat {
    pub id: u32,
    pub cat: Cat,
    pub bought: Bought,
    /// Angle (radians) the cat last aimed at, for drawing arms.
    pub aim: f32,
    /// Attacks made, for things that happen every so often (the honk).
    pub shots: u32,
    /// Seconds left licking off Dino Nugget ketchup (can't attack).
    pub stun: f32,
    pub target: Targeting,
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
    /// Super Cat with Laser Eyes: a fast laser bolt instead of a star.
    Laser,
    /// Bomb Cat with Fireworks: sparks flying out of a blast.
    Spark,
    /// Bomb Cat with Rocket Paws: a bomb that flies straight and fast.
    Rocket,
    /// Super Woodpecker: one peck (a flash at the bloon, like `Bullet`).
    Peck,
    /// Whip Cat's crack: a flash from the cat (dx, dy) to the bloon (x, y).
    Whip,
    /// A lightning jump between two bloons: from (dx, dy) to (x, y).
    Zap,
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
    /// Layers popped per hit.
    damage: u32,
    /// Thrown by a cat boosted by Fur-ocious: can hit frozen bloons.
    fur: bool,
    /// Bomb: seconds from throw to landing.
    flight: f32,
}

impl Projectile {
    fn new(id: u32, kind: ProjectileKind, from_cat: u32, at: (f32, f32)) -> Self {
        Projectile {
            id,
            kind,
            from_cat,
            x: at.0,
            y: at.1,
            dx: 0.0,
            dy: 0.0,
            target: None,
            t: 0.0,
            start: at,
            land: at,
            pierce_left: 1,
            hit: Vec::new(),
            damage: 1,
            fur: false,
            flight: BOMB_FLIGHT_S,
        }
    }

    /// Bomb arc progress 0..1 (for drawing the lob height).
    pub fn bomb_progress(&self) -> f32 {
        if self.kind == ProjectileKind::Bomb {
            (self.t / self.flight).min(1.0)
        } else if self.kind == ProjectileKind::Rocket {
            (self.t / ROCKET_FLIGHT_S).min(1.0)
        } else if matches!(self.kind, ProjectileKind::Bullet | ProjectileKind::Peck | ProjectileKind::Whip | ProjectileKind::Zap) {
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
    /// Tack Cat's Hissy Fit: a burst of rage around the cat.
    Hiss { x: f32, y: f32, radius: f32 },
    /// Super Goose honked and pushed bloons back.
    Honk { cat: u32 },
    /// Dino Nugget tricks: a roar (speeds bloons up), a stomp (cats nearby
    /// miss an attack) and the ketchup splat when it breaks.
    Roar { x: f32, y: f32 },
    Stomp { x: f32, y: f32 },
    Splat { x: f32, y: f32 },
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
    /// Ketchup puddles left by Dino Nuggets: (x, y, seconds left).
    pub puddles: Vec<(f32, f32, f32)>,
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
            puddles: Vec::new(),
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
    /// The bloon round `n` brings in for the first time, for the "New bloon"
    /// card: the toughest tier not seen in any earlier round, or regrow
    /// bloons the first time any show up. `(tier, regrow)`.
    pub fn new_bloon(&self, n: u32) -> Option<(BloonTier, bool)> {
        let mut seen = std::collections::HashSet::new();
        let mut regrow_seen = false;
        for r in self.rounds.iter().filter(|r| r.number < n) {
            for g in &r.groups {
                seen.extend(g.tiers.iter().copied());
                regrow_seen |= g.regrow;
            }
        }
        let r = self.rounds.iter().find(|r| r.number == n)?;
        let fresh = r.groups.iter().flat_map(|g| g.tiers.iter().copied()).filter(|t| !seen.contains(t)).max();
        if let Some(t) = fresh {
            return Some((t, false));
        }
        let g = r.groups.iter().find(|g| g.regrow).filter(|_| !regrow_seen)?;
        g.tiers.iter().copied().max().map(|t| (t, true))
    }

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
            shots: 0,
            stun: 0.0,
            target: Targeting::First,
        });
        Some(id)
    }

    // ---- Save and resume ------------------------------------------------

    /// The game as a short line of text, for saving between rounds:
    /// `catpop1|round|money|lives|kind,x,y,p1,p2;...`. Only meaningful while
    /// idle: a game quit mid-round resumes from the start of that round.
    pub fn save_text(&self) -> String {
        let cats: Vec<String> = self
            .cats
            .iter()
            .map(|c| {
                let k = CatKind::ALL.iter().position(|k| *k == c.cat.kind).unwrap_or(0);
                let t = c.target.index();
                format!("{},{},{},{},{},{}", k, c.cat.at.x, c.cat.at.y, c.bought.p1, c.bought.p2, t)
            })
            .collect();
        format!("catpop2|{}|{}|{}|{}", self.round, self.money, self.lives, cats.join(";"))
    }

    /// A fresh game set up from `save_text`. None if the text is damaged or
    /// from an older version that no longer fits.
    pub fn from_save(text: &str) -> Option<Game> {
        let f: Vec<&str> = text.trim().split('|').collect();
        // catpop1 saves (before targeting) still load, with every cat on First.
        if f.len() != 5 || (f[0] != "catpop1" && f[0] != "catpop2") {
            return None;
        }
        let mut g = Game::new();
        let round: u32 = f[1].parse().ok()?;
        if round < 1 || round > g.total_rounds() {
            return None;
        }
        g.round = round;
        g.money = f[2].parse().ok()?;
        g.lives = f[3].parse().ok()?;
        if g.lives == 0 {
            return None;
        }
        for c in f[4].split(';').filter(|c| !c.is_empty()) {
            let n: Vec<i32> = c.split(',').map(|v| v.parse().ok()).collect::<Option<_>>()?;
            if n.len() != 5 && n.len() != 6 {
                return None;
            }
            let target = *Targeting::ALL.get(n.get(5).copied().unwrap_or(0) as usize)?;
            let kind = *CatKind::ALL.get(n[0] as usize)?;
            if !CatKind::SHOP.contains(&kind) {
                return None;   // a cat that's no longer in the game
            }
            let at = GridPos::new(n[1], n[2]);
            let (p1, p2) = (n[3], n[4]);
            let ok = (0..=3).contains(&p1) && (0..=3).contains(&p2) && p1.min(p2) <= 2;
            if !ok || g.can_place(kind, at).is_err() {
                return None;
            }
            let id = g.id();
            g.cats.push(PlacedCat {
                id,
                cat: Cat { kind, at, cooldown: 0.0 },
                bought: Bought { p1: p1 as u8, p2: p2 as u8 },
                aim: -0.6,
                shots: 0,
                stun: 0.0,
                target,
            });
        }
        Some(g)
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

    /// Change which bloon a cat goes for. False if it has no choice.
    pub fn set_target(&mut self, id: u32, t: Targeting) -> bool {
        match self.cats.iter_mut().find(|c| c.id == id) {
            Some(c) if has_targeting(c.cat.kind) => {
                c.target = t;
                true
            }
            _ => false,
        }
    }

    /// Buy the next tier on path 1 or 2.
    pub fn upgrade(&mut self, id: u32, path: u8) -> Result<(), BuyError> {
        let money = &mut self.money;
        let c = self.cats.iter_mut().find(|c| c.id == id).ok_or(BuyError::NoSuchSlot)?;
        upgrade::buy(&c.cat.kind.stats(), &mut c.bought, path, money)
    }

    /// A cat's stats with any Yarn Ball Cat boosts applied. Boosts from
    /// several Yarn Ball Cats don't stack: each kind of boost takes the best.
    pub fn cat_stats(&self, id: u32) -> Option<Effective> {
        let c = self.cat(id)?;
        let mut e = c.stats();
        if c.cat.kind == CatKind::Yarn {
            return Some(e);
        }
        let centre = c.cat.centre();
        let (mut range, mut speed, mut pierce, mut damage) = (1.0f32, 1.0f32, 0u32, 0u32);
        for y in self.cats.iter().filter(|y| y.cat.kind == CatKind::Yarn) {
            let ye = y.stats();
            let yc = y.cat.centre();
            if (yc.0 - centre.0).hypot(yc.1 - centre.1) > ye.range_cells {
                continue;
            }
            let b = y.bought;
            range = range.max(if b.p2 >= 1 { LONG_YARN_RANGE } else { YARN_RANGE });
            if b.p2 >= 3 {
                speed = speed.max(CATNIP_SPEED);
            } else if b.p2 >= 2 {
                speed = speed.max(ZOOMIES_SPEED);
            }
            if b.p1 >= 1 {
                pierce = 1;
            }
            if b.p1 >= 2 {
                damage = 1;
            }
            e.fur |= ye.special(Special::Furocious);
        }
        e.range_cells *= range;
        e.attack_interval_s /= speed;
        e.pierce += pierce;
        e.damage += damage;
        Some(e)
    }

    /// The range a `kind` cat would have if placed at `at`, including the
    /// boost from any Yarn Ball Cat whose circle covers that spot. Shown while
    /// placing, like BTD, so you can see whether the new cat is in range.
    pub fn range_at(&self, kind: CatKind, at: GridPos) -> f32 {
        let base = kind.stats().range_cells;
        if kind == CatKind::Yarn {
            return base;
        }
        let centre = Cat { kind, at, cooldown: 0.0 }.centre();
        let boost = self
            .cats
            .iter()
            .filter(|y| y.cat.kind == CatKind::Yarn)
            .filter(|y| {
                let yc = y.cat.centre();
                (yc.0 - centre.0).hypot(yc.1 - centre.1) <= y.stats().range_cells
            })
            .map(|y| if y.bought.p2 >= 1 { LONG_YARN_RANGE } else { YARN_RANGE })
            .fold(1.0f32, f32::max);
        base * boost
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
        self.boss_tricks();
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

    /// Dino Nugget roars and stomps, and ketchup puddles slowing bloons.
    fn boss_tricks(&mut self) {
        let map = &self.map;
        let mut roars = Vec::new();
        let mut stomps = Vec::new();
        for b in self.bloons.iter_mut().filter(|b| b.tier == BloonTier::DinoNugget) {
            b.roar_t += DT;
            b.stomp_t += DT;
            if b.roar_t >= ROAR_EVERY_S {
                b.roar_t = 0.0;
                roars.push(b.position(map));
            }
            if b.stomp_t >= STOMP_EVERY_S {
                b.stomp_t = 0.0;
                stomps.push(b.position(map));
            }
        }
        for &(x, y) in &roars {
            for b in &mut self.bloons {
                let (bx, by) = b.position(map);
                if (bx - x).hypot(by - y) <= ROAR_RANGE {
                    b.rush = ROAR_RUSH_S;
                }
            }
            self.events.push(Event::Roar { x, y });
        }
        for &(x, y) in &stomps {
            for c in &mut self.cats {
                let (cx, cy) = c.cat.centre();
                if (cx - x).hypot(cy - y) <= STOMP_RANGE {
                    // shaken: this cat misses its next attack
                    c.cat.cooldown = c.cat.cooldown.max(c.stats().attack_interval_s.max(0.3));
                }
            }
            self.events.push(Event::Stomp { x, y });
        }
        for p in &mut self.puddles {
            p.2 -= DT;
        }
        self.puddles.retain(|p| p.2 > 0.0);
        for b in &mut self.bloons {
            let (bx, by) = b.position(map);
            if self.puddles.iter().any(|p| (bx - p.0).hypot(by - p.1) <= PUDDLE_RANGE) {
                b.slow = b.slow.max(0.1);
            }
        }
    }

    fn move_bloons(&mut self) {
        let map = &self.map;
        let mut escaped = Vec::new();
        for b in &mut self.bloons {
            b.regrow(DT);
            if b.frozen > 0.0 {
                b.frozen = (b.frozen - DT).max(0.0);
                if b.frozen == 0.0 {
                    b.thaw_guard = THAW_GUARD_S;
                }
                continue;
            }
            b.thaw_guard = (b.thaw_guard - DT).max(0.0);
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
                (c.cat.kind, c.cat.centre(), self.cat_stats(c.id).unwrap())
            };
            if kind == CatKind::Yarn {
                continue; // support only: no attack of its own
            }
            let r2 = eff.range_cells * eff.range_cells;
            // BTD's Full Metal Jacket rule: a Sniper Cookie that pops 4+
            // layers can also pop frozen bloons.
            let pops_frozen = (kind == CatKind::Sniper && eff.damage >= 4) || (eff.fur && kind != CatKind::Ice);
            let map = &self.map;
            let in_range = |b: &Bloon| {
                let (x, y) = b.position(map);
                (x - centre.0).powi(2) + (y - centre.1).powi(2) <= r2
                    && (can_hit(kind, b.tier, b.frozen > 0.0)
                        || (pops_frozen && (kind != CatKind::Bomb || eff.fur || !b.tier.immune_to_bombs())))
            };
            // Bloons in range that this cat can affect, best target first.
            let mut targets: Vec<(u32, (f32, f32), f32, BloonTier)> = self
                .bloons
                .iter()
                .filter(|b| in_range(b))
                .map(|b| (b.id, b.position(map), b.distance, b.tier))
                .collect();
            let near = |p: (f32, f32)| (p.0 - centre.0).hypot(p.1 - centre.1);
            let how = if has_targeting(kind) { self.cats[ci].target } else { Targeting::First };
            match how {
                Targeting::First => targets.sort_by(|a, b| b.2.total_cmp(&a.2)),
                Targeting::Last => targets.sort_by(|a, b| a.2.total_cmp(&b.2)),
                Targeting::Close => targets.sort_by(|a, b| near(a.1).total_cmp(&near(b.1))),
                Targeting::Strong => targets.sort_by(|a, b| b.3.cmp(&a.3).then(b.2.total_cmp(&a.2))),
            }

            let c = &mut self.cats[ci];
            if c.stun > 0.0 {
                c.stun = (c.stun - DT).max(0.0);
                continue; // licking off ketchup
            }
            // The cooldown keeps the leftover fraction of a frame, so attack
            // rates that aren't a whole number of 60 Hz steps still come out
            // right on average (Super Speed used to round back to 20 a second).
            c.cat.cooldown -= DT;
            let Some(&(tid, (tx, ty), _, _)) = targets.first() else {
                c.cat.cooldown = c.cat.cooldown.max(0.0);
                continue;
            };
            c.aim = (ty - centre.1).atan2(tx - centre.0);
            if c.cat.cooldown > 1e-5 {
                continue;
            }
            let mut interval = eff.attack_interval_s;
            if eff.special(Special::SuperWoodpecker) {
                interval = PECK_INTERVAL_S;
            }
            if eff.special(Special::DoubleWhip) {
                interval /= 2.0;
            }
            if eff.special(Special::ScaredyCat)
                && targets.iter().any(|t| (t.1 .0 - centre.0).hypot(t.1 .1 - centre.1) <= SCARED_RANGE)
            {
                interval /= 3.0;
            }
            c.cat.cooldown = (c.cat.cooldown + interval).max(0.0);
            c.shots += 1;
            let shots = c.shots;
            let cat_id = c.id;
            self.events.push(Event::Attacked { cat: cat_id, kind });

            match kind {
                CatKind::Dart => {
                    // Triple Darts: a dart at each of the first 3 bloons.
                    let n = if eff.special(Special::TripleDarts) { 3 } else { 1 };
                    for k in 0..n {
                        let (t, land) = targets.get(k).map_or((tid, (tx, ty)), |t| (t.0, t.1));
                        let id = self.id();
                        self.projectiles.push(Projectile {
                            target: Some(t),
                            land,
                            pierce_left: eff.pierce,
                            damage: eff.damage,
                            fur: eff.fur,
                            ..Projectile::new(id, ProjectileKind::Dart, cat_id, centre)
                        });
                    }
                }
                CatKind::Super if eff.special(Special::SuperWoodpecker) => {
                    let id = self.id();
                    self.projectiles.push(Projectile {
                        x: tx,
                        y: ty,
                        dx: centre.0,
                        dy: centre.1,
                        land: (tx, ty),
                        ..Projectile::new(id, ProjectileKind::Peck, cat_id, centre)
                    });
                    // each peck keeps path 1's pierce: it also hits the next
                    // bloons in line
                    let hits: Vec<u32> = targets.iter().take(eff.pierce.max(1) as usize).map(|t| t.0).collect();
                    for t in hits {
                        self.hit_now(t, eff.damage);
                    }
                }
                CatKind::Super => {
                    let k = if eff.special(Special::Lasers) { ProjectileKind::Laser } else { ProjectileKind::Star };
                    let id = self.id();
                    self.projectiles.push(Projectile {
                        target: Some(tid),
                        land: (tx, ty),
                        pierce_left: eff.pierce,
                        damage: eff.damage,
                        fur: eff.fur,
                        ..Projectile::new(id, k, cat_id, centre)
                    });
                    if eff.special(Special::SuperGoose) && shots % HONK_EVERY == 0 {
                        // HONK: everything nearby gets pushed back a bit.
                        let map = &self.map;
                        for b in &mut self.bloons {
                            let (x, y) = b.position(map);
                            if (x - centre.0).hypot(y - centre.1) <= HONK_RANGE {
                                let push = if b.tier >= BloonTier::FishBlimp { HONK_PUSH / 3.0 } else { HONK_PUSH };
                                b.distance = (b.distance - push).max(0.0);
                            }
                        }
                        self.events.push(Event::Honk { cat: cat_id });
                    }
                }
                CatKind::Tack if eff.special(Special::HissyFit) => {
                    // A burst of rage: pops every bloon in range at once.
                    let ids: Vec<u32> = targets.iter().map(|t| t.0).collect();
                    self.events.push(Event::Hiss { x: centre.0, y: centre.1, radius: eff.range_cells });
                    for id in ids {
                        self.hit_now(id, eff.damage);
                    }
                }
                CatKind::Tack => {
                    for i in 0..8 {
                        let a = i as f32 / 8.0 * std::f32::consts::TAU;
                        let id = self.id();
                        self.projectiles.push(Projectile {
                            dx: a.cos(),
                            dy: a.sin(),
                            t: eff.range_cells / FUR_SPEED,
                            pierce_left: eff.pierce,
                            damage: eff.damage,
                            fur: eff.fur,
                            ..Projectile::new(id, ProjectileKind::Fur, cat_id, centre)
                        });
                    }
                }
                CatKind::Bomb => {
                    let k = if eff.special(Special::RocketPaws) { ProjectileKind::Rocket } else { ProjectileKind::Bomb };
                    let id = self.id();
                    let flight = if eff.bought.p2 >= 1 { BOMB_TOSS_FLIGHT_S } else { BOMB_FLIGHT_S };
                    self.projectiles.push(Projectile {
                        land: (tx, ty),
                        pierce_left: u32::MAX,
                        damage: eff.damage,
                        fur: eff.fur,
                        flight,
                        ..Projectile::new(id, k, cat_id, centre)
                    });
                }
                CatKind::Sniper => {
                    // Instant hit: pop `damage` layers off the target, the
                    // way a BTD sniper's bullet goes through layers.
                    let id = self.id();
                    self.projectiles.push(Projectile {
                        x: tx,
                        y: ty,
                        // For a tracer, dx/dy hold where it was fired from,
                        // so the front ends can draw the line.
                        dx: centre.0,
                        dy: centre.1,
                        land: (tx, ty),
                        ..Projectile::new(id, ProjectileKind::Bullet, cat_id, centre)
                    });
                    self.hit_now(tid, eff.damage);
                }
                CatKind::Whip => {
                    // The crack hits the target and the bloons right around
                    // it; Lightning Lash then jumps on to more bloons.
                    let firsts = if eff.special(Special::DoubleWhip) { 2 } else { 1 };
                    let jumps = if eff.special(Special::ThunderCrack) {
                        10
                    } else if eff.special(Special::LightningLash) {
                        6
                    } else {
                        0
                    };
                    let mut hit: Vec<u32> = Vec::new();
                    let mut flashes: Vec<((f32, f32), (f32, f32), ProjectileKind)> = Vec::new();
                    for t in targets.iter().take(firsts) {
                        flashes.push((centre, t.1, ProjectileKind::Whip));
                        hit.push(t.0);
                        let mut near: Vec<&(u32, (f32, f32), f32, BloonTier)> = targets
                            .iter()
                            .filter(|o| !hit.contains(&o.0) && (o.1 .0 - t.1 .0).hypot(o.1 .1 - t.1 .1) <= WHIP_SPREAD)
                            .collect();
                        near.sort_by(|a, b| {
                            let da = (a.1 .0 - t.1 .0).hypot(a.1 .1 - t.1 .1);
                            let db = (b.1 .0 - t.1 .0).hypot(b.1 .1 - t.1 .1);
                            da.total_cmp(&db)
                        });
                        hit.extend(near.iter().take(eff.pierce.saturating_sub(1) as usize).map(|o| o.0));
                        // lightning: hop to the nearest bloon not hit yet
                        let map = &self.map;
                        let mut at = t.1;
                        for _ in 0..jumps {
                            let next = self
                                .bloons
                                .iter()
                                .filter(|b| !hit.contains(&b.id) && (can_hit(kind, b.tier, b.frozen > 0.0) || pops_frozen))
                                .map(|b| (b.id, b.position(map)))
                                .filter(|(_, p)| (p.0 - at.0).hypot(p.1 - at.1) <= LIGHTNING_HOP)
                                .min_by(|a, b| {
                                    (a.1 .0 - at.0).hypot(a.1 .1 - at.1).total_cmp(&(b.1 .0 - at.0).hypot(b.1 .1 - at.1))
                                });
                            let Some((id, p)) = next else { break };
                            flashes.push((at, p, ProjectileKind::Zap));
                            hit.push(id);
                            at = p;
                        }
                    }
                    for (from, to, k) in flashes {
                        let id = self.id();
                        self.projectiles.push(Projectile {
                            x: to.0,
                            y: to.1,
                            dx: from.0,
                            dy: from.1,
                            land: to,
                            ..Projectile::new(id, k, cat_id, from)
                        });
                    }
                    for id in hit {
                        self.hit_now(id, eff.damage);
                    }
                }
                CatKind::Yarn => {}
                CatKind::Ice => {
                    let freeze = eff.freeze_s.unwrap_or(0.0);
                    let mut frozen = Vec::new();
                    let map = &self.map;
                    for b in &mut self.bloons {
                        let (x, y) = b.position(map);
                        if (x - centre.0).powi(2) + (y - centre.1).powi(2) <= r2 && !b.tier.immune_to_freeze() {
                            // the sneeze stings every bloon it reaches...
                            frozen.push(b.id);
                            // ...but a bloon that's already frozen, or has
                            // only just thawed, isn't frozen again: it has to
                            // thaw and creep forward first
                            if b.frozen > 0.0 || b.thaw_guard > 0.0 {
                                continue;
                            }
                            b.frozen = freeze;
                            if eff.special(Special::Shatter) {
                                b.shatter = true;
                            }
                            if eff.special(Special::Permafrost) {
                                b.slow = b.slow.max(PERMAFROST_S);
                            }
                        }
                    }
                    self.events.push(Event::Froze {
                        x: centre.0,
                        y: centre.1,
                        radius: eff.range_cells,
                    });
                    // Frostbite / Ice Storm: the sneeze pops layers too.
                    if eff.freeze_damage > 0 {
                        for id in frozen {
                            for _ in 0..eff.freeze_damage {
                                self.pop(id);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Pop `layers` layers off one bloon at once (sniper shots, pecks,
    /// the Hissy Fit). Cracks the ice if it was frozen.
    fn hit_now(&mut self, id: u32, layers: u32) {
        for _ in 0..layers {
            let Some(b) = self.bloons.iter_mut().find(|b| b.id == id) else { break };
            let was_frozen = b.frozen > 0.0;
            self.pop(id);
            if was_frozen {
                if let Some(b) = self.bloons.iter_mut().find(|b| b.id == id) {
                    b.frozen = 0.0;
                    b.thaw_guard = THAW_GUARD_S;
                }
            }
        }
    }

    /// Pop one layer off a bloon. Pays $1, unless that layer grew back.
    /// A frozen bloon from a Shatter Ice Cat also pops the bloons around it.
    fn pop(&mut self, id: u32) {
        let shattered = self.pop_one(id);
        if let Some((x, y)) = shattered {
            let near: Vec<u32> = self
                .bloons
                .iter()
                .filter(|b| b.id != id)
                .filter(|b| {
                    let (bx, by) = b.position(&self.map);
                    (bx - x).hypot(by - y) <= SHATTER_RANGE
                })
                .map(|b| b.id)
                .collect();
            for n in near {
                self.pop_one(n);
            }
        }
    }

    /// Pop one layer. Returns where it was if it shattered.
    fn pop_one(&mut self, id: u32) -> Option<(f32, f32)> {
        let i = self.bloons.iter().position(|b| b.id == id)?;
        let (x, y) = self.pos(&self.bloons[i]);
        let tier = self.bloons[i].tier;
        let shatters = self.bloons[i].frozen > 0.0 && self.bloons[i].shatter;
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
                if tier == BloonTier::DinoNugget {
                    // KETCHUP: a puddle on the track, and nearby cats stop
                    // to lick it off.
                    self.events.push(Event::Splat { x, y });
                    self.puddles.push((x, y, PUDDLE_S));
                    for c in &mut self.cats {
                        let (cx, cy) = c.cat.centre();
                        if (cx - x).hypot(cy - y) <= SPLASH_RANGE {
                            c.stun = SPLASH_STUN_S;
                        }
                    }
                }
                // Big bloons split: release the rest just behind it.
                for (k, &t) in extra.iter().enumerate() {
                    let id = self.id();
                    let child = self.bloons[i].split_child(id, t, k);
                    self.bloons.push(child);
                }
            }
            crate::bloon::Popped::Damaged => {}
        }
        shatters.then_some((x, y))
    }

    fn move_projectiles(&mut self) {
        let mut done = Vec::new();
        // (bloon, layers, thaws it)
        let mut pops: Vec<(u32, u32, bool)> = Vec::new();
        // (x, y, radius, layers, fireworks, from cat)
        let mut blasts: Vec<(f32, f32, f32, u32, bool, u32)> = Vec::new();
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
                ProjectileKind::Dart | ProjectileKind::Star | ProjectileKind::Laser => {
                    let kind = if p.kind == ProjectileKind::Dart { CatKind::Dart } else { CatKind::Super };
                    let speed = match p.kind {
                        ProjectileKind::Dart => DART_SPEED,
                        ProjectileKind::Laser => LASER_SPEED,
                        _ => STAR_SPEED,
                    };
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
                                .filter(|b| b.0 != first && (can_hit(kind, b.3, b.4) || p.fur))
                                .filter(|b| (b.1 - tx).powi(2) + (b.2 - ty).powi(2) <= 0.75 * 0.75)
                                .take(extra)
                                .map(|b| b.0),
                        );
                        pops.extend(hits.into_iter().map(|h| (h, p.damage, false)));
                        done.push(p.id);
                    }
                }
                ProjectileKind::Fur | ProjectileKind::Spark => {
                    let speed = if p.kind == ProjectileKind::Fur { FUR_SPEED } else { SPARK_SPEED };
                    p.x += p.dx * speed * DT;
                    p.y += p.dy * speed * DT;
                    p.t -= DT;
                    if let Some(b) = positions.iter().find(|b| {
                        !p.hit.contains(&b.0)
                            && (can_hit(CatKind::Tack, b.3, b.4) || p.fur)
                            && (b.1 - p.x).powi(2) + (b.2 - p.y).powi(2) <= HIT_RADIUS * HIT_RADIUS
                    }) {
                        pops.push((b.0, p.damage, false));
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
                ProjectileKind::Bomb | ProjectileKind::Rocket => {
                    p.t += DT;
                    let flight = if p.kind == ProjectileKind::Rocket { ROCKET_FLIGHT_S } else { p.flight };
                    let f = (p.t / flight).min(1.0);
                    p.x = p.start.0 + (p.land.0 - p.start.0) * f;
                    p.y = p.start.1 + (p.land.1 - p.start.1) * f;
                    let (dx, dy) = (p.land.0 - p.start.0, p.land.1 - p.start.1);
                    let d = dx.hypot(dy).max(1e-4);
                    p.dx = dx / d;
                    p.dy = dy / d;
                    if f >= 1.0 {
                        blasts.push((p.land.0, p.land.1, 0.0, p.damage, false, p.from_cat));
                        done.push(p.id);
                    }
                }
                ProjectileKind::Bullet | ProjectileKind::Peck | ProjectileKind::Whip | ProjectileKind::Zap => {
                    p.t += DT;
                    if p.t >= BULLET_FLASH_S {
                        done.push(p.id);
                    }
                }
            }
        }
        self.projectiles.retain(|p| !done.contains(&p.id));

        for (x, y, _, layers, _, from) in blasts {
            let Some(eff) = self.cat_stats(from) else { continue };
            let r = eff.blast_radius.unwrap_or(1.5) * if eff.special(Special::RocketPaws) { ROCKET_BLAST } else { 1.0 };
            self.events.push(Event::Blast { x, y, radius: r });
            pops.extend(
                positions
                    .iter()
                    .filter(|b| can_hit(CatKind::Bomb, b.3, b.4) || eff.fur)
                    .filter(|b| (b.1 - x).powi(2) + (b.2 - y).powi(2) <= r * r)
                    .map(|b| (b.0, layers, true)),
            );
            if eff.special(Special::Fireworks) {
                for i in 0..8 {
                    let a = i as f32 / 8.0 * std::f32::consts::TAU;
                    let id = self.id();
                    self.projectiles.push(Projectile {
                        dx: a.cos(),
                        dy: a.sin(),
                        t: SPARK_RANGE / SPARK_SPEED,
                        pierce_left: 2,
                        ..Projectile::new(id, ProjectileKind::Spark, from, (x, y))
                    });
                }
            }
        }
        for (id, layers, thaws) in pops {
            for _ in 0..layers {
                // A frozen bloon hit by a blast thaws as it pops (after the
                // pop, so a Shatter freeze still shatters).
                self.pop(id);
                if thaws {
                    if let Some(b) = self.bloons.iter_mut().find(|b| b.id == id) {
                        b.frozen = 0.0;
                        b.thaw_guard = THAW_GUARD_S;
                    }
                }
            }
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
        assert!(g.place(CatKind::Dart, GridPos::new(2, 3)).is_some());
        assert!(g.place(CatKind::Dart, GridPos::new(2, 10)).is_some());
        assert_eq!(g.money, 150);
        run_round(&mut g);
        assert_eq!(g.lives, 2323, "no reds should escape");
        // 150 left + 12 pops + 100 bonus
        assert_eq!(g.money, 150 + 12 + 100);
    }

    #[test]
    fn cannot_place_on_path_or_overlap_or_broke() {
        let mut g = Game::new();
        assert!(g.place(CatKind::Dart, GridPos::new(1, 6)).is_none()); // on path
        assert!(g.place(CatKind::Dart, GridPos::new(2, 3)).is_some());
        assert!(g.place(CatKind::Dart, GridPos::new(3, 4)).is_none()); // overlaps
        assert!(g.place(CatKind::Super, GridPos::new(24, 15)).is_none()); // too expensive
    }

    #[test]
    fn upgrade_and_sell() {
        let mut g = Game::new();
        let id = g.place(CatKind::Dart, GridPos::new(2, 3)).unwrap();
        assert_eq!(g.upgrade(id, 1), Ok(()));
        let up = crate::upgrade::find(CatKind::Dart, 1, 1).unwrap().cost;
        assert_eq!(g.money, 650 - 250 - up);
        let value = ((250 + up) as f32 * crate::tower::SELL_RATE).round() as u32;
        assert_eq!(g.sell_value(id), value);
        assert!(g.sell(id));
        assert_eq!(g.money, 650 - 250 - up + value);
        assert!(g.cats.is_empty());
    }

    #[test]
    fn tack_bomb_ice_and_super_all_fire() {
        let mut g = Game::new();
        g.money = 100_000;
        g.place(CatKind::Tack, GridPos::new(2, 3)).unwrap();
        g.place(CatKind::Ice, GridPos::new(5, 4)).unwrap();
        g.place(CatKind::Bomb, GridPos::new(2, 10)).unwrap();
        g.place(CatKind::Super, GridPos::new(27, 4)).unwrap();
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
        let id = g.place(CatKind::Sniper, GridPos::new(25, 15)).unwrap();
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

    /// Buy a cat with these tiers on a clean board and return the game.
    fn with_cat(kind: CatKind, at: GridPos, p1: u8, p2: u8) -> (Game, u32) {
        let mut g = Game::new();
        g.money = 1_000_000;
        let id = g.place(kind, at).unwrap();
        for _ in 0..p1 {
            g.upgrade(id, 1).unwrap();
        }
        for _ in 0..p2 {
            g.upgrade(id, 2).unwrap();
        }
        (g, id)
    }

    fn bloon_at(g: &mut Game, tier: BloonTier, distance: f32) -> u32 {
        let id = g.id();
        let mut b = Bloon::new(id, tier);
        b.distance = distance;
        g.bloons.push(b);
        id
    }

    #[test]
    fn new_bloon_cards() {
        let g = Game::new();
        assert_eq!(g.new_bloon(1), Some((BloonTier::Red, false)));
        assert_eq!(g.new_bloon(2), None);
        assert_eq!(g.new_bloon(3), Some((BloonTier::Orange, false)));
        assert_eq!(g.new_bloon(27), Some((BloonTier::Black, false)));
        assert_eq!(g.new_bloon(40), Some((BloonTier::Blue, true)));   // first regrow bloons
        assert_eq!(g.new_bloon(50), Some((BloonTier::Ceramic, false)));
    }

    #[test]
    fn thawed_bloons_cant_be_refrozen_straight_away() {
        let (mut g, _) = with_cat(CatKind::Ice, GridPos::new(2, 3), 0, 0);
        let id = bloon_at(&mut g, BloonTier::Red, 3.0);
        let b = g.bloons.iter_mut().find(|b| b.id == id).unwrap();
        b.frozen = DT / 2.0;
        g.move_bloons();
        let b = g.bloons.iter().find(|b| b.id == id).unwrap();
        assert_eq!(b.frozen, 0.0);
        assert!(b.thaw_guard > 0.0);
        g.cats[0].cat.cooldown = 0.0;
        g.cats_attack();
        assert_eq!(g.bloons.iter().find(|b| b.id == id).unwrap().frozen, 0.0, "still guarded");
    }

    #[test]
    fn several_ice_cats_cant_hold_a_bloon_forever() {
        let (mut g, _) = with_cat(CatKind::Ice, GridPos::new(2, 3), 0, 0);
        g.money = 10_000;
        let spot = (0..g.map.width)
            .flat_map(|x| (0..g.map.height).map(move |y| GridPos::new(x, y)))
            .filter(|p| g.can_place(CatKind::Ice, *p).is_ok())
            .min_by_key(|p| (p.x - 2).abs() + (p.y - 2).abs())
            .unwrap();
        g.place(CatKind::Ice, spot).unwrap();
        let id = bloon_at(&mut g, BloonTier::Red, 3.0);
        let start = g.bloons.iter().find(|b| b.id == id).unwrap().distance;
        g.phase = Phase::Playing;
        for _ in 0..(60 * 20) {
            g.cats_attack();
            g.move_bloons();
            if g.bloons.iter().all(|b| b.id != id) {
                return; // it got away (or popped): fine
            }
        }
        let now = g.bloons.iter().find(|b| b.id == id).unwrap().distance;
        assert!(now > start + 1.0, "stuck at {now} from {start}");
    }

    #[test]
    fn placing_near_yarn_shows_bigger_range() {
        let (mut g, _) = with_cat(CatKind::Yarn, GridPos::new(2, 3), 0, 0);
        let base = CatKind::Dart.stats().range_cells;
        let near = (0..g.map.width)
            .flat_map(|x| (0..g.map.height).map(move |y| GridPos::new(x, y)))
            .find(|p| g.can_place(CatKind::Dart, *p).is_ok() && (p.x - 2).abs() + (p.y - 2).abs() <= 2)
            .unwrap();
        assert!((g.range_at(CatKind::Dart, near) - base * YARN_RANGE).abs() < 1e-4);
        assert_eq!(g.range_at(CatKind::Dart, GridPos::new(28, 15)), base);
        let id = g.place(CatKind::Dart, near).unwrap();
        assert_eq!(g.cat_stats(id).unwrap().range_cells, g.range_at(CatKind::Dart, near));
    }

    #[test]
    fn targeting_picks_first_last_strong() {
        for (how, want) in [(Targeting::First, 3), (Targeting::Last, 0), (Targeting::Strong, 1)] {
            let (mut g, id) = with_cat(CatKind::Dart, GridPos::new(2, 3), 0, 0);
            assert!(g.set_target(id, how));
            let ids: Vec<u32> = [(BloonTier::Red, 3.0), (BloonTier::Blue, 4.0), (BloonTier::Red, 5.0), (BloonTier::Red, 6.0)]
                .iter()
                .map(|&(t, d)| bloon_at(&mut g, t, d))
                .collect();
            g.cats_attack();
            assert_eq!(g.projectiles[0].target, Some(ids[want]), "{how:?}");
        }
        let (mut g, id) = with_cat(CatKind::Tack, GridPos::new(2, 3), 0, 0);
        assert!(!g.set_target(id, Targeting::Last));
        g.cats.clear();
        let text = "catpop1|3|100|50|";
        assert!(Game::from_save(text).is_some());
    }

    #[test]
    fn triple_darts_throw_three() {
        let (mut g, _) = with_cat(CatKind::Dart, GridPos::new(2, 3), 0, 3);
        for d in [3.0, 4.0, 5.0, 6.0] {
            bloon_at(&mut g, BloonTier::Red, d);
        }
        g.cats_attack();
        let darts = g.projectiles.iter().filter(|p| p.kind == ProjectileKind::Dart).count();
        assert_eq!(darts, 3);
    }

    #[test]
    fn hissy_fit_pops_everything_in_range() {
        let (mut g, _) = with_cat(CatKind::Tack, GridPos::new(2, 3), 3, 0);
        for d in [6.0, 7.0, 8.0] {
            bloon_at(&mut g, BloonTier::Red, d);
        }
        g.cats_attack();
        assert!(g.bloons.is_empty(), "left: {:?}", g.bloons.len());
    }

    #[test]
    fn frostbite_pops_and_permafrost_slows() {
        let (mut g, _) = with_cat(CatKind::Ice, GridPos::new(2, 3), 1, 3);
        let id = bloon_at(&mut g, BloonTier::Green, 7.0);
        g.cats_attack();
        let b = g.bloons.iter().find(|b| b.id == id).unwrap();
        assert_eq!(b.tier, BloonTier::Yellow);
        assert!(b.frozen > 0.0 && b.slow > 0.0);
    }

    #[test]
    fn shatter_pops_neighbours() {
        let (mut g, _) = with_cat(CatKind::Ice, GridPos::new(2, 3), 3, 0);
        let a = bloon_at(&mut g, BloonTier::Black, 7.0);
        let b = bloon_at(&mut g, BloonTier::Black, 7.5);
        g.cats_attack(); // freezes (and Ice Storm pops 2 layers each, with shatter)
        let before: Vec<BloonTier> = g.bloons.iter().map(|x| x.tier).collect();
        g.pop(a);
        let nb = g.bloons.iter().find(|x| x.id == b).unwrap().tier;
        assert!(nb < before[1], "neighbour popped too");
    }

    #[test]
    fn woodpecker_pecks_fast_and_goose_honks() {
        let (mut g, _) = with_cat(CatKind::Super, GridPos::new(2, 3), 2, 3);
        bloon_at(&mut g, BloonTier::Ceramic, 6.0);
        for _ in 0..60 {
            g.cats_attack();
        }
        // ~40 pecks in a second: the 10-hit shell is long gone.
        assert!(g.bloons.iter().all(|b| b.tier != BloonTier::Ceramic));
        let (mut g, _) = with_cat(CatKind::Super, GridPos::new(2, 3), 3, 2);
        bloon_at(&mut g, BloonTier::FishBlimp, 6.0);
        let mut honked = false;
        for _ in 0..600 {
            g.cats_attack();
            honked |= g.events.iter().any(|e| matches!(e, Event::Honk { .. }));
        }
        assert!(honked);
    }

    #[test]
    fn fireworks_and_rockets() {
        let (mut g, _) = with_cat(CatKind::Bomb, GridPos::new(2, 3), 3, 2);
        bloon_at(&mut g, BloonTier::Red, 7.0);
        g.cats_attack();
        for _ in 0..40 {
            g.move_projectiles();
        }
        assert!(g.events.iter().any(|e| matches!(e, Event::Blast { .. })));
        let (mut g, _) = with_cat(CatKind::Bomb, GridPos::new(2, 3), 2, 3);
        bloon_at(&mut g, BloonTier::Red, 7.0);
        g.cats_attack();
        assert!(g.projectiles.iter().any(|p| p.kind == ProjectileKind::Rocket));
    }

    #[test]
    fn whip_cracks_and_lightning_jumps() {
        let (mut g, _) = with_cat(CatKind::Whip, GridPos::new(2, 3), 2, 0);
        for d in [6.0, 6.3, 8.5, 10.5, 12.5] {
            bloon_at(&mut g, BloonTier::Red, d);
        }
        g.cats_attack();
        // 4 from Leather Lash around the target, the rest by lightning
        assert!(g.bloons.len() <= 1, "left {}", g.bloons.len());
        assert!(g.projectiles.iter().any(|p| p.kind == ProjectileKind::Zap));
    }

    #[test]
    fn yarn_ball_boosts_nearby_cats_without_stacking() {
        let mut g = Game::new();
        g.money = 1_000_000;
        let dart = g.place(CatKind::Dart, GridPos::new(2, 3)).unwrap();
        let base = g.cat_stats(dart).unwrap();
        let y1 = g.place(CatKind::Yarn, GridPos::new(4, 3)).unwrap();
        let boosted = g.cat_stats(dart).unwrap();
        assert!((boosted.range_cells / base.range_cells - YARN_RANGE).abs() < 1e-4);
        for _ in 0..2 {
            g.upgrade(y1, 1).unwrap();
            g.upgrade(y1, 2).unwrap();
        }
        let e = g.cat_stats(dart).unwrap();
        assert_eq!((e.pierce, e.damage), (base.pierce + 1, base.damage + 1));
        assert!((base.attack_interval_s / e.attack_interval_s - ZOOMIES_SPEED).abs() < 1e-3);
        // a second Yarn Ball Cat changes nothing
        g.place(CatKind::Yarn, GridPos::new(2, 5)).unwrap();
        assert_eq!(g.cat_stats(dart).unwrap(), e);
        // Fur-ocious lets the dart cat target a frozen bloon
        g.upgrade(y1, 1).unwrap();
        assert!(g.cat_stats(dart).unwrap().fur);
    }

    #[test]
    fn dino_nugget_bursts_into_fish_with_ketchup() {
        let (mut g, cat) = with_cat(CatKind::Dart, GridPos::new(2, 3), 0, 0);
        let id = bloon_at(&mut g, BloonTier::DinoNugget, 6.0);
        for _ in 0..700 {
            g.pop(id);
        }
        let fish = g.bloons.iter().filter(|b| b.tier == BloonTier::FishBlimp).count();
        assert_eq!(fish, 4);
        assert!(g.events.iter().any(|e| matches!(e, Event::Splat { .. })));
        assert_eq!(g.puddles.len(), 1);
        assert!(g.cat(cat).unwrap().stun > 0.0, "cat next to it got ketchup on it");
    }

    #[test]
    fn dino_nugget_roars_and_stomps() {
        let (mut g, _) = with_cat(CatKind::Dart, GridPos::new(2, 3), 0, 0);
        bloon_at(&mut g, BloonTier::DinoNugget, 6.0);
        let r = bloon_at(&mut g, BloonTier::Red, 6.5);
        for _ in 0..(ROAR_EVERY_S / DT) as usize + 2 {
            g.boss_tricks();
        }
        assert!(g.bloons.iter().find(|b| b.id == r).unwrap().rush > 0.0);
        assert!(g.events.iter().any(|e| matches!(e, Event::Stomp { .. })));
    }

    #[test]
    fn save_and_resume() {
        let mut g = Game::new();
        g.money = 5000;
        let spot = (0..g.map.width)
            .flat_map(|x| (0..g.map.height).map(move |y| GridPos::new(x, y)))
            .find(|p| g.can_place(CatKind::Dart, *p).is_ok())
            .unwrap();
        let id = g.place(CatKind::Dart, spot).unwrap();
        g.upgrade(id, 2).unwrap();
        g.round = 7;
        g.lives = 2000;
        let text = g.save_text();
        let h = Game::from_save(&text).expect("loads");
        assert_eq!(h.save_text(), text);
        assert_eq!((h.round, h.money, h.lives), (7, g.money, 2000));
        assert_eq!(h.cats[0].bought, g.cats[0].bought);
        assert!(Game::from_save("nonsense").is_none());
        assert!(Game::from_save("catpop1|99|0|1|").is_none());
    }
}
