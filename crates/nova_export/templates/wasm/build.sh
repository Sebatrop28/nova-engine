#!/bin/sh
set -eu

cd "$(dirname "$0")"
if [ "$(wasm-bindgen --version 2>/dev/null || true)" != "wasm-bindgen 0.2.130" ]; then
    echo "Install the matching tool: cargo install wasm-bindgen-cli --version 0.2.130 --locked" >&2
    exit 1
fi

target_dir="$PWD/build/target"
(
    cd build
    cargo build -p nova_runtime --target wasm32-unknown-unknown --release --target-dir "$target_dir"
)
wasm-bindgen --target web --out-dir pkg "$target_dir/wasm32-unknown-unknown/release/nova_runtime.wasm"
