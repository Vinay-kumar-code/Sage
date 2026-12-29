# Sage

A Windows 11 personal assistant built with Rust, Tauri 2 and Svelte 5. Use dedicated floating bars for Sage AI, Dictation, and Translate, open Conversations to review transcripts and tool calls, and right-click the tray icon for timers, modes, and background controls. Closing the main window keeps Sage running. Choose Quit in the tray to exit.

## Quick start

| Default shortcut | Action |
| --- | --- |
| `Ctrl+Alt+J` | Start voice chat with the ultra-compact AI bar, or stop and auto-close it |
| `Ctrl+Alt+D` | Start dictation with the floating bar & live text pill, or finish, paste, and auto-close |
| `Ctrl+Alt+T` | Start live translation with the floating bar & live text pill, or finish, paste, and auto-close |
| `Ctrl+Alt+G` | Toggle zero-click full-screen sharing |
| `Ctrl+Alt+End` | Stop local voice, dictation, sharing, visual guides, and computer control |

Change every action binding in **Settings → Keyboard Shortcuts**, and customize floating bar shape (`Pill`, `Rounded`, `Squircle`, `Sharp`, `Notch`), width, height, corners, opacity, blur, position, labels, and live feedback pill with an interactive preview in **Settings → Floating Bar Shape & Live Feedback**. Bars only appear while active (no close button needed) and auto-close when you stop with the same shortcut. Apply the shortcuts and check registration status. Older settings with the original `Alt+J` default migrate on upgrade, and removed idle-bar bindings are ignored cleanly. Custom voice bindings are preserved.

**Voice, dictation, and translation** require a Gemini API key in **Connections**. Choose an available Live model for voice. Dictation (`Ctrl+Alt+D`) and translation (`Ctrl+Alt+T`) use dedicated tool-free sessions over `v1beta` (with `v1alpha` fallback). Translation supports both `gemini-4-live-translate` (default) and `gemini-3.5-live-translate-preview` using `AUDIO` modality with `inputAudioTranscription` and `outputAudioTranscription` enabled so translated text streams live while incoming audio chunks are ignored. Set a target language code such as `en`, `hi`, `te`, or `es` in Settings (blank defaults translation to English). The two model IDs in Settings are editable (with quick-pick buttons for Gemini 4 and 3.5 Live Translate) because account access and model availability vary. Pick a microphone (with a built-in 5-second live level test), or use dictation-only options (spoken language hint, vocabulary, verbatim mode), chimes, clipboard keeping, or silence detection. A silence value of zero means finish manually.

Start dictation or translation with the shortcut in a text field and wait for the listening cue. A compact pill underneath the floating bar streams live spoken/translated text so you can confirm Sage is hearing every word. Repeated cumulative Gemini Live snapshots are automatically deduplicated, and Alt-menu masking + modifier-release waiting prevent `Ctrl+Alt+D` / `Ctrl+Alt+T` from selecting browser menu bars when pasting. Keep the same field focused until the bar finishes. Short single-line transcripts type via Win32 Unicode input; multiline or longer transcripts (>240 chars) paste via `Ctrl+V` with hardware scan codes (and automatic clipboard restore when clipboard keeping is off). Every completed transcript is saved locally in **Dictation History** inside Conversations (search, stats, WPM, copy, reuse, delete, clear, and JSON export). Sage checks for native password controls, but custom and web fields can share a window handle. Turn off automatic insertion for sensitive work. Audio is sent to Gemini. Dictation and assistant conversations take turns using the microphone.

**Screen sharing & visual guide** capture full-screen JPEG frames natively via Win32 GDI so Live tools (`inspect_screen` and `toggle_live_screen_vision`) can start sharing without clicking a picker. Continuous sharing checks for changes every two seconds and skips identical frames. Stop capture from the AI bar, Conversations, the tray, or `Ctrl+Alt+G`. Default computer control combines smooth Win32 `SendInput` navigation, focus switching (`AttachThreadInput`), and a transparent click-through **Visual Guide** overlay (`highlight` with `pointer`, `arrow`, `circle`, `rect`, `spotlight`, `step`, `line`, and `textbox`, plus `clear_guide` and preview buttons in **Connections → Computer Use Driver**).

## Focus and privacy

- **Timers & system health** include countdowns, stopwatch laps, Pomodoro, dedicated 20-20-20 eye care settings (blank `#000000` black screen or guided caption, strict break lock preventing early Esc/Skip/Close, and optional media pause/mute buttons and keys for pausing video without stopping the break), and a 60-second battery/RAM/CPU/thermal monitor that shows top-right floating alerts with sound and 10-second auto-close. Hide a timer pill to keep it running out of view.
- **Built-in & Live tools** include offline commands (`/time`, `/status`, `/calc sqrt(144)`, `/timer 10m`, `/stopwatch`, `/pomodoro 25/5`, `/202020`, `/note`, `/help`) plus Live tools for web search, webpage fetch, weather, Wikipedia, clipboard read/write, approved-folder listing/reading, Markdown notes with undo, native PNG screenshots, Gemini image generation, active window & live vision, Win32 CUA control, and local Rust MCP utilities (`world_clock`, `top_processes`, `network_summary`, `unit_convert`, `format_json`). Widgets support interactive lists, text and sandboxed HTML panels.
- **Memory** is stored locally by workspace. Pin important items and set the number sent when starting voice chat (default 12, maximum 24). Private chats omit memory. Start a new session after changing context. Removing a memory cannot recall data already sent to a provider.
- **Tool execution modes & permissions** in Settings switch between **Normal** (asks consent per tool rule; power actions and Hermes approvals always confirm) and **Turbo** (runs tool calls immediately with zero prompts; Offline mode and active 20-20-20 breaks still apply). The **Tools** drawer in Conversations inspects tool calls scoped to that conversation only. The local audit log retains the latest 500 entries.
- **Offline mode** blocks cloud voice, dictation, Hermes, web services and remote MCP connections. Only install trusted local tools. A program launched over stdio runs with your Windows account's permissions.

## Optional services

### Hermes

Set the server base URL, profile and optional model in Connections. Keep `HERMES_API_KEY` in the Windows vault or environment. Submit a task there and use **Tasks** to check, steer, stop or answer an approval. Sage reuses the session for that server and profile, submits idempotent runs, streams events and falls back to polling. A server without the runs API (404 or 405) uses streaming chat. Closing that stream stops local reception only. Run controls and resumption require a durable server run ID. Completion feedback includes an in-app notice, best-effort Windows toast and optional spoken alert.

### MCP

In **Connections → MCP Servers**, add a server or paste one JSON object per entry. This example is disabled until you enable it.

```json
{
  "id": "local-example",
  "name": "Local tools",
  "transport": "streamable_http",
  "url": "http://localhost:8080/mcp",
  "enabled": false,
  "autoConnect": false
}
```

Use `streamable_http`, `http` or `sse` with `url`. For `stdio`, supply `command`, `args` and optionally `workingDir`. Map header and environment names to credential names with `headerSecretRefs` and `envSecretRefs`. Keep secrets out of JSON, commands, arguments and URLs. Enable and test a trusted server to discover tools, then restart Live. Testing a stdio server launches the program. `world_clock`, `top_processes`, `network_summary`, `unit_convert` and `format_json` run directly in Rust without an external server.

## Development

```bash
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui run build
cargo check --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets
```

The desktop target requires Tauri's native build dependencies. A browser preview cannot exercise global shortcuts, Windows input, the vault, native overlays or the tray. The [engineering documentation](docs/README.md) covers architecture, data flows, data model/APIs, and CI/release workflows ([original design spec](docs/SAGE.md)).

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
