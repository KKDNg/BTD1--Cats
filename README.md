# BTD1--Cats

A personal, unpublished remake of Bloons TD 1, with cats in place of monkeys.

## Layout

- `crates/catpop_core`: pure Rust game logic (grid, pathing, bloons, cats, waves). No engine code.
- `godot/` (coming): the Godot frontend that draws the game and handles touch input.

## Maps

Maps are ASCII grids in `crates/catpop_core/src/maps.rs`:

| Char | Meaning |
|------|---------|
| `.`  | grass, cats can be placed |
| `#`  | path |
| `S`  | entrance |
| `E`  | exit |
| `X`  | blocked scenery |

Track 1 is currently a placeholder until the BTD1 route is traced.

## Run the tests

```
cargo test
```
