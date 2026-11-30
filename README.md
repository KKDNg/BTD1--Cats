# BTD1--Cats

A personal, unpublished remake of Bloons TD 1, with cats in place of monkeys.

## Layout

- `crates/catpop_core`: pure Rust game logic (grid, pathing, bloons, cats, waves). No engine code.
- `crates/catpop_godot`: connects the Rust game to Godot (a `CatGame` class).
- `godot/`: the Godot 4.6 project that draws the game and handles taps.
- `data/`: numbers synced from the design sheet (towers, upgrades, rounds, comments).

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

## Play it (Windows)

1. Install **Rust** from rustup.rs and **Godot 4.6** (standard, not .NET) from godotengine.org.
2. Build the game library, from this folder:

   ```
   cargo build --release -p catpop_godot
   copy target\release\catpop_godot.dll godot\bin\
   ```

3. Open Godot, choose **Import**, pick `godot/project.godot`, then press **Run** (F5).

Controls: tap a cat in the shop, then tap the map to place it. Tap a placed
cat to upgrade or sell it. The green button starts a round, and speeds it up
(2x) while a round is playing. Esc cancels.
