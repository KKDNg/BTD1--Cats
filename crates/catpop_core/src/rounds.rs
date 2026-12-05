//! Round definitions and pre-round comments, from `data/rounds.csv` and
//! `data/comments.csv` (synced from the Rounds and Comments tabs).

use crate::bloon::BloonTier;

const ROUNDS_CSV: &str = include_str!("../../../data/rounds.csv");
const COMMENTS_CSV: &str = include_str!("../../../data/comments.csv");

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Usually one tier. Several (written "Black/Yellow" in the sheet) take
    /// turns: Black, Yellow, Black, Yellow, ...
    pub tiers: Vec<BloonTier>,
    /// Regrow bloons (written "Regrow Green" in the sheet).
    pub regrow: bool,
    pub count: u32,
    /// Seconds between bloons in this group.
    pub gap_s: f32,
    /// Seconds to wait before this group starts.
    pub delay_s: f32,
}

impl Group {
    /// The tier of the `i`th bloon in this group (0-based).
    pub fn tier_at(&self, i: u32) -> BloonTier {
        self.tiers[i as usize % self.tiers.len()]
    }

    /// How many of each tier the group sends, in order of first appearance.
    pub fn counts(&self) -> Vec<(BloonTier, u32)> {
        let n = self.tiers.len() as u32;
        self.tiers
            .iter()
            .enumerate()
            .map(|(k, &t)| (t, self.count / n + u32::from((k as u32) < self.count % n)))
            .collect()
    }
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
        self.groups
            .iter()
            .flat_map(Group::counts)
            .map(|(t, c)| c * t.layers())
            .sum()
    }
}

fn tier_from_name(s: &str) -> BloonTier {
    BloonTier::ALL
        .into_iter()
        .find(|t| t.name() == s)
        .unwrap_or_else(|| panic!("unknown bloon in rounds.csv: {s}"))
}

/// The rounds built into the game (data/rounds.csv + data/comments.csv).
pub fn all_rounds() -> Vec<Round> {
    parse_rounds(ROUNDS_CSV, COMMENTS_CSV)
}

/// Read rounds from the text of a rounds.csv and a comments.csv. The balance
/// bot uses this to try out rounds without rebuilding the game.
pub fn parse_rounds(rounds_csv: &str, comments_csv: &str) -> Vec<Round> {
    let mut rounds: Vec<Round> = Vec::new();
    for line in rounds_csv.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with("round,") {
            continue;
        }
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        let bad = || -> ! { panic!("bad row in rounds.csv: {line}") };
        let number: u32 = f[0].parse().unwrap_or_else(|_| bad());
        let (regrow, names) = match f[2].strip_prefix("Regrow ") {
            Some(rest) => (true, rest),
            None => (false, f[2]),
        };
        let group = Group {
            tiers: names.split('/').map(|s| tier_from_name(s.trim())).collect(),
            regrow,
            count: f[3].parse().unwrap_or_else(|_| bad()),
            gap_s: f[4].parse().unwrap_or_else(|_| bad()),
            delay_s: f[5].parse().unwrap_or_else(|_| bad()),
        };
        match rounds.last_mut() {
            Some(r) if r.number == number => r.groups.push(group),
            _ => rounds.push(Round { number, groups: vec![group], comment: None }),
        }
    }
    for line in comments_csv.lines().map(str::trim) {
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
    fn eighty_rounds_in_order() {
        let rounds = all_rounds();
        assert_eq!(rounds.len(), 80);
        for (i, r) in rounds.iter().enumerate() {
            assert_eq!(r.number as usize, i + 1);
            assert!(!r.groups.is_empty());
        }
        assert_eq!(rounds[0].total_layers(), 12);
        assert_eq!(rounds[59].total_layers(), 472); // round 60: one Fish Blimp
    }

    #[test]
    fn mixed_groups_take_turns() {
        use BloonTier::*;
        let g = Group { tiers: vec![Black, Yellow], regrow: false, count: 5, gap_s: 0.5, delay_s: 0.0 };
        let order: Vec<_> = (0..5).map(|i| g.tier_at(i)).collect();
        assert_eq!(order, [Black, Yellow, Black, Yellow, Black]);
        assert_eq!(g.counts(), [(Black, 3), (Yellow, 2)]);
    }
}
