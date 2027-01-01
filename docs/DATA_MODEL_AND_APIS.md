# Sage Data Model & API Reference

## 1. SQLite Schema (`sage.db`, WAL Mode, `foreign_keys = ON`)

Stored under `SAGE_DATA_DIR` or platform local data dir (`%LOCALAPPDATA%\Sage\data\sage.db`). Contains **14 tables**, **2 indexes**, and **2 retention triggers**.

```mermaid
erDiagram
    chat_sessions ||--o{ chat_messages : "session_id (ON DELETE CASCADE)"
    chat_sessions {
        TEXT id PK
        TEXT title
        TEXT workspace
        INTEGER private_mode "DEFAULT 0"
        TEXT created_at
        TEXT updated_at
    }
    chat_messages {
        TEXT id PK
        TEXT session_id FK
        TEXT role
        TEXT content
        TEXT route
        TEXT attachments_json
        TEXT included_context_json
        TEXT created_at
    }
    tool_audit_log {
        TEXT id PK
        TEXT session_id "indexed (session_id, timestamp DESC)"
        TEXT timestamp
        TEXT source
        TEXT action
        TEXT decision
        INTEGER duration_ms
        TEXT status
        TEXT summary "secret-redacted; trigger caps 500"
    }
    dictations {
        TEXT id PK
        TEXT created_at "indexed DESC"
        TEXT text "trigger caps 500"
        TEXT mode
        TEXT target_lang
        INTEGER duration_ms
        INTEGER word_count
        INTEGER inserted
    }
    memories {
        TEXT id PK
        TEXT workspace
        TEXT category
        TEXT content
        INTEGER pinned "DEFAULT 0"
        TEXT created_at
        TEXT updated_at
    }
    kv_store {
        TEXT key PK "app_settings | widgets_seeded | hermes_session:<sha256>"
        TEXT value
        TEXT updated_at
    }
    widgets {
        TEXT id PK
        TEXT payload_json "WidgetRecord"
        TEXT updated_at
    }
    named_layouts {
        TEXT name PK
        TEXT payload_json
        TEXT saved_at
    }
    mcp_servers {
        TEXT id PK
        TEXT payload_json "McpServerConfig"
        TEXT updated_at
    }
    hermes_runs {
        TEXT local_request_id PK
        TEXT payload_json "HermesRunRecord (list limit 200)"
        TEXT updated_at
    }
    task_runs {
        TEXT id PK
        TEXT payload_json "list limit 100"
        TEXT updated_at
    }
    idempotency {
        TEXT request_id PK
        TEXT payload_hash
        TEXT result_json
        TEXT created_at
    }
    note_ledger {
        TEXT id PK
        TEXT payload_json "pre_hash, post_hash, previous_content"
        TEXT created_at
    }
    app_aliases {
        TEXT alias PK
        TEXT target_path
        TEXT updated_at
    }
```

### Triggers, Indexes & Migrations
- `idx_audit_session` on `tool_audit_log(session_id, timestamp DESC)` + `trim_tool_audit` trigger keeping latest **500** rows.
- `idx_dictations_created_at` on `dictations(created_at DESC)` + `trim_dictations` trigger keeping latest **500** rows.
- **Conditional migrations**: adds `session_id` to `tool_audit_log` if absent; migrates legacy `audit_log` (latest 500 rows) once and renames to `legacy_audit_log`.
- **Settings migration**: forces legacy `activeRoute != "gemini_live"` → `"gemini_live"`, fills empty `geminiLiveModel` with `"gemini-4-live"`, sets missing `geminiLiveApiVersion` to `"auto"`, fills empty `dictationModel`/`translationModel` with `"gemini-transcribe-live-1"`/`"gemini-4-live-translate"`, migrates the legacy `"gemini-3.5-transcribe-live"` default once via `migration:dictation_model_v2`, and migrates `Alt+J` → `Ctrl+Alt+J` once when `dictation` binding was absent.
- **Vault (`sage-store`)**: `MANAGED_KEYS = ["GEMINI_API_KEY", "HERMES_API_KEY"]` (plus arbitrary secret refs for MCP). Uses Windows Credential Manager (`keyring` service `"dev.sage.desktop"`) with env-var fallback on Windows, and an in-memory `FALLBACK_VAULT` + env fallback on non-Windows.

## 2. Live Tool Catalog (53 Built-In + Dynamic MCP)

### From `sage-models` (23 core Live declarations)
| Category | Tools |
| --- | --- |
| Clock / Math / System | `get_current_datetime`, `get_system_status`, `calculate` |
| Timers & Eye Care | `start_timer`, `start_stopwatch`, `start_pomodoro`, `start_eye_care_timer`, `manage_timer`, `set_timer_pills_hidden`, `stop_all_timers` |
| Windows & Guide | `list_open_windows`, `get_screen_info`, `highlight`, `clear_guide`, `focus_window` |
| CUA Control | `cua_click`, `cua_drag`, `cua_scroll`, `cua_type_text`, `cua_press_keys` |
| Launch & Media | `open_application`, `open_website`, `media_control` |

### From `apps/sage-desktop/src/tools.rs` (27 extra declarations)
| Category | Tools |
| --- | --- |
| Computer Use (UIA) | `cua_controls` (`page`, `query`), `cua_steps` (`page`, 1–6 `activate`/`fill`/`wait`/`guide` steps with `expect`) |
| Screen & Vision | `get_active_window`, `inspect_screen` (optional `crop`), `toggle_live_screen_vision`, `take_screenshot` |
| Memory *(omitted in private chat)* | `save_memory`, `recall_memories`, `pin_memory`, `delete_memory` |
| Power | `power_control` (`lock`, `sleep`, `restart`, `shutdown`) |
| Hermes Delegation | `delegate_to_hermes`, `list_hermes_tasks`, `check_hermes_task`, `steer_hermes_task`, `stop_hermes_task`, `respond_hermes_approval` |
| Web & Weather | `web_search` (DuckDuckGo IA), `fetch_webpage`, `get_weather` (Open-Meteo), `wikipedia_summary` |
| Files & Clipboard | `read_clipboard`, `write_clipboard`, `list_directory`, `read_text_file`, `save_note` |
| Image Generation | `generate_image` (Gemini `gemini-2.5-flash-image` → `gemini-2.0-flash-exp-image-generation`) |

### Built-In Local Rust MCP Utilities (`sage-local-utilities`, 5)
`world_clock` (IANA via `chrono-tz`), `top_processes` (1–50 by memory), `network_summary`, `unit_convert` (C/F/K, km/mi, m/ft, kg/lb, gb/mb), `format_json`.

### External MCP Tools (up to 64)
Namespaced deterministically as `mcp_<sanitized_42>_<sha256_16>` (≤64 chars).

### Policy Defaults (`sage-policy`)
- **Default `Automatic`**: `get_current_datetime`, `get_system_status`, `calculate`, `start_timer`, `start_stopwatch`, `start_pomodoro`, `set_timer_reminder`, `manage_timers`, `manage_timer`, `set_timer_pills_hidden`, `stop_all_timers`, `world_clock`, `top_processes`, `network_summary`, `unit_convert`, `format_json`.
- **Default `Ask`**: everything else (`start_eye_care_timer`, `highlight`, `cua_*`, web, files, clipboard, Hermes, power, MCP). In `Normal` mode, `power_control` and `respond_hermes_approval` cannot be set to `Automatic`.
- **`Turbo` mode**: executes immediately with no prompts (overridden only by Offline mode for cloud tools and active 20-20-20 blackout).

## 3. External Protocol Contracts

### Gemini Live WebSocket (`sage-models`)
- Endpoint: `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.{ver}.GenerativeService.BidiGenerateContent?key=...` (`auto` tries `v1beta` then `v1alpha`).
- Presets: `gemini-4-live` (default), `gemini-3.8-live`, `gemini-3.8-live-extended-thinking`, `gemini-live-1`, `gemini-3.1-flash-live-preview`.
- Model discovery: `GET https://generativelanguage.googleapis.com/v1beta/models?pageSize=100` with the `x-goog-api-key` request header.
- Frames: `realtimeInput.audio` (`audio/pcm;rate=16000`), `realtimeInput.video` (`image/jpeg`), `realtimeInput.audioStreamEnd: true`, `clientContent`, `toolResponse.functionResponses`.

### Hermes API Contract (`sage-hermes`)
- Base URL normalization: strips trailing `/` and `/v1`; non-default profile appends `/p/{profile}` (`[A-Za-z0-9_-]`).
- Headers: `X-Hermes-Profile`, `Authorization: Bearer <key>`, `X-Hermes-Session-Key`, `Idempotency-Key`, `Last-Event-ID`.
- Endpoints: `GET /v1/capabilities`, `POST /v1/runs`, `GET /v1/runs/{id}/events` (SSE), `GET /v1/runs/{id}` (poll fallback), `POST /v1/runs/{id}/steer`, `POST /v1/runs/{id}/stop`, `POST /v1/runs/{id}/approval`, fallback `POST /v1/chat/completions` (`stream: true`).
- Terminal states: `completed`, `failed`, `cancelled`, `interrupted`, `stopped`.

### MCP Transport Contract (`sage-mcp`)
- Protocol revision: `2025-06-18` (`initialize` → `notifications/initialized` → `tools/list` / `tools/call`, 25 s timeout).
- Transports: `builtin`, `stdio` (cleared env + allowlist + `envSecretRefs`, `CREATE_NO_WINDOW`), `streamable_http` / `http` (`Mcp-Session-Id` + `Mcp-Protocol-Version` + `DELETE` teardown), `sse` (legacy GET `event: endpoint` + same-origin POST).

## 4. Tauri IPC Commands (119 Total)

| Domain | Commands |
| --- | --- |
| Bootstrap, Settings & Theme | `get_bootstrap`, `get_runtime_snapshot`, `save_settings`, `preview_accent`, `set_autostart`, `set_control_mode`, `set_tool_execution_mode`, `export_profile`, `open_local_path`, `show_window`, `close_window`, `toggle_compact_bar_cmd` |
| Chat & Sessions | `create_session`, `list_sessions`, `set_active_session`, `delete_session`, `clear_session`, `get_messages`, `send_chat_message`, `decide_approval`, `undo_note`, `copy_text_clipboard` |
| Audit & Tasks | `list_audit`, `list_session_audit`, `list_tasks`, `emergency_stop`, `resume_from_stop` |
| Voice Live | `live_start`, `live_stop`, `live_send_audio`, `live_send_text`, `live_send_video`, `trigger_voice_toggle`, `set_audio_muted`, `list_gemini_live_models`, `list_preset_live_models`, `test_provider` |
| Dictation (`dictation.rs`, 5) | `toggle_dictation`, `toggle_translate`, `cancel_dictation`, `dictation_audio`, `dictation_status` |
| Dictation History (`commands.rs`) | `list_dictations`, `dictation_stats`, `delete_dictation`, `clear_dictations`, `export_dictations` |
| Screen, Vision & Overlay | `start_native_screen_share`, `start_sharing_metadata`, `stop_sharing`, `take_screenshot`, `generate_image`, `apply_annotation_op`, `list_annotations`, `clear_guide_overlay`, `preview_guide_demo` |
| CUA & Windows | `cua_list_windows`, `cua_screen_info`, `cua_focus_window`, `cua_grant_app`, `cua_clear_grant`, `cua_execute`, `cua_self_test`, `list_apps`, `save_app_alias`, `launch_app`, `get_settings_catalog`, `open_windows_setting`, `sample_system`, `media_control`, `request_power_action`, `confirm_power_action` |
| Focus, Timers & Eye Care | `get_focus_snapshot`, `start_timer`, `start_stopwatch`, `start_pomodoro`, `manage_timer`, `pause_all_timers`, `resume_all_timers`, `stop_all_timers`, `dismiss_timer`, `set_timer_pills_hidden`, `set_strict_eye_care`, `control_eye_care`, `reset_eye_care`, `set_eye_care_pill_hidden` |
| Widgets & Layouts | `list_widgets`, `save_widget`, `delete_widget`, `open_widget_window`, `unlock_all_panels`, `update_widget_task`, `toggle_widget_task`, `update_widget_text`, `undo_widget`, `redo_widget`, `render_widget_srcdoc`, `widget_load`, `get_widget_snapshot`, `save_layout`, `restore_layout` |
| Memory | `list_memories`, `save_memory`, `pin_memory`, `delete_memory`, `clear_memories` |
| Vault, MCP & Hermes | `list_key_statuses`, `save_secret`, `delete_secret`, `list_builtin_mcp_tools`, `call_builtin_mcp_tool`, `list_mcp_servers`, `save_mcp_server`, `delete_mcp_server`, `probe_mcp`, `hermes_capabilities`, `delegate_to_hermes`, `list_hermes_runs`, `manage_hermes` |
| Notifications (`notifications.rs` + test) | `get_system_toasts`, `dismiss_system_toast`, `test_system_alert` |

*(Total unique commands: `112` in `commands.rs` + `5` in `dictation.rs` + `2` in `notifications.rs` = **119**.)*

## 5. Rust → UI Tauri Events (21 Emitted)

`sage:annotations`, `sage:audit-changed`, `sage:bar-style`, `sage:chime`, `sage:dictation`, `sage:dictations-changed`, `sage:focus-tick`, `sage:hermes`, `sage:live-event`, `sage:navigate`, `sage:notice`, `sage:ptt`, `sage:vision`, `sage:screen-frame`, `sage:state-changed`, `sage:theme`, `sage:timer-events`, `sage:toast-sound`, `sage:toasts`, `sage:toggle-live`, `sage:widgets-changed`, `sage:widget-level`.

The main window handles `sage:vision` so screen sharing uses the selected session, privacy mode and excluded memories. `sage:ptt` reports the interrupt shortcut press and release during Live.

`get_bootstrap` accepts `sessionId` and `privateMode` to scope pending note approvals. A pending action expires after five minutes. Clearing the conversation, stopping Sage or restarting invalidates outstanding approvals. Private note previews and their task steps stay in memory. Approving a write creates a local file and undo record.
