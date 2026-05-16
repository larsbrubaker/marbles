// Phone-side controller. Connects to the game over peerjs by ID (from the
// URL ?peer=… set by the QR) and streams tilt frames over the data
// channel. Two input sources, arbitrated each frame:
//   * DeviceMotion (preferred when firing — requires a secure context),
//   * On-screen virtual joystick (always available; sole input on phones
//     where DeviceMotion is silent, e.g. Android Chrome over plain HTTP).

import { Peer, type DataConnection } from "peerjs";

const params = new URLSearchParams(window.location.search);
const peerId = params.get("peer");
const statusEl = document.getElementById("status") as HTMLParagraphElement;
const startBtn = document.getElementById("start") as HTMLButtonElement;
const liveEl = document.getElementById("live") as HTMLParagraphElement;
const padEl = document.getElementById("pad") as HTMLDivElement | null;
const knobEl = document.getElementById("pad-knob") as HTMLDivElement | null;
const sourceEl = document.getElementById("pad-source") as HTMLDivElement | null;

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
  startBtn.style.display = "none";
  setStatus("Requesting motion permission…");
  await requestMotionPermission();
  setStatus("Connecting…");
  if (padEl) padEl.classList.add("active");

  const peer = new Peer({ debug: 1 });
  let conn: DataConnection | undefined;
  peer.on("open", () => {
    conn = peer.connect(peerId!, { reliable: false, serialization: "json" });
    conn.on("open", () => {
      setStatus("Connected — tilt the phone or drag the pad.");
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

  // ── Joystick state ──
  let knobNormX = 0;
  let knobNormY = 0;
  let joystickActive = false;
  let activePointerId: number | null = null;
  function joystickFromClient(clientX: number, clientY: number): void {
    if (!padEl || !knobEl) return;
    const rect = padEl.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = clientX - cx;
    const dy = clientY - cy;
    const r = Math.min(rect.width, rect.height) / 2;
    let nx = dx / r;
    let ny = dy / r;
    const mag = Math.hypot(nx, ny);
    if (mag > 1.0) {
      nx /= mag;
      ny /= mag;
    }
    knobNormX = nx;
    knobNormY = ny;
    knobEl.style.left = `${50 + nx * 36}%`;
    knobEl.style.top = `${50 + ny * 36}%`;
  }
  function joystickRelease(): void {
    if (knobEl) {
      knobEl.style.left = "50%";
      knobEl.style.top = "50%";
    }
    joystickActive = false;
    activePointerId = null;
    knobNormX = 0;
    knobNormY = 0;
  }
  if (padEl) {
    padEl.addEventListener("pointerdown", (ev) => {
      activePointerId = ev.pointerId;
      padEl.setPointerCapture(ev.pointerId);
      joystickActive = true;
      joystickFromClient(ev.clientX, ev.clientY);
    });
    padEl.addEventListener("pointermove", (ev) => {
      if (!joystickActive || ev.pointerId !== activePointerId) return;
      joystickFromClient(ev.clientX, ev.clientY);
    });
    const finishPointer = (ev: PointerEvent) => {
      if (ev.pointerId !== activePointerId) return;
      try {
        padEl.releasePointerCapture(ev.pointerId);
      } catch {
        // releasePointerCapture throws if the pointer was already released
        // by the OS (rare race on touch end + pointercancel); ignore.
      }
      joystickRelease();
    };
    padEl.addEventListener("pointerup", finishPointer);
    padEl.addEventListener("pointercancel", finishPointer);
    padEl.addEventListener("pointerleave", finishPointer);
  }

  // ── Send loop arbitrates between DeviceMotion and the joystick ──
  let motionEvents = 0;
  let tiltsSent = 0;
  let gyrosSent = 0;
  let lastMotionMs = -1e9;
  let lastSentTiltMs = 0;
  let firstSampleAt = 0;
  let lastSentSource = "—";
  let lastTilt = { ax: 0, ay: 0, az: 0 };
  let lastGyro = { gx: 0, gy: 0, gz: 0 };

  setTimeout(() => {
    if (motionEvents === 0 && sourceEl) {
      const hint =
        window.location.protocol === "https:"
          ? "Motion permission may be denied in Settings."
          : "Page is on plain HTTP; modern browsers gate DeviceMotion behind HTTPS. Use the joystick.";
      sourceEl.textContent = `no motion — ${hint}`;
    }
  }, 2000);

  window.addEventListener("devicemotion", (ev) => {
    motionEvents += 1;
    if (motionEvents === 1) firstSampleAt = performance.now();
    lastMotionMs = performance.now();
    if (ev.accelerationIncludingGravity) {
      const a = ev.accelerationIncludingGravity;
      lastTilt = { ax: a.x ?? 0, ay: a.y ?? 0, az: a.z ?? 0 };
    }
    if (ev.rotationRate) {
      const r = ev.rotationRate;
      lastGyro = { gx: r.alpha ?? 0, gy: r.beta ?? 0, gz: r.gamma ?? 0 };
    }
  });

  function frame(): void {
    const now = performance.now();
    if (conn && conn.open && now - lastSentTiltMs >= 16) {
      const motionFresh = now - lastMotionMs < 500;
      let payload: { ax: number; ay: number; az: number; t_ms: number };
      if (motionFresh) {
        payload = { ...lastTilt, t_ms: now };
        lastSentSource = "motion";
      } else if (joystickActive || knobNormX !== 0 || knobNormY !== 0) {
        // Map joystick displacement to the gravity-projection convention
        // the real accelerometer reports: pad-right (+nx) maps to phone
        // tilted right (= ax negative); pad-up (-ny on Y-down screen)
        // maps to forward tilt (= ay negative). Scale 9.81 so the
        // existing tilt-as-force path feels identical to physical motion.
        payload = {
          ax: -knobNormX * 9.81,
          ay: knobNormY * 9.81,
          az: 0,
          t_ms: now,
        };
        lastSentSource = "joystick";
      } else {
        payload = { ax: 0, ay: 0, az: 0, t_ms: now };
        lastSentSource = "rest";
      }
      try {
        conn.send({ type: "tilt", ...payload });
        tiltsSent += 1;
      } catch (err) {
        console.warn("send tilt", err);
      }
      if (motionFresh) {
        try {
          conn.send({ type: "gyro", ...lastGyro, t_ms: now });
          gyrosSent += 1;
        } catch (err) {
          console.warn("send gyro", err);
        }
      }
      lastSentTiltMs = now;
    }
    if (liveEl) {
      const ageSec = firstSampleAt ? ((now - firstSampleAt) / 1000).toFixed(1) : "0.0";
      const connState = conn && conn.open ? "open" : conn ? "opening" : "no conn";
      liveEl.textContent =
        `src:${lastSentSource} motion:${motionEvents} tilt:${tiltsSent} gyro:${gyrosSent} conn:${connState} t:${ageSec}s`;
    }
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
});
