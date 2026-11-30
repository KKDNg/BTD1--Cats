//! CatPop TD core: pure game logic, no rendering or engine code.

pub mod map;
pub mod maps;

pub use map::{Cell, GridPos, Map, MapError};
