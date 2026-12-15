#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --release --lib --target wasm32-unknown-unknown --no-default-features
wasm-bindgen --target web --out-dir web/public/wasm --out-name flow --no-typescript target/wasm32-unknown-unknown/release/flow_intelligence.wasm
npm --prefix web run build
