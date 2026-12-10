//! Godot bindings: exposes the Rust game as a `CatGame` class that GDScript
//! drives. All game rules live in `catpop_core`; this file only converts
//! data to and from Godot types.

use catpop_core::{BloonTier, CatKind, Event, Game, GridPos, Phase, ProjectileKind};
use godot::prelude::*;

struct CatPopExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CatPopExtension {}

const KINDS: [CatKind; 8] = CatKind::ALL;

fn kind(i: i64) -> Option<CatKind> {
    KINDS.get(i as usize).copied()
}

fn kind_index(k: CatKind) -> i64 {
    KINDS.iter().position(|x| *x == k).unwrap_or(0) as i64
}

fn tier_index(t: BloonTier) -> i64 {
    BloonTier::ALL.iter().position(|x| *x == t).unwrap_or(0) as i64
}

#[derive(GodotClass)]
#[class(base = RefCounted, init)]
pub struct CatGame {
    game: Game,
    base: Base<RefCounted>,
}

#[godot_api]
impl CatGame {
    /// Fixed simulation step, in seconds.
    #[func]
    fn step_seconds(&self) -> f32 {
        catpop_core::DT
    }

    #[func]
    fn reset(&mut self) {
        self.game = Game::new();
    }

    /// Advance the simulation by `steps` fixed steps.
    #[func]
    fn advance(&mut self, steps: i64) {
        for _ in 0..steps.max(0) {
            self.game.step();
        }
    }

    // ---- Map ------------------------------------------------------------

    #[func]
    fn map_width(&self) -> i64 {
        self.game.map.width as i64
    }

    #[func]
    fn map_height(&self) -> i64 {
        self.game.map.height as i64
    }

    /// Route cell centres, in cell units.
    #[func]
    fn route(&self) -> PackedVector2Array {
        self.game
            .map
            .route
            .iter()
            .map(|p| Vector2::new(p.x as f32 + 0.5, p.y as f32 + 0.5))
            .collect()
    }

    // ---- Status ---------------------------------------------------------

    #[func]
    fn money(&self) -> i64 {
        self.game.money as i64
    }

    #[func]
    fn lives(&self) -> i64 {
        self.game.lives as i64
    }

    /// The round playing now, or the next one when idle.
    #[func]
    fn round(&self) -> i64 {
        self.game.round.min(self.game.total_rounds()) as i64
    }

    #[func]
    fn total_rounds(&self) -> i64 {
        self.game.total_rounds() as i64
    }

    /// The game as save text, for between rounds.
    #[func]
    fn save_text(&self) -> GString {
        GString::from(self.game.save_text().as_str())
    }

    /// Resume from save text. False if it was damaged or out of date.
    #[func]
    fn load_save(&mut self, text: GString) -> bool {
        match Game::from_save(&text.to_string()) {
            Some(g) => {
                self.game = g;
                true
            }
            None => false,
        }
    }

    /// The bloon round `n` brings in for the first time: tier, +16 for
    /// regrow, or -1 if none.
    #[func]
    fn new_bloon(&self, n: i64) -> i64 {
        match self.game.new_bloon(n as u32) {
            Some((t, regrow)) => t as i64 + if regrow { 16 } else { 0 },
            None => -1,
        }
    }

    /// Pre-round comment for round `n` (empty if none).
    #[func]
    fn round_comment(&self, n: i64) -> GString {
        let s = self
            .game
            .rounds
            .iter()
            .find(|r| r.number as i64 == n)
            .and_then(|r| r.comment.clone())
            .unwrap_or_default();
        GString::from(s.as_str())
    }

    /// 0 idle, 1 playing, 2 won, 3 lost.
    #[func]
    fn phase(&self) -> i64 {
        match self.game.phase {
            Phase::Idle => 0,
            Phase::Playing => 1,
            Phase::Won => 2,
            Phase::Lost => 3,
        }
    }

    /// Upcoming groups as [tier, count, tier, count, ...].
    #[func]
    fn upcoming(&self) -> PackedInt32Array {
        let mut out = PackedInt32Array::new();
        if let Some(r) = self.game.upcoming() {
            for (tier, count, regrow) in r.groups.iter().flat_map(|g| g.counts().into_iter().map(|(t, c)| (t, c, g.regrow))) {
                // tier + 16 marks a Regrow bloon
                out.push(tier_index(tier) as i32 + if regrow { 16 } else { 0 });
                out.push(count as i32);
            }
        }
        out
    }

    // ---- Shop and cats --------------------------------------------------

    #[func]
    fn cat_cost(&self, k: i64) -> i64 {
        kind(k).map_or(0, |k| k.stats().cost as i64)
    }

    #[func]
    fn cat_range(&self, k: i64) -> f32 {
        kind(k).map_or(0.0, |k| k.stats().range_cells)
    }

    /// Range a cat would have placed at (x, y), with any Yarn Ball Cat boost.
    #[func]
    fn cat_range_at(&self, k: i64, x: i64, y: i64) -> f32 {
        kind(k).map_or(0.0, |k| self.game.range_at(k, GridPos::new(x as i32, y as i32)))
    }

    #[func]
    fn can_place(&self, k: i64, x: i64, y: i64) -> bool {
        kind(k).is_some_and(|k| {
            self.game.affordable(k) && self.game.can_place(k, GridPos::new(x as i32, y as i32)).is_ok()
        })
    }

    /// Whether a 2x2 tile at (x, y) is free grass, ignoring money.
    #[func]
    fn tile_free(&self, x: i64, y: i64) -> bool {
        self.game.can_place(CatKind::Dart, GridPos::new(x as i32, y as i32)).is_ok()
    }

    /// Place a cat; returns its id, or 0 if it can't go there.
    #[func]
    fn place(&mut self, k: i64, x: i64, y: i64) -> i64 {
        kind(k)
            .and_then(|k| self.game.place(k, GridPos::new(x as i32, y as i32)))
            .map_or(0, |id| id as i64)
    }

    /// Testing only: jump to a round with some money (used by tests/screens.gd).
    #[func]
    fn debug_jump(&mut self, round: i64, money: i64) {
        self.game.round = round.clamp(1, self.game.rounds.len() as i64) as u32;
        self.game.money = money.max(0) as u32;
    }

    /// Id of the cat covering cell (x, y), or 0.
    #[func]
    fn cat_at(&self, x: i64, y: i64) -> i64 {
        self.game.cat_at(GridPos::new(x as i32, y as i32)).map_or(0, |i| i as i64)
    }

    /// Placed cats as [id, kind, tile_x, tile_y, aim, path1_tier, path2_tier, range, cooldown_frac] per cat.
    #[func]
    fn cats(&self) -> PackedFloat32Array {
        let mut out = PackedFloat32Array::new();
        for c in &self.game.cats {
            let eff = self.game.cat_stats(c.id).unwrap();
            let base = c.cat.kind.stats().attack_interval_s;
            out.push(c.id as f32);
            out.push(kind_index(c.cat.kind) as f32);
            out.push(c.cat.at.x as f32);
            out.push(c.cat.at.y as f32);
            out.push(c.aim);
            out.push(c.bought.p1 as f32);
            out.push(c.bought.p2 as f32);
            out.push(eff.range_cells);
            out.push(if base > 0.0 { (c.cat.cooldown / eff.attack_interval_s.max(1e-3)).min(1.0) } else { 0.0 });
        }
        out
    }

    /// Upgrade info for a cat kind: [name, effect, cost] for path 1 tiers
    /// 1-3, then path 2 tiers 1-3 (18 strings).
    #[func]
    fn upgrade_info(&self, k: i64) -> PackedStringArray {
        let mut out = PackedStringArray::new();
        let Some(k) = kind(k) else { return out };
        for path in 1..=2u8 {
            for tier in 1..=3u8 {
                let (n, d, c) = catpop_core::upgrade::find(k, path, tier)
                    .map_or((String::new(), String::new(), 0), |u| (u.name.clone(), u.describe(), u.cost));
                out.push(&GString::from(n.as_str()));
                out.push(&GString::from(d.as_str()));
                out.push(&GString::from(c.to_string().as_str()));
            }
        }
        out
    }

    /// The cat's targeting: 0 First, 1 Last, 2 Close, 3 Strong; -1 if it
    /// has no choice (Tack, Ice, Yarn).
    #[func]
    fn cat_target(&self, id: i64) -> i64 {
        match self.game.cat(id as u32) {
            Some(c) if catpop_core::has_targeting(c.cat.kind) => c.target.index() as i64,
            _ => -1,
        }
    }

    #[func]
    fn set_target(&mut self, id: i64, t: i64) -> bool {
        match catpop_core::Targeting::ALL.get(t as usize) {
            Some(&t) => self.game.set_target(id as u32, t),
            None => false,
        }
    }

    /// Buy the next tier on path 1 or 2.
    #[func]
    fn upgrade(&mut self, id: i64, path: i64) -> bool {
        self.game.upgrade(id as u32, path as u8).is_ok()
    }

    #[func]
    fn sell_value(&self, id: i64) -> i64 {
        self.game.sell_value(id as u32) as i64
    }

    #[func]
    fn sell(&mut self, id: i64) -> bool {
        self.game.sell(id as u32)
    }

    #[func]
    fn start_round(&mut self) -> bool {
        self.game.start_round()
    }

    // ---- Moving things --------------------------------------------------

    /// Bloons as [x, y, tier, flags, hp_fraction, heading] per bloon, in cell
    /// units. flags: 1 frozen, 2 regrow. heading in radians.
    #[func]
    fn bloons(&self) -> PackedFloat32Array {
        let mut out = PackedFloat32Array::new();
        for b in &self.game.bloons {
            let (x, y) = b.position(&self.game.map);
            out.push(x);
            out.push(y);
            out.push(tier_index(b.tier) as f32);
            // flags: 1 = frozen, 2 = regrow
            out.push(f32::from(u8::from(b.frozen > 0.0) + 2 * u8::from(b.is_regrow())));
            out.push(b.hp_fraction());
            out.push(b.heading(&self.game.map));
        }
        out
    }

    /// Projectiles as [kind, x, y, dx, dy, bomb_progress] each.
    /// kind: 0 dart, 1 star, 2 fur, 3 bomb.
    #[func]
    fn projectiles(&self) -> PackedFloat32Array {
        let mut out = PackedFloat32Array::new();
        for p in &self.game.projectiles {
            out.push(match p.kind {
                ProjectileKind::Dart => 0.0,
                ProjectileKind::Star => 1.0,
                ProjectileKind::Fur => 2.0,
                ProjectileKind::Bomb => 3.0,
                ProjectileKind::Bullet => 4.0,
                ProjectileKind::Laser => 5.0,
                ProjectileKind::Spark => 6.0,
                ProjectileKind::Rocket => 7.0,
                ProjectileKind::Peck => 8.0,
                ProjectileKind::Whip => 9.0,
                ProjectileKind::Zap => 10.0,
            });
            out.push(p.x);
            out.push(p.y);
            out.push(p.dx);
            out.push(p.dy);
            out.push(p.bomb_progress());
        }
        out
    }

    /// Events since the last call, as dictionaries with a "type" key.
    #[func]
    fn take_events(&mut self) -> VarArray {
        let mut out = VarArray::new();
        for e in self.game.events.drain(..) {
            let d: VarDictionary = match e {
                Event::RoundStarted { round, comment } => vdict! {
                    "type" => "round_started", "round" => round as i64,
                    "comment" => comment.unwrap_or_default(),
                },
                Event::RoundCleared { round, bonus } => vdict! {
                    "type" => "round_cleared", "round" => round as i64, "bonus" => bonus as i64,
                },
                Event::Attacked { cat, kind } => vdict! {
                    "type" => "attacked", "cat" => cat as i64, "kind" => kind_index(kind),
                },
                Event::Popped { x, y, tier } => vdict! {
                    "type" => "popped", "x" => x, "y" => y, "tier" => tier_index(tier),
                },
                Event::Froze { x, y, radius } => vdict! {
                    "type" => "froze", "x" => x, "y" => y, "radius" => radius,
                },
                Event::Blast { x, y, radius } => vdict! {
                    "type" => "blast", "x" => x, "y" => y, "radius" => radius,
                },
                Event::Hiss { x, y, radius } => vdict! {
                    "type" => "hiss", "x" => x, "y" => y, "radius" => radius,
                },
                Event::Honk { cat } => vdict! { "type" => "honk", "cat" => cat as i64 },
                Event::Roar { x, y } => vdict! { "type" => "roar", "x" => x, "y" => y },
                Event::Stomp { x, y } => vdict! { "type" => "stomp", "x" => x, "y" => y },
                Event::Splat { x, y } => vdict! { "type" => "splat", "x" => x, "y" => y },
                Event::Escaped { tier, lives_lost } => vdict! {
                    "type" => "escaped", "tier" => tier_index(tier), "lives_lost" => lives_lost as i64,
                },
                Event::Won => vdict! { "type" => "won" },
                Event::Lost => vdict! { "type" => "lost" },
            };
            out.push(&d.to_variant());
        }
        out
    }
}
