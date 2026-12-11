//! Spam lab: one cat type, each one taken to a fixed build before the next
//! is bought (e.g. Sniper 2-3). Shows how far that alone gets.
//! Run: SPAM=Sniper BUILD=2-3 cargo run --release -p catpop_bot --example spam
//! Optional: SNIPER_COST, SNIPER_INTERVAL etc. are not read; edit data to test prices.
use catpop_core::{CatKind, Game, GridPos, Phase};

fn spots(g: &Game, kind: CatKind) -> Vec<GridPos> {
    // spots nearest the track first (matters only for cats with a range)
    let len = g.map.route_length();
    let pts: Vec<(f32, f32)> = (0..(len * 2.0) as i32).map(|i| g.map.point_at(i as f32 * 0.5)).collect();
    let r = kind.stats().range_cells.min(12.0);
    let mut v: Vec<(usize, GridPos)> = vec![];
    for y in 0..g.map.height - 1 {
        for x in 0..g.map.width - 1 {
            let c = (x as f32 + 1.0, y as f32 + 1.0);
            let n = pts.iter().filter(|p| (p.0 - c.0).hypot(p.1 - c.1) <= r).count();
            v.push((n, GridPos::new(x, y)));
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, p)| p).collect()
}

fn spend(g: &mut Game, kind: CatKind, build: (u8, u8), order: &[GridPos]) {
    loop {
        // finish the newest cat's build first: path with fewer tiers bought first, cheapest step
        let mut did = false;
        let ids: Vec<u32> = g.cats.iter().filter(|c| c.cat.kind == kind).map(|c| c.id).collect();
        for id in ids {
            let c = g.cats.iter().find(|c| c.id == id).unwrap();
            let (p1, p2) = (c.bought.p1, c.bought.p2);
            let path = if p1 < build.0 && (p1 <= p2 || p2 >= build.1) { 1 } else if p2 < build.1 { 2 } else { 0 };
            if path == 0 { continue; }
            if g.upgrade(id, path).is_ok() { did = true; break; } else { return; }
        }
        if did { continue; }
        if g.money < kind.stats().cost { return; }
        let mut placed = false;
        for &p in order {
            if g.can_place(kind, p).is_ok() { g.place(kind, p); placed = true; break; }
        }
        if !placed { return; }
    }
}

fn main() {
    let kind = match std::env::var("SPAM").as_deref().unwrap_or("Sniper") {
        "Dart" => CatKind::Dart, "Tack" => CatKind::Tack, "Bomb" => CatKind::Bomb, "Ice" => CatKind::Ice, _ => CatKind::Sniper };
    let b = std::env::var("BUILD").unwrap_or("2-3".into());
    let mut it = b.split('-').map(|s| s.parse::<u8>().unwrap());
    let build = (it.next().unwrap(), it.next().unwrap());
    let mut g = Game::new();
    let order = spots(&g, kind);
    let mut lost_at = vec![];
    while g.phase == Phase::Idle {
        let (round, before) = (g.round, g.lives);
        spend(&mut g, kind, build, &order);
        g.start_round();
        let mut steps = 0;
        while g.phase == Phase::Playing && steps < 60 * 900 {
            g.step(); g.events.clear(); steps += 1;
            if steps % 120 == 0 { spend(&mut g, kind, build, &order); }
        }
        if before > g.lives { lost_at.push(format!("r{}:-{}", round, before - g.lives)); }
        if g.phase == Phase::Lost { println!("{kind:?} {}-{}: GAME OVER at round {round}  {}", build.0, build.1, lost_at.join(" ")); return; }
    }
    let n = g.cats.len();
    println!("{kind:?} {}-{}: WON with {} lives, {} cats  {}", build.0, build.1, g.lives, n, lost_at.join(" "));
}
