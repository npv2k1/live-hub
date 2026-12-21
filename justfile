dev:
    pnpm tauri dev --config src-tauri/tauri.dev.conf.json

bindings:
    cargo run --manifest-path src-tauri/Cargo.toml --features export-bindings --bin export-bindings

check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    pnpm exec biome check src vite.config.ts
    pnpm exec tsc --noEmit
    pnpm test
    just bindings
    git diff --exit-code -- src/bindings.ts

build:
    pnpm tauri build

build-dev:
    ./scripts/build-dev.sh

verify-dev:
    ./scripts/verify-dev.sh
