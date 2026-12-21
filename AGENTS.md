# LiveHub
- Build & validate: `pnpm install --frozen-lockfile`, `just bindings`, `just check`, `just dev`, `just build`.
- Rust: `src-tauri/src/commands` only handles IPC orchestration; `audio/`, `live/`, `playback.rs`, `session.rs` implement runtime behavior; `crates/core` holds platform-independent DSP and wire protocols.
- Audio capture: macOS uses ScreenCaptureKit / CoreAudio Process Tap (`audio/macos.rs`, `audio/tap.m`); Windows uses WASAPI Process Loopback (`audio/windows.rs`). Always exclude the app's own process audio when capturing globally.
- Do not hand-edit `src/bindings.ts`. Regenerate via `cargo run --manifest-path src-tauri/Cargo.toml --features export-bindings --bin export-bindings`.
- Never log, store, commit, or echo API keys, raw audio, raw transcript text, or session resumption handles. Never run `--ignored` live network tests without explicit approval.
- Keep all queues bounded newest-first, cleanly stop capture/socket/playback on stop, and keep IPC errors typed (`AppError`). Use synthetic data in unit tests.
