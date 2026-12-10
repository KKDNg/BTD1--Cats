//! Balance bot: a simple computer player for BTD1--Cats.
//!
//! It is not a great player, just a sensible one. Before each round (and
//! every couple of seconds during it) it spends its money on whatever gives
//! the most popping power per coin: a new cat on the best free spot, or an
//! upgrade on a cat it already has. If the best option is too expensive it
//! saves up for it instead of buying something worse.
//!
//! "Popping power" is rough on purpose: attacks per second x bloons hit per
//! attack x how much track the cat can reach (with diminishing returns).
//! When the map is full it sells its weakest cat to make room for a Super
//! Cat, as a real player would.
//! The bot never buys Ice Cats, because frozen bloons can only be popped by
//! bombs and a simple player would freeze its own darts out of work, or
//! Yarn Ball Cats (support only). It doesn't save for anything more than
//! twice the money it has, and never saves with no cats out.

use catpop_core::upgrade::{self, effective, Effective};
use catpop_core::{Bought, CatKind, Game, GridPos, Phase, DT};

/// The cats the bot will buy.
/// How much single-target damage counts next to crowd popping.
const BOSS_WEIGHT: f32 = 0.0;   // off: it made the bot worse overall (try BOT_BOSS=3)
/// Saves for something only if it beats what's affordable by this much.
const SAVE_FOR: f32 = 0.0;   // 0 = always save up for the best thing

fn env_or(name: &str, default: f32) -> f32 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}
fn save_for() -> f32 {
    static V: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *V.get_or_init(|| env_or("BOT_SAVE_FOR", SAVE_FOR))
}
fn boss_weight() -> f32 {
    static V: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *V.get_or_init(|| env_or("BOT_BOSS", BOSS_WEIGHT))
}

const KINDS: [CatKind; 5] = [CatKind::Dart, CatKind::Tack, CatKind::Bomb, CatKind::Super, CatKind::Sniper];

/// BOT_ONLY=Dart (or Tack, Ice, Bomb, Super, Sniper, or a pair such as
/// Ice,Bomb): buy only those cats, to compare cats with each other.
/// Unset: the usual mix.
fn kinds() -> Vec<CatKind> {
    static V: std::sync::OnceLock<Vec<CatKind>> = std::sync::OnceLock::new();
    V.get_or_init(|| match std::env::var("BOT_ONLY") {
        Ok(names) => CatKind::SHOP
            .into_iter()
            .filter(|k| names.split(',').any(|n| format!("{k:?}").eq_ignore_ascii_case(n.trim())))
            .collect(),
        Err(_) => KINDS.to_vec(),
    })
    .clone()
}

/// How the bot did in one round.
#[derive(Debug, Clone)]
pub struct RoundReport {
    pub round: u32,
    pub lives_lost: u32,
    pub lives: u32,
    pub money: u32,
    pub cats: usize,
    pub seconds: f32,
    pub game_over: bool,
}

pub struct Bot {
    /// Points every quarter cell along the track.
    samples: Vec<(f32, f32)>,
    /// Every top-left cell a 2x2 cat could sit on.
    tiles: Vec<GridPos>,
}

#[derive(Clone, Copy)]
enum Action {
    Place(CatKind, GridPos),
    Upgrade(u32, u8),
    /// Sell this cat and put a Super Cat in its spot.
    ReplaceWithSuper(u32),
}

impl Bot {
    pub fn new(g: &Game) -> Self {
        let len = g.map.route_length();
        let mut samples = Vec::new();
        let mut d = 0.25;
        while d < len {
            samples.push(g.map.point_at(d));
            d += 0.25;
        }
        let mut tiles = Vec::new();
        for y in 0..g.map.height - 1 {
            for x in 0..g.map.width - 1 {
                tiles.push(GridPos { x, y });
            }
        }
        Bot { samples, tiles }
    }

    /// Cells of track within `r` of `c`.
    fn track_in_range(&self, c: (f32, f32), r: f32) -> f32 {
        let r2 = r * r;
        let n = self.samples.iter().filter(|(x, y)| (x - c.0).powi(2) + (y - c.1).powi(2) <= r2).count();
        n as f32 * 0.25
    }

    /// Rough attack power per second: bloons popped if there were always
    /// targets, plus a bonus for hitting one big bloon hard.
    fn power(kind: CatKind, e: &Effective) -> f32 {
        use catpop_core::Special as S;
        let d = e.damage as f32;
        let per_attack = match kind {
            CatKind::Dart => e.pierce as f32 * d * if e.special(S::TripleDarts) { 2.5 } else { 1.0 },
            CatKind::Super if e.special(S::SuperWoodpecker) => d * 0.025f32.recip() * e.attack_interval_s,
            CatKind::Super => e.pierce as f32 * d,
            // 8 fur spikes, but only a few point at the track
            CatKind::Tack if e.special(S::HissyFit) => 6.0 * d,
            CatKind::Tack => 8.0 * e.pierce as f32 * d * 0.35 * if e.special(S::ScaredyCat) { 2.0 } else { 1.0 },
            // a blast catches a few bloons, more with a bigger blast
            CatKind::Bomb => {
                3.0 * d * (e.blast_radius.unwrap_or(1.5) / 1.5).powi(2) * if e.special(S::Fireworks) { 1.6 } else { 1.0 }
            }
            // a sneeze pops every bloon around it once Frostbite is bought;
            // before that the Ice Cat only slows them, worth a little
            CatKind::Ice if e.freeze_damage > 0 => 4.0 * e.freeze_damage as f32,
            CatKind::Ice => 0.6,
            CatKind::Sniper => d,
            CatKind::Whip => {
                let jumps = if e.special(S::ThunderCrack) { 10.0 } else if e.special(S::LightningLash) { 6.0 } else { 0.0 };
                (e.pierce as f32 + jumps * 0.5) * d * if e.special(S::DoubleWhip) { 2.0 } else { 1.0 }
            }
            CatKind::Yarn => 0.0,
        };
        // Hits on one bloon per attack: what matters against Ceramics and
        // Fish Blimps, where pierce and splash don't help much.
        let single = match kind {
            CatKind::Dart if e.special(S::TripleDarts) => 3.0 * d,
            CatKind::Ice | CatKind::Yarn => 0.0,
            _ => d,
        };
        (per_attack + boss_weight() * single) / e.attack_interval_s
    }

    /// Rough popping power of a cat of `kind` with stats `e` at `centre`.
    fn worth(&self, kind: CatKind, e: &Effective, centre: (f32, f32)) -> f32 {
        let reach = self.track_in_range(centre, e.range_cells);
        // more track helps, but a cat can only throw so fast
        Self::power(kind, e) * 6.0 * (1.0 - (-reach / 6.0).exp())
    }

    fn best_action(&self, g: &Game) -> Option<(u32, Action)> {
        // Best value per coin overall, and best among what we can afford now.
        let money = g.money;
        let mut best: Option<(f32, u32, Action)> = None;
        let mut best_now: Option<(f32, u32, Action)> = None;
        let mut consider = |value: f32, cost: u32, a: Action| {
            if value > 0.0 && best.as_ref().is_none_or(|b| value > b.0) {
                best = Some((value, cost, a));
            }
            if value > 0.0 && cost <= money && best_now.as_ref().is_none_or(|b| value > b.0) {
                best_now = Some((value, cost, a));
            }
        };
        // With a pair in BOT_ONLY, keep the counts even: a cat of one kind
        // only once the other kind has caught up.
        let ks = kinds();
        let count = |k: CatKind| g.cats.iter().filter(|c| c.cat.kind == k).count();
        let fewest = ks.iter().map(|&k| count(k)).min().unwrap_or(0);
        for kind in ks.iter().copied() {
            if ks.len() > 1 && count(kind) > fewest {
                continue;
            }
            let base = kind.stats();
            let e = effective(&base, Bought::default());
            let mut spot: Option<(f32, GridPos)> = None;
            for &t in &self.tiles {
                if g.can_place(kind, t).is_ok() {
                    let w = self.worth(kind, &e, (t.x as f32 + 1.0, t.y as f32 + 1.0));
                    if spot.is_none_or(|s| w > s.0) {
                        spot = Some((w, t));
                    }
                }
            }
            if let Some((w, t)) = spot {
                consider(w / base.cost as f32, base.cost, Action::Place(kind, t));
            } else if kind == CatKind::Super {
                // No room left: swap out the cat that does least for a Super.
                let e = effective(&base, Bought::default());
                for c in g.cats.iter().filter(|c| c.cat.kind != CatKind::Super) {
                    let centre = c.cat.centre();
                    let gain = self.worth(kind, &e, centre) - self.worth(c.cat.kind, &c.stats(), centre);
                    let net = base.cost.saturating_sub(g.sell_value(c.id)).max(1);
                    consider(gain / net as f32, net, Action::ReplaceWithSuper(c.id));
                }
            }
        }
        for c in &g.cats {
            let base = c.cat.kind.stats();
            if !base.upgradable || c.cat.kind == CatKind::Ice {
                continue;
            }
            for slot in 1..=2u8 {
                if c.bought.blocked(slot).is_some() {
                    continue;
                }
                let next = c.bought.tier(slot) + 1;
                let Some(up) = upgrade::find(c.cat.kind, slot, next) else {
                    continue;
                };
                let mut after = c.bought;
                if slot == 1 { after.p1 = next } else { after.p2 = next }
                let centre = c.cat.centre();
                let gain = self.worth(c.cat.kind, &effective(&base, after), centre)
                    - self.worth(c.cat.kind, &effective(&base, c.bought), centre);
                consider(gain / up.cost as f32, up.cost, Action::Upgrade(c.id, slot));
            }
        }
        // Save up for the best thing only if it's much better than anything
        // affordable right now.
        // Never save with no cats out (there'd be no pops to earn from), and
        // don't save for something more than twice what we have: a real
        // player buys what helps now.
        let within_reach = |b: &(f32, u32, Action)| !g.cats.is_empty() && b.1 <= money.saturating_mul(2);
        match (best, best_now) {
            (Some(b), Some(n)) if n.0 * save_for() >= b.0 || !within_reach(&b) => Some((n.1, n.2)),
            (b, _) => b.map(|(_, cost, a)| (cost, a)),
        }
    }

    /// Spend money on the best options until the best one costs too much.
    pub fn spend(&self, g: &mut Game) {
        while let Some((cost, action)) = self.best_action(g) {
            if g.money < cost {
                break; // save up for it
            }
            let done = match action {
                Action::Place(kind, at) => g.place(kind, at).is_some(),
                Action::Upgrade(id, slot) => g.upgrade(id, slot).is_ok(),
                Action::ReplaceWithSuper(id) => {
                    let at = g.cat(id).map(|c| c.cat.at);
                    match at {
                        Some(at) if g.sell(id) => g.place(CatKind::Super, at).is_some(),
                        _ => false,
                    }
                }
            };
            if !done {
                break;
            }
        }
    }

    /// Play the next round, shopping before it and every 2 s during it.
    pub fn play_round(&self, g: &mut Game) -> RoundReport {
        let round = g.round;
        let lives_before = g.lives;
        self.spend(g);
        g.start_round();
        let mut steps = 0u32;
        while g.phase == Phase::Playing && steps < 60 * 900 {
            g.step();
            g.events.clear();
            steps += 1;
            if steps % 120 == 0 {
                self.spend(g);
            }
        }
        RoundReport {
            round,
            lives_lost: lives_before - g.lives,
            lives: g.lives,
            money: g.money,
            cats: g.cats.len(),
            seconds: steps as f32 * DT,
            game_over: g.phase == Phase::Lost,
        }
    }
}
