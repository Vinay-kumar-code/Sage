<script lang="ts">
  import { onMount } from 'svelte';
  import { applyPaletteToDom, invokeCmd, isTauri, listenEvent } from './lib/api';
  import type {
    AppSettings,
    ApprovalRequest,
    BootstrapPayload,
    ChatMessage,
    ControlMode,
    FocusSnapshot,
    HermesRunRecord,
    KeyStatus,
    McpServerConfig,
    McpToolInfo,
    MemoryEntry,
    RuntimeSnapshot,
    SettingsCoverageReport,
    TaskRun,
    ThemeMode,
    ThemePalette,
    WidgetRecord,
    WindowsSettingEntry
  } from './lib/types';
  import Icon from './lib/components/Icon.svelte';
  import ChatView from './lib/views/ChatView.svelte';
  import TasksView from './lib/views/TasksView.svelte';
  import TimersView from './lib/views/TimersView.svelte';
  import WidgetsView from './lib/views/WidgetsView.svelte';
  import MemoryView from './lib/views/MemoryView.svelte';
  import ConnectionsView from './lib/views/ConnectionsView.svelte';
  import SettingsView from './lib/views/SettingsView.svelte';
  import CompactBar from './lib/views/CompactBar.svelte';
  import FloatingWidget from './lib/views/FloatingWidget.svelte';

  type Tab = 'chat' | 'tasks' | 'timers' | 'widgets' | 'memory' | 'connections' | 'settings';

  const params = new URLSearchParams(typeof window !== 'undefined' ? window.location.search : '');
  const viewMode = params.get('view') ?? 'main';
  const widgetIdParam = params.get('id');

  if (viewMode === 'compact' || viewMode === 'widget') {
    document.documentElement.classList.add('transparent-window');
  }

  let tab: Tab = $state('chat');
  let toast = $state('');
  let previewBanner = $state(false);
  let sending = $state(false);
  let sessionId = $state('sess_default');
  let privateMode = $state(false);
  let excludedMemoryIds: string[] = $state([]);

  let settings: AppSettings = $state({
    appearance: { accentColor: '#58B994', themeMode: 'dark', followWindowsAccent: false, reducedMotion: false, recentColors: ['#58B994', '#3B82F6', '#E07A5F', '#A78BFA'] },
    shortcuts: { summon: 'Ctrl+Alt+Space', pushToTalk: 'Ctrl+Alt+V', screenPicker: 'Ctrl+Alt+G', emergencyStop: 'Ctrl+Alt+End', legacyAltJ: false },
    voice: { enabled: true, wakeWordEnabled: false, wakeSensitivity: 0.55, noiseCalibration: 0.4, echoSuppression: true, language: 'en-US', voiceName: 'Puck', speechSpeed: 1, chimeEnabled: true, inputDevice: null, muted: false, recognitionMode: 'local' },
    providers: { activeRoute: 'local_only', localOnly: false, geminiTextModel: 'gemini-2.5-flash', geminiLiveModel: 'gemini-2.5-flash-native-audio-preview-12-2025', openrouterModel: 'openrouter/auto', ollamaBaseUrl: 'http://127.0.0.1:11434', ollamaModel: 'llama3.2', imageProvider: 'google', hermesBaseUrl: '', hermesProfile: 'default', hermesModel: null },
    focus: { strictEyeCareEnabled: false, eyeCareIntervalSecs: 1200, eyeCareBreakSecs: 20, eyeCareWarningSecs: 15, pomodoroFocusMins: 25, pomodoroBreakMins: 5, healthAlertsEnabled: true, batteryLowPct: 20, batteryFullPct: 95, highRamPct: 90, highCpuPct: 92, quietHoursEnabled: false, quietHoursStart: '22:00', quietHoursEnd: '07:00', timerChimeEnabled: true, spokenAlertsEnabled: false },
    launchAtSignIn: false,
    notesDir: 'Documents/Sage/Notes',
    outputDir: 'Outputs',
    approvedFolders: [],
    siteAliases: {},
    toolPermissions: {},
    auditRetentionDays: 30,
    activeWorkspace: 'Default',
    assistantInstructions: 'Be concise, accurate, and explain what requires permission before acting.',
    cuaMaxActions: 20,
    cuaMaxDurationSecs: 120,
    externalCuaEndpoint: ''
  });

  let palette: ThemePalette = $state({
    version: 1,
    mode: 'dark',
    accent: '#58B994',
    accentHover: '#6FC4A4',
    accentActive: '#479879',
    accentSoft: 'rgba(88,185,148,0.16)',
    accentBorder: 'rgba(88,185,148,0.42)',
    accentFocus: 'rgba(88,185,148,0.55)',
    onAccent: '#0A100E',
    contrastRatioOnAccent: 8.6,
    cssVars: { '--sage-accent': '#58B994', '--sage-on-accent': '#0A100E' }
  });

  let runtime: RuntimeSnapshot = $state({
    version: '0.1.0',
    voiceState: 'ready',
    controlMode: 'observe',
    sharingActive: false,
    sharingSource: null,
    sharingRecipient: null,
    sharingStartedAt: null,
    activeWindowTitle: null,
    activeProcessName: null,
    lastError: null,
    emergencyStopped: false,
    platform: 'windows-x86_64'
  });

  let focus: FocusSnapshot = $state({
    timers: [],
    eyeCare: { enabled: false, phase: 'disabled', intervalSecs: 1200, breakSecs: 20, warningSecs: 15, activeElapsedSecs: 0, blackoutCoveredSecs: 0, coverageVerified: false, lockedOrAsleep: false, completedBreaks: 0, interruptedBreaks: 0 }
  });

  let messages: ChatMessage[] = $state([]);
  let tasks: TaskRun[] = $state([]);
  let approvals: ApprovalRequest[] = $state([]);
  let widgets: WidgetRecord[] = $state([]);
  let memories: MemoryEntry[] = $state([]);
  let keyStatuses: KeyStatus[] = $state([]);
  let mcpServers: McpServerConfig[] = $state([]);
  let builtinTools: McpToolInfo[] = $state([]);
  let hermesRuns: HermesRunRecord[] = $state([]);
  let shortcutsStatus: Record<string, string> = $state({});
  let audioAssets: BootstrapPayload['audio']['assets'] = $state([]);
  let cuaStatus: BootstrapPayload['cua'] = $state({ driverKind: 'builtin_rust', connected: true, version: '0.1.0', supportedActions: [], targetApp: null, lastSelfTest: null, lastSelfTestOk: true });
  let toolDescriptors: BootstrapPayload['toolDescriptors'] = $state([]);
  let settingsCatalog: WindowsSettingEntry[] = $state([]);
  let coverage: SettingsCoverageReport | null = $state(null);
  let floatingSrcdoc = $state('');

  function flash(msg: string) {
    toast = msg;
    setTimeout(() => {
      if (toast === msg) toast = '';
    }, 3500);
  }

  async function hydrate() {
    if (!isTauri()) {
      previewBanner = true;
      return;
    }
    const b = await invokeCmd<BootstrapPayload>('get_bootstrap');
    settings = b.settings;
    palette = b.palette;
    runtime = b.runtime;
    focus = b.focus;
    widgets = b.widgets;
    keyStatuses = b.keyStatuses;
    tasks = b.tasks;
    mcpServers = b.mcpServers;
    hermesRuns = b.hermesRuns;
    shortcutsStatus = b.shortcuts;
    audioAssets = b.audio.assets;
    cuaStatus = b.cua;
    toolDescriptors = b.toolDescriptors;
    approvals = b.pendingApprovals;
    applyPaletteToDom(palette, settings.appearance.reducedMotion);

    const [cat, bTools, mems, msgs] = await Promise.all([
      invokeCmd<{ entries: WindowsSettingEntry[]; report: SettingsCoverageReport }>('get_settings_catalog'),
      invokeCmd<McpToolInfo[]>('list_builtin_mcp_tools'),
      invokeCmd<MemoryEntry[]>('list_memories', { workspace: settings.activeWorkspace, query: null }),
      invokeCmd<ChatMessage[]>('get_messages', { sessionId, privateMode })
    ]);
    settingsCatalog = cat.entries;
    coverage = cat.report;
    builtinTools = bTools;
    memories = mems;
    messages = msgs;

    if (viewMode === 'widget' && widgetIdParam) {
      const target = widgets.find((w) => w.id === widgetIdParam);
      const htmlBlock = target?.blocks.find((bl) => bl.kind === 'html');
      if (htmlBlock && htmlBlock.kind === 'html') {
        floatingSrcdoc = await invokeCmd<string>('render_widget_srcdoc', { html: htmlBlock.html, css: htmlBlock.css });
      }
    }
  }

  onMount(() => {
    hydrate().catch((e) => flash(String(e)));
    let cleanups: (() => void)[] = [];
    (async () => {
      cleanups.push(await listenEvent<ThemePalette>('sage:theme', (p) => { palette = p; applyPaletteToDom(p, settings.appearance.reducedMotion); }));
      cleanups.push(await listenEvent<FocusSnapshot>('sage:focus-tick', (f) => { focus = f; }));
      cleanups.push(await listenEvent<string>('sage:navigate', (t) => { tab = t as Tab; }));
      cleanups.push(await listenEvent<void>('sage:state-changed', () => { hydrate().catch(() => {}); }));
      cleanups.push(await listenEvent<{ message: string }[]>('sage:timer-events', (evs) => {
        if (evs.length > 0) flash(evs.map((e) => e.message).join(' · '));
      }));
    })();
    return () => cleanups.forEach((fn) => fn());
  });

  async function sendChat(text: string) {
    if (!isTauri()) {
      messages = [
        ...messages,
        { id: `u${Date.now()}`, sessionId, role: 'user', content: text, route: null, attachments: [], includedContext: [], createdAt: new Date().toISOString() },
        { id: `a${Date.now()}`, sessionId, role: 'assistant', content: 'Browser preview mode active. Build the Windows executable via GitHub Actions to run the full Rust backend.', route: 'Preview', attachments: [], includedContext: [], createdAt: new Date().toISOString() }
      ];
      return;
    }
    sending = true;
    try {
      const res = await invokeCmd<{
        userMessage: ChatMessage;
        assistantMessage: ChatMessage;
        taskRun: TaskRun | null;
        approval: ApprovalRequest | null;
        navigateTo: string | null;
        focus: FocusSnapshot;
      }>('send_chat_message', {
        payload: { sessionId, text, workspace: settings.activeWorkspace, privateMode, excludedMemoryIds }
      });
      messages = [...messages, res.userMessage, res.assistantMessage];
      focus = res.focus;
      if (res.taskRun) tasks = [res.taskRun, ...tasks];
      if (res.approval) approvals = [...approvals, res.approval];
      if (res.navigateTo) tab = res.navigateTo as Tab;
    } catch (e) {
      flash(String(e));
    } finally {
      sending = false;
    }
  }

  async function decideApproval(apr: ApprovalRequest, decision: 'allow_once' | 'skip' | 'deny', edited?: string) {
    try {
      const msg = await invokeCmd<string>('decide_approval', { approvalId: apr.id, decision, editedText: edited ?? null });
      approvals = approvals.filter((a) => a.id !== apr.id);
      flash(msg);
    } catch (e) {
      flash(String(e));
    }
  }

  async function previewAccent(hex: string, mode: ThemeMode) {
    if (!isTauri()) {
      document.documentElement.style.setProperty('--sage-accent', hex);
      document.documentElement.setAttribute('data-theme', mode);
      return;
    }
    const p = await invokeCmd<ThemePalette>('preview_accent', { accentColor: hex, mode });
    palette = p;
    applyPaletteToDom(p, settings.appearance.reducedMotion);
  }

  async function saveSettings(next: AppSettings) {
    settings = next;
    if (!isTauri()) {
      flash('Saved in preview state.');
      return;
    }
    try {
      palette = await invokeCmd<ThemePalette>('save_settings', { newSettings: next });
      applyPaletteToDom(palette, next.appearance.reducedMotion);
      flash('Settings saved.');
    } catch (e) {
      flash(String(e));
    }
  }

  let activeTimersCount = $derived(focus.timers.filter((t) => t.state === 'running').length);
  let routeLabel = $derived(
    settings.providers.activeRoute === 'local_only' ? 'Local only' :
    settings.providers.activeRoute === 'gemini_live' ? 'Gemini Live' :
    settings.providers.activeRoute === 'gemini_text' ? 'Gemini text' :
    settings.providers.activeRoute === 'open_router' ? 'OpenRouter' : 'Ollama'
  );
</script>

{#if viewMode === 'compact'}
  <CompactBar
    {runtime}
    onStop={() => invokeCmd('emergency_stop').catch(() => {})}
    onOpenMain={() => invokeCmd('show_window', { label: 'main' }).catch(() => {})}
    onStopSharing={() => invokeCmd('stop_sharing').catch(() => {})}
  />
{:else if viewMode === 'widget'}
  <FloatingWidget widget={widgets.find((w) => w.id === widgetIdParam) ?? null} {focus} srcdoc={floatingSrcdoc} />
{:else if viewMode === 'blackout'}
  <div style="position:fixed; inset:0; background:#000000; cursor:none;"></div>
{:else}
  <div class="shell">
    <aside class="nav" aria-label="Sage navigation">
      <div class="brand">
        <span class="brand-dot"></span>
        <span class="brand-title">SAGE</span>
      </div>
      <button class="btn btn-sm" style="width:100%;" onclick={() => { sessionId = `sess_${Date.now()}`; messages = []; tab = 'chat'; }}>
        <Icon name="plus" size={14} /> <span class="nav-label">New chat</span>
      </button>

      <nav class="nav-links">
        <button class="nav-item" class:active={tab === 'chat'} onclick={() => (tab = 'chat')}><Icon name="chat" /> <span class="nav-label">Chat</span></button>
        <button class="nav-item" class:active={tab === 'tasks'} onclick={() => (tab = 'tasks')}><Icon name="tasks" /> <span class="nav-label">Tasks</span> {#if approvals.length > 0}<span class="pill">{approvals.length}</span>{/if}</button>
        <button class="nav-item" class:active={tab === 'timers'} onclick={() => (tab = 'timers')}><Icon name="timer" /> <span class="nav-label">Timers</span> {#if activeTimersCount > 0}<span class="pill">{activeTimersCount}</span>{/if}</button>
        <button class="nav-item" class:active={tab === 'widgets'} onclick={() => (tab = 'widgets')}><Icon name="widget" /> <span class="nav-label">Widgets</span></button>
        <button class="nav-item" class:active={tab === 'memory'} onclick={() => (tab = 'memory')}><Icon name="memory" /> <span class="nav-label">Memory</span></button>
        <button class="nav-item" class:active={tab === 'connections'} onclick={() => (tab = 'connections')}><Icon name="plug" /> <span class="nav-label">Connections</span></button>
        <button class="nav-item" class:active={tab === 'settings'} onclick={() => (tab = 'settings')}><Icon name="settings" /> <span class="nav-label">Settings</span></button>
      </nav>

      <div class="nav-foot">
        <div class="subtle nav-label">v{runtime.version} · {settings.providers.localOnly ? 'Offline' : runtime.voiceState}</div>
        <button class="btn btn-sm" style="width:100%;" onclick={() => invokeCmd('show_window', { label: 'compact' }).catch(() => flash('Desktop window available in Sage.exe'))}>
          <Icon name="mic" size={14} /> <span class="nav-label">Compact bar</span>
        </button>
      </div>
    </aside>

    <main class="main">
      {#if previewBanner}
        <div class="card" style="margin-bottom:12px; border-color:var(--sage-accent-border); padding:8px 12px; font-size:12.5px;">
          UI preview mode. All native Win32, SQLite, Credential Manager, shortcut, and blackout features run inside the Windows executable built by GitHub Actions.
        </div>
      {/if}
      {#if toast}
        <div class="toast" role="status">{toast}</div>
      {/if}

      {#if tab === 'chat'}
        <ChatView
          {messages}
          workspace={settings.activeWorkspace}
          {privateMode}
          controlMode={runtime.controlMode}
          {routeLabel}
          localOnly={settings.providers.localOnly}
          {memories}
          {excludedMemoryIds}
          {approvals}
          tools={toolDescriptors}
          {sending}
          onSend={sendChat}
          onClear={async () => { messages = []; if (isTauri()) await invokeCmd('clear_session', { sessionId, privateMode }); }}
          onTogglePrivate={() => { privateMode = !privateMode; messages = []; }}
          onToggleMemory={(id) => { excludedMemoryIds = excludedMemoryIds.includes(id) ? excludedMemoryIds.filter((x) => x !== id) : [...excludedMemoryIds, id]; }}
          onDecideApproval={decideApproval}
          onSetControlMode={async (mode: ControlMode) => { if (isTauri()) runtime = await invokeCmd<RuntimeSnapshot>('set_control_mode', { mode }); else runtime = { ...runtime, controlMode: mode }; }}
          onOpenScreenPicker={() => flash('Screen source picker opens Windows Graphics Capture when Gemini Live is connected.')}
        />
      {:else if tab === 'tasks'}
        <TasksView
          {tasks}
          {hermesRuns}
          {approvals}
          emergencyStopped={runtime.emergencyStopped}
          onEmergencyStop={async () => { const m = await invokeCmd<string>('emergency_stop'); flash(m); hydrate(); }}
          onResumeStop={async () => { await invokeCmd('resume_from_stop'); hydrate(); }}
          onDecideApproval={decideApproval}
          onPollHermes={async (id) => { await invokeCmd('poll_hermes_run', { localRequestId: id }); hydrate(); }}
          onStopHermes={async (id) => { await invokeCmd('stop_hermes_run', { localRequestId: id }); hydrate(); }}
        />
      {:else if tab === 'timers'}
        <TimersView
          {focus}
          onStartTimer={async (label, secs, isReminder) => { await invokeCmd('start_timer', { requestId: null, label, durationSecs: secs, isReminder }); hydrate(); }}
          onStartStopwatch={async () => { await invokeCmd('start_stopwatch', { label: 'Stopwatch' }); hydrate(); }}
          onStartPomodoro={async (fm, bm) => { await invokeCmd('start_pomodoro', { focusMins: fm, breakMins: bm, cycles: 4 }); hydrate(); }}
          onManageTimer={async (id, action) => { await invokeCmd('manage_timer', { id, action }); hydrate(); }}
          onStopAll={async () => { const n = await invokeCmd<number>('stop_all_timers'); flash(`Stopped ${n} timer(s). Strict eye breaks excluded.`); hydrate(); }}
          onSetStrictEyeCare={async (enabled) => { focus = await invokeCmd<FocusSnapshot>('set_strict_eye_care', { enabled }); flash(enabled ? 'Strict 20-20-20 enabled.' : 'Future eye breaks disabled.'); }}
        />
      {:else if tab === 'widgets'}
        <WidgetsView
          {widgets}
          {focus}
          onSaveWidget={async (w) => { await invokeCmd('save_widget', { widget: w }); flash('Widget saved.'); hydrate(); }}
          onUpdateTask={async (widgetId, blockId, idx, text, rev) => {
            const out = await invokeCmd<{ applied: boolean; conflict: string | null }>('update_widget_task', { widgetId, blockId, itemIndex: idx, newText: text, expectedRevision: rev });
            flash(out.applied ? 'Task updated without resetting timer.' : out.conflict ?? 'Conflict.');
            hydrate();
          }}
          onUndo={async (id) => { await invokeCmd('undo_widget', { id }); hydrate(); }}
          onRedo={async (id) => { await invokeCmd('redo_widget', { id }); hydrate(); }}
          onDelete={async (id) => { await invokeCmd('delete_widget', { id }); hydrate(); }}
          onDetach={async (w) => { await invokeCmd('open_widget_window', { widget: w }); flash(`Detached ${w.title}.`); }}
          onUnlockAll={async () => { const n = await invokeCmd<number>('unlock_all_panels'); flash(`Unlocked ${n} panel(s).`); hydrate(); }}
          onRenderPreview={(html, css) => invokeCmd<string>('render_widget_srcdoc', { html, css })}
          onSaveLayout={async (name) => { await invokeCmd('save_layout', { name }); flash(`Saved layout "${name}".`); }}
        />
      {:else if tab === 'memory'}
        <MemoryView
          workspace={settings.activeWorkspace}
          {memories}
          instructions={settings.assistantInstructions}
          onChangeWorkspace={async (ws) => { settings = { ...settings, activeWorkspace: ws }; await saveSettings(settings); memories = await invokeCmd<MemoryEntry[]>('list_memories', { workspace: ws, query: null }); }}
          onSaveMemory={async (category, content, pinned) => { await invokeCmd('save_memory', { workspace: settings.activeWorkspace, category, content, pinned, privateMode }); memories = await invokeCmd<MemoryEntry[]>('list_memories', { workspace: settings.activeWorkspace, query: null }); }}
          onDeleteMemory={async (id) => { await invokeCmd('delete_memory', { id }); memories = memories.filter((m) => m.id !== id); }}
          onClearWorkspace={async () => { await invokeCmd('clear_memories', { workspace: settings.activeWorkspace }); memories = []; }}
          onSaveInstructions={(text) => saveSettings({ ...settings, assistantInstructions: text })}
        />
      {:else if tab === 'connections'}
        <ConnectionsView
          {settings}
          {keyStatuses}
          {mcpServers}
          {builtinTools}
          {hermesRuns}
          {cuaStatus}
          onSaveSettings={saveSettings}
          onSaveSecret={async (name, val) => { keyStatuses = await invokeCmd<KeyStatus[]>('save_secret', { keyName: name, value: val }); flash(`Saved ${name} to Credential Manager.`); }}
          onDeleteSecret={async (name) => { keyStatuses = await invokeCmd<KeyStatus[]>('delete_secret', { keyName: name }); flash(`Removed ${name}.`); }}
          onTestProvider={async (p) => { try { const r = await invokeCmd<{ message: string }>('test_provider', { provider: p }); return r.message; } catch (e) { return String(e); } }}
          onCuaSelfTest={async () => { cuaStatus = await invokeCmd('cua_self_test'); flash('CUA driver self-test passed.'); }}
          onSaveMcp={async (srv) => { mcpServers = await invokeCmd('save_mcp_server', { server: srv }); flash('MCP server saved.'); }}
          onDeleteMcp={async (id) => { mcpServers = await invokeCmd('delete_mcp_server', { id }); }}
          onProbeMcp={async (srv) => { const r = await invokeCmd<{ connected: boolean; tools: McpToolInfo[]; lastError: string | null }>('probe_mcp', { server: srv }); return r.connected ? `Connected (${r.tools.length} tools)` : `Failed: ${r.lastError}`; }}
          onRunBuiltinTool={async (name, args) => { const res = await invokeCmd<unknown>('call_builtin_mcp_tool', { name, args }); return JSON.stringify(res, null, 2); }}
          onHermesCaps={async () => { try { const c = await invokeCmd<{ missingNotes: string[] }>('hermes_capabilities'); return c.missingNotes.length ? `Connected with notes: ${c.missingNotes.join(' ')}` : 'Connected (all capabilities supported).'; } catch (e) { return String(e); } }}
          onDelegateHermes={async (instruction) => { await invokeCmd('delegate_to_hermes', { instruction, sessionId: null }); hydrate(); }}
        />
      {:else if tab === 'settings'}
        <SettingsView
          {settings}
          {palette}
          {shortcutsStatus}
          {audioAssets}
          {settingsCatalog}
          {coverage}
          {toolDescriptors}
          onPreviewAccent={previewAccent}
          onSaveSettings={saveSettings}
          onSetAutostart={async (enabled) => { await invokeCmd('set_autostart', { enabled }); settings = { ...settings, launchAtSignIn: enabled }; }}
          onOpenWinSetting={async (uri) => { await invokeCmd('open_windows_setting', { uri }); }}
          onExportProfile={async () => { const p = await invokeCmd<unknown>('export_profile'); return `Export ready (${JSON.stringify(p).length} bytes, credentials excluded).`; }}
          onRequestPower={async (action) => { const ch = await invokeCmd<{ message: string }>('request_power_action', { action }); return ch.message; }}
        />
      {/if}
    </main>
  </div>
{/if}

<style>
  .shell {
    display: flex;
    height: 100vh;
    overflow: hidden;
  }
  .nav {
    width: 220px;
    flex-shrink: 0;
    background: var(--bg-elevated);
    border-right: 1px solid var(--border);
    padding: 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 4px;
  }
  .brand-dot {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--sage-accent);
    box-shadow: 0 0 12px var(--sage-accent-focus);
  }
  .brand-title {
    font-weight: 700;
    letter-spacing: 0.14em;
    font-size: 14px;
  }
  .nav-links {
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 1;
  }
  .nav-item {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted);
    text-align: left;
  }
  .nav-item:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .nav-item.active {
    background: var(--sage-accent-soft);
    border-color: var(--sage-accent-border);
    color: var(--sage-accent);
    font-weight: 600;
  }
  .pill {
    margin-left: auto;
    padding: 1px 7px;
    font-size: 11px;
    border-radius: 999px;
    background: var(--sage-accent);
    color: var(--sage-on-accent);
    font-weight: 700;
  }
  .nav-foot {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .main {
    flex: 1;
    overflow-y: auto;
    padding: 18px 22px;
    position: relative;
  }
  .toast {
    position: fixed;
    bottom: 18px;
    right: 22px;
    z-index: 40;
    background: var(--bg-elevated);
    border: 1px solid var(--sage-accent-border);
    border-radius: var(--radius-sm);
    padding: 9px 14px;
    box-shadow: var(--shadow);
    max-width: 420px;
  }
  /* At narrow viewports or 200% Windows scaling, collapse nav labels before hiding controls */
  @media (max-width: 760px) {
    .nav { width: 64px; align-items: center; padding: 12px 6px; }
    .nav-label, .brand-title { display: none; }
    .nav-item { justify-content: center; padding: 9px; }
  }
</style>
