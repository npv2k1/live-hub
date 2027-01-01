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
- **Local credential storage**: `credentials.json` in a private user directory; no platform keychain (JavaScript never receives stored keys).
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

Open **Settings → API key** inside LiveHub and save your key to the local credential file (not separately encrypted). Alternatively, launch from a terminal with an environment variable:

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
- Stored API keys stay in the local credential file, are not returned to the frontend webview, and are never written to logs.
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

### Chế độ Phụ đề nổi (macOS & Windows)

Ở màn hình chính, bật **Phụ đề nổi** trước khi bắt đầu phiên dịch (hoặc chọn
trong Settings → Chế độ âm thanh). LiveHub giữ nguyên tiếng hệ thống qua
ScreenCaptureKit trên macOS hoặc WASAPI loopback trên Windows, tiếp tục nhận bản dịch và lưu note nhưng không mở thiết bị
phát tiếng dịch. Phụ đề được đặt gần đáy màn hình đang chứa cửa sổ LiveHub,
trên các ứng dụng khác và không nhận chuột hay focus. Dừng phiên để đổi chế
độ hoặc ẩn lớp phụ đề. Chế độ vẫn sử dụng các giao thức dịch hiện có; không
ngụ ý provider chỉ gửi văn bản hoặc giảm phí API.

Trên macOS, lớp phụ đề là NSPanel AppKit native (không bật private API của Tauri).

Kiểm tra macOS và Windows thủ công: mở ứng dụng phát âm thanh và một cửa sổ khác;
bật Phụ đề nổi, bắt đầu dịch, xác nhận tiếng gốc vẫn nghe được và không có
tiếng dịch; di chuyển con trỏ lên vùng phụ đề, thử bấm nút/nhập chữ ở ứng dụng
bên dưới; dừng và xác nhận overlay biến mất. Chuyển về Gốc + dịch và chạy
lại để kiểm tra đường phát tiếng dịch không bị thay đổi.

Trên macOS, kiểm tra thêm với một video toàn màn hình ở Space khác và màn hình
Retina/ngoài: panel không lấy focus; chữ không còn sau 7 giây không có phụ đề
mới; dừng/kết nối lại không giữ chữ cũ. CI không thay thế kiểm thử GUI thật.

### Data directory

All app-owned persistent data is under `~/.live-hub/` (production) or
`~/.live-hub/dev/` (development). Includes `settings.json` (including theme),
`credentials.json`, `notes/*.jsonl`, optional `notes/*.wav`, and exported
`logs/*.jsonl`. Credentials are plaintext, with POSIX directory mode 0700 /
credential file mode 0600; Windows inherits the user's home-folder ACL. Do not
commit or publicly share this directory. Environment credentials still override
the local Gemini key. Existing app-data settings, notes, and exported logs are
copied once without overwriting new data; old files are left intact. The old
Keychain/Credential Manager is not read or deleted: re-enter the key once.
