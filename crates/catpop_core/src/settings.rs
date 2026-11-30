//! Game-wide settings, from `data/settings.csv` (the "Game Settings" tab).

const SETTINGS_CSV: &str = include_str!("../../../data/settings.csv");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub starting_money: u32,
    pub starting_lives: u32,
    pub round_bonus_first: u32,
    pub round_bonus_drop: u32,
    pub sell_rate: f32,
}

impl Settings {
    pub fn load() -> Self {
        let get = |key: &str| -> f32 {
            SETTINGS_CSV
                .lines()
                .map(str::trim)
                .filter(|l| !l.starts_with('#'))
                .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(',')))
                .unwrap_or_else(|| panic!("settings.csv is missing {key}"))
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("settings.csv has a bad value for {key}"))
        };
        Settings {
            starting_money: get("starting_money") as u32,
            starting_lives: get("starting_lives") as u32,
            round_bonus_first: get("round_bonus_first") as u32,
            round_bonus_drop: get("round_bonus_drop") as u32,
            sell_rate: get("sell_rate"),
        }
    }

    /// Cash paid when round `round` (1-based) is cleared. BTD1 rule:
    /// starts at 100 and drops by 1 each round. Never negative.
    pub fn round_bonus(&self, round: u32) -> u32 {
        self.round_bonus_first
            .saturating_sub(round.saturating_sub(1) * self.round_bonus_drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_load_and_round_bonus() {
        let s = Settings::load();
        assert_eq!(s.starting_money, 650);
        assert_eq!(s.starting_lives, 100);
        assert_eq!(s.round_bonus(1), 100);
        assert_eq!(s.round_bonus(2), 99);
        assert_eq!(s.round_bonus(50), 51);
        assert_eq!(s.sell_rate, crate::tower::SELL_RATE);
    }
}
