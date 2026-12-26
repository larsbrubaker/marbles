// Loads the game (marbles-web, built into public/pkg) into the page's canvas. The pkg files keep
// their names from build to build, so each is asked for with this build's stamp: without it a
// phone would go on playing an old copy after a release.
const status = document.getElementById('status');

// `?webgl` hides WebGPU, to see the page as a phone without it does.
if (new URLSearchParams(location.search).has('webgl')) {
  Object.defineProperty(navigator, 'gpu', { value: undefined });
}

const pkg = (name) => new URL(`./pkg/${name}?v=${__BUILD_ID__}`, document.baseURI).href;
try {
  const { default: init } = await import(/* @vite-ignore */ pkg('marbles_web.js'));
  await init({ module_or_path: pkg('marbles_web_bg.wasm') });
  status.remove();
  document.getElementById('game').focus();
} catch (error) {
  status.textContent = 'Marbles could not start: ' + error;
}

// Leaning a phone, or watching a race the phones steer, touches nothing for minutes: keep the
// screen from going dark. Browsers allow it after a tap, and drop it whenever the page is hidden.
let lock = null;
async function stayAwake() {
  if (!navigator.wakeLock || document.visibilityState !== 'visible' || (lock && !lock.released)) return;
  try {
    lock = await navigator.wakeLock.request('screen');
  } catch {
    // Low on battery, or not allowed: the phone sleeps when it likes.
  }
}
addEventListener('pointerup', stayAwake);
document.addEventListener('visibilitychange', stayAwake);
