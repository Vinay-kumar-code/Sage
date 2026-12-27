# Sage

A Windows 11 personal assistant built with Rust, Tauri 2 and Svelte 5. Use the floating bar for voice or dictation, open Chat for transcripts and local commands, and right-click the tray icon for timers and background controls. Closing the main window keeps Sage running. Choose Quit in the tray to exit.

## Quick start

| Default shortcut | Action |
| --- | --- |
| `Ctrl+Alt+Space` | Show or hide the compact bar |
| `Ctrl+Alt+J` | Start voice chat with the bar, or end the active session |
| `Ctrl+Alt+D` | Start or finish dictation in your current editor |
| `Ctrl+Alt+G` | Request the screen picker or stop sharing |
| `Ctrl+Alt+End` | Stop local voice, dictation, sharing and computer control |

Change the first three in **Settings → Keyboard Shortcuts**. Apply the shortcuts and check registration status. Older settings with the original `Alt+J` default migrate on upgrade. Custom voice bindings are preserved.

**Voice and dictation** require a Gemini API key in **Connections**. Choose an available Live model for voice. Dictation uses its own tool-free session. Set a target language code such as `es` to translate, or leave it empty to transcribe. The two model IDs in Settings are editable because account access and model availability vary. Pick a microphone and optionally set language hints, vocabulary, verbatim mode or silence detection. A silence value of zero means finish manually.

Start dictation with the shortcut in a text field and wait for the listening cue. Keep the same field focused until the pill reports the result. Automatic insertion types plain Unicode text with line breaks flattened to spaces. If focus changes or insertion fails, copy the transcript from Chat. Sage checks for native password controls, but custom and web fields can share a window handle. Turn off automatic insertion for sensitive work. Audio is sent to Gemini. Dictation and assistant conversations take turns using the microphone.

**Screen sharing** requires a source selected in the Windows picker. One-shot inspection sends a fresh JPEG. Continuous sharing checks for changes every two seconds and skips identical frames. Stop capture from Chat, the compact bar, the tray or the system sharing indicator. Default computer control combines observation, guidance and execution, subject to permissions.

## Focus and privacy

- **Timers** include countdowns, stopwatch laps, Pomodoro and 20-20-20. Hide a timer pill to keep it running out of view. Eye care offers pause, resume, reset and skip, with a chime and a native countdown on each display. Press `Esc` to skip a rest.
- **Offline commands** include `/time`, `/status`, `/calc sqrt(144)`, `/timer 10m`, `/stopwatch`, `/pomodoro 25/5`, `/202020`, `/note` and `/help`. Widgets support interactive lists, text and sandboxed HTML panels.
- **Memory** is stored locally by workspace. Pin important items and set the number sent when starting voice chat (default 12, maximum 24). Private chats omit memory. Start a new session after changing context. Removing a memory cannot recall data already sent to a provider.
- **Tool permissions** in Settings apply to assistant requests. Choose Auto, Confirm or Disabled per tool. Windows lock, sleep, restart and shutdown always need local confirmation when enabled. The local audit log retains the latest 500 entries.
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

The desktop target requires Tauri's native build dependencies. A browser preview cannot exercise global shortcuts, Windows input, the vault, native overlays or the tray. The [original design document](docs/SAGE.md) provides additional project context.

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
