//! Built-in maps.
//!
//! `TRACK_1` follows the BTD1 route on a 32x24 grid. It lives in
//! `data/track1.txt`, synced from the "Map" tab of the design sheet.

pub const TRACK_1: &str = include_str!("../../../data/track1.txt");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GridPos, Map};

    #[test]
    fn track_1_parses_and_routes() {
        let map = Map::from_ascii(TRACK_1).expect("map should be valid");
        assert_eq!((map.width, map.height), (24, 24));
        assert_eq!(map.route.first(), Some(&GridPos::new(0, 11)));
        assert_eq!(map.route.last(), Some(&GridPos::new(13, 0)));
        assert!(!map.is_buildable(GridPos::new(3, 11)));
        assert!(map.is_buildable(GridPos::new(0, 0)));
    }

    #[test]
    fn forked_path_is_rejected() {
        let bad = "
            S##E
            .#..
        ";
        assert!(Map::from_ascii(bad).is_err());
    }
}
