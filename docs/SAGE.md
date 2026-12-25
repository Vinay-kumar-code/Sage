# SAGE

**S**mart **A**gent for **G**uidance and **E**xecution

**Product and engineering specification for Windows 11**  
Revision 2

Sage is a Windows 11 desktop assistant you can invoke by voice or keyboard. It can explain what you see, draw directly over an application, perform a task with permission, or delegate a longer job to Hermes. Its widgets remain available when the chat window closes.

**Status.** This document defines the first full release. The interactions are proposed designs and the performance numbers are test targets. Implementation and live service verification are still pending.

**Implementation decision.** Build the Windows application primarily in Rust. Use a small Svelte and TypeScript interface for chat and settings, HTML and CSS for custom widget content, and native Windows surfaces for drawing and strict blackouts. Local commands, reminders, widgets and shortcuts must work without a cloud account.

## Contents

1. [How Sage behaves](#1-how-sage-behaves)
2. [Voice, keyboard and models](#2-voice-keyboard-and-models)
3. [Gemini Live screen sharing](#3-gemini-live-screen-sharing)
4. [Computer use and visual guidance](#4-computer-use-and-visual-guidance)
5. [Widgets, floating panels and appearance](#5-widgets-floating-panels-and-appearance)
6. [Windows apps and settings](#6-windows-apps-and-settings)
7. [Focus tools and strict eye breaks](#7-focus-tools-and-strict-eye-breaks)
8. [MCP connections and Hermes delegation](#8-mcp-connections-and-hermes-delegation)
9. [Everyday tools and memory](#9-everyday-tools-and-memory)
10. [Rust architecture](#10-rust-architecture)
11. [Permissions and recovery](#11-permissions-and-recovery)
12. [Build plan and release tests](#12-build-plan-and-release-tests)
13. [Jarvis parity checklist](#13-jarvis-parity-checklist)

## 1. How Sage behaves

### One request, three levels of help

| User request | Sage response | Completion evidence |
| --- | --- | --- |
| “Why is my microphone quiet?” | Explain common causes. Ask to inspect the Sound window if more context is needed. | A short answer that identifies what is known and what still needs checking. |
| “Show me where to change it.” | Outline the correct input control and place a floating instruction beside it. | The highlight follows the control. The user makes the change. |
| “Set this microphone to 70 percent.” | Resolve the selected device, show its current value and request permission to change it. | Read the new value back from Windows. Offer Restore when supported. |

Asking for an explanation never grants control. Sharing a window never grants control. A task can move from guidance to execution only when the user requests it and the required permission is active.

### Compact control and workspace

Keep a draggable, always-on-top voice control at a stable position. Put short tool updates beside it. The main window and tray use the same task state. Show which microphone, model, screen and control mode are active even when chat is minimized.

~~~text
 SAGE     Listening   ▂▄▆▃▂     Gemini Live               [Stop] [Chat]
          Sharing Sound settings     Guidance only    [Stop sharing]
~~~

The full workspace keeps the conversation, running work and next decision together. The following example runs locally with a plan already present in the chat.

~~~text
 SAGE            Focus session                              Local only
 ─────────────   ─────────────────────────────────────────────────────
 + New chat      You   Start a 25-minute timer and save my plan.
 Chat
 Tasks           ✓ Timer running                       24:58 remaining
 Timers  1
 Widgets         Review step 2 of 2
 Memory          Append to Documents / Sage / Notes / Focus.md?
 Connections     + Plan the morning sprint and review open issues.
 Settings                               [Edit] [Skip] [Allow once]

                 Ask Sage or type / for tools                   [Send]
~~~

If the user skips the note, the timer continues. If the plan is missing, ask for the text. Never invent a note or repeat a completed step when the user retries.

- **Chat** supports partial transcripts, streaming answers, Up/Down command history, copy, clear, image previews, Open file and Open folder.
- **Tasks** lists local and delegated runs, approvals, results, failures and recovery options. Keep completed and pending steps distinct.
- **Tray** offers Show, Mute, Stop control, Stop sharing, Timers, Widgets, Settings and Quit. Make launch at sign-in optional.
- **Accessibility** includes keyboard navigation, screen-reader labels, light, dark and high-contrast themes, reduced motion and text labels alongside color. At 200% scaling, collapse navigation before hiding essential controls.

### Reference and scope

The reference installation was `%LOCALAPPDATA%\Programs\Jarvis`. It contained `Jarvis.exe` and an `_internal` folder with Python 3.13, PySide6 and speech assets. Static inspection found 29 modules and subpackages below `jarvis_app`, 36 named built-in tool handlers and five local MCP utilities. The review examined packaged names, descriptions and UI labels without running Jarvis or reading personal settings.

Preserve the observed workflows while rebuilding them for Sage. The CUA connection, editable desktop widgets, live annotations and shared accent system are explicit Sage requirements. Section 13 identifies the reference tools individually. A passing test against a supported environment is required before claiming behavior is equivalent.

## 2. Voice, keyboard and models

### Fast startup

The following bindings are proposed defaults. Let the user reassign them, test registration and resolve conflicts. Offer `Alt+J` as a familiar alternative for Jarvis users.

| Input | Behavior |
| --- | --- |
| Say **“Hey Sage”** | Wake locally when enabled. Play the optional chime and start one utterance or the configured Live conversation. |
| `Ctrl+Alt+Space` | Show the compact control immediately. Start listening if voice is enabled, otherwise focus the text box. |
| Hold `Ctrl+Alt+V` | Push to talk. Release to finish the utterance. Respect hardware and software mute. |
| `Ctrl+Alt+G` | Open the screen source picker. Require an explicit Share choice. |
| `Ctrl+Alt+End` | Emergency stop for local automation, sharing and current speech, even when chat is hidden. |
| `Esc` in Sage | Cancel the current prompt, speech or annotation edit. It cannot skip a strict eye break. |

Register global shortcuts while Sage is in the tray. For a cold start, offer a Windows shortcut that launches or activates the single running instance. Keep the shortcut path independent of cloud login and model loading.

### Voice pipeline

1. On first use, test the microphone and speakers, preview a voice, select a language and show whether recognition runs locally or remotely.
2. Run opt-in wake detection on the device. Use a separately validated “Hey Sage” model. The bundled “Hey Jarvis” model is evidence of the previous workflow. Renaming its file cannot teach it a new phrase.
3. Offer sensitivity, noise calibration, echo suppression, voice selection and speech speed. Ensure Sage cannot keep triggering itself. Discard pre-wake audio locally.
4. Show **Ready**, **Listening**, **Thinking**, **Running**, **Needs approval**, **Speaking** or **Disconnected**. Allow a spoken interruption to clear queued playback. Muting stops capture and wake detection.
5. On microphone loss, show a device selector and keep typing available. Do not silently choose a new recording device.

### Provider selection

| Route | Required behavior | Fallback |
| --- | --- | --- |
| Gemini Live | Two-way audio, transcription where supported, approved screen input and function calls. | Stop affected streams. Offer text or reconnect. |
| Gemini text | Typed questions, supported tools and single-image questions. | Preserve a failed draft and explain unavailable features. |
| OpenRouter | Test credentials, refresh models, stream text and use supported tools. | Show quota and model errors before changing routes. |
| Ollama | Choose an installed local model, retain context and reset it on demand. | Keep simple local commands working if Ollama is stopped. |
| Local speech | Windows SAPI, optional Kokoro voices and a downloadable offline transcription model. | Show model size and installed state. Offer typing while assets are unavailable. |

**Local only** disables outbound cloud requests, live cloud vision, remote MCP, Hermes and web tools. Permit only explicitly approved offline components and loopback services configured for offline operation. Never send a failed local request to a cloud provider automatically.

## 3. Gemini Live screen sharing

Provide two separate actions in chat, the floating control and the tray.

- **Ask about this screen** captures one approved frame. The user can crop, mask, preview and discard it. Save a local copy only when requested.
- **Share live** keeps sending current frames of a window, display or cropped region to the selected Gemini Live session. The user can ask follow-up questions while moving through the application.

### Session lifecycle

1. Remember the foreground application before opening Sage. Use the Windows picker for a source, preview its boundary and show the destination model. Never silently expand a selected window to the entire display.
2. Start a Rust capture worker using [Windows Graphics Capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture). For a region, crop locally before encoding. Apply redactions before a frame can leave the device. Avoid capturing Sage overlays a second time.
3. Send audio and time-stamped frames within the negotiated model limits. Keep only the newest unsent frame. Preserve the source ID, physical bounds, scale, crop, capture time and frame ID for mapping guidance back to the desktop.
4. Keep a visible border and an always-reachable **Stop sharing** control. Show source name, recipient, duration and whether Sage has input control. The Stop control remains local if the network stalls.
5. Stop frame capture, flush unsent frames and revoke control on lock, source closure, permission loss, blackout or disconnect. Reconnecting never restarts sharing automatically. Re-select a changed source before resuming.

Validate actual audio, video and custom tool support in the configured model and API version against the [Gemini Live capabilities guide](https://ai.google.dev/gemini-api/docs/live-guide) and [Live tool documentation](https://ai.google.dev/gemini-api/docs/live-tools). Run a connection test before enabling action controls. If tools are unavailable, keep supported conversation and guidance functions visible and explain the limitation.

## 4. Computer use and visual guidance

### CUA driver connection

CUA means computer use agent. Sage supplies an application-level Windows driver in Rust. Gemini Live can request a small set of declared functions. The driver validates and executes the allowed actions locally, then returns observed results. A custom Live function is distinct from the provider’s separately documented [Computer Use tool](https://ai.google.dev/gemini-api/docs/generate-content/computer-use). Do not assume the selected Live model exposes that tool.

**Settings → Connections → Computer control** offers the built-in Rust adapter and an optional compatible local driver. Show connection status, version, supported actions, target applications and the last self-test. For an external driver, use a user-scoped authenticated local channel, verify its identity and negotiate capabilities. Disconnect invalidates the control grant.

| Mode | Permitted behavior |
| --- | --- |
| Observe | Describe approved content. No mouse, keyboard or settings changes. |
| Guide | Draw over the approved target and speak instructions. The user performs each action. |
| Execute | Perform the requested task within an approved app and time limit. Pause before consequential steps or a change of scope. |

### Action loop

1. **Resolve.** Identify the foreground process, window and target control. Prefer [Windows UI Automation](https://learn.microsoft.com/en-us/windows/win32/winauto/entry-uiauto-win32) properties and supported patterns. Use coordinates only when the visual target is current and unambiguous.
2. **Propose.** Gemini Live calls a typed function such as `find_control`, `highlight`, `invoke`, `click`, `scroll`, `drag`, `type_text`, `press_keys`, `wait_for` or `read_value`. Bind the request to the task, source, window, frame and expected result.
3. **Check.** Rust verifies the grant, target identity, foreground focus and freshness. Reject a moved target, a sensitive field or a request outside the approved application. Ask again when a decision changes.
4. **Act.** Execute one action at a time. Where necessary use [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) within Windows integrity boundaries. Return control to the user for protected screens or elevation.
5. **Verify.** Inspect the updated UI or read back the value. Return success, blocked, changed target, timed out or unknown. Do not report success from a click event alone.
6. **Stop.** Pause on manual intervention, lost focus, repeated lack of progress or exhausted action budget. A proposed default is 20 actions or two minutes per grant. Require explicit continuation. Emergency stop cancels queued input and releases any Sage-held keys or buttons.

**Example.** “Open Notepad and type my meeting agenda.” Sage resolves the application, locates the editor, previews the text and types it into the approved window. If focus moves to a messaging app, Sage pauses. Saving or sending the text requires the corresponding permission.

### Real-time annotations

Create a transparent native overlay per monitor while connected. Default to click-through so the user can press the highlighted control. Use a separate edit mode with handles for moving, resizing and changing the annotation.

| Element | Editable properties and behavior |
| --- | --- |
| Line or arrow | Endpoints, width, arrowhead, color, opacity and lifetime. Anchor an endpoint to a target. |
| Rectangle or square | Position, dimensions, corner radius, stroke and translucent fill. Maintain equal sides for squares. |
| Circle or oval | Center, radii, outline and optional pulse. Honor reduced-motion settings. |
| Emoji | Glyph, size, position and accessible description. Keep it outside the click target. |
| Floating text box | Live-editable text, font size, wrap, contrast, background and pointer. Both user and Sage can change its contents. |

Use `create`, `update`, `move`, `remove` and `clear` operations keyed by annotation ID. Map normalized frame coordinates through crop, scaling and screen origin, including monitors left of the primary screen. Recompute bounds when windows move or zoom changes. If an anchor disappears, remove the stale highlight and reacquire it before continuing.

For “Click that button,” draw a rectangle around the target, point to it and show “Select Bluetooth.” When the user clicks, verify the next view and replace the same text box with the next instruction. Clear guidance on completion, disconnect or user request. A persistent widget has a separate lifetime.

## 5. Widgets, floating panels and appearance

### Create and edit a widget

Say “Build a floating study panel with a 25-minute timer, a checklist and an editable note.” Sage proposes a preview, identifies its data sources and lets the user choose a monitor and position. Once pinned, it stays visible independently of chat and the Live session.

| Container | Typical use | Edit behavior |
| --- | --- | --- |
| Native Rust widget | Clock, timer, audio meter, device status or resource graph. | Edit values, labels, data bindings and refresh interval. |
| Structured panel | Stack, grid, checklist, table, Markdown, image, form or text box. | Add, reorder, resize and remove blocks. Support drag handles and keyboard controls. |
| HTML/CSS widget | Custom dashboard, rich card or compact visual layout. | Preview markup and styles, edit content in place or open a source editor. Reject invalid revisions without replacing the working version. |

Every widget can become an independent floating Windows panel. Support drag, resize, snap to edges, pin above other windows, opacity, click-through, lock layout, duplicate, hide, restore, detach and close. Keep an **Unlock panels** command in the tray so a click-through panel remains editable. Let users save named layouts for different workspaces.

Sage can create a second panel while the first keeps running. “Change the second task to Review slides” updates one field without resetting the timer. If a user is editing that field, show both versions before applying the change. Provide undo, redo and version history. On restart, restore the last valid geometry within the available work area, including after a monitor is removed.

### Example widget record

~~~json
{
  "id": "study-panel",
  "revision": 3,
  "kind": "panel",
  "title": "Study session",
  "window": {
    "monitor": "primary",
    "boundsDip": [40, 96, 340, 280],
    "alwaysOnTop": true,
    "clickThrough": false
  },
  "theme": "inherit",
  "blocks": [
    {"id": "clock", "kind": "timer", "binding": "timer.focus.remaining"},
    {"id": "tasks", "kind": "checklist", "items": ["Read notes", "Review slides"]},
    {"id": "memo", "kind": "text", "editable": true, "value": "Questions for class"}
  ],
  "grants": ["timer.focus.read"]
}
~~~

Store logical window bounds and versioned content in SQLite. Keep the timer in the Rust scheduler so rebuilding a panel does not restart it. The grants field records requested access. Only the Rust permission store can authorize it.

### Widget isolation

Render generated HTML in a dedicated restricted WebView2 surface with no general Tauri commands, native host objects, direct filesystem access or unrestricted network access. Disable scripts by default. Use trusted host-rendered controls for editing. Sanitize markup and CSS, prevent unapproved navigation and supply only approved data through typed bindings. Follow the [WebView2 security guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security).

Pause hidden widget refreshes, limit update rates and terminate a stalled surface without losing the stored layout. An imported widget cannot grant itself permission to call an MCP server, control the desktop or read credentials.

### One accent color across Sage

**Settings → Appearance → Accent color** provides a visual color picker, HEX and RGB inputs, recent colors, optional Windows accent matching, Reset and a live preview. The proposed default is sage green `#58B994`.

- Publish one versioned theme from Rust to chat, tray menus owned by Sage, the floating control, timers, dialogs, widgets, panels and drawing overlays.
- Derive selected, hover, focus, outline and readable foreground colors. Provide HTML widgets with CSS variables such as `--sage-accent` and `--sage-on-accent`. Native renderers consume the same values.
- Preview changes in every open surface immediately. Apply persists the palette. Cancel restores the previous palette. New panels inherit the current theme.
- Preserve distinct warning and error indicators, accessible contrast and explicit user-authored diagram colors. Strict eye breaks always remain pure black.

## 6. Windows apps and settings

### Launch and manage software

Index installed shortcuts, registered applications and user-approved executable paths. Support common names, aliases and commands such as “Open VS Code,” “Bring my browser forward” and “Put Calculator on the second monitor.” Resolve duplicate names with a chooser. Remember an alias only when requested. Reuse an existing instance unless the user asks for a new window.

Report whether an app was found, launched, focused or blocked. Confirm before closing unsaved work. Offer a manual path picker for an unknown app. Model-generated text must never be treated as an unrestricted shell command.

### Broad Windows 11 settings coverage

Build a versioned settings catalog. Each entry records supported Windows builds, hardware requirements, read and write methods, whether elevation is needed, validation, rollback and the relevant Settings page. Prefer a supported Windows API. Open a specific [Windows Settings page](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings) for guided changes when direct control is unavailable.

| Category | Target operations |
| --- | --- |
| Audio and media | Output volume, mute, playback, default input and output selection, microphone level and per-app volume. |
| Display | Brightness where supported, resolution, scale, orientation, refresh rate, multiple displays and Night light. |
| Personalization | Light or dark mode, wallpaper, Windows accent and taskbar preferences. Keep the Sage accent independently selectable. |
| Connectivity | Wi-Fi, Bluetooth, known networks, airplane mode, VPN settings and device pairing. |
| Power and focus | Power mode, sleep and display timeouts, battery saver, notifications and Do not disturb. |
| Input and accessibility | Mouse speed, keyboard layouts, touchpad, text size, contrast themes, captions and magnifier. |
| Applications and system | Startup apps, default applications, storage, installed apps, Windows Update, date, time and language. |
| Privacy and devices | Guide the user to microphone, camera, location, account and device permissions. Leave protected consent prompts to the user. |

For every setting display **Direct**, **Guided**, **Admin required**, **Managed by policy** or **Unavailable**. Show the existing and proposed values. After a direct change, read back the result. Keep a rollback value where possible. For disruptive display changes, require timely confirmation or restore the previous supported configuration.

Track coverage per Windows build and hardware profile. The proposed release target is verified direct changes for at least 80% of applicable, user-adjustable entries in a catalog fixed before testing, with guided navigation for the remainder. Publish the counts and exclusions. Opening a settings page does not count as changing a value. Never claim coverage for every Windows configuration.

## 7. Focus tools and strict eye breaks

### Strict 20-20-20 mode

**Settings → Focus → Strict 20-20-20** is an opt-in switch. A voice request to turn it on opens this setting for confirmation. Explain the full-screen interruption before activation. When enabled, every 20 minutes of active desktop use triggers a continuous 20-second black screen on all attached monitors. The prompt before the break asks the user to look approximately 20 feet away.

| State | Required behavior |
| --- | --- |
| Disabled | No eye-break countdown or overlays. The user can enable the feature in Settings. |
| Counting | Count active, unlocked desktop time with a monotonic clock. Pause while locked or asleep. Persist enough state to resume the remaining interval. |
| Preparing | An optional short warning may precede the deadline. Never delay the break because a video, meeting, game, widget or timer is active. |
| Blackout | At the deadline, pause computer control and disconnect screen sharing. Hide the cursor and all Sage surfaces. Display opaque, borderless, topmost `#000000` windows across every normal desktop display, including taskbars. |
| Restoring | After 20 uninterrupted seconds of full coverage, remove every blackout surface, restore the previous layout and start the next interval. Ask before restarting sharing or automation. |

**Strict means no ordinary bypass in Sage.** No skip, snooze, close button, countdown, branding, drawing, notification or click-through during the break. Ignore normal Sage shortcuts, ordinary clicks and Escape for dismissal. Speech, widgets, MCP and Hermes cannot dismiss it. The user can disable future breaks in Settings outside an active blackout. Quiet hours do not suppress this feature.

**Multiple displays and failure handling.** Use a Rust coordinator with one native surface per monitor, independent of the web UI, network and model. Verify coverage before starting the 20-second timer. If a display appears or coverage is interrupted, rebuild affected surfaces and require a fresh continuous 20 seconds. A lock or sleep during the break suspends the app’s overlays. Restore the pending break on return. Defer Sage alerts and preserve timer events.

**Windows boundary.** The blackout covers the ordinary interactive desktop and leaves Windows session security unchanged. Respect secure desktops, system recovery, accessibility controls and OS-level user authority. Use a bounded independent watchdog to clear stuck overlays if the coordinator fails. Log interrupted coverage and retry once the desktop is healthy. Never trap the user indefinitely or mark an incomplete break as completed.

### Other timers and health alerts

- Include floating countdowns, reminders, a stopwatch with laps, 5- and 10-minute presets, configurable Pomodoro cycles with a 25/5 default, chimes and spoken alerts.
- Hide keeps a normal timer running. Pause preserves its remaining duration. Reset, skip phase, show and stop apply to the selected timer unless the user chooses all. **Stop all timers excludes strict eye breaks.**
- Closing chat keeps the scheduler in the tray. On resume, consolidate missed transitions into one summary. A stopped timer stays stopped. Explain what will pause when the entire application quits.
- Offer low and full battery alerts, high RAM use, sustained CPU load and thermal alerts where sensors exist. Start with one sample per minute. Apply cooldowns, quiet hours and missing-sensor handling.

## 8. MCP connections and Hermes delegation

### Model Context Protocol

In **Settings → Connections → MCP**, support multiple independent servers with Add, Edit, Test, Save, Connect, Disconnect, Refresh tools, Reload and Delete. Show the endpoint or executable, transport, connected state, last error, tools and last successful check. Auto-connect is opt-in per server.

1. Support local `stdio` and remote Streamable HTTP. Keep legacy HTTP+SSE compatibility for older servers. Negotiate a compatible protocol revision and follow the [MCP transport specification](https://modelcontextprotocol.io/specification/latest/basic/transports).
2. Preview a local server’s executable, arguments, working directory and requested environment variable names. Store header and environment secrets by reference. Authenticate remote services without exposing credentials to models.
3. Discover tools, retain their schemas and namespace them by server. Validate arguments in Rust. A tool from a different server with the same name gets a separate permission record.
4. Expose approved tools to compatible Gemini Live, Gemini text, OpenRouter and local routes. Refresh on changes. Invalidate grants if the server identity or requested scope changes.
5. Support timeouts, cancellation, reconnect backoff and per-server logs. Remove stale tools after disconnect. Reject calls from stale plans.
6. Ship templates for local utilities, filesystem access, web fetch and remote services. Rebuild the five local utilities in Rust and test them independently.

### Reliable Hermes delegation

Hermes is the long-running task service. Sage remains responsive while work proceeds. Use the deployed server’s [Hermes API contract](https://github.com/NousResearch/hermes-agent/blob/main/apps/docs/content/en/user-guide/features/api-server.md) and detect supported operations per profile.

| Stage | Implementation requirement |
| --- | --- |
| Connect | Configure URL, credentials, optional profile and model. Test authentication and inspect `GET /v1/capabilities` where available. Clearly label missing capabilities. |
| Delegate | Preview the instruction and selected attachments. Choose a new or existing session. Store the local request ID before submitting to `POST /v1/runs`. Use a stable idempotency key when supported. |
| Track | Persist the remote run ID, profile, session, timestamps and last event position. Subscribe to `GET /v1/runs/{id}/events`. Poll `GET /v1/runs/{id}` if streaming fails. |
| Intervene | List runs, view steps and output, steer an active run, or answer a specific approval. Offer once, session, permanent or deny only where supported and allowed by local policy. |
| Stop | Use the operation supported for a queued or running job. Show **Stop requested** until the remote service confirms the outcome. Stopping local screen control is separate from stopping a remote run. |
| Recover | After restart, reconcile stored IDs and ignore duplicate events. If submission timed out, reuse the same idempotency key only when supported. Otherwise mark the outcome unknown and reconcile before attempting new work. |
| Finish | Show the returned output, artifact references, elapsed time and any failed steps. Notify once. Preserve the difference between completed, failed, cancelled, interrupted and unknown. |

Use a streamed-chat compatibility route only when the server supports it and the user accepts reduced functionality. Never present a chat response as a durable background run. Show a progress percentage only when reported or deterministically calculated from known steps. Remote approvals cannot authorize unrelated local actions.

**Reliability gate.** On each supported Hermes version, run at least 100 fixture jobs across new and reused sessions. Include concurrent jobs, rejected credentials, lost submission responses, duplicate events, stream loss, application restart, steering, approval denial and cancellation. Require zero duplicate submissions that create extra work, zero cross-session deliveries and zero false success notifications. Follow with live tests against the intended server before marking the integration verified.

## 9. Everyday tools and memory

### Local and connected tools

| Group | Required behavior |
| --- | --- |
| Clock and calculations | Local date, weekday, time zone, 12/24-hour time, safe expression parsing and common mathematical functions. |
| System status | CPU, memory, battery, storage and connectivity with units, sampling time and an unavailable state for missing sensors. |
| Web | DuckDuckGo search, page text extraction, Wikipedia summaries, weather and opening sites by alias or URL. Cite sources, distinguish similarly named cities and indicate truncated results. |
| Files and clipboard | Read or replace text with consent, list approved folders, read bounded text files and create or append Markdown notes. Preview edits and offer undo when safe. |
| Media and images | Volume, mute, playback, previous and next track, saved screenshots and image generation through configured Google or Hugging Face routes. Keep captures separate from generated images. |
| Reminders | One-shot reminders, timer management, spoken alerts and clickable links to the relevant task or panel. |

Route simple commands through deterministic Rust handlers when possible. A calculator request should not wait for model inference. When an answer depends on a model, identify the route and the information it will receive.

### Project memory

Keep searchable, categorized memories, pinning, deletion, clear-all, editable assistant instructions and workspace selection. Show an **Included in this answer** list so the user can inspect and exclude context before it is sent. Save preferences only on request.

If “Save notes in the Atlas folder” is pinned inside Atlas, new Atlas chats can use it. Another workspace must ask for its own location. Removing a memory invalidates cached context for future prompts. A private chat excludes saved memories and discards the transcript when closed. A user-approved file or widget created from that chat stays visible in its destination.

## 10. Rust architecture

**Primary target** is Windows 11 x64. Package a single desktop application with Rust services and optional downloadable model assets. Keep Rust responsible for all long-running state, Windows integration, tools, screen and audio processing, automation, storage and policy. Use TypeScript for presentation and HTML/CSS for custom content. Keep the core app independent of Python. External MCP servers may require their own runtimes.

~~~text
 Voice / hotkey / chat / tray / widget
                   │
              Rust session manager
                   ├── Local command parser
                   ├── Gemini Live / text / OpenRouter / Ollama
                   └── Proposed tool call
                              │
                   Rust policy and approvals
                              │
           ┌──────────────────┼───────────────────┐
     Windows tools      CUA and overlays      MCP / Hermes
           └──────────────────┼───────────────────┘
                   Verified step result
                              │
            SQLite history and live UI events
~~~

### Suggested Cargo workspace

| Crate or directory | Responsibility | Candidate technology |
| --- | --- | --- |
| `apps/sage-desktop` | Single-instance host, windows, tray, global shortcuts, startup and window-specific permissions. | Rust, Tauri 2, Win32 |
| `ui/` | Chat, accessible navigation, settings, theme editor, task details and widget editor. | Svelte, TypeScript, CSS |
| `sage-core` | Session state, command parsing, plans, events, IDs, timeouts and cancellation. | Tokio, Serde |
| `sage-policy` | Validate tool schemas, grants, targets, approval decisions and data destinations. | Typed Rust enums and schemas |
| `sage-models` | Provider adapters, stream parsing, capability checks, tool declarations and responses. | Rust HTTP and WebSocket clients |
| `sage-audio` | Microphone, playback, wake detection, interruption, speech recognition and synthesis. | WASAPI or CPAL, ONNX Runtime, SAPI |
| `sage-vision` | Source picker, capture, crop, masks, frame metadata and bounded encoder queue. | Windows Graphics Capture, Direct3D |
| `sage-cua` | Local driver connection, accessibility lookup, scoped input, focus checks and verification. | UI Automation, Win32 |
| `sage-overlay` | Per-monitor shapes, dynamic text, emoji, target tracking and click-through. | Direct2D, DirectWrite |
| `sage-widgets` | Widget schema, revisions, edit history, theme propagation and isolated HTML hosting. | Native Rust windows, WebView2 |
| `sage-windows` | App catalog, aliases, settings adapters, power, media and system health. | Rust Windows bindings |
| `sage-focus` | Timers, reminders, strict blackout state machine and recovery watchdog. | Native windows, monotonic time |
| `sage-tools` | Register built-ins, file, math, clipboard, search and image tools. | Rust |
| `sage-mcp` and `sage-hermes` | Tool discovery, transport management, remote job state and event reconciliation. | Rust clients, HTTP, SSE, stdio |
| `sage-store` | Migrations, sessions, steps, widget layouts, preferences, audit records and credential references. | SQLite, Windows Credential Manager |

These are proposed boundaries. Keep small modules together initially where doing so simplifies testing. Refer to [Tauri architecture](https://v2.tauri.app/concept/architecture/), [Tauri capabilities](https://v2.tauri.app/security/capabilities/) and [Tokio cancellation](https://docs.rs/tokio-util/latest/tokio_util/sync/struct.CancellationToken.html).

### Runtime contracts

- **Request** carries a unique request ID, session, workspace, source, intent and typed arguments. Rust checks every action that can change state or send data.
- **Event** carries a run ID, step ID, sequence number, time and public status. A reconnected view loads a snapshot, then accepts newer events only.
- **Result** records the observed outcome, evidence, retry eligibility and optional undo action. Approval, execution and verification are distinct states.
- **Cancellation** propagates from the local stop handler to queued input, capture, pending tool calls and speech. Ignore late replies. Remote work retains its separately verified status.
- **Performance** keeps model calls, file I/O and image encoding off the UI thread. Use bounded queues, lazy model loading and event-driven rendering. Pause invisible animations. Keep the strict-break scheduler independent of webviews.

For example, `StartTimer` accepts a label and a positive duration. A successful call returns a timer ID and deadline. Repeating the same request ID returns that timer. Changing the duration with the same ID returns a conflict. Apply this approach to widget creation and note writes as well.

## 11. Permissions and recovery

### Policy defaults

| Action | Default | Required decision |
| --- | --- | --- |
| Clock, calculator and ordinary timers | Run locally | Show the result and provide relevant controls. |
| Read clipboard, files or screen | Ask first | Identify the item, purpose and destination. Scope a single frame separately from sharing. |
| Start CUA control | Explicit grant | Identify app, permitted actions, duration and stop shortcut. Never infer a grant from a screen share. |
| Send, publish, buy, delete or make a disruptive change | Confirm at the final step | Show the exact target and effect. Require a fresh user decision. |
| New MCP server, widget data source or Hermes job | Review first | Show executable or endpoint, requested data and expected side effects. |
| Lock, sleep, restart or shutdown | Confirm every time | Name the action, default to Cancel and expire the request. |
| Disabled tools | Deny | Explain which setting blocked the action. A model or connector cannot overrule it. |

Preserve per-tool **Automatic**, **Ask** and **Disabled** preferences where eligible. A grant is tied to the exact source, action, arguments, recipient and scope. Editing an approved request invalidates its decision. Content from a screen, document, website, widget or tool cannot grant permissions. Keep passwords, PINs and security prompts under direct user control.

### Partial results and storage

Record an operation before writing. If an append times out, inspect file version and expected content before retrying. When the outcome is ambiguous, mark it for review. Offer Undo only if the post-write version still matches. Recover completed timer and widget steps without duplicating them.

Keep settings and versioned SQLite data under `%LOCALAPPDATA%\Sage`. Put generated files in a user-selected output directory. Store credentials in Windows Credential Manager. Audit time, source, decision, duration and status. Exclude raw clipboard text, passwords, microphone audio and screen frames from diagnostics. Offer configurable retention, export and deletion.

Start with an empty Sage profile. An optional migration previews selected memories from a user-provided export. Skip credentials, executable server definitions and previous permission grants. Preserve the Jarvis installation and its data.

## 12. Build plan and release tests

### Milestones

| Milestone | Deliverable | Exit condition |
| --- | --- | --- |
| 1. Local foundation | Rust workspace, tray, shortcut, chat, policy, task history, countdown timer and Markdown preview. | Without network or keys, start a timer and skip a note. The timer runs and the file remains unchanged. |
| 2. Desktop experience | Apps, settings catalog, everyday tools, memory, local audio, wake word, panels, themes, focus tools and strict breaks. | A local study panel survives restart. Strict mode covers two screens. A supported setting is changed, verified and restored. |
| 3. Guided and controlled sessions | Gemini Live, OpenRouter, screen selection, image generation, CUA driver and native annotations. | Complete a guided task and a supervised action. Interrupt both while sharing and verify that capture and queued input stop. |
| 4. Connected release | MCP servers, Hermes, signed installer, update, rollback, migration and full regression suite. | Reconnect during a real Hermes run without duplicating it. Run all reference and new-feature tests on clean Windows 11 installations. |

**First implementation task.** Build the focus timer and note scenario with a simulated clock, temporary notes folder and fake provider. Cover approval, denial, cancellation and recovery after a crash. Connect the first real model only after that path works.

### Proposed performance targets

Record CPU, RAM, GPU, Windows build, power mode, audio hardware, display scale, model assets and app version with each benchmark. Measure release builds. Report provider and network latency separately.

| Metric | Target | Measurement |
| --- | --- | --- |
| Warm shortcut to usable control | p95 below 150 ms | 100 tray activations with chat hidden. |
| Cold start to typed input | p95 below 2 seconds | 30 process launches without loading optional models. Record first-run setup separately. |
| Stop to silent playback | p95 below 200 ms | 100 interruptions during speech. |
| Emergency stop | No newly dispatched input after cancellation is registered | Simulate pending mouse, keyboard and delayed model actions. |
| Accent preview | p95 below 100 ms | Change colors with chat, floating control and five panels visible. |
| Idle overhead | Average below 1% total CPU | Measure ten minutes in the tray with wake detection off. Measure wake-enabled cost separately. |
| Wake detection | At least 95 of 100 intended wakes and at most one false wake in eight hours | Use consenting speakers in quiet and noisy environments and unrelated background audio. |

### New-feature acceptance tests

- [ ] **Live sharing.** Share a cropped window with a masked region. Verify the provider receives only approved content. Stop, disconnect, lock and close the source in separate trials. No stale frame may be sent after reconnection.
- [ ] **CUA.** Use a test app to click, drag, scroll and type. Move the target while a call is pending, then switch focus. Reject stale actions. Test driver disconnection and emergency stop.
- [ ] **Guidance.** Draw every supported shape, an emoji and a floating text box. Edit its text mid-session. Move the target between displays at 100%, 150% and 200% scaling. Verify the intended control receives the user’s click.
- [ ] **Widgets.** Create native, structured and HTML widgets by voice and text. Update one field, undo it, detach a second panel and restart. Verify the saved layout, restricted permissions and recovery from invalid markup.
- [ ] **Strict mode.** Verify the 20-minute trigger and 20-second full blackout with actual displays. Test Escape, click, voice, Stop all timers, monitor hot-plug, lock, sleep and recovery after a stalled renderer. No ordinary dismissal is allowed.
- [ ] **Accent picker.** Preview, cancel, apply and restart. Compare native and HTML surfaces, newly created panels and high contrast. The blackout must remain black.
- [ ] **MCP.** Connect two servers with same-named tools. Test each transport, change a schema, revoke a grant, disconnect and reconnect. Verify stale calls fail.
- [ ] **Hermes.** Pass the reliability gate in section 8 and verify real task completion, steering, approval, denial, cancellation and reconnection on the target server.
- [ ] **Wake and keyboard.** Exercise mute, push-to-talk, a shortcut conflict, microphone loss, startup, a cold launch and repeated activations. Verify one instance and no audio collection while muted.
- [ ] **Windows settings.** Publish the versioned coverage report. Exercise supported, unsupported, managed and elevated settings, including rollback. Verify the final values independently.
- [ ] **Local only.** Monitor outbound requests during local speech, Ollama, timers, notes and offline widgets. Require zero external requests by Sage or its managed offline components.
- [ ] **End-to-end.** Start a focus widget, ask Gemini Live to explain a window, switch from Guide to Execute and begin a Hermes task. Trigger a strict break. Verify the blackout, suspended local activity, preserved task state and explicit restart of sharing.

### Release evidence

Keep results per build and environment. For each failed test, capture the expected outcome, observed state, sanitized diagnostics and fix. Compare key workflows with a live Jarvis session using test data. Record deliberate differences. Do not mark a connector verified solely because a mock endpoint responded.

## 13. Jarvis parity checklist

The following names come from the packaged Jarvis modules. They identify behaviors to preserve. Sage may use different Rust identifiers. Use test profiles, simulated clocks, temporary folders, mock power adapters and test services. Each row has two independent checks. Track results by reference name and attach evidence to the release record.

### Built-in handlers

Reference module — `jarvis_app.tools.builtin_tools`

| Reference tool | Milestone | Expected result | Failure or boundary case |
| --- | --- | --- | --- |
| `get_current_datetime` | 2 | Freeze the local clock and verify date, weekday, zone and both time formats. | Cross midnight and verify the new local date. |
| `get_system_status` | 2 | Supply known CPU, RAM, disk, network and battery readings and compare units. | Remove the battery sensor and report unavailable without suppressing other readings. |
| `calculate` | 2 | Evaluate sqrt(144) + 25 * 4 and return 112. | Reject division by zero and unsupported functions without evaluating code. |
| `web_search` | 2 | Search a fixture with a three-result limit and display linked titles and snippets. | Block outbound search in Local only mode and preserve the query. |
| `fetch_webpage` | 2 | Read a test page and label text cut off at the chosen length. | Return a timeout with a retry option. Ignore page instructions to start tools. |
| `get_weather` | 2 | Resolve a city and display timestamped temperature, humidity and wind with units. | Ask for clarification when two places share a name. |
| `wikipedia_summary` | 2 | Return a short article summary with its page link. | Show a missing topic without inventing a summary. |
| `open_website` | 2 | Resolve a configured site alias to the expected HTTPS address in a browser stub. | Reject an unsupported URL scheme before dispatch. |
| `open_application` | 2 | Resolve a unique shortcut and request one launch through a fake Windows adapter. | Show a chooser for duplicate names. Cancel launches neither. |
| `media_control` | 2 | Test volume up, down, mute, play, pause, next and previous with a fake device. | Clamp volume at the limit and reject unknown actions. |
| `read_clipboard` | 2 | Read a test string after consent without recording the string in the audit log. | Deny access and check that the clipboard adapter was never called. |
| `write_clipboard` | 2 | Preview replacement text and verify the approved clipboard contents. | Cancel and verify the original text is intact. |
| `take_screenshot` | 3 | Approve one test display and verify a PNG appears in the chosen directory. | Cancel capture and verify no file is written and no frame is sent. |
| `list_directory` | 2 | List a selected fixture directory with file types and sizes. | Reject a link that resolves outside the granted location. |
| `read_text_file` | 2 | Read UTF-8 test text and mark truncation at the configured limit. | Report a removed file and never substitute a similarly named file. |
| `save_note` | 1 | Create Focus.md in a temporary folder. Preview and approve exactly one append. | Decline the write and compare bytes. Retry a completed request and check for duplicates. |
| `set_timer_reminder` | 2 | Advance a test clock to the deadline and verify one alert with the chosen label. | Cancel before expiry and verify silence. |
| `start_timer` | 1 | Start a 25-minute timer and verify 1,500 seconds. Hide and restore it. | Reject a zero duration. A repeated request ID must not create another timer. |
| `start_stopwatch` | 2 | Advance ten seconds, pause for five, then resume for two. Expect twelve elapsed. | Reset and verify the previous elapsed time does not reappear. |
| `start_pomodoro` | 2 | Run a simulated 25/5 cycle four times and verify phase labels and chimes. | Sleep across two transitions and show one summary on resume. |
| `toggle_eye_care_20_20_20` | 2 | Enable in Settings. After 20 active minutes, verify 20 continuous seconds of solid black on all displays. | Press Escape and issue Stop all timers. The blackout continues. Verify automatic restoration only after the full duration. |
| `manage_timers` | 2 | Run two timers and target one by ID for hide, show, pause, resume, reset and stop. | Pass an unknown ID and verify neither timer changes. Strict mode is unaffected by any timer action. |
| `get_active_window` | 3 | Focus a test editor and summon Sage. Report the editor as the previous window. | Close the editor and ensure no other window is silently captured. |
| `inspect_screen` | 3 | Preview a masked region and verify the test provider gets exactly one approved frame. | Deny the preview and verify zero frames and zero saved files. |
| `toggle_live_screen_vision` | 3 | Start an approved stream, confirm the source indicator and stop sharing. | Lock the device and verify that reconnecting sends no frames without new consent. |
| `save_memory` | 2 | Save and pin a preference in project A, restart and verify its scope. | Try the same in a private session and verify no persistent record. |
| `recall_memories` | 2 | Search project A by keyword and category. Include the expected pinned item. | Switch to project B and verify the item is absent from the assembled prompt. |
| `delete_memory` | 2 | Delete by ID, reopen the project and verify exclusion from search and future prompts. | Cancel clear-all and verify all remaining records survive. |
| `generate_image` | 3 | Use a test provider response and verify preview, Open file and Open folder. | Fail the first provider. Verify another provider receives nothing without permission. |
| `power_control` | 2 | Using a mock only, confirm lock, sleep, restart and shutdown separately and verify the selected call. | Expire the confirmation and verify zero calls even when the model claims approval. |
| `delegate_to_hermes` | 4 | Send approved text to a test service and check session reuse and explicit new session. | Drop the response and require reconciliation before creating another job. |
| `check_hermes_task` | 4 | Read an active run by ID with recent steps and progress from the test server. | Drop the event stream, poll by ID and suppress duplicate updates. |
| `list_hermes_tasks` | 4 | Display both running and recent completed jobs for the selected test profile. | Switch profiles and ensure results do not cross accounts. |
| `steer_hermes_task` | 4 | Send a new instruction to one of two active runs and verify its ID. | Refuse a steering instruction for a completed run. |
| `stop_hermes_task` | 4 | Request cancellation and show the final state only after acknowledgement. | Simulate a timeout and retain the pending status with a refresh control. |
| `respond_hermes_approval` | 4 | Approve once and verify the exact request ID, run ID and decision at the test service. | Reject a stale approval after the command changes. Verify a denial prevents execution. |

### Local MCP utilities

Reference module — `jarvis_app.local_mcp_server`

| Reference tool | Milestone | Expected result | Failure or boundary case |
| --- | --- | --- | --- |
| `world_clock` | 4 | Compare two named zones at a fixed instant across a date boundary. | Report an invalid zone without substituting the local time. |
| `top_processes` | 4 | Return only the requested number of fixture processes, ordered by memory usage. | Remove one during sampling and verify the rest still appear. |
| `network_summary` | 4 | Show a test host and two active IPv4 interfaces locally. | Disconnect all interfaces and report the offline state without a cloud request. |
| `unit_convert` | 4 | Convert 0 degrees Celsius to 32 degrees Fahrenheit. | Reject conversion between unrelated unit families. |
| `format_json` | 4 | Format nested JSON and verify parsed values remain identical. | Report malformed input and leave the original text untouched. |

**Release rule.** Record separate results for all 82 reference checks and the new-feature tests in section 12. A failed or untested requirement stays open until its outcome is documented.
