//! CatPop TD core: pure game logic, no rendering or engine code.

pub mod bloon;
pub mod game;
pub mod map;
pub mod maps;
pub mod rounds;
pub mod settings;
pub mod tower;
pub mod upgrade;

pub use bloon::{Bloon, BloonTier, Moved, Popped};
pub use map::{Cell, GridPos, Map, MapError};
pub use tower::{can_hit, can_place, can_pop_frozen, Cat, CatKind, CatStats, PlaceError};
pub use upgrade::{Bought, BuyError, Effective, Special, Upgrade};
pub use settings::{Settings, SETTINGS};
pub use game::{has_targeting, Event, Game, Phase, PlacedCat, Projectile, ProjectileKind, Targeting, DT};
pub use rounds::{all_rounds, parse_rounds, Group, Round};
