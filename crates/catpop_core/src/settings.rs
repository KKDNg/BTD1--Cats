//! Game-wide settings. Fixed in code on purpose: these are not edited
//! from the design sheet.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub starting_money: u32,
    pub starting_lives: u32,
    pub round_bonus_first: u32,
    pub round_bonus_drop: u32,
    pub sell_rate: f32,
}

pub const SETTINGS: Settings = Settings {
    starting_money: 650,
    starting_lives: 2323,
    round_bonus_first: 100,
    round_bonus_drop: 1,
    sell_rate: 0.8,
};

impl Settings {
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
    fn round_bonus_follows_btd1() {
        assert_eq!(SETTINGS.starting_money, 650);
        assert_eq!(SETTINGS.starting_lives, 2323);
        assert_eq!(SETTINGS.round_bonus(1), 100);
        assert_eq!(SETTINGS.round_bonus(2), 99);
        assert_eq!(SETTINGS.round_bonus(50), 51);
        assert_eq!(SETTINGS.sell_rate, crate::tower::SELL_RATE);
    }
}
