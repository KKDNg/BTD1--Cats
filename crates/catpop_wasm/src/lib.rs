//! Web build of the game: exposes the Rust rules to JavaScript through plain
//! C-style functions (no extra tooling). Lists come back as f32 buffers the
//! page reads straight out of WebAssembly memory; text comes back as UTF-8.
//!
//! Buffer layouts mirror the Godot extension (`catpop_godot`).

use std::cell::RefCell;

use catpop_core::{BloonTier, CatKind, Event, Game, GridPos, Phase, ProjectileKind};

thread_local! {
    static GAME: RefCell<Game> = RefCell::new(Game::new());
    static FLOATS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static BYTES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn with<R>(f: impl FnOnce(&mut Game) -> R) -> R {
    GAME.with(|g| f(&mut g.borrow_mut()))
}

/// Store a float list; the page then calls `floats_ptr`.
fn put_floats(v: Vec<f32>) -> u32 {
    let n = v.len() as u32;
    FLOATS.with(|b| *b.borrow_mut() = v);
    n
}

fn put_text(s: String) -> u32 {
    let n = s.len() as u32;
    BYTES.with(|b| *b.borrow_mut() = s.into_bytes());
    n
}

fn kind(i: i32) -> Option<CatKind> {
    CatKind::ALL.get(i as usize).copied()
}

fn kind_index(k: CatKind) -> f32 {
    CatKind::ALL.iter().position(|x| *x == k).unwrap_or(0) as f32
}

fn tier_index(t: BloonTier) -> f32 {
    BloonTier::ALL.iter().position(|x| *x == t).unwrap_or(0) as f32
}

#[unsafe(no_mangle)]
pub extern "C" fn floats_ptr() -> *const f32 {
    FLOATS.with(|b| b.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn bytes_ptr() -> *const u8 {
    BYTES.with(|b| b.borrow().as_ptr())
}

/// The game as save text, for between rounds. Read it with `bytes_ptr`.
#[unsafe(no_mangle)]
pub extern "C" fn save_text() -> u32 {
    put_text(with(|g| g.save_text()))
}

/// Room for `n` bytes of text from the page; it writes there, then calls
/// `load_save(n)`.
#[unsafe(no_mangle)]
pub extern "C" fn text_in(n: u32) -> *mut u8 {
    BYTES.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        b.resize(n as usize, 0);
        b.as_mut_ptr()
    })
}

/// Resume from save text placed by `text_in`. 1 if it loaded.
#[unsafe(no_mangle)]
pub extern "C" fn load_save(n: u32) -> i32 {
    let text = BYTES.with(|b| String::from_utf8_lossy(&b.borrow()[..n as usize]).into_owned());
    match Game::from_save(&text) {
        Some(loaded) => {
            with(|g| *g = loaded);
            1
        }
        None => 0,
    }
}

/// The bloon round `n` brings in for the first time: tier, +16 for regrow,
/// or -1 if none.
#[unsafe(no_mangle)]
pub extern "C" fn new_bloon(n: i32) -> i32 {
    with(|g| match g.new_bloon(n as u32) {
        Some((t, regrow)) => t as i32 + if regrow { 16 } else { 0 },
        None => -1,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn reset() {
    with(|g| *g = Game::new());
}

#[unsafe(no_mangle)]
pub extern "C" fn advance(steps: i32) {
    with(|g| {
        for _ in 0..steps.max(0) {
            g.step();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn step_seconds() -> f32 {
    catpop_core::DT
}

#[unsafe(no_mangle)]
pub extern "C" fn map_width() -> i32 {
    with(|g| g.map.width)
}

#[unsafe(no_mangle)]
pub extern "C" fn map_height() -> i32 {
    with(|g| g.map.height)
}

/// Route cell centres as [x, y, ...].
#[unsafe(no_mangle)]
pub extern "C" fn route() -> u32 {
    let v = with(|g| {
        g.map.route.iter().flat_map(|p| [p.x as f32 + 0.5, p.y as f32 + 0.5]).collect()
    });
    put_floats(v)
}

#[unsafe(no_mangle)]
pub extern "C" fn money() -> i32 {
    with(|g| g.money as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn lives() -> i32 {
    with(|g| g.lives as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn round() -> i32 {
    with(|g| g.round.min(g.total_rounds()) as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn total_rounds() -> i32 {
    with(|g| g.total_rounds() as i32)
}

/// 0 idle, 1 playing, 2 won, 3 lost.
#[unsafe(no_mangle)]
pub extern "C" fn phase() -> i32 {
    with(|g| match g.phase {
        Phase::Idle => 0,
        Phase::Playing => 1,
        Phase::Won => 2,
        Phase::Lost => 3,
    })
}

/// Upcoming groups as [tier, count, ...].
#[unsafe(no_mangle)]
pub extern "C" fn upcoming() -> u32 {
    let v = with(|g| {
        g.upcoming()
            .map(|r| {
                r.groups
                    .iter()
                    .flat_map(|gr| gr.counts().into_iter().map(move |(t, c)| (t, c, gr.regrow)))
                    // tier + 16 marks a Regrow bloon
                    .flat_map(|(t, c, regrow)| [tier_index(t) + if regrow { 16.0 } else { 0.0 }, c as f32])
                    .collect()
            })
            .unwrap_or_default()
    });
    put_floats(v)
}

#[unsafe(no_mangle)]
pub extern "C" fn cat_cost(k: i32) -> i32 {
    kind(k).map_or(0, |k| k.stats().cost as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn cat_range(k: i32) -> f32 {
    kind(k).map_or(0.0, |k| k.stats().range_cells)
}

/// Range a cat would have placed at (x, y), with any Yarn Ball Cat boost.
#[unsafe(no_mangle)]
pub extern "C" fn cat_range_at(k: i32, x: i32, y: i32) -> f32 {
    with(|g| kind(k).map_or(0.0, |k| g.range_at(k, GridPos::new(x, y))))
}

#[unsafe(no_mangle)]
pub extern "C" fn can_place(k: i32, x: i32, y: i32) -> i32 {
    with(|g| {
        kind(k).is_some_and(|k| g.affordable(k) && g.can_place(k, GridPos::new(x, y)).is_ok()) as i32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn place(k: i32, x: i32, y: i32) -> i32 {
    with(|g| kind(k).and_then(|k| g.place(k, GridPos::new(x, y))).map_or(0, |id| id as i32))
}

#[unsafe(no_mangle)]
pub extern "C" fn cat_at(x: i32, y: i32) -> i32 {
    with(|g| g.cat_at(GridPos::new(x, y)).map_or(0, |i| i as i32))
}

/// Cats as [id, kind, tile_x, tile_y, aim, path1_tier, path2_tier, range, cooldown_frac] each.
#[unsafe(no_mangle)]
pub extern "C" fn cats() -> u32 {
    let v = with(|g| {
        let mut out = Vec::new();
        for c in &g.cats {
            let eff = g.cat_stats(c.id).unwrap();
            out.extend([
                c.id as f32,
                kind_index(c.cat.kind),
                c.cat.at.x as f32,
                c.cat.at.y as f32,
                c.aim,
                c.bought.p1 as f32,
                c.bought.p2 as f32,
                eff.range_cells,
                (c.cat.cooldown / eff.attack_interval_s.max(1e-3)).min(1.0),
            ]);
        }
        out
    });
    put_floats(v)
}

/// Upgrade info as lines "name\neffect\ncost" for path 1 tiers 1-3, then
/// path 2 tiers 1-3 (18 lines).
#[unsafe(no_mangle)]
pub extern "C" fn upgrade_info(k: i32) -> u32 {
    let mut parts = Vec::new();
    if let Some(k) = kind(k) {
        for path in 1..=2u8 {
            for tier in 1..=3u8 {
                match catpop_core::upgrade::find(k, path, tier) {
                    Some(u) => parts.extend([u.name.clone(), u.describe(), u.cost.to_string()]),
                    None => parts.extend([String::new(), String::new(), "0".into()]),
                }
            }
        }
    }
    put_text(parts.join("\n"))
}

/// The cat's targeting: 0 First, 1 Last, 2 Close, 3 Strong; -1 if it has
/// no choice (Tack, Ice, Yarn).
#[unsafe(no_mangle)]
pub extern "C" fn cat_target(id: i32) -> i32 {
    with(|g| match g.cat(id as u32) {
        Some(c) if catpop_core::has_targeting(c.cat.kind) => c.target.index() as i32,
        _ => -1,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn set_target(id: i32, t: i32) -> i32 {
    with(|g| match catpop_core::Targeting::ALL.get(t as usize) {
        Some(&t) => g.set_target(id as u32, t) as i32,
        None => 0,
    })
}

/// Buy the next tier on path 1 or 2.
#[unsafe(no_mangle)]
pub extern "C" fn upgrade(id: i32, path: i32) -> i32 {
    with(|g| g.upgrade(id as u32, path as u8).is_ok() as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn sell_value(id: i32) -> i32 {
    with(|g| g.sell_value(id as u32) as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn sell(id: i32) -> i32 {
    with(|g| g.sell(id as u32) as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn start_round() -> i32 {
    with(|g| g.start_round() as i32)
}

/// Bloons as [x, y, tier, flags, hp_fraction, heading] each.
#[unsafe(no_mangle)]
pub extern "C" fn bloons() -> u32 {
    let v = with(|g| {
        let mut out = Vec::with_capacity(g.bloons.len() * 6);
        for b in &g.bloons {
            let (x, y) = b.position(&g.map);
            // flags: 1 = frozen, 2 = regrow
            let flags = f32::from(u8::from(b.frozen > 0.0) + 2 * u8::from(b.is_regrow()));
            out.extend([x, y, tier_index(b.tier), flags, b.hp_fraction(), b.heading(&g.map)]);
        }
        out
    });
    put_floats(v)
}

/// Projectiles as [kind, x, y, dx, dy, bomb_progress] each.
#[unsafe(no_mangle)]
pub extern "C" fn projectiles() -> u32 {
    let v = with(|g| {
        let mut out = Vec::with_capacity(g.projectiles.len() * 6);
        for p in &g.projectiles {
            let k = match p.kind {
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
            };
            out.extend([k, p.x, p.y, p.dx, p.dy, p.bomb_progress()]);
        }
        out
    });
    put_floats(v)
}

/// Events since the last call, 4 floats each: [type, a, b, c].
/// 1 round_started(round), 2 round_cleared(round, bonus), 3 attacked(cat, kind),
/// 4 popped(x, y, tier), 5 froze(x, y, r), 6 blast(x, y, r),
/// 7 escaped(tier, lives), 8 won, 9 lost, 10 hiss(x, y, r), 11 honk(cat), 12 roar(x, y), 13 stomp(x, y), 14 splat(x, y).
#[unsafe(no_mangle)]
pub extern "C" fn take_events() -> u32 {
    let v = with(|g| {
        let mut out = Vec::new();
        for e in g.events.drain(..) {
            out.extend(match e {
                Event::RoundStarted { round, .. } => [1.0, round as f32, 0.0, 0.0],
                Event::RoundCleared { round, bonus } => [2.0, round as f32, bonus as f32, 0.0],
                Event::Attacked { cat, kind } => [3.0, cat as f32, kind_index(kind), 0.0],
                Event::Popped { x, y, tier } => [4.0, x, y, tier_index(tier)],
                Event::Froze { x, y, radius } => [5.0, x, y, radius],
                Event::Blast { x, y, radius } => [6.0, x, y, radius],
                Event::Escaped { tier, lives_lost } => [7.0, tier_index(tier), lives_lost as f32, 0.0],
                Event::Won => [8.0, 0.0, 0.0, 0.0],
                Event::Lost => [9.0, 0.0, 0.0, 0.0],
                Event::Hiss { x, y, radius } => [10.0, x, y, radius],
                Event::Honk { cat } => [11.0, cat as f32, 0.0, 0.0],
                Event::Roar { x, y } => [12.0, x, y, 0.0],
                Event::Stomp { x, y } => [13.0, x, y, 0.0],
                Event::Splat { x, y } => [14.0, x, y, 0.0],
            });
        }
        out
    });
    put_floats(v)
}

/// Pre-round comment for a round (empty if none).
#[unsafe(no_mangle)]
pub extern "C" fn round_comment(n: i32) -> u32 {
    let s = with(|g| {
        g.rounds
            .iter()
            .find(|r| r.number as i32 == n)
            .and_then(|r| r.comment.clone())
            .unwrap_or_default()
    });
    put_text(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floats(n: u32) -> Vec<f32> {
        unsafe { std::slice::from_raw_parts(floats_ptr(), n as usize).to_vec() }
    }

    #[test]
    fn plays_round_one_through_the_c_api() {
        reset();
        assert_eq!(money(), 650);
        assert!(place(0, 2, 3) != 0);
        assert!(place(0, 2, 10) != 0);
        assert_eq!(can_place(0, 1, 6), 0);
        assert_eq!(floats(route()).len(), 161 * 2);
        assert_eq!(start_round(), 1);
        let mut n = 0;
        while phase() == 1 && n < 60 * 120 {
            advance(1);
            n += 1;
        }
        let ev = floats(take_events());
        assert!(ev.chunks(4).any(|e| e[0] == 2.0));
        assert_eq!((money(), lives(), round()), (262, 2323, 2));
        let info = upgrade_info(0);
        let text = unsafe { std::str::from_utf8(std::slice::from_raw_parts(bytes_ptr(), info as usize)).unwrap() };
        assert!(text.starts_with("Sharp Claws\n"));
    }
}
