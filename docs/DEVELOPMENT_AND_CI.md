# Sage Development, Testing & Release Pipeline

## 1. Local Development & Verification

```bash
# Frontend (ui/)
npm --prefix ui ci
npm --prefix ui run check     # svelte-check + TypeScript
npm --prefix ui run build     # Outputs ui/dist/

# Rust workspace (14 crates + apps/sage-desktop)
cargo check --locked --workspace --all-targets
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

- Native Windows APIs (global shortcuts, Win32 GDI capture, `SendInput`, Credential Manager, native blackout windows, tray) require building/running on Windows 11.
- Copy `.env.example` to `.env` for optional local defaults; on desktop installs, store keys in **Connections → API Keys Vault**. Never commit `.env` files.
- Note: The repository is public with secret scanning enabled — keep all tokens, keys, personal paths, and logs out of commits and docs.

## 2. Version Sync (`scripts/bump-version.mjs`)

`scripts/bump-version.mjs` accepts `patch`, `minor`, `major`, or an explicit `X.Y.Z` string and keeps all version files synchronized:
1. `VERSION`
2. `Cargo.toml` (`[workspace.package].version`)
3. `apps/sage-desktop/tauri.conf.json`
4. `ui/package.json`
5. `ui/package-lock.json` and the workspace packages in `Cargo.lock`

## 3. Automated Windows Release Pipeline (`.github/workflows/release-windows.yml`)

Runs on `windows-latest` with Node 22 and Rust stable. Triggers on pushes to `main` (ignoring `**/*.md`, `docs/**`, `.gitignore`, `.env.example`), `v*` tags, PRs to `main`, and manual `workflow_dispatch` (`version_tag`, `bump`).

```mermaid
flowchart LR
    Trigger["Push to main (code) / v* tag / Manual"] --> Ver["Compare VERSION vs v* tags (auto-bump patch if released)"]
    Ver --> Sync["scripts/bump-version.mjs syncs manifests and lockfiles"]
    Sync --> UI["npm --prefix ui ci && check && build"]
    UI --> Test["cargo test --locked --workspace"]
    Test --> Build["tauri build (NSIS setup + binary; optional signing key)"]
    Build --> Pack["Package portable.exe, setup.exe & SHA256SUMS.txt"]
    Pack --> Art["Upload 90-day workflow artifact"]
    Art --> Rel["Publish / update GitHub Release vX.Y.Z (non-PR)"]
```

## 4. Test coverage

Run `cargo test --workspace --locked` on Windows to include the desktop host. To exercise the libraries on a Linux machine without desktop dependencies, use `cargo test --workspace --locked --exclude sage-desktop`. Platform-specific test totals differ.

| Area | What the tests exercise |
| --- | --- |
| Commands and timers | Duration units, command precedence, arithmetic limits, repeated timer IDs, Pomodoro and eye-care transitions |
| Audio, Live and vision | Speech detection, transcript merging, translation payloads, frame filtering and coordinate mapping |
| Storage and policy | Approval cancellation on restart, private memory, redaction, environment defaults, scoped audit history and dictation export |
| Files and desktop control | Note path checks, bounded reads, undo, input routing, widgets and app selection |
| MCP and Hermes | Local HTTP and event-stream peers, authentication requirements, fallback behavior and process transport |
| Windows host | Command routing, tool schemas, quiet hours and blackout controls |

The web build and `svelte-check` verify compilation and types. They do not exercise Windows input or a real provider session. For a manual release check, try a timer while the app is hidden, switch between private and ordinary chats with a pending note, and test stop during voice connection and initial screen capture. In a disposable text field, try dictation and translation, then switch focus before insertion.

## 5. Windows 11 Settings Catalog Status

`sage_windows::build_settings_catalog()` currently contains **32 entries**:
- **`Direct`**: 7 (`21.9%` — vs `80%` target in `SAGE.md`)
- **`Guided`**: 24
- **`AdminRequired`**: 1
- **`ManagedByPolicy` / `Unavailable`**: 0

All 32 entries currently open `ms-settings:` URIs via `rundll32 url.dll,FileProtocolHandler`; native Win32 read/write/rollback adapters are not yet implemented.

## 6. Computer Use Benchmark Checklist (Windows 11)

Run `scripts/benchmark-cua.ps1` in PowerShell on Windows 11 x64 to capture automated crate test timings and produce a JSON template (`sage-cua-benchmark.json`) for recording manual side-by-side latency, completion, and misclick rates across:
- App launch and focus
- Windows Settings navigation by accessible name
- Browser document search (`page=true`) with `expect` verification
- Editable form fill with `ValuePattern` verification
- Physical mouse takeover interruption during `Guided` motion
- Gemini Live voice interruption cancelling a queued tool batch
- Detail-crop (`inspect_screen(crop=...)`) frame-coordinate click

*(No Windows 11 side-by-side timings versus OpenAI Skydive have been measured in Linux CI.)*

## 7. Known Open Items & Cleanups

- **Per-window Tauri capabilities**: Splitting `capabilities/default.json` would apply least-privilege to `overlay-*`, `widget-*`, `timer-*`, and `compact-*`.
- **Multi-monitor overlay**: `overlay-primary` currently renders on the primary display only; controls on secondary displays report bounds and `overlayDrawn: false`.
- **Eye-care persistence & power hooks**: Persisting `active_elapsed_secs` and handling `WM_WTSSESSION_CHANGE` / OS sleep events.
- **Unwired UI/settings**: `follow_windows_accent`, `audit_retention_days`, `AudioMeter`/`ResourceGraph` widget renderers, `named_layouts` load/delete commands.
- **Verification**: No formal test-evidence records exist in-repo for `SAGE.md`'s Jarvis parity checklist.
