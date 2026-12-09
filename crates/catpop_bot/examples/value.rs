//! Value lab: how many bloon layers one cat pops per $1,000 spent.
//! Each build gets the best spot on the track (most track in range), then
//! plays a few test rounds alone. Run: cargo run --release -p catpop_bot --example value
use catpop_core::{CatKind, Event, Game, GridPos, Phase, DT};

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
    let builds = [(0u8, 0u8), (2, 0), (0, 2), (2, 2), (3, 2), (2, 3)];
    println!("{:<8} {:>5} {:>7}  {:>7} {:>7} {:>7}   {:>9}", "cat", "build", "cost", "r38", "r46", "r50", "per $1k");
    for kind in CatKind::ALL {
        if kind == CatKind::Yarn { continue; }
        for b in builds {
            let cost = spend(kind, b);
            let p: Vec<u32> = rounds.iter().map(|&r| pops(kind, b, r, false)).collect();
            let total: u32 = p.iter().sum();
            println!("{:<8} {:>2}-{:<2} {:>7}  {:>7} {:>7} {:>7}   {:>9.0}", format!("{kind:?}"), b.0, b.1, cost, p[0], p[1], p[2], total as f32 * 1000.0 / cost as f32);
        }
    }
    println!("\nYarn Ball Cat 2-2 ($2,500) next to a Dart Cat 2-2:");
    let a: u32 = rounds.iter().map(|&r| pops(CatKind::Dart, (2, 2), r, false)).sum();
    let b: u32 = rounds.iter().map(|&r| pops(CatKind::Dart, (2, 2), r, true)).sum();
    println!("  without {a}, with {b}");
}
