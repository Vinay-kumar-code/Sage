# Sage Data Flows

Exact runtime call chains across Sage's Svelte 5 UI, Tauri desktop host, Rust crates, external services, and Win32 APIs.

## 1. Gemini Live Voice Session

Microphone capture and PCM playback always run inside the **`main` WebView**; secondary windows (`compact-ai`, pills) only reflect state broadcast via Tauri events.

```mermaid
sequenceDiagram
    actor User
    participant OS as Global Shortcut (main.rs)
    participant Tray as tray.rs / pills.rs
    participant UI as main WebView (App.svelte)
    participant Live as live.rs / sage-models
    participant Tool as tools.rs / sage-policy
    participant DB as sage-store (SQLite)
    participant G as Gemini Live WS

    User->>OS: Ctrl+Alt+J
    OS->>OS: mask_alt_menu_key()
    OS->>Tray: Request voice session
    Tray-->>UI: sage:toggle-live("start")
    UI->>Live: invoke("live_start")
    Live->>DB: Load instructions and selected memories (none in private chat)
    Live->>G: Connect v1beta -> v1alpha (fallback: full -> builtin -> minimal)
    G-->>Live: setupComplete
    Live-->>UI: Open compact-ai and send sage:live-event (ready)
    UI->>UI: startMicCapture (pcm-processor.js -> 16 kHz Int16 PCM)
    loop Active conversation
        UI->>Live: invoke("live_send_audio", base64 chunk ~100 ms)
        Live->>G: realtimeInput.audio (audio/pcm;rate=16000)
        G-->>Live: audio (24 kHz) / transcripts / interrupted / toolCall
        Live-->>UI: sage:live-event -> PcmPlayer / drafts / interrupt()
        opt toolCall received
            Live->>Tool: tools::execute(call)
            Tool->>Tool: Check blackout, offline, Normal/Turbo, 60 s OS confirm dialog
            Tool->>DB: Record tool_audit_log & chat_messages (skipped if private)
            Tool-->>Live: functionResponse
            Live->>G: toolResponse.functionResponses
        end
    end
    User->>OS: Ctrl+Alt+J (stop)
    OS->>Live: Close WS, stop mic & share, hide compact-ai
```

## 2. Dictation & Live Translation Pipeline

Dictation (`Ctrl+Alt+D`) and Translation (`Ctrl+Alt+T`) use dedicated **tool-free** Gemini Live sessions (`v1beta` → `v1alpha`, no retry on timeout or auth errors):
- **Dictation**: `dictation_model` (default `gemini-transcribe-live-1`, fallback preset `gemini-3.5-transcribe-live` on model-not-found/unsupported), `responseModalities: ["TEXT"]`, `inputAudioTranscription` omitting empty `languageCodes`/`customVocabulary` (capped at 1,000 terms), `SMART`/`VERBATIM`, with field-rejection fallback (`dictation_no_mode` → `dictation_minimal`) and `modelTurn.parts[].text` fallback.
- **Translation**: `translation_model` (default `gemini-4-live-translate`), `responseModalities: ["AUDIO"]`, `translationConfig: { targetLanguageCode, echoTargetLanguage: false }`, empty `inputAudioTranscription: {}` & `outputAudioTranscription: {}` (with `translate_minimal` fallback dropping `inputAudioTranscription` if rejected; incoming audio chunks ignored, text streamed from transcriptions).

```mermaid
flowchart TD
    Key["Ctrl+Alt+D / Ctrl+Alt+T"] --> Mask["mask_alt_menu_key()"]
    Mask --> Target["Capture DictationTarget (rejects own app & password fields)"]
    Target --> Bar["Open compact-dictation / compact-translate (+74 px live pill)"]
    Bar --> Stream["main mic -> dictation_audio (mpsc cap 100) -> Gemini Live WS"]
    Stream --> Dedup["SpeechGate (16 kHz energy) + Transcript dedup (Unicode/Indic-safe)"]
    Dedup --> Pill["Emit live preview to compact pill"]
    Dedup --> Done{"Second press or silence_ms > 0?"}
    Done -- "Yes" --> Drain["Require gate.heard(); send tail silence (11x100 ms translate / 4x100 ms dictation) + audioStreamEnd"]
    Drain --> Wait["Drain remaining events (<= 8 s translate / 5 s dictation; early exit on turnComplete)"]
    Wait --> Mod["Wait modifiers released (<= 1200 ms); verify target unchanged; Esc if menu mode"]
    Mod --> Insert{"paste_multiline && (>240 chars or newline/tab)?"}
    Insert -- "Yes" --> Paste["Clipboard write + read-back + Ctrl+V scan codes (+650 ms restore if unchanged)"]
    Insert -- "No" --> Type["Win32 KEYEVENTF_UNICODE typing"]
    Paste & Type --> Save["Insert DictationRecord (500 cap) + chime + auto-close bar after 1350 ms"]
```

## 3. Screen Sharing & Visual Guide Overlay

```mermaid
flowchart LR
    Trigger["Ctrl+Alt+G or AI bar"] --> UI["Main window selects current context"]
    UI --> Bind["Reuse Live or connect with microphone off"]
    Bind --> GDI
    Tool["Live inspection or sharing tool"] --> GDI["Win32 GDI BitBlt/StretchBlt (1440-1920 px, optional detail crop)"]
    GDI --> Diff["256×144 thumbnail signature (160 ms poll) + 1 FPS shared Live gate"]
    Diff --> Live["realtimeInput.video -> Gemini Live WS (ack-gated, ImageMap retained)"]
    Diff --> Preview["sage:screen-frame -> ChatView thumbnail"]
    Live --> Call["Gemini toolCall: highlight / clear_guide / cua_steps(guide)"]
    Call --> Store["OverlayStore (11 annotation kinds, lifetime expiry)"]
    Store --> Win["overlay-primary (transparent, WS_EX_NOACTIVATE, click-through)"]
    Win --> SVG["OverlayView.svelte renders SVG glow/mask/shapes/callouts"]
```

## 4. CUA Control Loop & Emergency Stop

- **Action execution**: Gemini Live invokes `cua_controls` then `cua_steps` (UI Automation first, optional `page=true` browser-document isolation, 1–6 verified steps with exact names/roles and `expect` post-conditions) or falls back to `cua_click`, `cua_drag`, `cua_scroll`, `cua_type_text`, `cua_press_keys`, and `focus_window` through `apps/sage-desktop/src/computer.rs`. Frame-space coordinates map back to virtual-desktop pixels through `ImageMap::desktop()` and reject missing, stale (`> 2500 ms`), cancelled, or wrong-window frames. Physical mouse and keyboard hooks (`WH_MOUSE_LL`, `WH_KEYBOARD_LL`) and Live `toolCallCancellation` / `serverContent.interrupted` cancel pending steps immediately (drags always release `LEFTUP`). Cursor motion uses configurable `CursorSpeed` (`instant`, `adaptive`, `guided`). UI `cua_execute` runs off the main thread on `spawn_blocking`, checks `password_focused()` on text and shortcut input, and redacts input payloads from SQLite audit logs.
- **Emergency stop (`Ctrl+Alt+End`, tray, or TasksView)**: `AppState::emergency_stop_all()` performs atomically:
  1. Cancels and replaces `cancel_token`.
  2. Cancels active dictation and native screen share.
  3. Clears pending power confirmation tokens and closes Live WebSocket.
  4. Sets `cua.emergency_stopped = true`, stops share and flushes `frame_queue`.
  5. Stops speech, clears `OverlayStore`, revokes policy session grants.
  6. Hides all 3 compact bars, logs an audit entry, and refreshes the tray.

## 5. Local Slash Commands & Policy Enforcement

```mermaid
flowchart TD
    Input["ChatView composer / slash command"] --> Parse["sage_core::parse_local_intent()"]
    Parse --> Route{"LocalIntent::ModelQuery?"}
    Route -- "Yes" --> Forward["Send text to active Gemini Live session"]
    Route -- "No" --> Auth["tools::authorize_chat()"]
    Auth --> Blackout{"strict_blackout_active?"}
    Blackout -- "Yes" --> Block["Deny (Disabled)"]
    Blackout -- "No" --> Offline{"local_only && cloud tool?"}
    Offline -- "Yes" --> Block
    Offline -- "No" --> Mode{"Turbo mode?"}
    Mode -- "Yes" --> Run["Execute deterministic Rust handler"]
    Mode -- "No" --> Rule{"ToolPermissionMode"}
    Rule -- "Automatic" --> Run
    Rule -- "Disabled" --> Block
    Rule -- "Ask" --> Dialog{"save_note?"}
    Dialog -- "Yes" --> Card["Return editable ApprovalRequest card"]
    Dialog -- "No" --> OS["Native OS confirm dialog (60 s timeout)"]
    OS -- "Approved" --> Run
    Card -- "Approved" --> Run
    Run --> Audit["Persist chat_messages + session-scoped tool_audit_log"]
```

## 6. Strict 20-20-20 Eye-Break Blackout Lifecycle

Driven by the 1-second monotonic loop in `main.rs` independent of WebViews or network state.

```mermaid
stateDiagram-v2
    [*] --> Disabled
    Disabled --> Counting: Enable in Settings
    Counting --> Disabled: Disable (outside Blackout)
    Counting --> Preparing: active_elapsed >= interval - warning
    Preparing --> Blackout: active_elapsed >= interval
    Preparing --> Counting: Skip (only if strict_mode == false)
    Blackout --> Blackout: coverage interrupted -> reset covered_secs = 0
    Blackout --> Restoring: covered_secs >= break_secs (continuous)
    Blackout --> Counting: Watchdog ceiling (break+15 s, min 30 s) or coverage_failed
    Restoring --> Counting: Restore WebViews, chime "done", clear blackout flag
```

On entering `Blackout`, Rust sets `policy.strict_blackout_active = true`, invokes `emergency_stop_all()`, chimes `"rest"`, hides visible WebViews, and spawns the `sage-blackout` OS thread creating one borderless topmost `#000000` Win32 window per monitor (`WM_CLOSE`/`SC_CLOSE` blocked, `ShowCursor(0)`). Optional media controls (`Space`, hardware media keys `0xAD..=0xB3`, hover `Pause / Play` & `Mute`) remain usable when `allow_media_pause` is enabled.

## 7. Hermes Delegation & Reconciliation

```mermaid
sequenceDiagram
    participant UI as TasksView / Connections / Live
    participant Int as integrations.rs
    participant Store as sage-store (hermes_runs)
    participant H as Hermes API

    UI->>Int: delegate(input, model?)
    Int->>Store: Persist status="pending_submit" + idempotency_key + reused session_key
    Int->>H: POST /v1/runs (X-Hermes-Session-Key, Idempotency-Key)
    alt 200/202 with remote_run_id
        H-->>Int: remote_run_id
        Int->>Store: Save active run -> spawn monitor()
        Int->>H: GET /v1/runs/{id}/events (SSE + Last-Event-ID)
        loop SSE events
            H-->>Int: seq, event (strictly increasing seq dedup; cap 256 KB)
            Int->>Store: Persist (throttled >= 250 ms or status change) + emit sage:hermes
        end
        opt SSE drops
            Int->>H: Poll GET /v1/runs/{id} every 3 s (5 errors -> status="unknown")
        end
    else 404 or 405
        Int->>H: Fallback POST /v1/chat/completions (stream: true) -> status="chat_stream"
    else Network timeout / invalid ID
        Int->>Store: Mark status="unknown" (no blind retry)
    end
    Note over Int: On terminal state -> fixed native Windows toast
```

On app restart, `integrations::on_start()` reconnects monitors for all non-terminal durable runs and marks any interrupted `chat_stream` runs as `interrupted`.

## 8. MCP Discovery & Invocation

- **Discovery** (startup for `enabled && autoConnect` non-builtin servers, or **Test** in Connections): `sage_mcp::probe_mcp_server()` validates URL/Offline rules, resolves `headerSecretRefs`/`envSecretRefs` from Vault/env, runs JSON-RPC `initialize` (`protocolVersion: "2025-06-18"`) → `notifications/initialized` → `tools/list` (cap 64 tools), sanitizes schemas (depth 8, budget 256 nodes, max 64 props), and caches namespaced `mcp_<42>_<sha256_16>` tools in `AppState.mcp_tools` for the next Live session.
- **Invocation**: `tools::dispatch()` re-verifies the server is enabled in SQLite, opens a fresh transport session (`stdio` with cleared env + allowlist, `streamable_http`/`http` with `Mcp-Session-Id` + `DELETE` teardown, or legacy `sse` with same-origin endpoint check), executes `tools/call` (25 s timeout), and returns the result.

## 9. Theme & Accent Propagation

`preview_accent` or `save_settings` → `sage_core::derive_palette(accent_hex, mode, version)` computes WCAG-compliant `on_accent` (`#0A100E` vs `#FFFFFF`) and `--sage-accent*` CSS variables → increments `theme_version` → broadcasts `sage:theme` to all WebViews → `applyPaletteToDom()` updates `:root` variables and `data-theme`, and `FloatingWidget` rebuilds `<iframe srcdoc>` palettes live.
