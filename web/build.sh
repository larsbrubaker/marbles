#!/usr/bin/env bash
# Builds the browser version into web/dist, as the Great Friends Games site does. Then
# `web/serve.py` serves it. Needs wasm-pack (`cargo install wasm-pack`) and bun.
set -euo pipefail
cd "$(dirname "$0")/.."
wasm-pack build marbles-web --target web --out-dir ../web/public/pkg --no-typescript
cd web && bun install --frozen-lockfile && bun run build
echo "Built web/dist. Serve it: python3 web/serve.py"
