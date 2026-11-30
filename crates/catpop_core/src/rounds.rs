//! Round definitions and pre-round comments, from `data/rounds.csv` and
//! `data/comments.csv` (synced from the Rounds and Comments tabs).

use crate::bloon::BloonTier;

const ROUNDS_CSV: &str = include_str!("../../../data/rounds.csv");
const COMMENTS_CSV: &str = include_str!("../../../data/comments.csv");

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub tier: BloonTier,
    pub count: u32,
    /// Seconds between bloons in this group.
    pub gap_s: f32,
    /// Seconds to wait before this group starts.
    pub delay_s: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub number: u32,
    pub groups: Vec<Group>,
    /// Pre-round comment, if one has been written.
    pub comment: Option<String>,
}

impl Round {
    pub fn total_bloons(&self) -> u32 {
        self.groups.iter().map(|g| g.count).sum()
    }
    pub fn total_layers(&self) -> u32 {
        self.groups.iter().map(|g| g.count * g.tier.layers()).sum()
    }
}

fn tier_from_name(s: &str) -> BloonTier {
    BloonTier::ALL
        .into_iter()
        .find(|t| t.name() == s)
        .unwrap_or_else(|| panic!("unknown bloon in rounds.csv: {s}"))
}

pub fn all_rounds() -> Vec<Round> {
    let mut rounds: Vec<Round> = Vec::new();
    for line in ROUNDS_CSV.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with("round,") {
            continue;
        }
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        let bad = || -> ! { panic!("bad row in rounds.csv: {line}") };
        let number: u32 = f[0].parse().unwrap_or_else(|_| bad());
        let group = Group {
            tier: tier_from_name(f[2]),
            count: f[3].parse().unwrap_or_else(|_| bad()),
            gap_s: f[4].parse().unwrap_or_else(|_| bad()),
            delay_s: f[5].parse().unwrap_or_else(|_| bad()),
        };
        match rounds.last_mut() {
            Some(r) if r.number == number => r.groups.push(group),
            _ => rounds.push(Round { number, groups: vec![group], comment: None }),
        }
    }
    for line in COMMENTS_CSV.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((n, text)) = line.split_once('|') {
            let text = text.trim();
            if let (Ok(n), false) = (n.trim().parse::<u32>(), text.is_empty()) {
                if let Some(r) = rounds.iter_mut().find(|r| r.number == n) {
                    r.comment = Some(text.to_string());
                }
            }
        }
    }
    rounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifty_rounds_in_order() {
        let rounds = all_rounds();
        assert_eq!(rounds.len(), 50);
        for (i, r) in rounds.iter().enumerate() {
            assert_eq!(r.number as usize, i + 1);
            assert!(!r.groups.is_empty());
        }
        assert_eq!(rounds[0].total_layers(), 12);
        assert_eq!(rounds[42].total_layers(), 1500); // round 43
    }
}
