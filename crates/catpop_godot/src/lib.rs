//! Godot bindings: exposes the Rust game as a `CatGame` class that GDScript
//! drives. All game rules live in `catpop_core`; this file only converts
//! data to and from Godot types.

use catpop_core::upgrade::all_upgrades;
use catpop_core::{BloonTier, CatKind, Event, Game, GridPos, Phase, ProjectileKind};
use godot::prelude::*;

struct CatPopExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CatPopExtension {}

const KINDS: [CatKind; 5] = CatKind::ALL;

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
            for g in &r.groups {
                out.push(tier_index(g.tier) as i32);
                out.push(g.count as i32);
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

    /// Id of the cat covering cell (x, y), or 0.
    #[func]
    fn cat_at(&self, x: i64, y: i64) -> i64 {
        self.game.cat_at(GridPos::new(x as i32, y as i32)).map_or(0, |i| i as i64)
    }

    /// Placed cats as [id, kind, tile_x, tile_y, aim, slot1, slot2, range, cooldown_frac] per cat.
    #[func]
    fn cats(&self) -> PackedFloat32Array {
        let mut out = PackedFloat32Array::new();
        for c in &self.game.cats {
            let eff = c.stats();
            let base = c.cat.kind.stats().attack_interval_s;
            out.push(c.id as f32);
            out.push(kind_index(c.cat.kind) as f32);
            out.push(c.cat.at.x as f32);
            out.push(c.cat.at.y as f32);
            out.push(c.aim);
            out.push(c.bought.slot1 as i32 as f32);
            out.push(c.bought.slot2 as i32 as f32);
            out.push(eff.range_cells);
            out.push(if base > 0.0 { (c.cat.cooldown / eff.attack_interval_s.max(1e-3)).min(1.0) } else { 0.0 });
        }
        out
    }

    /// Upgrade info for a cat kind: [name1, effect1, cost1, name2, effect2, cost2].
    #[func]
    fn upgrade_info(&self, k: i64) -> PackedStringArray {
        let mut out = PackedStringArray::new();
        let Some(k) = kind(k) else { return out };
        if !k.stats().upgradable {
            return out;
        }
        let ups = all_upgrades();
        for slot in [1u8, 2] {
            if let Some(u) = ups.iter().find(|u| u.kind == k && u.slot == slot) {
                out.push(&GString::from(u.name.as_str()));
                out.push(&GString::from(describe(u).as_str()));
                out.push(&GString::from(u.cost.to_string().as_str()));
            }
        }
        out
    }

    #[func]
    fn upgrade(&mut self, id: i64, slot: i64) -> bool {
        self.game.upgrade(id as u32, slot as u8).is_ok()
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

    /// Bloons as [x, y, tier, frozen(0/1)] per bloon, in cell units.
    #[func]
    fn bloons(&self) -> PackedFloat32Array {
        let mut out = PackedFloat32Array::new();
        for b in &self.game.bloons {
            let (x, y) = b.position(&self.game.map);
            out.push(x);
            out.push(y);
            out.push(tier_index(b.tier) as f32);
            out.push(if b.frozen > 0.0 { 1.0 } else { 0.0 });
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

fn describe(u: &catpop_core::Upgrade) -> String {
    use catpop_core::upgrade::{Change, Stat};
    let what = match u.stat {
        Stat::Pierce => "pierce",
        Stat::Range => "range",
        Stat::AttackInterval => "attack speed",
        Stat::Freeze => "freeze time",
        Stat::BlastRadius => "blast size",
    };
    match (u.stat, u.change) {
        (Stat::Pierce, Change::Set(v)) => format!("Pops {} bloons", v as i32),
        (Stat::AttackInterval, Change::Multiply(v)) => {
            format!("+{}% attack speed", ((1.0 / v - 1.0) * 100.0).round() as i32)
        }
        (_, Change::Multiply(v)) => format!("+{}% {what}", ((v - 1.0) * 100.0).round() as i32),
        (_, Change::Set(v)) => format!("{what} {v}"),
    }
}
