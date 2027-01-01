# Sage

**Sage is a Windows 11 desktop assistant for typing by voice, getting help on screen and staying focused.** Start a timer or take a note without an account. Connect Gemini Live when you want to dictate into another app, translate speech or ask about what you see on your desktop.

[Download for Windows x64](https://github.com/Vinay-kumar-code/Sage/releases/latest) · [Shortcuts](#keyboard-shortcuts) · [Privacy and permissions](#privacy-and-permissions) · [Build from source](#build-from-source) · [Engineering docs](docs/README.md)

## Install and try it

1. Open the [latest release](https://github.com/Vinay-kumar-code/Sage/releases/latest). Under **Assets**, download the file ending in `-x64-setup.exe` for a per-user installation. The `-x64-portable.exe` runs without installation. Both use Microsoft Edge WebView2. The installer can download the runtime if it is missing.
2. Open **Conversations**, enter `/calc sqrt(144) + 25 * 4` and press Enter. Sage should return **112**. This runs locally.
3. Try `/timer 10m`. A floating countdown stays visible while you work in another app. Type `/hide-timers` to put it away without stopping it.
4. To keep using only local features, turn on **Connections → Offline mode**. To try speech, follow [Connect Gemini Live](#connect-gemini-live).

Closing the main window leaves Sage running in the system tray. Right-click the tray icon and select **Quit** to exit. The portable build still stores settings and history on the PC.

<details>
<summary>Verify the download in PowerShell</summary>

Download `SHA256SUMS.txt` from the same release. Open PowerShell in your download folder and run the following commands. For a portable download, replace `setup` with `portable`.

```powershell
Get-FileHash .\Sage-v*-x64-setup.exe -Algorithm SHA256 | Format-List Path, Hash
Get-Content .\SHA256SUMS.txt
```

Compare the hash for the exact filename, ignoring letter case. If the values differ, discard that download.

</details>

## Everyday commands

Type one command at a time in **Conversations**. Use `/help` for the built-in list.

| Try this | What happens |
| --- | --- |
| `/time` or `/status` | See the current local time or system readings such as memory and battery use. |
| `/calc (18 + 7) × 4` | Evaluate an expression locally. |
| `/timer 30s`, `/timer 10m` or `/timer 1h30m` | Start a countdown. A bare number means minutes. `/timer` alone defaults to 25 minutes. |
| `/stopwatch Reading` | Start a named stopwatch. |
| `/pomodoro 25/5` | Alternate focus and break periods, in minutes. |
| `pause all timers`, `resume all timers` or `/stop-timers` | Control ordinary timers together. Eye breaks have separate controls. |
| `/hide-timers` or `/show-timers` | Hide or restore the floating timer displays. |
| `/note Review the pull request tomorrow` | Append text to `Focus.md` in the notes folder, subject to your note permissions. |
| `/timer 20m and save my plan: Outline the demo` | Start a timer and request a note in one message. Skipping the note leaves the timer running. |
| `/widget Reading list` | Open the widget builder. |
| `/open Notepad` | Ask Windows to launch a discovered app. |
| `/search lunar eclipse`, `/wiki Ada Lovelace` or `/weather Hyderabad` | Query an online service. These commands need internet access. |

With the default note permission, review the proposed text and destination in **Conversations** or **Tasks**. Edit the text, allow one write or skip it. The approval expires after five minutes. Changing the notes folder requires a fresh request.

For a question outside the local commands, start a Live session first. Sage can forward your typed question to that session.

## Connect Gemini Live

1. Go to **Connections → API Keys Vault** and save a Gemini API key under `GEMINI_API_KEY`. Check that **Offline mode** is off.
2. Choose **Refresh Live models**, select a model your account can use and click **Save Live settings**. Run **Test Gemini Live** to check the voice connection.
3. In **Settings → Voice & dictation → Microphone and model IDs**, choose the input device and test its level. Save the voice settings.
4. Press `Ctrl+Alt+J` and wait for the connection. Ask a question, then press the same shortcut to end the session.

Voice, dictation and translation use separate model settings. The defaults in the app are `gemini-4-live`, `gemini-transcribe-live-1` and `gemini-4-live-translate` respectively. The pickers also offer `gemini-3.5-transcribe-live` (legacy dictation) and `gemini-3.5-live-translate-preview`. Availability depends on your provider account; use **Test transcription** and **Test translation** in Settings to check each handshake directly.

### Dictate or translate into another app

**Example** · To translate speech into English in a text editor, set **Translate to** to `en`, save, place the cursor in the editor and press `Ctrl+Alt+T`. Wait for the listening cue, speak in the source language and press the same keys again. Keep the destination focused until the bar finishes.

- Use `Ctrl+Alt+D` for dictation in the spoken language. Spoken-language hints, vocabulary and verbatim mode apply to dictation. Translation uses the target language and displays the translated transcript. A blank target defaults to English.
- The floating bar shows a running preview. The default silence setting of zero means you finish manually. End voice chat before starting either recording mode.
- By default, Sage tries to insert the result and keeps a copy on the clipboard. Long or multiline results can use clipboard paste. If focus changes, check **Conversations → Dictations** to recover the text. Turn off automatic insertion and clipboard copying before sensitive work.

## Keyboard shortcuts

| Default keys | Action |
| --- | --- |
| `Ctrl+Alt+J` | Start or stop Gemini Live voice. |
| `Ctrl+Alt+D` | Start or finish dictation. |
| `Ctrl+Alt+T` | Start or finish translation. |
| `Ctrl+Alt+G` | Start or stop sharing the primary screen. |
| `Ctrl+Alt+V` | During Live voice, interrupt playback. Releasing the keys signals the end of the current audio segment. The Live microphone can keep listening. |
| `Ctrl+Alt+End` | Emergency stop for Live, dictation, screen sharing, guide overlays and desktop control. |

Change bindings and check registration under **Settings → Keyboard Shortcuts**. Adjust the floating bars and preview transcript placement under **Floating Bar Shape & Live Feedback**.

**Emergency stop** is also available as `/stop`. Resume with **Tasks → Clear emergency stop**. A strict eye break continues until its countdown ends. Use `/stop-timers` for ordinary timers.

## Screen sharing and desktop control

Press `Ctrl+Alt+G` when the primary display is ready to share. **Capture starts without a window picker.** Sage sends a full-screen image to Gemini, then checks a small local preview about every 160 ms. It refreshes the full capture after two seconds even if the preview looks unchanged. Visible notifications and other apps can be included. Close sensitive content first. There is no automatic masking.

Starting continuous sharing by itself opens a Live connection without switching on the microphone. If voice is already running, sharing uses that session. Press `Ctrl+Alt+G` again to stop the images. End Live separately with `Ctrl+Alt+J`.

- **Inspect** requests a fresh screen image through Live (up to 1920 px wide, with an optional detail crop in physical desktop pixels). Use it for a single question when continuous sharing is off. Continuous sharing polls locally with a thumbnail signature and sends changed frames at most once per second.
- **Guide** can draw pointers, arrows, outlines, spotlights and step labels on a transparent overlay anchored to screen coordinates or accessible control bounds. Try the demos in **Connections → Computer Use Driver**.
- **Desktop control** looks up controls by their exact Windows accessibility names and roles. For example, ask “Find the Print button in the active tab and point to it.” For browser pages, Sage can inspect just the web document, excluding the address bar and tabs. It checks the document identity before acting. If a tab changes, a split view is ambiguous or a page cannot be identified, inspect again.
- **Verification** uses up to six named steps per request. Sage stops when a target is missing or ambiguous, or when it cannot confirm the result. A click marked **dispatched** means input was sent once. Check the result before repeating it. Screenshot clicks must land in the active window and use a frame no older than 2.5 seconds.
- **Takeover** works with physical mouse input, key presses and Live interruption during a sequence. Choose **Instant**, **Adaptive** or **Guided** in **Connections → Computer Use Driver**. To try typing, choose **Observe windows**, enter harmless test text and click **Type in 4s** beside the intended window. Focus a plain text field there within four seconds. Sage checks the window and blocks password fields.

## Focus, widgets and memory

- **Focus** manages countdowns, reminders, stopwatch laps and Pomodoro sessions. Timer alerts can appear while the main window is hidden. Optional system alerts cover battery, CPU, memory and available temperature readings.
- **Eye care** is off by default. Configure the interval, break length and display under **Settings → 20-20-20 Eye Care**. `/202020` starts it. Strict mode blocks early dismissal during the break. The break also stops Live and desktop control.
- **Widgets** → **Create panel** saves a clock, timers, a checklist and notes. Optionally add CPU, memory and microphone meters. The mic meter uses only the level from an existing Live or dictation session. Choose **Float** to detach the panel. **Locked** prevents edits, dragging and resizing. Use **Unlock panels** from the tray if you enabled click-through.
- **HTML cards** run in isolated frames. **Pin widget** saves and opens the card. Hover to see the drag handle. Choose **Edit HTML and CSS** to change a saved card. The surrounding window is transparent. For the card itself, use `background: var(--sage-surface)` to follow the theme or `background: transparent` to remove your own fill.
- **Desk layouts** remember the position, size and settings of open panels. Arrange them, choose a name and select **Save layout**. Pick a saved name and **Restore layout** to reopen those panels with their current contents. Deleted widgets stay deleted. Other windows stay open.
- **Memory** is scoped to a workspace. Pin important entries and exclude items that should stay out of the next Live session. Sage includes up to 12 entries by default, configurable up to 24. Start a fresh session after changing the context.

## Privacy and permissions

Leave **Settings → Tool execution mode & permissions** on **Normal** while setting up. Review which tools can run automatically, need approval or are disabled. **Turbo bypasses approval prompts and individual Disabled settings**, including for file writes, computer control and power actions. Offline restrictions and active eye breaks still apply.

| Data or setting | What to expect |
| --- | --- |
| Local storage | Settings, regular chat messages, tasks, memories, widgets and tool history use a local SQLite database named `sage.db`. The audit log keeps the latest 500 entries. Notes normally go to `Documents\Sage\Notes`. |
| Private chat | Messages, pending note previews and conversation tool history stay in memory. Workspace memories are omitted. Approved writes, undo records, dictation history and external services are separate. Private mode still allows cloud requests. |
| Dictation history | The latest 500 completed dictations and translations are stored locally. Search, copy, delete or clear them in Conversations. **Export JSON** writes all retained records and statistics to the output folder, regardless of the search filter. |
| Gemini Live | Active features send microphone audio, shared images, prompts and relevant tool results to Gemini. Stopping a session ends future capture. |
| Credentials | Keys entered in the vault use Windows Credential Manager. Environment variables are a fallback. Keep credentials out of chat, screenshots, issue reports and committed files. |
| Offline mode | Blocks Sage’s cloud voice, transcription, web tools, Hermes and remote MCP connections. Apps you open and local programs you run can still use the network independently. |

## Optional integrations

**Hermes** runs longer tasks on a server you configure. Enter the base URL, profile and optional model in **Connections**. Store `HERMES_API_KEY` in the vault when required. Use **Tasks** to follow progress, steer or stop a run. Server-side controls depend on support for the runs API. Stopping a fallback chat stream only ends local reception.

**MCP** (Model Context Protocol) lets Sage use additional tools. Built-in utilities include time-zone comparison, unit conversion, JSON formatting, process information and a network summary. To add a server in **Connections → MCP Servers**, use a configuration such as this disabled local example.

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

Use `streamable_http`, `http` or `sse` with a URL. For `stdio`, specify `command`, `args` and an optional `workingDir`. Testing a `stdio` server launches the program under your Windows account. Only enable software you trust. Map headers or environment variables to vault names with `headerSecretRefs` or `envSecretRefs`. Remote MCP secret headers and remote Hermes API keys require HTTPS. Test the connection and restart Live after changing tools.

## Troubleshooting

| Symptom | First check |
| --- | --- |
| Voice works but translation fails | Verify the translation model and target language. Speak a different language from the target. Translation requests audio output and reads the translated text from the output transcript. |
| A shortcut does nothing | Check its registration in Settings, choose a free combination and look for an active recording, emergency stop or eye break. |
| The transcript appears but nothing is typed | Release the modifier keys and keep the original text field focused. Check automatic insertion and recover the completed text from Dictations. |
| The app looks closed | Look in the Windows system tray. Closing the window hides it. |
| A tool is unavailable | Check Offline mode, the tool permission and the active session. A local `SAGE_LOCAL_ONLY=true` setting enforces Offline mode until you change it and restart. |

When [reporting a bug](https://github.com/Vinay-kumar-code/Sage/issues), include the Sage version, Windows build, steps to reproduce and the expected and observed results. Remove keys, private text and screen contents from any example.

## Build from source

Use Windows 11 x64 with Git, Node.js 22 and npm, stable Rust with the MSVC toolchain, Microsoft C++ Build Tools with the Windows SDK, and WebView2. The Tauri CLI is installed with the UI dependencies.

```powershell
git clone https://github.com/Vinay-kumar-code/Sage.git
Set-Location Sage
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui run build
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

To run the desktop app in development, start the Tauri CLI from the app directory.

```powershell
Set-Location apps/sage-desktop
node ../../ui/node_modules/@tauri-apps/cli/tauri.js dev
```

From that same directory, use `node ../../ui/node_modules/@tauri-apps/cli/tauri.js build` for a release build. Look under `target/release` at the repository root for `sage.exe` and `bundle/nsis` for the installer. For a browser-only preview, run `npm --prefix ui run dev` from the repository root. Native shortcuts, Windows input, the tray and the vault require the desktop host.

For optional local defaults, copy [.env.example](.env.example) to `.env` at the repository root. `SAGE_DATA_DIR` selects the data directory. Model, theme and notes-folder defaults apply when settings are first created. Keep `.env` out of version control.

### Project map and releases

| Directory | Responsibility |
| --- | --- |
| [apps/sage-desktop](apps/sage-desktop) | Windows app lifecycle, tray, shortcuts, audio sessions, desktop commands and overlays. |
| [crates](crates) | Rust libraries for parsing, policy, storage, timers, vision, provider connections and Windows input. |
| [ui](ui) | Svelte and TypeScript views, microphone capture and audio playback. |
| [docs](docs/README.md) | Architecture, data flow, interfaces, tests and the original design specification. |

Maintainers can run `node scripts/bump-version.mjs patch` at the repository root to sync the version, manifests and lockfiles. The [Windows workflow](.github/workflows/release-windows.yml) checks the UI, runs workspace tests and packages the app. Code pushes to `main` trigger a release. Documentation-only pushes are excluded. See [Development and CI](docs/DEVELOPMENT_AND_CI.md) for tag handling and verification.
