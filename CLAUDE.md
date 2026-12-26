# Claude guidance for Marbles

README.md says how to run it and what each crate is. The design and its open questions are
`Docs/marbles` in the GreatFriendsGames repo.

- **`marbles` is the game; the other crates are shells.** They open a window or a page, pass on
  input and time, and decide nothing. The game crate knows no window, no browser and no thread.
- **The simulation is deterministic.** `sim` and `course` run at 60 ticks a second on whole-number
  commands: no wall clock, no `std` trigonometry, nothing random. The same commands give the same
  run in a browser and natively, and a run can be saved, restored and replayed; multiplayer rests
  on this. Everything only seen (`run`'s cameras and words, `signs`, `pad`, `look`) stays out of it.
- **Look at it by playing it.** `marbles-mcp` steers every player and pictures any screen at any
  tick. Check a change to the look or the feel there, beside `Docs/marbles/img`, not by reading code.
- **Everything must run on a phone's WebGL2** (`?webgl`). The look is `gfg-toy`'s: improve it
  there, for every game, and never name this game in the engine.
- **Fix a gap in our libraries in the library** (agg-gui, box3d-rust, GFG-Engine), not round it here.
- `tests/file_line_count.rs` stops a file at 800 lines: that means split it along its parts, never
  squeeze it.
- **Done** is `scripts/gates.sh` green.
