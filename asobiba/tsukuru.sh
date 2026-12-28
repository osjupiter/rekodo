# ブラウザ版を作り直す:  bash asobiba/tsukuru.sh   (はじめに1回 rustup target add wasm32-wasip1)
cd "$(dirname "$0")/.." && cargo build --release --target wasm32-wasip1 && cp target/wasm32-wasip1/release/rekodo.wasm gm.mjs rei/* asobiba/
