// Checks that a browser's wasm plays every game to the very same end as this machine: friends
// online each run the game themselves and must agree to the last bit. Needs node, and the
// wasm32-unknown-unknown target.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const cargo = (...args) =>
  execFileSync('cargo', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 26 });

const here = cargo('run', '--release', '-q', '-p', 'marbles', '--example', 'fingerprint');
const wasm = 'wasm32-unknown-unknown';
cargo('build', '--release', '-q', '-p', 'marbles', '--example', 'fingerprint_web', '--target', wasm);
const target = JSON.parse(cargo('metadata', '--no-deps', '--format-version', '1')).target_directory;
const module = new WebAssembly.Module(readFileSync(`${target}/${wasm}/release/examples/fingerprint_web.wasm`));

// The browser's own functions, none of which a simulation may need.
const imports = {};
for (const { module: from, name } of WebAssembly.Module.imports(module)) {
  (imports[from] ??= {})[name] = () => {
    throw new Error(`the simulation called ${name}`);
  };
}
const { memory, fingerprint } = new WebAssembly.Instance(module, imports).exports;
const at = BigInt.asUintN(64, fingerprint());
const text = new Uint8Array(memory.buffer, Number(at & 0xffffffffn), Number(at >> 32n));
const there = new TextDecoder().decode(text);

const [ours, theirs] = [here, there].map((t) => t.trim().split('\n'));
const odd = ours.filter((line, i) => line !== theirs[i]);
for (const line of odd) console.error(`differs in a browser: ${line.split(/ [0-9a-f]{16}/)[0]}`);
if (odd.length || ours.length !== theirs.length || !ours[0]) process.exit(1);
console.log(`${ours.length} games end the same here and in wasm`);
