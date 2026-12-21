# Security Policy

## Privacy & Security Model

- **No backend / no telemetry**: LiveHub connects directly from your machine to the translation provider you configure.
- **Credential isolation**: API keys are stored in macOS Keychain or Windows Credential Manager via `keyring` (or read from environment variables) and are never sent to the webview JavaScript context.
- **Redacted logs**: Request logs redact API keys, raw PCM audio, transcript text, and session resumption handles.
- **Local storage permissions**: Saved notes, WAV recordings, and exported JSONL logs are written with restrictive permissions (`0o600`) on Unix platforms.

## Reporting a Vulnerability

If you discover a security issue in LiveHub, please report it privately using **GitHub Security Advisories** on the repository (`Security` → `Report a vulnerability`) rather than opening a public issue.

Please include:
- A concise description of the issue and potential impact.
- Steps or a minimal proof of concept to reproduce.
- Affected OS (macOS / Windows) and LiveHub version or commit.

Do **not** include real API keys, private recordings, or personal transcripts in reports.
