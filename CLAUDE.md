# Claude guidance for the Marbles repo

## Architecture invariants

- 4-crate workspace: `marbles-core` (logic + widgets + physics + net protocol), `marbles-native` (winit + wgpu + webrtc-rs), `marbles-wasm` (cdylib + web-sys WebRTC), `demo/` (TS shell + phone page). Mirrors agg-gui's demo-* pattern.
- `marbles-core` MUST stay `wasm32`-clean. No `tokio`, no `winit`, no `wgpu`. Both shells inject services through traits in `marbles_core::net::transport`.
- **Shell-minimum policy (load-bearing).** Platform shells contain **no game or UI content, period.** Everything visible to the user — every screen, widget, label, scene, audio cue, mode-switch, controller pad, QR scanner, settings panel, animation — lives in `marbles-core` and is shared by both shells via `marbles_core::ui::build_marbles_app`. A shell may **only** contain:
  - OS window / browser canvas creation,
  - wgpu device / surface init,
  - input event forwarding into agg-gui's `App`,
  - the WebRTC transport implementation (because the JS/Rust split is unavoidable),
  - a local HTTP server *only* on native and *only* for serving the static phone-controller page over the LAN.

  No widget construction, no widget tree composition, no game logic, no mode decisions, no string literals the user will see. If a shell file mentions a `marbles_core::ui::*Widget` type by name, that's a policy violation; rework the API so the shell calls a single core builder. `marbles-core/tests/platform_shell_policy.rs` enforces this; widen its forbidden-snippet list as new widgets land.

  This mirrors agg-gui's own demo-native / demo-wasm pattern and is what lets a single core binary host either the game or the controller depending on connection state (see "Mode switching" below).
- Platform split:
  - **Game / widget / layout / mode-switching code** → `marbles-core`
  - **GPU 3D scene + WGSL shaders** → `marbles-core::render::scene_3d` (uses wgpu via the shared `demo-wgpu` device/queue)
  - **Platform shell (OS window or browser canvas + event forwarding + WebRTC transport + LAN phone-page server)** → `marbles-native` and `marbles-wasm`
- **3D rendering target**: a widget-owned wgpu texture (color + depth) blitted into the canvas. Supports SSAA via an integer super-sample factor. Lets agg-gui paint 2D HUD/QR on top.
- **Physics: rapier3d.** Don't hand-roll. Fixed `(0, -9.8, 0)` gravity; phone tilt becomes a horizontal force vector applied each fixed step.
- **Fixed timestep:** physics runs through `agg_gui::FixedTimestep` at 60 Hz. Never feed wall-clock deltas into rapier. Slow frames may run up to four fixed updates before drawing; beyond that, drop time so collisions stay bounded.
- **All UI through agg-gui.** No custom widgets local to Marbles — every visible piece is an agg-gui widget. **When functionality is missing, add it to agg-gui itself** (in `../agg-gui/agg-gui/src/…`), don't work around it inside Marbles. Marbles is one of the real-app drivers proving agg-gui out.
- **No accounts, no persistence, no Supabase, no leaderboard.** WebRTC signaling rides the public peerjs cloud (`0.peerjs.com`). If a feature requires a stateful backend, it's out of scope for the prototype.
- Phone-flat == zero. There is no gyro-reset UI yet.

## Local development uses agg-gui as a path dep — improve it as you go

The workspace `Cargo.toml` redirects `agg-gui` to `../agg-gui/agg-gui` via `[patch.crates-io]`. **This is the default state** — every commit assumes contributors are running with the path override active.

When Marbles needs an agg-gui feature that doesn't exist yet, **add it to agg-gui** (not a one-off here). Workflow:

1. Make the change in `../agg-gui/agg-gui/src/…`.
2. Run Marbles against the patched local crate (`cargo check --workspace`).
3. When stable, publish a new agg-gui version (Lars handles this manually).
4. CI builds against the published crates.io version. The CI workflow clones `larsbrubaker/agg-gui` as a sibling so the path patch resolves there too.

Standalone clone: `git clone https://github.com/larsbrubaker/agg-gui.git ../agg-gui` from this repo's root.

## Mode switching: one core, two roles

A single Marbles build can be either the **game host** (renders the playfield, runs physics, accepts incoming tilt) or the **controller** (renders a joystick + ball preview, scans a QR with the camera, sends tilt outbound). The decision is made dynamically by `marbles-core::app_mode::AppMode`, not at compile time. Both shells just build `build_marbles_app` and start painting; the core picks the right widget tree based on connection state.

- **Default** = `AppMode::Game`. We register a peer ID with peerjs cloud, render the QR, wait for an inbound DataChannel.
- **Becomes** `AppMode::Controller` when the user (a) explicitly hits a "Connect to game" affordance in-app and (b) provides a peer ID — either via the camera QR scanner (planned: in-app camera capture + QR decode) or via paste. We then call `peer.connect(<id>)` outbound and stream joystick/tilt frames.
- **Reverts** to `AppMode::Game` on disconnect.

Phones running the WASM build can therefore *play* the game on their own (just sit in `Game` mode and never connect), or *control* another instance (scan that instance's QR with the camera and switch to `Controller` mode). Same binary, no separate "controller app".

The phone-page (`phone.html`) remains useful as the zero-install option for a casual user with a regular phone-camera QR scanner: they scan, the browser opens the phone page, and they're in controller mode without installing anything. Once in-app QR scanning lands, this becomes the fallback rather than the primary path.

**Camera QR scan in-app is a tracked TODO**, not yet implemented. The native side will use a webcam capture path (deferred — large dep surface); the WASM side will use `getUserMedia` + a JS QR decoder library, plumbed through wasm-bindgen.

## WebRTC stack

Three endpoints, one signaling cloud:

- **Phone** (`demo/phone.html` + `demo/src/phone.ts`): plain `peerjs` JS library.
- **Game on WASM** (`marbles-wasm` + `demo/src/signaling.ts`): `web-sys` `RTCPeerConnection` plus a small TypeScript shim that speaks peerjs's signaling protocol against `wss://0.peerjs.com/peerjs`.
- **Game on native** (`marbles-native`): `webrtc-rs` plus a Rust peerjs signaling client (WebSocket JSON over `tokio-tungstenite`).

The signaling protocol is documented at <https://github.com/peers/peerjs-server>. Match `OPEN`, `OFFER`, `ANSWER`, `CANDIDATE`, `LEAVE`, `HEARTBEAT`.

Phone connects by peer ID encoded in the QR. Both ends register as peers, the phone initiates the connection, a single `RTCDataChannel` carries `Tilt` JSON frames.

## Build & test

```bash
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# WASM
wasm-pack build marbles-wasm --target web --out-dir ../demo/public/pkg --no-typescript
```

`default-members` excludes `marbles-wasm` so plain `cargo build` doesn't drag wasm-only deps into a native build.

## File-size guardrail

`marbles-core/tests/file_line_count.rs` enforces 800 lines/file on first-party source. When it panics, **do a real refactor** — extract a coherent module. Don't compress code to slip under the limit.

## Plan

The top-level prototype plan lives at `C:\Users\LarsBrubaker\.claude\plans\i-want-to-make-jiggly-platypus.md` (host machine). Don't duplicate it here.
