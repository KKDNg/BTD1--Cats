//! Balance bot command line.
//!
//!   catpop_bot report [rounds.csv]
//!       Play every round with the bot and print how each went.
//!
//!   catpop_bot tune <template.csv> <targets.csv> <out_rounds.csv> [margin]
//!       Build rounds from a template, one round at a time. Each round gets
//!       as many bloons as its target allows (100% = the target), but no
//!       more than `margin` (default 0.85) times what the bot can clear
//!       without losing a life in 90 s, so a human has some room.
//!       Writes a rounds.csv.
//!
//! Template rows: round,group,bloon,weight,gap_s,delay_s
//!   weight is how big this group is compared with the round's other
//!   groups; "=3" means exactly 3 (not scaled, e.g. Fish Blimps).
//! Targets rows: round,layers

use catpop_bot::Bot;
use catpop_core::{parse_rounds, BloonTier, Game, Phase};
use std::fmt::Write as _;

fn layers_of(name: &str) -> f32 {
    let names = name.strip_prefix("Regrow ").unwrap_or(name);
    let parts: Vec<&str> = names.split('/').collect();
    let total: u32 = parts
        .iter()
        .map(|p| {
            BloonTier::ALL
                .into_iter()
                .find(|t| t.name() == p.trim())
                .unwrap_or_else(|| panic!("unknown bloon {p}"))
                .layers()
        })
        .sum();
    total as f32 / parts.len() as f32
}

struct TGroup {
    bloon: String,
    weight: f32,
    fixed: Option<u32>,
    gap: f32,
    delay: f32,
}

fn read_template(path: &str) -> Vec<(u32, Vec<TGroup>)> {
    let text = std::fs::read_to_string(path).expect("read template");
    let mut out: Vec<(u32, Vec<TGroup>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with("round,") {
            continue;
        }
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        let r: u32 = f[0].parse().unwrap();
        let (weight, fixed) = match f[3].strip_prefix('=') {
            Some(n) => (0.0, Some(n.parse().unwrap())),
            None => (f[3].parse().unwrap(), None),
        };
        let g = TGroup { bloon: f[2].to_string(), weight, fixed, gap: f[4].parse().unwrap(), delay: f[5].parse().unwrap() };
        match out.last_mut() {
            Some((n, gs)) if *n == r => gs.push(g),
            _ => out.push((r, vec![g])),
        }
    }
    out
}

/// A round may take at most this long to send all its bloons; bigger rounds
/// pack their bloons closer together instead of dragging on.
const MAX_SEND_S: f32 = 45.0;

/// A round must be cleared within this time (Regrow rounds can drag on).
const MAX_ROUND_S: f32 = 90.0;

/// Rows of one round at `scale` of its target.
fn build(r: u32, groups: &[TGroup], target: f32, scale: f32) -> Vec<(u32, u32, String, u32, f32, f32)> {
    let fixed_layers: f32 = groups.iter().filter_map(|g| g.fixed.map(|n| n as f32 * layers_of(&g.bloon))).sum();
    let unit: f32 = groups.iter().filter(|g| g.fixed.is_none()).map(|g| g.weight * layers_of(&g.bloon)).sum();
    let k = if unit > 0.0 { ((target * scale - fixed_layers).max(0.0)) / unit } else { 0.0 };
    let mut rows: Vec<_> = groups
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let parts = g.bloon.split('/').count() as u32;
            let count = match g.fixed {
                Some(n) => n,
                None => (((g.weight * k) / parts as f32).round() as u32).max(1) * parts,
            };
            (r, i as u32 + 1, g.bloon.clone(), count, g.gap, g.delay)
        })
        .collect();
    let send: f32 = rows.iter().map(|(_, _, _, n, gap, d)| d + n.saturating_sub(1) as f32 * gap).sum();
    if send > MAX_SEND_S {
        let squeeze = MAX_SEND_S / send;
        for row in &mut rows {
            if !row.2.starts_with("Fish Blimp") {
                row.4 = ((row.4 * squeeze * 100.0).round() / 100.0).max(0.04);
            }
        }
    }
    rows
}

fn to_csv(rows: &[(u32, u32, String, u32, f32, f32)]) -> String {
    let mut s = String::new();
    for (r, g, b, n, gap, d) in rows {
        let _ = writeln!(s, "{r},{g},{b},{n},{gap},{d}");
    }
    s
}

fn report(path: Option<&str>) {
    let mut g = Game::new();
    if let Some(p) = path {
        let text = std::fs::read_to_string(p).expect("read rounds");
        g.rounds = parse_rounds(&text, "");
    }
    let bot = Bot::new(&g);
    println!("round  lost  lives  money  cats  secs");
    while g.phase == Phase::Idle {
        let r = bot.play_round(&mut g);
        println!("{:5} {:5} {:6} {:6} {:5} {:5.0}", r.round, r.lives_lost, r.lives, r.money, r.cats, r.seconds);
        if r.game_over || (r.round % 20 == 0 && std::env::var("BOT_CATS").is_ok()) {
            // what the bot has built, as kind:tiers counts
            let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
            for c in &g.cats {
                *seen.entry(format!("{:?}:{}-{}", c.cat.kind, c.bought.p1, c.bought.p2)).or_default() += 1;
            }
            println!("  cats: {seen:?}");
        }
        if r.game_over {
            println!("GAME OVER at round {}", r.round);
            return;
        }
    }
    println!("{}", if g.phase == Phase::Won { "WON" } else { "stopped" });
}

fn tune(template: &str, targets: &str, out: &str, margin: f32) {
    let tpl = read_template(template);
    let tg: Vec<f32> = std::fs::read_to_string(targets)
        .expect("read targets")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("round,") && !l.trim().is_empty())
        .map(|l| l.split(',').nth(1).unwrap().trim().parse().unwrap())
        .collect();
    assert_eq!(tg.len(), tpl.len(), "one target per round");
    let rounds_at = |scales: &[f32]| -> Vec<(u32, u32, String, u32, f32, f32)> {
        tpl.iter().zip(&tg).zip(scales).flat_map(|(((r, gs), t), s)| build(*r, gs, *t, *s)).collect()
    };
    let mut scales = vec![1.0f32; tpl.len()];
    let mut g = Game::new();
    g.rounds = parse_rounds(&to_csv(&rounds_at(&scales)), "");
    let bot = Bot::new(&g);
    println!("round  target  scale  layers  lost  lives  money  cats  secs");
    for i in 0..tpl.len() {
        let (r, groups) = &tpl[i];
        // Can the bot clear this round at `s` without losing a life, within
        // MAX_ROUND_S?
        let clears = |s: f32| -> bool {
            let mut h = g.clone();
            h.rounds[i] = parse_rounds(&to_csv(&build(*r, groups, tg[i], s)), "").remove(0);
            let rep = bot.play_round(&mut h);
            rep.lives_lost == 0 && !rep.game_over && rep.seconds <= MAX_ROUND_S
        };
        // Every round keeps a margin below what the bot can just about clear.
        let top = 1.0 / margin;
        let s = if clears(top) {
            1.0
        } else {
            let (mut lo, mut hi) = (0.0f32, top);
            for _ in 0..9 {
                let mid = (lo + hi) / 2.0;
                if clears(mid) { lo = mid } else { hi = mid }
            }
            (lo * margin).clamp(0.02, 1.0)
        };
        scales[i] = s;
        let rows = build(*r, groups, tg[i], s);
        let layers: f32 = rows.iter().map(|(_, _, b, n, _, _)| *n as f32 * layers_of(b)).sum();
        g.rounds[i] = parse_rounds(&to_csv(&rows), "").remove(0);
        let rep = bot.play_round(&mut g);
        println!(
            "{:5} {:7.0} {:6.2} {:7.0} {:5} {:6} {:6} {:5} {:5.0}",
            r, tg[i], s, layers, rep.lives_lost, rep.lives, rep.money, rep.cats, rep.seconds
        );
        if rep.game_over {
            println!("GAME OVER at round {r}");
            break;
        }
    }
    let mut csv = String::from("round,group,bloon,count,gap_s,delay_s\n");
    csv.push_str(&to_csv(&rounds_at(&scales)));
    std::fs::write(out, csv).expect("write rounds");
    println!("wrote {out}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("report") => report(args.get(2).map(String::as_str)),
        Some("tune") if args.len() >= 5 => {
            let margin = args.get(5).and_then(|m| m.parse().ok()).unwrap_or(0.85);
            tune(&args[2], &args[3], &args[4], margin)
        }
        _ => eprintln!("usage: catpop_bot report [rounds.csv] | tune <template.csv> <targets.csv> <out.csv> [margin]"),
    }
}
