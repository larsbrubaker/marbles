// Browser bootstrap for Marbles' single Rust/agg-gui application.
//
// Owns: loading marbles-wasm, canvas input forwarding, PeerJS transport
// plumbing, and the requestAnimationFrame loop. It must not render visible
// game/controller UI or decide product modes; that belongs in marbles-core.

import { Peer, type DataConnection } from "peerjs";

// `wasm-pack build --no-typescript` does not emit .d.ts files, so we
// reference the generated module structurally.
type WasmModule = {
  default: (url?: string) => Promise<unknown>;
  render: (w: number, h: number, t: number) => void;
  set_device_pixel_ratio: (dpr: number) => void;
  peer_id: () => string;
  push_peer_msg: (json: string) => void;
  set_phone_connected: (yes: boolean) => void;
  on_mouse_move: (x: number, y: number) => void;
  on_mouse_down: (x: number, y: number, b: number) => void;
  on_mouse_up: (x: number, y: number, b: number) => void;
  on_mouse_leave: () => void;
  needs_draw: () => boolean;
};

const canvas = document.getElementById("marbles-canvas") as HTMLCanvasElement;

async function loadWasm(): Promise<WasmModule> {
  const url = new URL("../public/pkg/marbles_wasm.js", import.meta.url).toString();
  const mod = (await import(/* @vite-ignore */ url)) as WasmModule;
  const wasmUrl = new URL("../public/pkg/marbles_wasm_bg.wasm", import.meta.url).toString();
  await mod.default(wasmUrl);
  return mod;
}

function resizeToDPR(canvas: HTMLCanvasElement): { w: number; h: number } {
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.floor(canvas.clientWidth * dpr));
  const h = Math.max(1, Math.floor(canvas.clientHeight * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  return { w, h };
}

function wireInput(wasm: WasmModule, canvas: HTMLCanvasElement): void {
  const dpr = () => window.devicePixelRatio || 1;
  const local = (ev: MouseEvent | PointerEvent) => {
    const rect = canvas.getBoundingClientRect();
    const x = (ev.clientX - rect.left) * dpr();
    const y = (ev.clientY - rect.top) * dpr();
    return { x, y };
  };
  canvas.addEventListener("pointermove", (ev) => {
    const { x, y } = local(ev);
    wasm.on_mouse_move(x, y);
  });
  canvas.addEventListener("pointerdown", (ev) => {
    const { x, y } = local(ev);
    wasm.on_mouse_down(x, y, ev.button);
  });
  canvas.addEventListener("pointerup", (ev) => {
    const { x, y } = local(ev);
    wasm.on_mouse_up(x, y, ev.button);
  });
  canvas.addEventListener("pointerleave", () => {
    wasm.on_mouse_leave();
  });
}

function startPeer(wasm: WasmModule): void {
  const id = wasm.peer_id();
  if (!id) {
    console.error("marbles-wasm did not return a peer id");
    return;
  }
  const peer = new Peer(id, {
    debug: 1,
  });
  let phoneConnected = false;
  let lastPhoneMessageAt = 0;
  peer.on("open", () => {
    console.log(`marbles: peerjs registered as ${id}`);
  });
  peer.on("connection", (conn: DataConnection) => {
    console.log(`marbles: phone connected from ${conn.peer}`);
    phoneConnected = true;
    lastPhoneMessageAt = performance.now();
    wasm.set_phone_connected(true);
    conn.on("data", (raw) => {
      lastPhoneMessageAt = performance.now();
      const text = typeof raw === "string" ? raw : JSON.stringify(raw);
      wasm.push_peer_msg(text);
    });
    conn.on("close", () => {
      console.log("marbles: phone disconnected");
      phoneConnected = false;
      wasm.set_phone_connected(false);
    });
    conn.on("error", (err) => {
      console.warn("marbles: data-channel error", err);
      phoneConnected = false;
      wasm.set_phone_connected(false);
    });
  });
  peer.on("error", (err) => {
    console.warn("marbles: peerjs error", err);
  });
  setInterval(() => {
    if (phoneConnected && performance.now() - lastPhoneMessageAt > 2500) {
      console.warn("marbles: phone timed out");
      phoneConnected = false;
      wasm.set_phone_connected(false);
    }
  }, 500);
}

(async () => {
  const wasm = await loadWasm();
  wireInput(wasm, canvas);
  wasm.set_device_pixel_ratio(window.devicePixelRatio || 1);
  startPeer(wasm);

  const frame = (t: number) => {
    const { w, h } = resizeToDPR(canvas);
    if (wasm.needs_draw()) {
      wasm.render(w, h, t);
    }
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
})();
