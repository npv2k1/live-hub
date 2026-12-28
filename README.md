# LiveHub

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/npv2k1/live-hub/actions/workflows/ci.yml/badge.svg)](https://github.com/npv2k1/live-hub/actions/workflows/ci.yml)

**LiveHub** is an open-source, cross-platform desktop app (**macOS** & **Windows**) that captures live system or per-app audio, streams it to **Gemini Live Translate** (or compatible OpenAI Realtime WebSocket gateways), plays back translated speech in real time, and saves bilingual transcripts locally. No microphone required.

## Features

- **Real-time audio translation** powered by `gemini-4-live-translate` and `gemini-3.5-live-translate-preview` (plus custom WebSocket gateways speaking Gemini `BidiGenerateContent` or OpenAI Realtime `/v1/realtime`).
- **System & per-app audio capture** with automatic feedback-loop exclusion:
  - **macOS 13+**: ScreenCaptureKit (`Original` mode) and CoreAudio Process Tap on macOS 14.2+ (`Background` & `DubOnly` modes).
  - **Windows 10 (20348+) / 11**: WASAPI Process Loopback (`Original` mode), excluding LiveHub's own process tree.
- **Anti-stutter streaming playback**: Bounded jitter-aware `PlaybackBuffer` with soft fade-in/fade-out ramps, live volume slider, and configurable prebuffer/jitter delay.
- **Resilient live sessions**: Make-before-break `GoAway` handoff, session resumption, context window compression, 20 s WebSocket ping keepalive, and jittered exponential reconnect backoff.
- **70+ target languages** (BCP-47), curated fixed voices + custom voice names, register presets, custom system instructions, glossary support, and VAD tuning.
- **Privacy-first local notes & request log inspector**: Local JSONL transcripts, optional local WAV recordings, and a real-time **Request Log** viewer with automatic redaction of API keys, raw audio bytes, transcripts, and session handles.
- **OS-native credential storage**: macOS Keychain & Windows Credential Manager via `keyring` (JavaScript never sees raw API keys).
- **Light & Dark UI** designed with clean macOS/iOS-inspired tokens and translucent sidebars.

## Requirements

### Runtime
- **macOS 13.0+** (macOS 14.2+ required for `DubOnly` and `Background` capture modes). Grant **System Settings → Privacy & Security → Screen & System Audio Recording** when prompted.
- **Windows 10 build 20348+ / Windows 11** (64-bit) with WebView2 Runtime. No Screen Recording permission is required. Currently supports `Original` (`Gốc + dịch`) capture mode via WASAPI Process Loopback.

### Build from source
- **Rust** (stable, with `rustfmt` and `clippy`)
- **Node.js 24+** and **pnpm 11+**
- **macOS**: Xcode Command Line Tools (to compile `src-tauri/src/audio/tap.m` and ScreenCaptureKit bindings)
- **Windows**: Visual Studio Build Tools with C++ workload (for `windows` / `cpal` / Tauri)
- Optional: [`just`](https://github.com/casey/just) command runner

## Getting Started

```bash
git clone https://github.com/npv2k1/live-hub.git
cd live-hub
pnpm install --frozen-lockfile
```

### Run in development

```bash
pnpm tauri dev --config src-tauri/tauri.dev.conf.json
# or: just dev
```

### Build installers

```bash
pnpm tauri build
# macOS produces .app / .dmg
# Windows produces .msi / NSIS .exe
```

### Configure API keys

Open **Settings → API key** inside LiveHub and save your key to the OS credential store (macOS Keychain or Windows Credential Manager). Alternatively, launch from a terminal with an environment variable:

| Mode | App Bundle ID | Environment Variable |
| --- | --- | --- |
| Dev | `io.github.npv2k1.livehub.dev` | `LIVE_HUB_DEV_GEMINI_API_KEY` |
| Prod | `io.github.npv2k1.livehub` | `GEMINI_API_KEY` |

For custom API gateways (e.g., `wss://your-gateway.example/live/v1/realtime`), select **API Gateway (Gemini Live)** in Settings and configure the WebSocket URL and auth mode. LiveHub auto-detects Gemini `BidiGenerateContent` vs. OpenAI Realtime `/v1/realtime` (`session.created` → `session.update` at 24 kHz PCM16) and appends `?model=<model>` when needed.

## Keyboard Shortcuts

| Action | macOS | Windows |
| --- | --- | --- |
| Start / Stop session | `⌘R` | `Ctrl+R` |
| Open Request Log | `⌘L` | `Ctrl+L` |
| Open Settings | `⌘,` | `Ctrl+,` |
| Return to main view | `Esc` | `Esc` |

## Architecture

```text
live-hub/
├── crates/core/          # Platform-independent DSP, PlaybackBuffer, Gemini & Realtime protocols
├── src-tauri/
│   ├── src/audio/        # macOS (ScreenCaptureKit + CoreAudio tap) & Windows (WASAPI loopback)
│   ├── src/live/         # WebSocket transport, protocol detection, error extraction
│   ├── src/commands/     # Typed Tauri IPC commands (specta)
│   ├── src/playback.rs   # Cross-platform cpal output with jitter buffering
│   ├── src/session.rs    # Live session lifecycle, reconnects, GoAway handoff, telemetry
│   └── src/request_log.rs# Bounded privacy-safe JSONL request log store
├── src/                  # React 19 + TypeScript + Vite + Tailwind CSS UI
└── .github/workflows/    # CI (frontend, macOS, Windows) & Release builds
```

## Privacy & Security

- No telemetry, no analytics, and no LiveHub backend server.
- Audio is only captured and streamed while you explicitly run a session.
- API keys are stored exclusively in the OS credential store and never exposed to the frontend webview or written to logs.
- Request Log entries redact API keys, PCM audio payloads, transcript text, and session resumption handles.
- See [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

## Verification

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --manifest-path src-tauri/Cargo.toml --features export-bindings --bin export-bindings
pnpm exec biome check src vite.config.ts
pnpm exec tsc --noEmit
pnpm test
pnpm build
```

Note: Live network tests against real providers are marked `#[ignore]` and are never executed by default.

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

Released under the [MIT License](LICENSE).

## Computer Use (preview, macOS 14+)

Open **Computer Use** from the monitor icon in LiveHub's main toolbar. Stop any
translation or recording session first. Grant Screen Recording and Accessibility
in System Settings, then choose an OpenAI-compatible vision model (for example,
a locally running Ollama vision model). The base URL defaults to
`http://127.0.0.1:11434/v1`; LiveHub does not install or download a model for you.
Remote connections must use HTTPS. An optional API key is stored separately in
Keychain, scoped to the exact endpoint and app bundle.

1. Enter a task and capture the primary display. LiveHub temporarily hides its
   own window and keeps the PNG in memory.
2. Inspect the preview and explicitly send it and your task to your chosen model.
   No screenshot is sent just by capturing it.
3. Review the one proposed action, including highlighted coordinates or exact
   replacement text. Approve it once or stop.
4. Before dispatch, LiveHub hides itself and captures again. If the screen,
   display geometry, or text-field identity changed, it refuses the action.
   Capture again to verify the result and plan the next step.

This is a supervised, one-step planner, not a continuous autonomous agent.
It supports primary-display click, scroll, and replacing the value of a
currently focused ordinary editable Accessibility field; no arbitrary
keyboard shortcuts, terminal/shell tools, or automatic submission. An
acknowledged dispatch is not proof that the task succeeded. Screen contents
may be sensitive: close private windows before sharing, and choose only a
trusted model endpoint. Stop invalidates unexecuted proposals and pending
requests, but cannot undo an already dispatched action. Screenshots, goals,
and model plans are not persisted in LiveHub notes or request logs.

Windows and other platforms retain existing translation/recording support;
Computer Use reports unsupported until a native controller is implemented.
Voice steering, realtime screen/audio transport, multi-monitor support, and
automatic planning across steps are future work. Test native input only on
a disposable desktop/sample document and with explicit consent.
