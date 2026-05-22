# Marbles

[Live Demo](https://larsbrubaker.github.io/marbles/) · [Repository](https://github.com/larsbrubaker/marbles)

3D ball-rolling game in Rust. The marble lives on a static playfield; a phone (iPhone or Android) acts as the controller, streaming its accelerometer over WebRTC. Tilt the phone, the ball rolls.

Built with [agg-gui](https://github.com/larsbrubaker/agg-gui) for everything UI, [rapier3d](https://rapier.rs/) for physics, and [peerjs](https://peerjs.com/) for browser-side signaling. Native (winit + wgpu) and WebAssembly both build from the same workspace.

## Quick start

```bash
# Native
cargo run -p marbles-native

# WebAssembly
wasm-pack build marbles-wasm --target web --out-dir ../demo/public/pkg --no-typescript --no-opt
cd demo && bun install && bun run dev
```

Open the game, scan the QR code in the corner with a phone, allow motion permission on the phone — the ball rolls when you tilt.

## Workspace layout

```
marbles-core/      # game logic + physics + widgets (target-agnostic; wasm32-clean)
marbles-native/    # winit + wgpu + webrtc-rs + peerjs signaling client
marbles-wasm/      # cdylib wasm-bindgen shell (web-sys WebRTC)
demo/              # TypeScript bundling shell + phone controller page
```

`marbles-core` is `wasm32`-clean — no `tokio`, no `winit`, no `wgpu`. Both shells inject a `Transport` impl that drains WebRTC data-channel messages.

## How the controller works

1. The game shows a QR code that encodes the phone-controller URL plus a short peer ID.
2. The phone scans it, opens `phone.html`, and uses [peerjs](https://peerjs.com/) to connect by peer ID through the public peerjs cloud (`0.peerjs.com`).
3. The game's WebRTC stack (native: `webrtc-rs`; WASM: `web-sys` RTCPeerConnection) speaks the same peerjs signaling protocol so both endpoints meet over STUN.
4. The phone streams `Tilt { ax, ay, az }` over a WebRTC data channel; the game treats it as a horizontal force vector on the ball each fixed-step.

Phone held flat == zero. No calibration UI yet.

## Architecture invariants

See [CLAUDE.md](CLAUDE.md).

## License

MIT — see [LICENSE](LICENSE).
