# Half Ball

FooBillard++ in the terminal: 8-ball, 9-ball, carom and snooker with
FooBillard's own physics, rules and computer opponent, ported to Rust and
Ratatui for the Asciiverse catalog, drawn in Mosaic with Braille aiming
lines. GPL-2.0-only.

Status: 0.1.0, playable (2026-12-23).

## Files

| File | What |
|---|---|
| `src/vec.rs`, `src/physics.rs` | `vmath.c`, `billmove.c`: same order of operations as the C, so results match to the last bit; the move log belongs to a `World`, not a global |
| `src/table.rs` | `billard.c`: cushions, pockets, racks, snooker spots; ball in hand areas and `part_balls` from `billard3d.c` |
| `src/rules.rs` | `evaluate_move.c`: fouls, turns, winners |
| `src/ai.rs` | `aiplayer.c`: the straightest pot, always at power 0.7 |
| `src/game.rs` | phases of a turn, the stroke (`queue_shot`), sounds, aiming guide (ours) |
| `src/scene.rs` | ray caster: balls, cue, rail, cloth, pockets, floor (ours) |
| `src/view.rs` | cameras (from above, the whole table turned, down the cue), cells, Braille lines; only cells around moved balls are redrawn |
| `src/mosaic.rs` | our glyph matcher, from Terminal Orbit (GPL-2.0-or-later), as in Another Rift |
| `src/audio.rs`, `src/audio.c` | made sounds, mixed here, played by `vendor/miniaudio.h` 0.11.22 |
| `src/ui.rs`, `src/main.rs` | menu, table, help; keys, mouse, gamepad, options |

## Checked against the C

`tools/c-check/build.sh [checkout] [dir]` builds a harness from
FooBillard++'s own C (alrusdi fork, `56015e3`); it plays whole matches with
its own computer player, random powers, spins and wild shots mixed in.
`tests/c_match.rs` replays them: every ball at the same place to the last
bit after every shot, same steps, scores, groups, turn, winner, and the same
aim wherever a pot is on. 2026-12-23: 400 matches, 17,290 shots, all equal.
17 of them are in `tests/data`; `HALFBALL_MATCHES=dir` replays another set.
Run it after any change to vec, physics, table, rules or ai.

Differences from FooBillard, on purpose:

- `World::settle` (off in the comparison): a ball with a spin just under
  0.8333 rad/s could creep at 1 mm/s for over an hour (its longest shot in
  the 400 matches was 598,263 steps); now it stops.
- The computer aimed at the lower left pocket from outside the table (sign
  slip in `create_6hole_walls`); the harness patches the C the same way.
- With no pot on in 8-ball and 9-ball the computer plays the first legal
  ball it can reach, as its snooker player does (the C's `nth_in_game`
  counts balls already gone and may run off the list).
- Not ported: cue clearance over the cushions (`check_cue`), training mode,
  tournaments, network play.

## Licenses of what we link

No dependency may be Apache-2.0 only: `tools/licenses.sh` checks. That
rules out `rodio` (its `cpal`), the catalog's usual sound library; hence
miniaudio (public domain or MIT-0).

## Commands

```bash
cargo run --release
cargo run --release -- --demo                      # computers, all games, all views
cargo test --release
RUST_LOG=halfball=debug cargo run --release 2>halfball.log
asciiverse/record-preview.sh                       # the 100x30 catalog preview
target/release/halfball --seed 5 --still a.ppm --size 100x30 --watch --at 40 && tools/still.py a.ppm a.png
```

## The name

A half-ball shot is the classic billiards shot where the cue ball's center
aims at the object ball's edge, so half of one ball covers half of the
other.

## Source

- FooBillard++ by Holger Schäkel, after Florian Berger's FooBillard 3.0a:
  SourceForge `foobillardplus`, last release 3.43; the maintained fork the
  port was made from is github.com/alrusdi/foobillardplus.
- Every version is GPL-2.0-only, so Half Ball is too.
- FooBillard's sounds, music, textures and font are not used.

## Open

See `ROADMAP.md`.
