# BTD1--Cats

A personal remake of Bloons TD 1, with cats in place of monkeys.

Play it in a browser: https://kkdng.github.io/BTD1--Cats/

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

1. Put Godot 4.6 at `..\Godot\Godot_v4.6-stable_win64.exe` (next to this folder).
2. Double-click **Play BTD1--Cats.bat**. The first run takes a few extra seconds.

**Edit in Godot.bat** opens the project in the Godot editor.

The Windows game library (`godot/bin/catpop_godot.dll`) is built by GitHub
automatically after every code or data change, so `git pull` keeps it current.

Controls: tap a cat in the shop, then tap the map to place it. Tap a placed
cat to upgrade or sell it. The green button starts a round, and speeds it up
(2x) while a round is playing. Esc cancels.
