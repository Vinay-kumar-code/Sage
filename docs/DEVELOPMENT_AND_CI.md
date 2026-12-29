# Sage Development, Testing & Release Pipeline

## 1. Local Development & Verification

```bash
# Frontend (ui/)
npm --prefix ui ci
npm --prefix ui run check     # svelte-check + TypeScript
npm --prefix ui run build     # Outputs ui/dist/

# Rust workspace (14 crates + apps/sage-desktop)
cargo check --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets
```

- Native Windows APIs (global shortcuts, Win32 GDI capture, `SendInput`, Credential Manager, native blackout windows, tray) require building/running on Windows 11.
- Copy `.env.example` to `.env` for optional local defaults; on desktop installs, store keys in **Connections → API Keys Vault**. Never commit `.env` files.
- Note: The repository is public with secret scanning enabled — keep all tokens, keys, personal paths, and logs out of commits and docs.

## 2. Version Sync (`scripts/bump-version.mjs`)

`scripts/bump-version.mjs` accepts `patch`, `minor`, `major`, or an explicit `X.Y.Z` string and keeps all four version files synchronized:
1. `VERSION`
2. `Cargo.toml` (`[workspace.package].version`)
3. `apps/sage-desktop/tauri.conf.json`
4. `ui/package.json`

## 3. Automated Windows Release Pipeline (`.github/workflows/release-windows.yml`)

Runs on `windows-latest` with Node 22 and Rust stable. Triggers on pushes to `main` (ignoring `**/*.md`, `docs/**`, `.gitignore`, `.env.example`), `v*` tags, PRs to `main`, and manual `workflow_dispatch` (`version_tag`, `bump`).

```mermaid
flowchart LR
    Trigger["Push to main (code) / v* tag / Manual"] --> Ver["Compare VERSION vs v* tags (auto-bump patch if released)"]
    Ver --> Sync["scripts/bump-version.mjs syncs 4 files"]
    Sync --> UI["npm --prefix ui ci && check && build"]
    UI --> Test["cargo test --workspace"]
    Test --> Build["tauri build (NSIS setup + binary; optional signing key)"]
    Build --> Pack["Package portable.exe, setup.exe & SHA256SUMS.txt"]
    Pack --> Art["Upload 90-day workflow artifact"]
    Art --> Rel["Publish / update GitHub Release vX.Y.Z (non-PR)"]
```

## 4. Test Suite Matrix (75 Rust Tests)

Protocol integration tests use `tests/support/http.rs`, a loopback-only scripted `TcpListener` peer (4 s timeout, asserts route prefixes, captures lowercased headers and bodies). No automated JS/Svelte unit tests exist beyond `svelte-check`.

| Crate | Count | Coverage Summary |
| --- | ---: | --- |
| `sage-core` | 9 | Math evaluator (2), `LocalIntent` parser (3), SSE decoder (1), WCAG theme palette (3) |
| `sage-audio` | 8 | Mute/PTT state (2), `SpeechGate` (1), `Transcript` dedup / translation / Unicode (5) |
| `sage-models` | 4 | Dictation/translation setup, model/version normalization, `realtimeInput` fields, WS URL encoding |
| `sage-vision` | 3 | RGBA redactions, `NewestFrameQueue`, Adler-32 `FrameFilter` |
| `sage-cua` | 4 | Paste routing, `Default` mode, focus/stale/budget when locked, virtual key map |
| `sage-overlay` | 2 | Negative-origin + DPI coordinate mapping, square + anchor removal |
| `sage-focus` | 6 | Request-ID idempotency, stopwatch, Pomodoro consolidation, strict coverage, eye controls, preparing skip + abort |
| `sage-windows` | 4 | Duplicate app chooser, catalog counts, screenshot filename sanitization, BGRA→RGB downscale |
| `sage-widgets` | 3 | HTML/CSS sanitizer, monitor clamping, partial task revision conflict |
| `sage-tools` | 4 | Power allowlist, unit/JSON/world_clock, bad URL scheme rejection, note idempotency + undo |
| `sage-policy` | 6 | Local-only block, edited payload invalidation, Live power/Hermes `Ask`, token redaction, Turbo bypass, blackout block |
| `sage-mcp` | 6 | Unit (3: sanitize/namespace, lookalike loopback, builtin offline) + `tests/protocol.rs` (3: HTTP session+DELETE, legacy SSE, Unix stdio) |
| `sage-hermes` | 5 | Unit (2: seq dedup, idempotency key) + `tests/protocol.rs` (3: SSE+headers, poll+controls, 404/405 vs 403 fallback) |
| `sage-store` | 6 | Memory scope/private, pin/limit/exclude, audit 500 trim & session scoping, `Alt+J` migration, idempotency, dictation search/stats |
| `sage-desktop` | 5 | `blackout.rs` (2: media VK, button hit-test), `main.rs` (1: overnight quiet hours), `tools.rs` (2: Gemini schema types, `chat_action`) |

## 5. Windows 11 Settings Catalog Status

`sage_windows::build_settings_catalog()` currently contains **32 entries**:
- **`Direct`**: 7 (`21.9%` — vs `80%` target in `SAGE.md`)
- **`Guided`**: 24
- **`AdminRequired`**: 1
- **`ManagedByPolicy` / `Unavailable`**: 0

All 32 entries currently open `ms-settings:` URIs via `rundll32 url.dll,FileProtocolHandler`; native Win32 read/write/rollback adapters are not yet implemented.

## 6. Known Open Items & Cleanups

- **Hardcoded stale fallback**: `App.svelte` fallback `runtime.version` is `'0.1.2'` (overwritten by `get_bootstrap`).
- **Per-window Tauri capabilities**: Splitting `capabilities/default.json` would apply least-privilege to `overlay-*`, `widget-*`, `timer-*`, and `compact-*`.
- **CUA hardening**: Wiring live `frame_age_ms`, native password-field checks (like `dictation_target()`), and UI Automation would align runtime behavior closer to `SAGE.md`.
- **Eye-care persistence & power hooks**: Persisting `active_elapsed_secs` and handling `WM_WTSSESSION_CHANGE` / OS sleep events.
- **Unwired UI/settings**: `follow_windows_accent`, `audit_retention_days`, `push_to_talk` release handler, `AudioMeter`/`ResourceGraph` widget renderers, `named_layouts` load/delete commands, and orphan `sage:vision` listener.
- **Policy mismatch**: Align `PolicyEngine::evaluate` (`toggle_eye_care_20_20_20`) with the declared Live tool name (`start_eye_care_timer`).
- **Verification**: No formal test-evidence records exist in-repo for `SAGE.md`'s Jarvis parity checklist.
