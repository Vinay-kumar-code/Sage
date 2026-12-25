# SAGE — Smart Agent for Guidance and Execution

A local-first **Windows 11 desktop assistant** built primarily in **Rust + Tauri 2**, with a **Svelte 5 + TypeScript** workspace UI, isolated HTML/CSS widget previews, and native Win32 strict eye-break blackouts.

> Full product and engineering specification: [docs/SAGE.md](docs/SAGE.md)

## Key Capabilities

- **Local-first by default:** Clock, safe recursive math parser (`sqrt(144) + 25 * 4 = 112`), countdown timers, reminders, stopwatch with laps, Pomodoro 25/5 cycles, Markdown notes with idempotent request IDs and hash-checked undo, widgets, and global shortcuts work without a cloud account or API keys.
- **Unified accent color & accessibility:** Default sage green `#58B994` propagates across chat, compact control bar, timers, widgets, and isolated HTML/CSS panels (`--sage-accent`, `--sage-on-accent`) with WCAG contrast calculation, live preview, Apply/Cancel, Light/Dark/High-contrast themes, and reduced motion.
- **Strict 20-20-20 eye breaks:** Opt-in confirmation inside Timers. Native per-monitor Win32 `#000000` topmost blackout windows run independently of the web UI, network, or model, with an independent bounded recovery watchdog. Escape, clicks, voice, and Stop all timers cannot dismiss an active strict break.
- **Client-side services & secret safety:**
  - `.env` is ignored by Git (copy `.env.example` for optional local dev defaults).
  - User-entered API keys (**Gemini**, **OpenRouter**, **Hugging Face**, **Hermes**) are stored in **Windows Credential Manager** via **Connections → API Keys Vault** and are never echoed back or committed.
  - **Local only** toggle blocks outbound cloud providers, web search/fetch/weather/wiki, remote MCP, and Hermes while still permitting loopback Ollama (`127.0.0.1` / `localhost`).
- **Computer use guardrails & annotations:** Observe / Guide / Execute modes, scoped grants (action budget + duration + focus check + stale-frame check), emergency stop (`Ctrl+Alt+End`), and multi-monitor coordinate mapping for arrows, rects, squares, circles, emojis, and floating text boxes.
- **Widgets & floating panels:** Native, structured, and sandboxed HTML/CSS widgets (`<iframe sandbox="">` + strict backend sanitizer blocking scripts, event handlers, and external URLs), undo/redo, conflict-checked single-task edits, layout persistence, and work-area geometry clamping.
- **MCP & Hermes delegation:** `stdio`, Streamable HTTP, and legacy SSE MCP discovery plus 5 built-in Rust local utilities (`world_clock`, `top_processes`, `network_summary`, `unit_convert`, `format_json`), and Hermes run tracking with persisted idempotency keys and deduplicated event sequence handling.
- **Windows 11 apps & settings catalog:** Start Menu shortcut indexer with duplicate chooser, user aliases, and versioned Settings catalog labeled `direct`, `guided`, `admin_required`, `managed_by_policy`, or `unavailable`.

## Environment Configuration (`.env`)

Copy `.env.example` to `.env` for optional local defaults:

```bash
cp .env.example .env
```

Never commit `.env`. On Windows desktop installs, prefer entering keys directly in **Connections → API Keys Vault** (stored securely in Windows Credential Manager).

## Automated GitHub Actions Releases

Pushing substantial code changes to `main` (Markdown-only and docs edits are ignored) automatically runs [`.github/workflows/release-windows.yml`](.github/workflows/release-windows.yml) on `windows-latest`:

1. Compares `VERSION` against existing `vX.Y.Z` tags and GitHub Releases, auto-incrementing the patch version if already released (or use manual **Actions → Run workflow** to pick `patch`, `minor`, `major`, or an explicit tag).
2. Syncs the version into `VERSION`, `Cargo.toml`, `apps/sage-desktop/tauri.conf.json`, and `ui/package.json`.
3. Runs `ui` typecheck (`svelte-check`) + build and `cargo test --workspace`.
4. Builds both:
   - `Sage-vX.Y.Z-x64-setup.exe` (NSIS installer)
   - `Sage-vX.Y.Z-x64-portable.exe` (standalone executable)
   - `SHA256SUMS.txt`
5. Publishes the new GitHub Release `vX.Y.Z` with all executables attached.

## Workspace Layout

```text
apps/sage-desktop/   Tauri 2 desktop host, tray, shortcuts, Win32 blackout coordinator
crates/
  sage-core/         Contracts, safe math parser, local intent parser, theme derivation
  sage-policy/       Permissions, scoped grants, local-only enforcement, secret redaction
  sage-store/        Bundled SQLite migrations, idempotency ledger, Credential Manager vault
  sage-focus/        Monotonic timers, stopwatch, Pomodoro, strict 20-20-20 state machine
  sage-widgets/      Widget schema, undo/redo, conflict checks, HTML/CSS sanitizer
  sage-overlay/      Multi-monitor annotation model and DPI/crop coordinate mapper
  sage-vision/       Capture metadata, RGBA redaction masking, newest-frame queue
  sage-audio/        Mute/PTT/interruption pipeline & local speech asset status
  sage-cua/          Observe/Guide/Execute guardrails, action budget, focus checks
  sage-windows/      App catalog, settings catalog, sysinfo metrics, power & media hooks
  sage-models/       Gemini text, Gemini Live WebSocket, OpenRouter, Ollama adapters
  sage-tools/        Everyday tools + 5 Rust local MCP utilities
  sage-mcp/          stdio / Streamable HTTP / SSE MCP client + built-in runner
  sage-hermes/       Hermes API client, idempotency keys, polling, cancel, dedup
ui/                  Svelte 5 + TypeScript + Vite accessible workspace UI
scripts/             bump-version.mjs version sync helper
docs/                SAGE.md specification
```
