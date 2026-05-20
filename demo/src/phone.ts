// Phone-side controller. Connects to the game over peerjs by ID (from the
// URL ?peer=… set by the QR) and streams tilt frames over the data
// channel. Two input sources, arbitrated each frame:
//   * DeviceMotion (preferred when firing — requires a secure context),
//   * On-screen virtual joystick (always available; sole input on phones
//     where DeviceMotion is silent, e.g. Android Chrome over plain HTTP).

import { Peer, type DataConnection } from "peerjs";

const params = new URLSearchParams(window.location.search);
let peerId = params.get("peer");
const statusEl = document.getElementById("status") as HTMLParagraphElement;
const startBtn = document.getElementById("start") as HTMLButtonElement;
const scanBtn = document.getElementById("scan") as HTMLButtonElement | null;
const liveEl = document.getElementById("live") as HTMLParagraphElement;
const padEl = document.getElementById("pad") as HTMLDivElement | null;
const knobEl = document.getElementById("pad-knob") as HTMLDivElement | null;
const sourceEl = document.getElementById("pad-source") as HTMLDivElement | null;
const scannerEl = document.getElementById("scanner") as HTMLDivElement | null;
const scannerVideo = document.getElementById("scanner-video") as HTMLVideoElement | null;
const scannerClose = document.getElementById("scanner-close") as HTMLButtonElement | null;
const scannerFile = document.getElementById("scanner-file") as HTMLInputElement | null;
const JOYSTICK_DEAD_ZONE_RADIUS = 0.12;

type BarcodeDetectorCtor = new (opts?: { formats?: string[] }) => {
  detect: (source: CanvasImageSource) => Promise<Array<{ rawValue: string }>>;
};
type QrDecoder = (source: CanvasImageSource) => Promise<string | null>;
type JsQr = (
  data: Uint8ClampedArray,
  width: number,
  height: number,
) => { data: string } | null;

const clientInfo = {
  mobile:
    matchMedia("(pointer: coarse)").matches ||
    /Android|iPhone|iPad|iPod/i.test(navigator.userAgent),
  dpr: window.devicePixelRatio || 1,
  highDpi: (window.devicePixelRatio || 1) >= 1.5,
};
document.body.classList.toggle("mobile", clientInfo.mobile);
document.body.classList.toggle("hidpi", clientInfo.highDpi);
padEl?.style.setProperty("--dead-zone-radius", `${JOYSTICK_DEAD_ZONE_RADIUS * 100}%`);
let stopScanner: (() => void) | null = null;
let qrDecoderPromise: Promise<QrDecoder | null> | null = null;

function setStatus(text: string): void {
  if (statusEl) statusEl.textContent = text;
}

function setDisconnectedUi(text: string): void {
  setStatus(text);
  if (scanBtn) scanBtn.style.display = "";
  if (startBtn.style.display === "none") {
    startBtn.style.display = "";
    startBtn.textContent = "Reconnect";
  }
  startBtn.disabled = !peerId;
}

function setConnectedUi(): void {
  setStatus("Connected — tilt the phone or drag the pad.");
  if (scanBtn) scanBtn.style.display = "none";
}

function setPeerId(nextPeerId: string): void {
  peerId = nextPeerId;
  const url = new URL(window.location.href);
  url.searchParams.set("peer", nextPeerId);
  window.history.replaceState(null, "", url);
  startBtn.disabled = false;
  if (scanBtn) scanBtn.style.display = "";
  setStatus("Desktop QR scanned. Tap to start.");
}

function peerIdFromQr(raw: string): string | null {
  try {
    const url = new URL(raw);
    return url.searchParams.get("peer");
  } catch {
    return new URLSearchParams(raw.startsWith("?") ? raw : `?${raw}`).get("peer");
  }
}

function loadScript(src: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const existing = document.querySelector(`script[src="${src}"]`);
    if (existing) {
      resolve();
      return;
    }
    const script = document.createElement("script");
    script.src = src;
    script.async = true;
    script.onload = () => resolve();
    script.onerror = () => reject(new Error(`failed to load ${src}`));
    document.head.appendChild(script);
  });
}

async function qrDecoder(): Promise<QrDecoder | null> {
  if (qrDecoderPromise) return qrDecoderPromise;
  qrDecoderPromise = (async () => {
    const Detector = (window as unknown as { BarcodeDetector?: BarcodeDetectorCtor })
      .BarcodeDetector;
    if (Detector) {
      const detector = new Detector({ formats: ["qr_code"] });
      return async (source) => {
        const codes = await detector.detect(source);
        return codes[0]?.rawValue ?? null;
      };
    }

    try {
      await loadScript("https://cdn.jsdelivr.net/npm/jsqr@1.4.0/dist/jsQR.js");
    } catch (err) {
      console.warn("load jsQR", err);
      return null;
    }
    const jsQR = (window as unknown as { jsQR?: JsQr }).jsQR;
    if (!jsQR) return null;
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return null;
    return async (source) => {
      const width =
        source instanceof HTMLVideoElement
          ? source.videoWidth
          : "width" in source
            ? Number(source.width)
            : 0;
      const height =
        source instanceof HTMLVideoElement
          ? source.videoHeight
          : "height" in source
            ? Number(source.height)
            : 0;
      if (width <= 0 || height <= 0) return null;
      canvas.width = width;
      canvas.height = height;
      ctx.drawImage(source, 0, 0, width, height);
      const image = ctx.getImageData(0, 0, width, height);
      return jsQR(image.data, width, height)?.data ?? null;
    };
  })();
  return qrDecoderPromise;
}

if (!peerId) {
  setDisconnectedUi("Scan the desktop QR, or open this page from the QR code.");
} else if (scanBtn) {
  scanBtn.style.display = "none";
}

async function scanDesktopQr(): Promise<void> {
  if (!navigator.mediaDevices?.getUserMedia || !scannerEl || !scannerVideo) {
    setStatus("Camera stream unavailable in this browser context.");
    return;
  }
  let stream: MediaStream | undefined;
  let scanning = true;
  stopScanner = () => {
    scanning = false;
    stream?.getTracks().forEach((track) => track.stop());
  };
  try {
    const decodeQr = await qrDecoder();
    if (!decodeQr) {
      setStatus("QR decoder unavailable, but camera access was requested.");
      return;
    }
    stream = await navigator.mediaDevices.getUserMedia({
      video: { facingMode: { ideal: "environment" } },
      audio: false,
    });
    scannerVideo.srcObject = stream;
    scannerEl.classList.add("active");
    scannerEl.setAttribute("aria-hidden", "false");
    await scannerVideo.play();
    setStatus("Point the camera at the desktop QR code.");

    while (scanning) {
      const raw = await decodeQr(scannerVideo);
      const scannedPeer = raw ? peerIdFromQr(raw) : null;
      if (scannedPeer) {
        setPeerId(scannedPeer);
        scanning = false;
      }
      if (scanning) {
        await new Promise((resolve) => setTimeout(resolve, 120));
      }
    }
  } catch (err) {
    console.warn("qr scan", err);
    if (scanning) {
      setStatus("Could not use the camera. Check browser camera permission.");
    }
  } finally {
    scannerEl?.classList.remove("active");
    scannerEl?.setAttribute("aria-hidden", "true");
    stream?.getTracks().forEach((track) => track.stop());
    stopScanner = null;
  }
}

scanBtn?.addEventListener("click", () => void scanDesktopQr());
scannerClose?.addEventListener("click", () => {
  stopScanner?.();
  scannerEl?.classList.remove("active");
  scannerEl?.setAttribute("aria-hidden", "true");
  if (scannerVideo) scannerVideo.srcObject = null;
});
scannerFile?.addEventListener("change", async () => {
  const file = scannerFile.files?.[0];
  scannerFile.value = "";
  if (!file) return;
  try {
    const decodeQr = await qrDecoder();
    if (!decodeQr) return;
    const bitmap = await createImageBitmap(file);
    const raw = await decodeQr(bitmap);
    bitmap.close();
    const scannedPeer = raw ? peerIdFromQr(raw) : null;
    if (scannedPeer) {
      setPeerId(scannedPeer);
    } else {
      setStatus("No Marbles QR code found in that image.");
    }
  } catch (err) {
    console.warn("qr image scan", err);
    setStatus("Could not scan that image.");
  }
});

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
  let connectionActive = false;
  let lastSuccessfulSendMs = performance.now();
  const disconnect = (text: string) => {
    if (!connectionActive && (!conn || !conn.open)) {
      setDisconnectedUi(text);
      return;
    }
    connectionActive = false;
    try {
      conn?.send({ type: "bye" });
    } catch {
      // Best effort only; the data channel may already be gone.
    }
    conn?.close();
    peer.destroy();
    setDisconnectedUi(text);
  };
  peer.on("open", () => {
    conn = peer.connect(peerId!, { reliable: false, serialization: "json" });
    conn.on("open", () => {
      connectionActive = true;
      lastSuccessfulSendMs = performance.now();
      setConnectedUi();
      try {
        conn!.send({
          type: "hello",
          phone_id: peer.id,
          mobile: clientInfo.mobile,
          dpr: clientInfo.dpr,
          high_dpi: clientInfo.highDpi,
        });
      } catch (err) {
        console.warn("send hello", err);
      }
    });
    conn.on("close", () => disconnect("Disconnected — scan the desktop QR again or reconnect."));
    conn.on("error", (err) => {
      console.warn("data-channel error", err);
      disconnect(`Error: ${err.type ?? err}`);
    });
  });
  peer.on("error", (err) => {
    console.warn("peerjs error", err);
    disconnect(`peerjs error: ${err.type ?? err}`);
  });
  document.addEventListener(
    "visibilitychange",
    () => {
      if (document.hidden && connectionActive) {
        disconnect("Disconnected while the phone was asleep.");
      }
    },
    { once: true },
  );
  window.addEventListener("pagehide", () => disconnect("Disconnected."), { once: true });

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
    if (mag < JOYSTICK_DEAD_ZONE_RADIUS) {
      nx = 0;
      ny = 0;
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
    if (connectionActive && now - lastSuccessfulSendMs > 2500) {
      disconnect("Disconnected after the phone paused.");
      return;
    }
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
        lastSuccessfulSendMs = now;
      } catch (err) {
        console.warn("send tilt", err);
        disconnect("Disconnected while sending tilt.");
      }
      if (motionFresh) {
        try {
          conn.send({ type: "gyro", ...lastGyro, t_ms: now });
          gyrosSent += 1;
          lastSuccessfulSendMs = now;
        } catch (err) {
          console.warn("send gyro", err);
          disconnect("Disconnected while sending gyro.");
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
