#!/usr/bin/env bash
# Every check for Marbles; the first failure stops it. Needs the sibling checkouts (README.md).
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== fmt";    cargo fmt -p marbles -p marbles-sound -p marbles-web -p marbles-native -p marbles-mcp -- --check
echo "== clippy"; cargo clippy --workspace --all-targets -- -D warnings
echo "== tests";  cargo test --workspace
echo "== wasm";   cargo check -p marbles-web --target wasm32-unknown-unknown
echo "== lab";    cargo check -p marbles-web --target wasm32-unknown-unknown --features lab
echo "== same";   node scripts/same.mjs
echo "gates: all passed"
