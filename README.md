# Half Ball

![The table at an angle, the cue ready to break](docs/table.png)

Billiards in the terminal: 8-ball, 9-ball, carom and snooker, against the
computer, a friend at the same keyboard, or as a spectator. See the table
from above, turn it round at an angle, or look down the cue. Balls roll, spin, follow, draw and jump.

Needs a terminal of 80x24 or more (100x30 is better) with 24-bit color, and
a font or terminal that draws Unicode's sextants and wedges; `P` or `--half`
switches to plain half blocks.

## Playing

| Key | |
|---|---|
| Left, Right | turn the cue; hold for faster, Shift or `,` `.` for finer |
| Up, Down | power |
| W A S D, X | where the tip strikes the ball; back to the middle |
| `[` `]` | lower, raise the butt of the cue |
| Space, Enter | put the ball down, shoot |
| Mouse | point to aim, press and pull back, let go to shoot; wheel for power |
| V | next view: from above, the whole table at an angle, down the cue |
| Q, E | turn the table; or drag it with the right mouse button |
| PgUp, PgDn, `+`, `-` | camera higher, lower, nearer, farther |
| G, H, B | aiming lines, hint, pick the ball in hand up again |
| F, M, P | faster, sound, picture |
| Esc | menu |

Gamepad: left stick aims, right stick sets the spin, d-pad fine aim and
power, A shoots, X hints, Y changes the view, B goes back.

`halfball --help` lists the options.

## Building

`cargo build --release` with Rust 1.93 (older versions not tried) and a C compiler; on Linux
also libudev's headers, for gamepads (`--no-default-features` does without).

## Credits

- The physics, rules, tables and computer player are those of
  **FooBillard** by Florian Berger (2001) and **FooBillard++** by Holger
  Schäkel (2010 to 2013), ported from C to Rust from
  github.com/alrusdi/foobillardplus.
- Sound output: miniaudio by David Reid (public domain or MIT-0).

## License

GNU General Public License version 2 only, as FooBillard; see `LICENSE`.
