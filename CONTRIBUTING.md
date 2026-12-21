# Contributing to LiveHub

Thank you for contributing to LiveHub!

## Local Setup

1. Install **Rust** (stable, with `rustfmt` and `clippy`), **Node.js 24+**, and **pnpm 11+**.
2. On **macOS**, install Xcode Command Line Tools. On **Windows**, install Visual Studio C++ Build Tools.
3. Install dependencies:
   ```bash
   pnpm install --frozen-lockfile
   ```

## Architecture Rules

- **`crates/core/`**: Keep DSP, queues, and wire protocol serializers/parsers pure Rust and OS-independent with unit tests.
- **`src-tauri/src/commands/`**: Thin IPC wrappers only. Put business logic in `audio/`, `live/`, `playback.rs`, `session.rs`, `notes.rs`, `request_log.rs`.
- **`src/bindings.ts`**: Never edit by hand. Regenerate with:
  ```bash
  cargo run --manifest-path src-tauri/Cargo.toml --features export-bindings --bin export-bindings
  ```
- **Audio safety**: Always exclude LiveHub's own process audio when capturing globally to prevent feedback loops. Keep capture/send/playback queues bounded newest-first.
- **Privacy**: Never log, store, commit, or echo API keys, raw audio bytes, raw transcripts, or session handles. Never commit real credentials or personal identifiers.
- **Errors**: Use typed `AppError` variants for IPC errors.

## Checks Before Opening a PR

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm exec biome check src vite.config.ts
pnpm exec tsc --noEmit
pnpm test
pnpm build
```

GitHub Actions runs these checks on Linux (frontend), macOS, and Windows.

## Pull Requests

- Keep changes focused and minimal.
- Add unit tests for new protocol, DSP, or data-store logic using synthetic data.
- If changing IPC commands or events, commit the regenerated `src/bindings.ts`.
