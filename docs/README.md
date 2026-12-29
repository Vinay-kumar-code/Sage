# Sage Engineering Documentation

Software engineering documentation for **Sage** (`dev.sage.desktop`), a Windows 11 desktop AI assistant built with **Rust**, **Tauri 2**, and **Svelte 5 / TypeScript**.

## Document Index

| Document | Scope |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Workspace structure, Cargo crate dependency DAG, all 14 crates and `apps/sage-desktop`, multi-window UI host, security boundaries, and spec-vs-implementation summary |
| [DATA_FLOW.md](DATA_FLOW.md) | End-to-end diagrams for Gemini Live voice, dictation/translation, screen share & visual guides, CUA & emergency stop, Normal/Turbo/Offline policy, 20-20-20 blackout, Hermes, MCP, and theme propagation |
| [DATA_MODEL_AND_APIS.md](DATA_MODEL_AND_APIS.md) | SQLite schema (14 tables, triggers, migrations), Credential Manager vault, 53 built-in Live tools, Hermes & MCP contracts, all 119 Tauri `invoke` commands, and 21 `sage:*` events |
| [DEVELOPMENT_AND_CI.md](DEVELOPMENT_AND_CI.md) | Local dev workflow, version bumping, Windows release pipeline, test coverage by component, Windows Settings catalog coverage, and gaps versus the original specification |
| [SAGE.md](SAGE.md) | Original Revision 2 product and engineering design specification (retained as historical baseline) |

## System at a Glance

```mermaid
flowchart TB
    subgraph UI["Svelte 5 Multi-Window UI (ui/)"]
        Main["main window (Chat, Tasks, Timers, Widgets, Memory, Connections, Settings)"]
        Bars["compact-ai / compact-dictation / compact-translate"]
        Float["timer-* / widget-* / overlay-primary / system-toast"]
    end

    subgraph Host["Tauri 2 Desktop Host (apps/sage-desktop)"]
        Cmd["commands.rs (112) / dictation.rs (5) / notifications.rs (2)"]
        Loops["live.rs / vision.rs / tray.rs / pills.rs / overlay.rs / blackout.rs / integrations.rs"]
    end

    subgraph Core["Rust Workspace Crates (crates/)"]
        Policy["sage-policy & sage-core"]
        Store["sage-store (SQLite WAL + Credential Manager)"]
        Integrations["sage-models / sage-mcp / sage-hermes / sage-tools"]
        Desktop["sage-windows / sage-cua / sage-focus / sage-overlay / sage-vision / sage-audio / sage-widgets"]
    end

    subgraph External["External Services & OS"]
        Gemini["Gemini Live WebSocket (v1beta / v1alpha)"]
        Hermes["Hermes API (/v1/runs + SSE)"]
        MCP["External MCP (stdio / Streamable HTTP / SSE)"]
        Win32["Win32 GDI, SendInput, Native Blackout & Toasts"]
    end

    UI <-->|"IPC invoke + sage:* events"| Cmd
    Cmd --> Loops
    Loops --> Policy & Store & Integrations & Desktop
    Integrations --> Gemini & Hermes & MCP
    Desktop --> Win32
    Loops -->|"Native blackout thread"| Win32
```
