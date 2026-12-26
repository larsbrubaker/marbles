# Marbles

Glass marbles raced over toy-box courses, after Marble Madness. One course so far, Timber Run: a
safe road and a plank, a swinging hammer, a rope bridge and a finish arch. One player on a phone or
a desktop today; the plan for playing together is `Docs/marbles` in the GreatFriendsGames repo.

## Play it

```bash
cargo run
```

opens the desktop game. Pick **Stick** or **Swipe** and drag with the mouse, or steer with the
arrow keys or a gamepad. Hold the red button to brake; let go once it is hot to burst away.
Sound and tilt are only in the browser version.

In a browser, or on a phone on the same Wi-Fi (needs `wasm-pack`):

```bash
web/build.sh
python3 web/serve.py
```

It prints the two addresses. A phone gives its tilt sensor only to an https page, so the server
makes its own certificate and the phone warns about it once. "Time this device" on the menu says
how many frames a second it draws and what the physics costs. Add `?webgl` to the address to run
without WebGPU, as older phones do.

## Play it from an AI client

```bash
cargo run --release -p marbles-mcp
```

serves the game over the Model Context Protocol at `http://127.0.0.1:47810/mcp` (`.mcp.json`
names it). Time stands still between calls: a client steers up to eight marbles, runs any number
of ticks, and gets back any player's screen, the split screen, or a player's phone controller
(`pad0`...) as pictures.

## What is where

| Crate | What it is |
| --- | --- |
| `marbles` | The game: course, simulation, steering, camera, lettering, controller. No window, no browser. |
| `marbles-native` | A desktop window round it. |
| `marbles-web`, `web/` | A browser round it, with sound; the page, its build and its server. |
| `marbles-mcp` | The game with no window, for AI clients. |

It is drawn by `gfg-toy` (GFG-Engine) and simulated by `box3d-rust`. Both, and `agg-gui`, are read
from the checkouts beside this one: `rust-apps/{Marbles, agg-gui, box3d-rust}` and
`GreatFriendsGames/GFG-Engine`.

`scripts/gates.sh` is every check. The lettering is Titan One (SIL Open Font License, beside it).
The first prototype (Rapier, a phone tilt controller over WebRTC and peerjs) is in this
repository's history up to `715289d`.
