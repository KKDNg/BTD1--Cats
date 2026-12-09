//! Upgrade lab: what each upgrade adds, in bloon layers popped per $1,000
//! it costs. Built on the value lab (value.rs).
//! Each build gets the best spot on the track (most track in range), then
//! plays a few test rounds alone. Run: cargo run --release -p catpop_bot --example upgrades
use catpop_core::{CatKind, Event, Game, GridPos, Phase, DT};

#[allow(dead_code)]
fn spend(kind: CatKind, b: (u8, u8)) -> u32 {
    let mut total = kind.stats().cost;
    for (path, tiers) in [(1u8, b.0), (2u8, b.1)] {
        for t in 1..=tiers {
            total += catpop_core::upgrade::find(kind, path, t).unwrap().cost;
        }
    }
    total
}

fn best_spot(g: &Game, kind: CatKind, range: f32) -> GridPos {
    let len = g.map.route_length();
    let pts: Vec<(f32, f32)> = (0..(len * 4.0) as i32).map(|i| g.map.point_at(i as f32 * 0.25)).collect();
    let mut best = (0usize, GridPos::new(0, 0));
    for y in 0..g.map.height - 1 {
        for x in 0..g.map.width - 1 {
            let at = GridPos::new(x, y);
            if g.can_place(kind, at).is_err() {
                continue;
            }
            let c = (x as f32 + 1.0, y as f32 + 1.0);
            let n = pts.iter().filter(|p| (p.0 - c.0).hypot(p.1 - c.1) <= range.min(12.0)).count();
            if n > best.0 {
                best = (n, at);
            }
        }
    }
    best.1
}

fn pops(kind: CatKind, b: (u8, u8), round: u32, with_yarn: bool) -> u32 {
    let mut g = Game::new();
    g.money = 1_000_000;
    g.lives = 1_000_000;
    let range = kind.stats().range_cells * 1.4;
    let at = best_spot(&g, kind, range);
    let id = g.place(kind, at).unwrap();
    for _ in 0..b.0 { g.upgrade(id, 1).unwrap(); }
    for _ in 0..b.1 { g.upgrade(id, 2).unwrap(); }
    if with_yarn {
        // a 2-2 Yarn Ball Cat right next to it
        let mut offs: Vec<(i32, i32)> = (-3..=3).flat_map(|dy| (-3..=3).map(move |dx| (dx, dy))).collect();
        offs.sort_by_key(|(dx, dy)| dx * dx + dy * dy);
        'outer: for (dx, dy) in offs {
            {
                if let Some(y) = g.place(CatKind::Yarn, GridPos::new(at.x + dx, at.y + dy)) {
                    for _ in 0..2 { g.upgrade(y, 1).unwrap(); }
                    for _ in 0..2 { g.upgrade(y, 2).unwrap(); }
                    break 'outer;
                }
            }
        }
    }
    g.round = round;
    g.start_round();
    let mut n = 0;
    let mut steps = 0;
    while g.phase == Phase::Playing && steps < 60 * 300 {
        g.step();
        n += g.events.iter().filter(|e| matches!(e, Event::Popped { .. })).count() as u32;
        g.events.clear();
        steps += 1;
    }
    let _ = DT;
    n
}

fn main() {
    let rounds = [38u32, 46, 50];
    let total = |k: CatKind, b: (u8, u8), y: bool| -> f32 { rounds.iter().map(|&r| pops(k, b, r, y)).sum::<u32>() as f32 };
    println!("{:<7} {:<18} {:>6}  {:>9} {:>9}", "cat", "upgrade", "cost", "alone", "w/ other@2");
    for kind in CatKind::ALL {
        if kind == CatKind::Yarn { continue; }
        for path in [1u8, 2] {
            for tier in 1..=3u8 {
                let u = catpop_core::upgrade::find(kind, path, tier).unwrap();
                let (from, to) = if path == 1 { ((tier - 1, 0), (tier, 0)) } else { ((0, tier - 1), (0, tier)) };
                let alone = total(kind, to, false) - total(kind, from, false);
                let (f2, t2) = if path == 1 { ((tier - 1, 2), (tier, 2)) } else { ((2, tier - 1), (2, tier)) };
                let with = total(kind, t2, false) - total(kind, f2, false);
                println!("{:<7} {}-{} {:<14} {:>6}  {:>9.0} {:>9.0}", format!("{kind:?}"), path, tier, u.name, u.cost,
                    alone * 1000.0 / u.cost as f32, with * 1000.0 / u.cost as f32);
            }
        }
    }
    // Yarn Ball Cat: what each tier adds to a Dart Cat 2-2 next to it.
    println!("\nYarn Ball Cat upgrades, measured on one Dart Cat 2-2 beside it:");
    for (b, name) in [((0u8, 0u8), "base"), ((1, 0), "Tangled Up"), ((2, 0), "Claws Out"), ((0, 1), "Long Yarn"), ((0, 2), "Zoomies"), ((2, 2), "2-2"), ((3, 2), "Fur-ocious"), ((2, 3), "Catnip Party")] {
        let n = total_with_yarn(b);
        println!("  {name:<13} {n:>6.0}");
    }
}

fn total_with_yarn(yb: (u8, u8)) -> f32 {
    [38u32, 46, 50].iter().map(|&r| pops_yarn(yb, r)).sum::<u32>() as f32
}

fn pops_yarn(yb: (u8, u8), round: u32) -> u32 {
    let mut g = Game::new();
    g.money = 1_000_000;
    g.lives = 1_000_000;
    let at = best_spot(&g, CatKind::Dart, CatKind::Dart.stats().range_cells * 1.4);
    let id = g.place(CatKind::Dart, at).unwrap();
    for p in [1, 1, 2, 2] { g.upgrade(id, p).unwrap(); }
    let mut offs: Vec<(i32, i32)> = (-3..=3).flat_map(|dy| (-3..=3).map(move |dx| (dx, dy))).collect();
    offs.sort_by_key(|(dx, dy)| dx * dx + dy * dy);
    for (dx, dy) in offs {
        if let Some(y) = g.place(CatKind::Yarn, GridPos::new(at.x + dx, at.y + dy)) {
            for _ in 0..yb.0 { g.upgrade(y, 1).unwrap(); }
            for _ in 0..yb.1 { g.upgrade(y, 2).unwrap(); }
            break;
        }
    }
    g.round = round;
    g.start_round();
    let mut n = 0;
    let mut steps = 0;
    while g.phase == Phase::Playing && steps < 60 * 300 {
        g.step();
        n += g.events.iter().filter(|e| matches!(e, Event::Popped { .. })).count() as u32;
        g.events.clear();
        steps += 1;
    }
    n
}
