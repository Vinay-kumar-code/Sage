# SAGE — Smart Agent for Guidance and Execution

A local-first **Windows 11 desktop assistant** built primarily in **Rust + Tauri 2**, with a **Svelte 5 + TypeScript** workspace UI, **Gemini Live** real-time voice and screen sharing, isolated HTML/CSS widget previews, and native Win32 strict eye-break blackouts.

> Full product and engineering specification: [docs/SAGE.md](docs/SAGE.md)

## Key Capabilities

- **Gemini Live voice & screen share:** Real-time bidirectional audio (16 kHz PCM mic input with resampling, 24 kHz PCM playback with instant barge-in interruption), live transcripts, local tool calling, and 1 FPS screen-share JPEG streaming over `BidiGenerateContent` (`realtimeInput.audio` / `realtimeInput.video`). Supports `gemini-4-live`, `gemini-3.8-live`, `gemini-3.8-live-extended-thinking`, `gemini-live-1`, `gemini-3.1-flash-live-preview`, custom model IDs, automatic `v1beta`/`v1alpha` fallback, and live model refresh.
- **No text-model bloat:** Text-only providers (Ollama, OpenRouter, Gemini text, local LLMs, and Hugging Face API) have been completely removed. Local slash/utility commands still run offline without any model or API key.
- **Offline commands built in:** Clock, safe recursive math parser (`sqrt(144) + 25 * 4 = 112`), countdown timers, reminders, stopwatch with laps, Pomodoro 25/5 cycles, Markdown notes with idempotent request IDs and hash-checked undo, widgets, and global shortcuts.
- **Unified accent color & accessibility:** Default sage green `#58B994` propagates across chat, compact control bar, timers, widgets, and isolated HTML/CSS panels (`--sage-accent`, `--sage-on-accent`) with WCAG contrast calculation, live preview, Apply/Cancel, Light/Dark/High-contrast themes, and reduced motion.
- **Strict 20-20-20 eye breaks:** Opt-in confirmation inside Timers. Native per-monitor Win32 `#000000` topmost blackout windows run independently of the web UI, network, or model, with an independent bounded recovery watchdog.
- **Client-side services & secret safety:**
  - `.env` is ignored by Git (copy `.env.example` for optional local dev defaults).
  - User-entered API keys (**Gemini**, **Hermes**) are stored in **Windows Credential Manager** via **Connections → API Keys Vault** and are never exposed to the WebView or committed to Git.
  - **Offline mode** toggle blocks outbound cloud calls (Gemini Live, web search/fetch/weather/wiki, remote MCP, Hermes).
- **Computer use guardrails & annotations:** Observe / Guide / Execute modes, scoped grants, emergency stop (`Ctrl+Alt+End`), and multi-monitor coordinate mapping.
- **Widgets & floating panels:** Native, panel, and sandboxed HTML/CSS widgets (`<iframe sandbox="">` + strict backend sanitizer), interactive checklists, editable text blocks, undo/redo, conflict checks, theme syncing, opacity/always-on-top/click-through/lock controls, and frameless transparent floating windows.
- **MCP & Hermes delegation:** `stdio`, Streamable HTTP, and legacy SSE MCP discovery plus 5 built-in Rust local utilities (`world_clock`, `top_processes`, `network_summary`, `unit_convert`, `format_json`), and Hermes run tracking with persisted idempotency keys.
- **Windows 11 apps & settings catalog:** Start Menu shortcut indexer with duplicate chooser, user aliases, and versioned Settings catalog.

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
4. Builds `Sage-vX.Y.Z-x64-setup.exe`, `Sage-vX.Y.Z-x64-portable.exe`, and `SHA256SUMS.txt`.
5. Publishes the new GitHub Release `vX.Y.Z`.
