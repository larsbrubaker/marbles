#!/usr/bin/env bash
# Builds the browser version into web/pkg. Then `web/serve.py` serves it.
# Needs wasm-pack (`cargo install wasm-pack`).
set -euo pipefail
cd "$(dirname "$0")/.."
wasm-pack build marbles-web --profile wasm-release --no-opt --target web \
  --out-dir ../web/pkg --no-typescript
rm -f web/pkg/.gitignore web/pkg/package.json
echo "Built web/pkg. Serve it: python3 web/serve.py"
