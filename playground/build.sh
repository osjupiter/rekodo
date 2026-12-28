# Rebuilds the browser version:  bash playground/build.sh   (once: rustup target add wasm32-wasip1)
cd "$(dirname "$0")/.." && cargo build --release --target wasm32-wasip1 && cp "${CARGO_TARGET_DIR:-target}/wasm32-wasip1/release/rekodo.wasm" gm.mjs examples/* playground/
