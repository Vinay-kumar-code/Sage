# Sage Architecture

Sage (workspace edition `2021`, `rust-version = "1.82"`) is a single-instance Windows 11 desktop assistant written primarily in **Rust** with a **Tauri 2** host (`apps/sage-desktop`) and a **Svelte 5 / TypeScript** multi-window UI (`ui/`). All long-running state, networking, policy enforcement, SQLite persistence, Win32 automation, and strict eye-care blackout windows live in Rust; the `main` WebView owns browser Web Audio microphone capture and PCM playback.

## Repository Layout

```text
sage/
├── VERSION                          # Project release version
├── Cargo.toml                       # Workspace (14 crates + apps/sage-desktop)
├── .env.example                     # Optional local env defaults (no secrets)
├── .github/workflows/
│   └── release-windows.yml          # Automated Windows CI, test & GitHub Release pipeline
├── scripts/
│   └── bump-version.mjs             # Syncs VERSION, Cargo.toml, tauri.conf.json, ui/package.json
├── tests/support/
│   └── http.rs                      # Loopback TcpListener peer for protocol integration tests
├── apps/sage-desktop/
│   ├── Cargo.toml / build.rs / tauri.conf.json
│   ├── capabilities/default.json    # Single Tauri capability shared across windows
│   └── src/                         # 13 host modules (main, state, commands, live, dictation,
│                                    # vision, overlay, blackout, pills, tray, notifications, tools, integrations)
├── crates/                          # 14 modular library crates
│   ├── sage-core/                   # Contracts, parser, math, SSE decoder, theme/WCAG math
│   ├── sage-policy/                 # Normal/Turbo/Offline/Blackout policy & secret redaction
│   ├── sage-store/                  # SQLite WAL store (14 tables) & Credential Manager vault
│   ├── sage-focus/                  # Monotonic timers, Pomodoro, 20-20-20 state machine
│   ├── sage-widgets/                # Widget schema, HTML/CSS sanitizer, undo/redo, clamping
│   ├── sage-overlay/                # Visual guide annotation store & coordinate mapping
│   ├── sage-vision/                 # Frame metadata, redaction helpers, Adler-32 dedup
│   ├── sage-audio/                  # SpeechGate & Unicode-safe Gemini transcript dedup
│   ├── sage-cua/                    # Win32 SendInput actions & dictation paste/type insertion
│   ├── sage-windows/                # GDI capture, app catalog, sysinfo, Settings catalog, toasts
│   ├── sage-models/                 # Gemini Live WS protocol, dictation/translate, 23 tool defs
│   ├── sage-tools/                  # 22 built-in tool descriptors & local/web/note/image handlers
│   ├── sage-mcp/                    # stdio/Streamable HTTP/SSE client + 5 Rust local utilities
│   └── sage-hermes/                 # Hermes /v1/runs, SSE, poll fallback, chat_stream fallback
├── ui/
│   ├── package.json / vite.config.ts / svelte.config.js / tsconfig.json
│   ├── public/pcm-processor.js      # AudioWorkletProcessor (Float32 -> 2048-frame transfer)
│   └── src/
│       ├── main.ts / App.svelte / app.css
│       ├── lib/{api,liveClient,types}.ts
│       ├── lib/components/{Icon,MessageContent}.svelte
│       └── lib/views/               # 12 Svelte 5 views (Chat, CompactBar, Connections, FloatingWidget,
│                                    # Memory, Overlay, Settings, SystemToast, Tasks, TimerPill, Timers, Widgets)
└── docs/                            # Engineering documentation & original SAGE.md spec
```

## Workspace Crate Dependency DAG

Exact internal dependency tiers derived from each crate's `Cargo.toml`:

```mermaid
flowchart TB
    subgraph T0["Tier 0 — Foundations"]
        core["sage-core"]
        overlay["sage-overlay"]
        vision["sage-vision"]
        windows["sage-windows"]
    end

    subgraph T1["Tier 1 — Domain Modules"]
        policy["sage-policy"]
        focus["sage-focus"]
        widgets["sage-widgets"]
        audio["sage-audio"]
        models["sage-models"]
        cua["sage-cua"]
    end

    subgraph T2["Tier 2 — Persistence"]
        store["sage-store (+ keyring on Windows)"]
    end

    subgraph T3["Tier 3 — Execution & Delegation"]
        tools["sage-tools"]
        hermes["sage-hermes"]
    end

    subgraph T4["Tier 4 — Protocol Gateway"]
        mcp["sage-mcp"]
    end

    subgraph T5["Tier 5 — Desktop Host"]
        desktop["apps/sage-desktop (sage)"]
    end

    policy --> core
    focus --> core
    widgets --> core
    audio --> core
    models --> core
    cua --> core
    cua --> windows
    store --> core
    store --> widgets
    tools --> core
    tools --> store
    tools --> windows
    hermes --> core
    hermes --> store
    mcp --> core
    mcp --> store
    mcp --> tools
    desktop --> core & overlay & vision & windows & policy & focus & widgets & audio & models & cua & store & tools & hermes & mcp
```

## Tech Stack & Exact Versions

| Layer | Technology / Crate | Version | Purpose |
| --- | --- | --- | --- |
| Host | `tauri` (`tray-icon`, `image-png`) | `2` | Multi-window shell, IPC, tray, plugins (`autostart`, `dialog`, `global-shortcut`, `single-instance`) |
| Async & IPC | `tokio`, `tokio-util`, `futures-util` | `1`, `0.7`, `0.3` | Multi-thread runtime, `CancellationToken`, bounded `mpsc` channels |
| Serialization | `serde`, `serde_json` | `1`, `1` | Typed Rust ↔ TS (`camelCase`) contracts |
| Storage | `rusqlite` (`bundled`), `keyring` (`windows-native`) | `0.32`, `3` | Local SQLite WAL + Windows Credential Manager (in `sage-store`) |
| Networking | `reqwest` (`rustls-tls`, `json`, `stream`), `tokio-tungstenite` | `0.12`, `0.26` | REST/SSE (Hermes, MCP, web, image gen) and Gemini Live WebSocket |
| System & Media | `windows-sys`, `windows` (toasts), `sysinfo`, `image`, `png`, `arboard` | `0.59`, `0.62`, `0.33`, `0.25`, `0.18`, `3` | Win32 GDI/Input/Power/Toasts, telemetry, JPEG/PNG, clipboard |
| Frontend | Svelte, Vite, TypeScript, `@tauri-apps/api` | `^5.28.0`, `^6.3.5`, `^5.8.3`, `^2.5.0` | Svelte 5 runes UI, strict TS, Vite `es2022` build |
| Release profile | Cargo `[profile.release]` | — | `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `opt-level = "s"` |

## Crate-by-Crate Responsibilities

| Crate | Key Responsibilities | Notable Implementation Details |
| --- | --- | --- |
| `sage-core` | Shared contracts, `LocalIntent` parser (21 intents), safe recursive-descent math evaluator (`MAX_DEPTH = 64`), bounded SSE decoder (2 MiB), WCAG theme/accent palette derivation | `ProviderRoute` has only `GeminiLive`; `DEFAULT_ACCENT = "#58B994"` |
| `sage-audio` | Audio state metadata, 16 kHz energy `SpeechGate`, Unicode/Indic-safe Gemini `Transcript` deduplicator | Actual mic capture, playback, chimes, and 5 s mic test live in `ui/` (`liveClient.ts`, `App.svelte`, `SettingsView.svelte`) |
| `sage-models` | Gemini Live WebSocket client (`v1beta` → `v1alpha`, `full` → `builtin` → `minimal` fallback), dictation & translation setup, model listing, 23 built-in tool declarations | Gemini Live only (OpenRouter, Ollama, and Gemini text were removed) |
| `sage-vision` | Frame metadata, `CropRect`, `RedactionMask`, `NewestFrameQueue`, Adler-32 `FrameFilter` | Native Win32 GDI loop (`vision.rs`) uses `FrameFilter`; `apply_rgba_redactions` and `NewestFrameQueue` are currently unused |
| `sage-cua` | Win32 `SendInput` mouse/keyboard/drag/scroll/unicode typing, smooth cubic cursor movement, `CuaCoordinator`, dictation insertion (`Ctrl+V` vs Unicode) | Uses Windows UI Automation for named controls and document scope. Starts in `ControlMode::Default` |
| `sage-overlay` | In-memory `OverlayStore` for 11 annotation kinds, `FrameMapping`, rest captions, toast/dictation models | Rendered in transparent Tauri WebView (`OverlayView.svelte`), not Direct2D |
| `sage-focus` | Monotonic `FocusScheduler` (countdown, reminder, stopwatch, Pomodoro, idempotent request IDs), strict 20-20-20 `EyeCarePhase` machine | In-memory only (only `strict_eye_care_enabled` and `FocusSettings` persist across restarts) |
| `sage-windows` | 32-entry Windows 11 Settings catalog, Start Menu `.lnk` app catalog, `sysinfo` health telemetry, media keys, window list/focus, GDI JPEG/PNG capture, native XML toasts, dictation target/menu helpers | `7` `Direct` (21.9%), `24` `Guided`, `1` `AdminRequired`; all open `ms-settings:` URIs only |
| `sage-widgets` | `WidgetRecord`, 9 block types, regex HTML/CSS sanitizer (128 KB / 64 KB limits), CSP `srcdoc` builder with `--sage-*` vars, undo/redo (50), monitor clamping | `WidgetMeters.svelte` displays local CPU, RAM and active mic levels |
| `sage-tools` | 22 tool descriptors, DuckDuckGo/Open-Meteo/Wikipedia/webpage fetch, Gemini image gen, approved-folder file reads, clipboard, idempotent Markdown note append+undo, 5 local utilities | `User-Agent: SageDesktop/0.1`; approved-folder checks enforce canonical prefix match |
| `sage-policy` | `Normal` vs `Turbo`, `local_only`, `strict_blackout_active`, secret redaction (`AIza`, `sk-`, `hf_`, `ghp_`, `Bearer`), approval payload hashing | Host `tools.rs` uses `mode()`/`live_mode()` + native OS 60 s confirm dialog rather than `evaluate()` |
| `sage-mcp` | `builtin` (5 Rust utilities), `stdio`, `streamable_http`/`http`, legacy `sse`; JSON-RPC `2025-06-18`; schema sanitizer (depth 8, budget 256, max 64 props) | Fresh transport session per call/probe; `stdio` clears env and copies allowlist + `envSecretRefs` |
| `sage-hermes` | `/v1/capabilities`, idempotent `/v1/runs`, SSE stream with `Last-Event-ID`, 3 s poll fallback, `/v1/chat/completions` `chat_stream` fallback, steer/stop/approval | Strict increasing `seq` dedup; output capped at 256 KB; rejects URL credentials/redirects |
| `sage-store` | SQLite WAL (14 tables, 2 indexes, 2 retention triggers), settings/legacy migrations, Windows Credential Manager vault (in-memory fallback on non-Windows) | Vault manages `GEMINI_API_KEY` & `HERMES_API_KEY` plus arbitrary MCP secret refs |

## Desktop Host & Multi-Window Architecture (`apps/sage-desktop`)

| Host Module | Responsibility |
| --- | --- |
| `main.rs` | `.env` loading, tracing, `single_instance` (focuses `main`), autostart (`--hidden`), global shortcuts (with `mask_alt_menu_key()`), 1 s monotonic scheduler loop, 60 s system health monitor (quiet hours & cooldowns), hide-to-tray on close |
| `state.rs` | `AppState` (`Arc<SageStore>` + `Mutex`-guarded subsystems), `emergency_stop_all()` |
| `widgets.rs` | Revision-checked widget writes, history, transparent windows and monitor-aware layout restoration |
| `commands.rs` | Tauri `invoke` commands covering chat, live, CUA, focus, memory, MCP, Hermes, settings, vault, audio, audit, dictations |
| `live.rs` | Gemini Live prompt builder, bidirectional WebSocket loop (`mpsc::channel(128)`), 23 built-in Live tool executors |
| `dictation.rs` | Tool-free dictation/translation WS sessions (`mpsc::channel(100)`), tail-silence draining, insertion, history persistence, 5 IPC commands |
| `vision.rs` | Native Win32 GDI capture (`max_width = 1280`, JPEG q72, 2 s cadence), Adler-32 dedup, `sage:screen-frame` preview emission |
| `overlay.rs` | Single primary-monitor transparent click-through `overlay-primary` window (`WS_EX_NOACTIVATE`), lifetime expiry |
| `blackout.rs` | Dedicated OS thread creating native Win32 `#000000` topmost `SageStrictBlackoutClass` windows per monitor (independent of WebView) |
| `pills.rs` | `compact-ai`, `compact-dictation`, `compact-translate` bars (+74 px feedback pill) and stacked `timer-*` pills (`248x46`) |
| `tray.rs` | Dynamic right-click tray menu (rebuilt only on structural change), voice/dictation/share/mode/timer controls, Quit cleanup |
| `notifications.rs` | `system-toast` stack (`364 px` wide, max 3 visible, 10 s auto-close) + 2 IPC commands |
| `tools.rs` | Builds Gemini declarations (23 + 25 + 5 + up to 64 `mcp_*`), handles chat/Live authorization, 60 s native confirm dialogs, dispatch, session audit |
| `integrations.rs` | Startup auto-connect for MCP, resumes active durable Hermes runs, marks interrupted `chat_stream` runs, fires fixed native toasts |

### Multi-Window Routing (`ui/src/App.svelte`)
All Tauri windows load `index.html` and route based on `window.__SAGE_VIEW__` (injected via `initialization_script`), URL query `?view=...`, or window label:

- `main` (static in `tauri.conf.json`, `1160x760`) — owns `PcmPlayer` and microphone capture controllers (`micCtrl`, `dictMic`) exclusively; renders `ChatView`, `TasksView`, `TimersView`, `WidgetsView`, `MemoryView`, `ConnectionsView`, `SettingsView`.
- `compact-ai`, `compact-dictation`, `compact-translate` — `CompactBar.svelte` (auto-hide floating bars + live feedback pill).
- `timer-eyecare`, `timer-<id>` — `TimerPill.svelte`.
- `widget-<id>` — `FloatingWidget.svelte` (HTML blocks isolated in `<iframe sandbox="" srcdoc=...>`).
- `overlay-primary` — `OverlayView.svelte` (SVG + HTML visual guide).
- `system-toast` — `SystemToast.svelte`.
- Native blackout windows — Win32 `SageStrictBlackoutClass` (not WebViews).

### Default Global Shortcuts
| Shortcut | Action | Notes |
| --- | --- | --- |
| `Ctrl+Alt+J` | Toggle AI Voice & `compact-ai` | Legacy `Alt+J` migrates once on upgrade |
| `Ctrl+Alt+D` | Toggle Dictation & `compact-dictation` | Alt-menu masked before trigger |
| `Ctrl+Alt+T` | Toggle Live Translation & `compact-translate` | Alt-menu masked before trigger |
| `Ctrl+Alt+G` | Toggle zero-click full-screen sharing | Win32 GDI capture |
| `Ctrl+Alt+End` | Emergency stop | Stops voice, dictation, sharing, guides, CUA |
| `Ctrl+Alt+V` | Push-to-talk (registered) | Currently sets `ptt_held` on press only; no release/Live hook |

## Security & Privacy Boundaries

- **WebView CSP (`tauri.conf.json`)**: `default-src 'self' asset:...; script-src 'self'; worker-src 'self' blob:; connect-src ipc: http://ipc.localhost https://ipc.localhost` (`withGlobalTauri: false`).
- **Tauri capability scope**: `capabilities/default.json` currently shares one broad `sage-main-capability` (including `global-shortcut`, `autostart`, and `dialog:default`) across `main` and secondary windows (`compact-*`, `timer-*`, `widget-*`, `overlay-*`, `system-toast`, `blackout-*`) rather than least-privilege per-window capabilities.
- **HTML widget isolation**: `sanitize_widget_html()` strips scripts, event handlers, external URLs, and dangerous CSS; `build_isolated_srcdoc()` wraps content in `<iframe sandbox="" srcdoc=...>` with `default-src 'none'; style-src 'unsafe-inline'; img-src data:;`.
- **Secrets & audit redaction**: Keys live in Windows Credential Manager (never returned to UI). Audit summaries and confirmation dialogs pass through `redact_secrets()`. Gemini Live WebSocket connections use the `?key=` query param (model listing and image generation use `x-goog-api-key` header); network errors call `without_url()` in `list_gemini_live_models` and `sage-mcp`.
- **Turbo & CUA boundaries**: `Turbo` mode bypasses all prompts including `power_control`, `respond_hermes_approval`, `cua_execute`, and per-tool `Disabled` flags (only Offline mode for cloud tools and active 20-20-20 blackouts override it). Default computer control allows actions without an app lock. Direct text entry checks for a focused external control and rejects recognized native password fields. Browser fields can share the same native window handle.
- **Path & MCP boundaries**: `list_directory` and `read_text_file` enforce canonical prefix checks against `approved_folders`. Opening a local path is restricted to directories, notes, exports and images in approved roots, including the notes and output folders. Web fetch checks public destinations on each redirect and caps the response at 2 MiB. Remote MCP secret headers and authenticated Hermes connections require HTTPS outside loopback. `sage-mcp::validate()` blocks URL userinfo/query/fragment, redirects, cross-origin SSE endpoints, and non-loopback HTTP/SSE in Offline mode (`stdio` remains permitted offline by design).
- **Offline mode check nuance**: `PolicyEngine::is_cloud_tool()` lists `"mcp_remote"` rather than dynamic `"mcp_*"`, though Live enforces `live_mode()` (blocks all tools when `local_only == true`) and `sage-mcp::validate()` enforces loopback-only HTTP/SSE independently.

## Key Differences from Original Spec ([SAGE.md](SAGE.md))

- **Models**: Gemini Live only (OpenRouter, Ollama, Gemini text, and local wake/STT models are not implemented; `VoiceSettings.recognitionMode` still defaults to `"local"`).
- **Screen capture**: Zero-click Win32 GDI `BitBlt` + `StretchBlt` thumbnail change signatures (`256×144`), up to `1920 px` detail crops and `1 FPS` Live gating with explicit `ImageMap` coordinate transforms back to virtual-desktop pixels.
- **CUA**: Windows UI Automation (`IUIAutomation2` on dedicated MTA worker threads, browser-document isolation, exact unique matching, pattern verification, bounded `cua_steps` sequences, and `WH_MOUSE_LL` physical mouse takeover) with frame-mapped Win32 `SendInput` fallback and configurable `Instant` / `Adaptive` / `Guided` cursor speeds.
- **Overlays**: Single primary-monitor transparent Tauri WebView rather than per-monitor Direct2D/DirectWrite overlays with edit handles.
- **Windows Settings catalog**: 7/32 `Direct` entries (`21.9%` vs `80%` target); all entries open `ms-settings:` URIs only.
- **Eye-care persistence**: Active elapsed seconds are not persisted across restarts, and OS lock/sleep hooks are not yet wired to `set_desktop_locked_or_asleep`.
- **Unused settings/fields**: `audit_retention_days` (SQLite triggers hard-cap at 500), `follow_windows_accent`, `external_cua_endpoint`, `named_layouts` apply/delete.
