// Phone-side controller. Connects to the game over peerjs by ID (from the
// URL ?peer=… set by the QR), asks for DeviceMotion permission, and streams
// tilt frames over the data channel.

import { Peer, type DataConnection } from "peerjs";

const params = new URLSearchParams(window.location.search);
const peerId = params.get("peer");
const statusEl = document.getElementById("status") as HTMLParagraphElement;
const startBtn = document.getElementById("start") as HTMLButtonElement;
const liveEl = document.getElementById("live") as HTMLParagraphElement;

function setStatus(text: string): void {
  if (statusEl) statusEl.textContent = text;
}

if (!peerId) {
  setStatus("Missing ?peer=<id> in URL — scan the QR from the game.");
  startBtn.disabled = true;
}

type DeviceMotionEventCtor = typeof DeviceMotionEvent & {
  requestPermission?: () => Promise<"granted" | "denied">;
};

async function requestMotionPermission(): Promise<boolean> {
  const ctor = window.DeviceMotionEvent as DeviceMotionEventCtor | undefined;
  if (ctor && typeof ctor.requestPermission === "function") {
    try {
      const result = await ctor.requestPermission();
      return result === "granted";
    } catch (err) {
      console.warn("DeviceMotion permission rejected", err);
      return false;
    }
  }
  // Android / desktop Chrome: no explicit permission flow.
  return true;
}

startBtn.addEventListener("click", async () => {
  if (!peerId) return;
  startBtn.disabled = true;
  setStatus("Requesting motion permission…");
  const ok = await requestMotionPermission();
  if (!ok) {
    setStatus("Motion permission denied.");
    startBtn.disabled = false;
    return;
  }
  setStatus("Connecting…");
  const peer = new Peer({ debug: 1 });
  let conn: DataConnection | undefined;
  peer.on("open", () => {
    conn = peer.connect(peerId, { reliable: false, serialization: "json" });
    conn.on("open", () => {
      setStatus("Connected — tilt the phone.");
      try {
        conn!.send({ type: "hello", phone_id: peer.id });
      } catch (err) {
        console.warn("send hello", err);
      }
    });
    conn.on("close", () => setStatus("Disconnected"));
    conn.on("error", (err) => {
      console.warn("data-channel error", err);
      setStatus(`Error: ${err.type ?? err}`);
    });
  });
  peer.on("error", (err) => {
    console.warn("peerjs error", err);
    setStatus(`peerjs error: ${err.type ?? err}`);
  });

  let lastSend = 0;
  window.addEventListener("devicemotion", (ev) => {
    const accel = ev.accelerationIncludingGravity;
    const rot = ev.rotationRate;
    const now = performance.now();
    if (now - lastSend < 16) return; // throttle to ~60 Hz
    lastSend = now;
    if (accel) {
      const ax = accel.x ?? 0;
      const ay = accel.y ?? 0;
      const az = accel.z ?? 0;
      if (liveEl) {
        liveEl.textContent = `accel: ${ax.toFixed(2)}, ${ay.toFixed(2)}, ${az.toFixed(2)}`;
      }
      if (conn && conn.open) {
        conn.send({ type: "tilt", ax, ay, az, t_ms: now });
      }
    }
    if (rot && conn && conn.open) {
      const gx = rot.alpha ?? 0;
      const gy = rot.beta ?? 0;
      const gz = rot.gamma ?? 0;
      conn.send({ type: "gyro", gx, gy, gz, t_ms: now });
    }
  });
});
