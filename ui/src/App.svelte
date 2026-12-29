<script lang="ts">
  import { version as appVersion } from '../package.json';
  import { onMount } from 'svelte';
  import { applyPaletteToDom, invokeCmd, isTauri, listenEvent } from './lib/api';
  import {
    PcmPlayer,
    startMicCapture,
    type MicCaptureController
  } from './lib/liveClient';
  import type {
    Annotation,
    AppSettings,
    ApprovalRequest,
    AuditEntry,
    BootstrapPayload,
    ChatMessage,
    ChatSession,
    CompactBarMode,
    ControlMode,
    CuaExecutionResult,
    DictationStatus,
    DictationRecord,
    DictationStats,
    FloatingBarSettings,
    FocusSnapshot,
    HermesRunRecord,
    KeyStatus,
    LiveEventPayload,
    LiveModelInfo,
    McpServerConfig,
    McpToolInfo,
    MemoryEntry,
    RuntimeSnapshot,
    SettingsCoverageReport,
    SystemToast as SystemToastItem,
    TaskRun,
    ThemeMode,
    ThemePalette,
    ToolExecutionMode,
    WidgetRecord,
    WindowInfo,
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
  import TimerPill from './lib/views/TimerPill.svelte';
  import FloatingWidget from './lib/views/FloatingWidget.svelte';
  import SystemToast from './lib/views/SystemToast.svelte';
  import OverlayView from './lib/views/OverlayView.svelte';

  type Tab = 'chat' | 'tasks' | 'timers' | 'widgets' | 'memory' | 'connections' | 'settings';
  type ViewMode = 'main' | 'compact' | 'widget' | 'timer_pill' | 'blackout' | 'system_toast' | 'overlay';

  function detectInitialView(): { mode: ViewMode; barMode: CompactBarMode; targetId: string | null } {
    if (typeof window === 'undefined') {
      return { mode: 'main', barMode: 'ai', targetId: null };
    }
    if (window.__SAGE_VIEW__) {
      const id = window.__SAGE_VIEW__ === 'timer_pill' ? window.__SAGE_TIMER_ID__ ?? null : window.__SAGE_WIDGET_ID__ ?? null;
      return { mode: window.__SAGE_VIEW__, barMode: window.__SAGE_BAR_MODE__ ?? 'ai', targetId: id };
    }
    const searchParams = new URLSearchParams(window.location.search);
    const viewQ = searchParams.get('view');
    const barQ = searchParams.get('mode');
    const barMode: CompactBarMode = barQ === 'dictation' || barQ === 'translate' ? barQ : 'ai';
    if (viewQ === 'compact' || viewQ === 'widget' || viewQ === 'timer_pill' || viewQ === 'blackout' || viewQ === 'system_toast' || viewQ === 'overlay') {
      return { mode: viewQ, barMode, targetId: searchParams.get('id') };
    }
    return { mode: 'main', barMode: 'ai', targetId: null };
  }

  const initial = detectInitialView();
  let viewMode: ViewMode = $state(initial.mode);
  let barMode: CompactBarMode = $state(initial.barMode);
  let targetIdParam: string | null = $state(initial.targetId);
  let currentWindowLabel = $state(
    initial.mode === 'compact'
      ? `compact-${initial.barMode}`
      : initial.mode === 'system_toast'
        ? 'system-toast'
        : initial.mode === 'overlay'
          ? 'overlay-primary'
          : initial.mode === 'widget' && initial.targetId
            ? `widget-${initial.targetId}`
            : initial.mode === 'timer_pill' && initial.targetId
              ? `timer-${initial.targetId}`
              : 'main'
  );

  if (initial.mode === 'compact' || initial.mode === 'widget' || initial.mode === 'timer_pill' || initial.mode === 'system_toast' || initial.mode === 'overlay') {
    document.documentElement.classList.add('transparent-window');
  } else if (initial.mode === 'main') {
    document.documentElement.classList.add('main-window');
  }

  let tab: Tab = $state('chat');
  let toast = $state('');
  let previewBanner = $state(false);
  let sending = $state(false);
  let sessionId = $state('sess_default');
  let privateMode = $state(false);
  let excludedMemoryIds: string[] = $state([]);

  // Gemini Live audio & screen-share controllers (owned by main window).
  const pcmPlayer = new PcmPlayer();
  let dictation = $state<DictationStatus>({ phase: 'idle', mode: '', preview: '', message: '' });
  let dictating = $derived(['connecting','listening','processing'].includes(dictation.phase));
  let systemToasts: SystemToastItem[] = $state([]);
  let annotations: Annotation[] = $state([]);
  let sessions: ChatSession[] = $state([]);
  let sessionAudit: AuditEntry[] = $state([]);
  let dictMic: MicCaptureController | null = null;
  let acquiring = false;
  let visionRequest = $state<'once' | 'start' | ''>('');
  let micCtrl: MicCaptureController | null = null;
  let liveActive = $state(false);
  let liveConnecting = $state(false);
  let micMuted = $state(false);
  let micLevel = $state(0);
  let sharingActive = $state(false);
  let screenPreviewUrl = $state('');
  let liveInputDraft = $state('');
  let liveOutputDraft = $state('');

  let settings: AppSettings = $state({
    appearance: { accentColor: '#58B994', themeMode: 'dark', followWindowsAccent: false, reducedMotion: false, recentColors: ['#58B994', '#3B82F6', '#E07A5F', '#A78BFA'] },
    shortcuts: { voiceToggle: 'Ctrl+Alt+J', pushToTalk: 'Ctrl+Alt+V', screenPicker: 'Ctrl+Alt+G', emergencyStop: 'Ctrl+Alt+End', dictation: 'Ctrl+Alt+D', translateDictation: 'Ctrl+Alt+T' },
    voice: { dictationModel: 'gemini-3.5-transcribe-live', translationModel: 'gemini-4-live-translate', translateTo: '', dictationLanguages: [], vocabulary: [], verbatim: false, autoInsert: true, copyToClipboard: true, pasteMultiline: true, silenceMs: 0, speakCompletions: false, enabled: true, wakeWordEnabled: false, wakeSensitivity: 0.55, noiseCalibration: 0.4, echoSuppression: true, language: 'en-US', voiceName: 'Puck', speechSpeed: 1, chimeEnabled: true, inputDevice: null, muted: false, recognitionMode: 'local' },
    providers: { activeRoute: 'gemini_live', localOnly: false, geminiLiveModel: 'gemini-4-live', geminiLiveApiVersion: 'auto', hermesBaseUrl: '', hermesProfile: 'default', hermesModel: null },
    focus: { strictEyeCareEnabled: false, eyeCareIntervalSecs: 1200, eyeCareBreakSecs: 20, eyeCareWarningSecs: 15, eyeCareBlankScreen: true, eyeCareStrictMode: true, eyeCareAllowMediaPause: true, pomodoroFocusMins: 25, pomodoroBreakMins: 5, timerPillsHidden: false, healthAlertsEnabled: true, batteryLowPct: 20, batteryFullPct: 95, highRamPct: 90, highCpuPct: 92, highTempC: 88, quietHoursEnabled: false, quietHoursStart: '22:00', quietHoursEnd: '07:00', timerChimeEnabled: true, spokenAlertsEnabled: false },
    floatingBar: (typeof window !== 'undefined' && window.__SAGE_BAR_CONFIG__) ? { ...window.__SAGE_BAR_CONFIG__ } : { shape: 'pill', cornerRadius: 999, widthPx: 196, heightPx: 38, opacity: 0.86, blur: 24, showLabels: false, showFeedbackPill: true, feedbackMaxWidth: 340, position: 'top_center', accentTint: true },
    launchAtSignIn: false,
    notesDir: 'Documents/Sage/Notes',
    outputDir: 'Outputs',
    approvedFolders: [],
    siteAliases: {},
    toolExecutionMode: 'normal',
    toolPermissions: {},
    memoryLimit: 12,
    auditRetentionDays: 30,
    activeWorkspace: 'Default',
    assistantInstructions: 'Be concise, accurate, and explain what requires permission before acting.',
    cursorSpeed: 'adaptive',
    cuaMaxActions: 20,
    cuaMaxDurationSecs: 120,
    externalCuaEndpoint: ''
  });

  let palette: ThemePalette = $state({
    version: 1,
    mode: 'dark',
    accent: '#58B994',
    accentHover: '#71C8A6',
    accentActive: '#479C7C',
    accentSoft: 'rgba(88,185,148,0.16)',
    accentBorder: 'rgba(88,185,148,0.42)',
    accentFocus: 'rgba(88,185,148,0.55)',
    onAccent: '#07100D',
    contrastRatioOnAccent: 8.6,
    cssVars: { '--sage-accent': '#58B994', '--sage-on-accent': '#07100D' }
  });

  let runtime: RuntimeSnapshot = $state({
    version: appVersion,
    voiceState: 'ready',
    controlMode: 'default',
    liveActive: false,
    liveModel: null,
    liveApiVersion: null,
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
    eyeCare: { paused: false, enabled: false, phase: 'disabled', intervalSecs: 1200, breakSecs: 20, warningSecs: 15, blankScreen: true, strictMode: true, allowMediaPause: true, activeElapsedSecs: 0, blackoutCoveredSecs: 0, coverageVerified: false, lockedOrAsleep: false, pillHidden: false, completedBreaks: 0, interruptedBreaks: 0 },
    pillsHidden: false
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
  let dictations: DictationRecord[] = $state([]);
  let dictationStats: DictationStats = $state({ totalRecords: 0, totalWords: 0, totalDurationMs: 0, avgWpm: 0, insertedCount: 0 });
  let shortcutsStatus: Record<string, string> = $state({});
  let audioAssets: BootstrapPayload['audio']['assets'] = $state([]);
  let cuaStatus: BootstrapPayload['cua'] = $state({
    driverKind: 'windows_uia_sendinput',
    connected: true,
    version: appVersion,
    mode: 'default',
    supportedActions: [],
    targetApp: null,
    activeWindowTitle: null,
    activeProcessName: null,
    lastSelfTest: null,
    lastSelfTestOk: true,
    lastSelfTestMessage: 'Default unified mode active.'
  });
  let toolDescriptors: BootstrapPayload['toolDescriptors'] = $state([]);
  let settingsCatalog: WindowsSettingEntry[] = $state([]);
  let coverage: SettingsCoverageReport | null = $state(null);
  let layouts: BootstrapPayload['layouts'] = $state([]);
  let widgetError = $state('');
  let widgetRequest = 0;
  // Share only the level from an already running capture. Widgets never request audio.
  const sharesLevel = $derived(viewMode === 'main' && isTauri()
    && widgets.some(w => w.blocks.some(b => b.kind === 'audio_meter')));
  $effect(() => {
    if (!sharesLevel || !(micConnected || dictation.phase === 'listening') || micMuted) return;
    let disposed = false;
    let timer: number | undefined;
    import('@tauri-apps/api/event').then(({emit}) => {
      if (disposed) return;
      timer = window.setInterval(() => {
        void emit('sage:widget-level', micMuted ? 0 : micLevel).catch(() => {});
      }, 180);
    });
    return () => { disposed = true; window.clearInterval(timer); };
  });

  function flash(msg: string) {
    toast = msg;
    setTimeout(() => {
      if (toast === msg) toast = '';
    }, 4000);
  }

  function pushLiveChatMessage(role: 'user' | 'assistant' | 'system', content: string) {
    const text = content.trim();
    if (!text) return;
    messages = [
      ...messages,
      {
        id: `live_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        sessionId,
        role,
        content: text,
        route: `Gemini Live (${settings.providers.geminiLiveModel})`,
        attachments: [],
        includedContext: [],
        createdAt: new Date().toISOString()
      }
    ];
  }

  function flushLiveDrafts() {
    if (liveInputDraft.trim()) {
      pushLiveChatMessage('user', liveInputDraft);
      liveInputDraft = '';
    }
    if (liveOutputDraft.trim()) {
      pushLiveChatMessage('assistant', liveOutputDraft);
      liveOutputDraft = '';
    }
  }

  async function refreshWidgets() {
    if (!isTauri() || (viewMode !== 'main' && viewMode !== 'widget')) return;
    const ticket = ++widgetRequest;
    try {
      if (viewMode === 'widget') {
        const snap = await invokeCmd<{ widget: WidgetRecord; focus: FocusSnapshot; palette: ThemePalette; reducedMotion: boolean }>(
          'get_widget_snapshot', { id: targetIdParam }
        );
        if (ticket !== widgetRequest) return;
        widgets = [snap.widget];
        focus = snap.focus;
        settings.appearance.reducedMotion = snap.reducedMotion;
        palette = snap.palette;
        applyPaletteToDom(palette, snap.reducedMotion);
        return;
      }
      const next = await invokeCmd<WidgetRecord[]>('list_widgets');
      if (ticket === widgetRequest) widgets = next;
    } catch (e) { reportWidgetError(e); }
  }

  function reportWidgetError(e: unknown) {
    if (viewMode === 'widget') widgetError = String(e);
    else flash(String(e));
  }

  async function widgetAction<T>(action: () => Promise<T>): Promise<T | undefined> {
    widgetError = '';
    try { return await action(); }
    catch (e) {
      reportWidgetError(e);
      await refreshWidgets();
      return undefined;
    }
  }

  async function editWidget(cmd: string, args: Record<string, unknown>): Promise<boolean> {
    return (await widgetAction(async () => {
      const out = await invokeCmd<{ applied: boolean; conflict: string | null }>(cmd, args);
      if (!out.applied) throw new Error(out.conflict ?? 'Widget changed. Review before retrying.');
      return true;
    })) ?? false;
  }

  async function saveWidget(widget: WidgetRecord) {
    return widgetAction(() => invokeCmd<WidgetRecord>('save_widget', { widget }));
  }

  async function restoreEdit(id: string, cmd: 'undo_widget' | 'redo_widget') {
    const result = await widgetAction(() => invokeCmd<WidgetRecord | null>(cmd, { id }));
    if (result === null) flash(cmd === 'undo_widget' ? 'Nothing to undo.' : 'Nothing to redo.');
    return Boolean(result);
  }

  let hydration = 0;
  let liveAttempt = 0;
  let dictQuery = '';
  let dictRequest = 0;
  let micConnected = $state(false);

  async function hydrate() {
    if (!isTauri()) {
      previewBanner = true;
      return;
    }
    if (viewMode === 'widget') return refreshWidgets();
    const ticket = ++hydration;
    const widgetTicket = ++widgetRequest;
    const requestedPrivate = privateMode;
    const requestedSession = sessionId;
    const b = await invokeCmd<BootstrapPayload>('get_bootstrap', {
      sessionId: viewMode === 'main' ? sessionId : null, privateMode
    });
    if (ticket !== hydration || privateMode !== requestedPrivate || sessionId !== requestedSession) return;
    settings = b.settings;
    palette = b.palette;
    runtime = b.runtime;
    focus = b.focus;
    if (widgetTicket === widgetRequest) widgets = b.widgets;
    layouts = b.layouts;
    micMuted = b.audio.muted;
    liveActive = b.runtime.liveActive;
    sharingActive = b.runtime.sharingActive;
    applyPaletteToDom(palette, settings.appearance.reducedMotion);

    if (viewMode === 'main') {
      if (!b.runtime.liveActive && micCtrl) {
        micCtrl.stop();
        micCtrl = null;
        micConnected = false;
        pcmPlayer.interrupt();
      }
      if (!b.runtime.sharingActive) {
        sharingActive = false;
        screenPreviewUrl = '';
      }
    }

    if (viewMode === 'compact' || viewMode === 'timer_pill') {
      return;
    }
    if (viewMode === 'overlay') {
      annotations = await invokeCmd<Annotation[]>('list_annotations').catch(() => []);
      return;
    }
    if (viewMode === 'system_toast') {
      systemToasts = await invokeCmd<SystemToastItem[]>('get_system_toasts').catch(() => []);
      return;
    }
    keyStatuses = b.keyStatuses;
    sessions = b.sessions;
    tasks = b.tasks;
    mcpServers = b.mcpServers;
    hermesRuns = b.hermesRuns;
    shortcutsStatus = b.shortcuts;
    audioAssets = b.audio.assets;
    cuaStatus = b.cua;
    toolDescriptors = b.toolDescriptors;
    approvals = b.pendingApprovals;

    const request = ++dictRequest;
    const [cat, bTools, mems, msgs, dicts, dStats, sAudit] = await Promise.all([
      invokeCmd<{ entries: WindowsSettingEntry[]; report: SettingsCoverageReport }>('get_settings_catalog'),
      invokeCmd<McpToolInfo[]>('list_builtin_mcp_tools'),
      invokeCmd<MemoryEntry[]>('list_memories', { workspace: settings.activeWorkspace, query: null }),
      invokeCmd<ChatMessage[]>('get_messages', { sessionId, privateMode }),
      invokeCmd<DictationRecord[]>('list_dictations', { query: dictQuery.trim() || null, limit: 500 }),
      invokeCmd<DictationStats>('dictation_stats'),
      invokeCmd<AuditEntry[]>('list_session_audit', { sessionId, privateMode, limit: 200 })
    ]);
    if (ticket !== hydration || privateMode !== requestedPrivate || sessionId !== requestedSession) return;
    settingsCatalog = cat.entries;
    coverage = cat.report;
    builtinTools = bTools;
    memories = mems;
    if (request === dictRequest) {
      dictations = dicts;
      dictationStats = dStats;
    }
    sessionAudit = sAudit;
    const transient = messages.filter(m => m.id.startsWith('live_') && m.sessionId === sessionId);
    messages = [...msgs, ...transient];
  }

  async function detectTauriWindowLabel() {
    if (!isTauri()) return;
    try {
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      const win = getCurrentWebviewWindow();
      currentWindowLabel = win.label;
      if (win.label === 'compact' || win.label.startsWith('compact-')) {
        viewMode = 'compact';
        barMode = win.label === 'compact-dictation' ? 'dictation' : win.label === 'compact-translate' ? 'translate' : 'ai';
        document.documentElement.classList.add('transparent-window');
      } else if (win.label === 'system-toast') {
        viewMode = 'system_toast';
        document.documentElement.classList.add('transparent-window');
      } else if (win.label.startsWith('overlay-')) {
        viewMode = 'overlay';
        document.documentElement.classList.add('transparent-window');
      } else if (win.label.startsWith('widget-')) {
        viewMode = 'widget';
        targetIdParam = win.label.slice('widget-'.length);
        document.documentElement.classList.add('transparent-window');
      } else if (win.label.startsWith('timer-')) {
        viewMode = 'timer_pill';
        targetIdParam = win.label.slice('timer-'.length);
        document.documentElement.classList.add('transparent-window');
      }
    } catch {
      // Keep init-script detection.
    }
  }

  function chime(kind: string) {
    try {
      const audio = new AudioContext();
      const seq: number[] =
        kind === 'alert_warning' ? [587, 784, 587]
        : kind === 'alert_info' ? [523, 659, 784]
        : kind === 'dict_start' ? [520, 780]
        : kind === 'dict_stop' ? [780, 520]
        : kind === 'dict_done' ? [600, 900]
        : kind === 'dict_error' ? [340, 250]
        : kind === 'done' ? [660, 880]
        : [880, 660];
      const step = kind.startsWith('alert_') ? 0.11 : kind.startsWith('dict_') ? 0.08 : 0.15;
      const dur = kind.startsWith('alert_') ? 0.20 : kind.startsWith('dict_') ? 0.11 : 0.34;
      for (const [i, frequency] of seq.entries()) {
        const tone = audio.createOscillator();
        const gain = audio.createGain();
        const t = audio.currentTime + i * step;
        tone.type = kind.startsWith('alert_') ? 'triangle' : 'sine';
        tone.frequency.value = frequency;
        gain.gain.setValueAtTime(0.001, t);
        gain.gain.exponentialRampToValueAtTime(kind.startsWith('alert_') ? 0.10 : 0.075, t + 0.015);
        gain.gain.exponentialRampToValueAtTime(0.001, t + Math.max(0.04, dur - 0.02));
        tone.connect(gain).connect(audio.destination);
        tone.start(t);
        tone.stop(t + dur);
      }
      window.setTimeout(() => audio.close(), 1200);
    } catch { /* Core flows run independently of sound availability. */ }
  }

  async function refreshSessionAudit() {
    if (!isTauri()) return;
    const current = sessionId;
    const isPrivate = privateMode;
    const entries = await invokeCmd<AuditEntry[]>('list_session_audit', {
      sessionId,
      privateMode,
      limit: 200
    }).catch(() => sessionAudit);
    if (sessionId === current && privateMode === isPrivate) sessionAudit = entries;
  }

  async function selectSession(id: string) {
    if (liveActive || liveConnecting) await stopLive();
    privateMode = false;
    sessionId = id;
    approvals = [];
    dictQuery = '';
    messages = [];
    sessionAudit = [];
    liveInputDraft = '';
    liveOutputDraft = '';
    if (isTauri()) {
      await invokeCmd('set_active_session', { sessionId: id }).catch(() => {});
      await hydrate();
    }
  }

  async function newSession() {
    if (liveActive || liveConnecting) await stopLive();
    const id = `sess_${Date.now()}`;
    sessionId = id;
    approvals = [];
    dictQuery = '';
    messages = [];
    sessionAudit = [];
    liveInputDraft = '';
    liveOutputDraft = '';
    if (isTauri()) {
      await invokeCmd('set_active_session', { sessionId: id }).catch(() => {});
    }
  }

  async function deleteSession(id: string) {
    if (!isTauri()) return;
    await invokeCmd('delete_session', { sessionId: id });
    if (id === sessionId) await newSession();
    await hydrate();
    flash('Conversation deleted.');
  }

  async function setToolMode(mode: ToolExecutionMode) {
    if (!isTauri()) {
      settings = { ...settings, toolExecutionMode: mode };
      return;
    }
    try {
      settings = await invokeCmd<AppSettings>('set_tool_execution_mode', { mode });
      flash(mode === 'turbo' ? 'TURBO mode ON: tool calls execute with no prompts.' : 'Normal mode ON: sensitive tools ask consent.');
    } catch (e) {
      flash(String(e));
    }
  }

  function toggleToolMode() {
    return setToolMode(settings.toolExecutionMode === 'turbo' ? 'normal' : 'turbo');
  }

  async function toggleNativeScreenShare() {
    if (!isTauri()) {
      flash('Screen sharing runs inside the Windows desktop app.');
      return;
    }
    if (viewMode === 'compact') {
      const { emitTo } = await import('@tauri-apps/api/event');
      await emitTo('main', 'sage:vision', 'toggle');
      return;
    }
    if (runtime.sharingActive || sharingActive) {
      await invokeCmd('stop_sharing').catch(() => {});
      sharingActive = false;
      screenPreviewUrl = '';
      flash('Screen sharing stopped.');
      return;
    }
    try {
      if (!liveActive && !(await startLive(false))) return;
      await invokeCmd('start_native_screen_share', { allMonitors: false });
      await hydrate();
      if (sharingActive) flash('Sharing the primary screen.');
    } catch (e) {
      flash(String(e));
    }
  }

  async function refreshDictations(query = dictQuery) {
    dictQuery = query;
    const request = ++dictRequest;
    if (!isTauri()) return;
    const [list, stats] = await Promise.all([
      invokeCmd<DictationRecord[]>('list_dictations', { query: query.trim() || null, limit: 500 }),
      invokeCmd<DictationStats>('dictation_stats')
    ]);
    if (request !== dictRequest) return;
    dictations = list;
    dictationStats = stats;
  }

  async function toggleDictation() {
    try { await invokeCmd(dictating && dictation.mode === 'translate' ? 'toggle_translate' : 'toggle_dictation'); }
    catch (e) {
      dictation = { phase: 'error', mode: 'dictation', message: String(e), preview: '' };
      flash(String(e));
    }
  }

  async function toggleTranslate() {
    try { await invokeCmd('toggle_translate'); }
    catch (e) {
      dictation = { phase: 'error', mode: 'translate', message: String(e), preview: '' };
      flash(String(e));
    }
  }

  async function updateDictation(next: DictationStatus) {
    dictation = next;
    if (viewMode !== 'main') return;
    if (next.phase !== 'listening') {
      dictMic?.stop();
      dictMic = null;
      micLevel = 0;
      if (next.phase === 'error') flash(next.message);
      return;
    }
    if (dictMic || acquiring) return;
    acquiring = true;
    try {
      const ctrl = await startMicCapture(settings.voice.echoSuppression,
        data => invokeCmd('dictation_audio', { data }).catch(e => flash(String(e))),
        level => { micLevel = level; }, () => micMuted, settings.voice.inputDevice,
        () => invokeCmd('cancel_dictation'));
      if (dictation.phase !== 'listening') ctrl.stop();
      else dictMic = ctrl;
    } catch (err) {
      await invokeCmd('cancel_dictation');
      flash('Microphone unavailable. ' + String(err));
    } finally { acquiring = false; }
  }

  const notified = new Set<string>();
  function updateHermes(run: HermesRunRecord) {
    hermesRuns = [run, ...hermesRuns.filter(item => item.localRequestId !== run.localRequestId)].slice(0, 200);
    if (run.status === 'waiting_for_approval') flash('Hermes needs approval in Tasks.');
    if (!['completed', 'interrupted', 'cancelled', 'failed', 'stopped'].includes(run.status) || notified.has(run.localRequestId)) return;
    notified.add(run.localRequestId);
    const message = 'Hermes task ' + run.status + '.';
    flash(message);
    if (settings.voice.speakCompletions && !liveActive && !dictating && 'speechSynthesis' in window) {
      const voice = speechSynthesis.getVoices().find(v => v.localService && v.lang.startsWith('en'));
      if (voice) {
        const line = new SpeechSynthesisUtterance(message);
        line.voice = voice;
        speechSynthesis.speak(line);
      }
    }
  }

  async function manageHermes(localRequestId: string, action: string, input = '', approvalId = '') {
    try {
      const run = await invokeCmd<HermesRunRecord>('manage_hermes', { localRequestId, action, input, approvalId });
      if (action !== "steer") updateHermes(run);
      else flash("Guidance sent.");
    } catch (e) { flash(String(e)); }
  }

  async function startLive(captureMic = true): Promise<boolean> {
    if (!isTauri()) {
      flash('Gemini Live runs inside the Windows desktop app.');
      return false;
    }
    if (settings.providers.localOnly) {
      flash('Offline mode is enabled. Turn it off in Connections to start Gemini Live.');
      return false;
    }
    if (liveActive || liveConnecting) return liveActive;

    const attempt = ++liveAttempt;
    liveConnecting = true;
    try {
      const info = await invokeCmd<{ model: string; apiVersion: string; setupMode: string }>('live_start', {
        sessionId,
        workspace: settings.activeWorkspace,
        privateMode,
        excludedMemoryIds
      });
      if (attempt !== liveAttempt) return false;
      liveActive = true;
      liveInputDraft = '';
      liveOutputDraft = '';

      if (!captureMic) {
        flash('Live started without the microphone.');
        return true;
      }
      try {
        const microphone = await startMicCapture(
          settings.voice.echoSuppression,
          (base64, rate) => {
            invokeCmd('live_send_audio', { data: base64, sampleRate: rate }).catch(() => {});
          },
          (rms) => {
            micLevel = rms;
          },
          () => micMuted || attempt !== liveAttempt, settings.voice.inputDevice,
          () => { if (attempt === liveAttempt) void stopLive(); }
        );
        if (!liveActive || attempt !== liveAttempt) { microphone.stop(); return false; }
        micCtrl = microphone;
        micConnected = true;
      } catch (micErr) {
        if (attempt !== liveAttempt) return false;
        flash(`Connected to ${info.model}, but microphone failed: ${String(micErr)}. Check Windows microphone permissions.`);
      }

      if (micCtrl) flash(
        info.setupMode === 'full'
          ? `Live connected: ${info.model} (${info.apiVersion})`
          : `Live connected: ${info.model} (${info.apiVersion}, minimal setup)`
      );
      await hydrate().catch(e => flash(String(e)));
      return attempt === liveAttempt && liveActive;
    } catch (e) {
      if (attempt !== liveAttempt) return false;
      liveActive = false;
      flash(String(e));
      return false;
    } finally {
      if (attempt === liveAttempt) liveConnecting = false;
    }
  }

  async function stopLive() {
    ++liveAttempt;
    liveConnecting = false;
    flushLiveDrafts();
    micCtrl?.stop();
    micCtrl = null;
    micConnected = false;
    micLevel = 0;
    screenPreviewUrl = '';
    sharingActive = false;
    pcmPlayer.interrupt();
    liveActive = false;
    if (isTauri()) {
      await invokeCmd('live_stop').catch(() => {});
    }
  }

  async function toggleMute() {
    const next = !micMuted;
    micMuted = next;
    if (isTauri()) {
      await invokeCmd('set_audio_muted', { muted: next }).catch(() => {});
    }
  }

  async function toggleScreenShare(once = false) {
    if (dictating || liveConnecting) return;
    visionRequest = '';
    if (once) {
      if (!isTauri()) {
        flash('Screen capture runs inside the Windows desktop app.');
        return;
      }
      try {
        if (!liveActive && !(await startLive())) return;
        await invokeCmd('live_send_text', { text: 'Please inspect my current full screen right now using inspect_screen.' });
        flash('Requested fresh full-screen capture.');
      } catch (e) {
        flash(String(e));
      }
      return;
    }
    await toggleNativeScreenShare();
  }

  function handleLiveEvent(ev: LiveEventPayload) {
    if (viewMode !== 'main') return;
    switch (ev.kind) {
      case 'ready':
        liveActive = true;
        break;
      case 'audio':
        if (settings.voice.enabled) {
          pcmPlayer.enqueue(ev.data, ev.sampleRate);
        }
        break;
      case 'input_transcript':
        liveInputDraft = liveInputDraft ? `${liveInputDraft}${ev.text}` : ev.text;
        break;
      case 'output_transcript':
      case 'model_text':
        liveOutputDraft = liveOutputDraft ? `${liveOutputDraft}${ev.text}` : ev.text;
        break;
      case 'interrupted':
        pcmPlayer.interrupt();
        flushLiveDrafts();
        break;
      case 'turn_complete':
        flushLiveDrafts();
        break;
      case 'tool_call':
        if (privateMode) {
          pushLiveChatMessage('system', `Tool ${ev.name}: ${ev.summary}`);
        }
        hydrate().catch(() => {});
        break;
      case 'go_away':
        flash(ev.message);
        break;
      case 'error':
        flash(ev.message);
        break;
      case 'closed':
        ++liveAttempt;
        liveConnecting = false;
        flushLiveDrafts();
        micCtrl?.stop();
        micCtrl = null;
        micConnected = false;
        micLevel = 0;
        screenPreviewUrl = '';
        sharingActive = false;
        pcmPlayer.interrupt();
        liveActive = false;
        if (ev.reason && ev.reason !== 'Stopped by user.') {
          flash(ev.reason);
        }
        break;
    }
  }

  onMount(() => {
    let cleanups: (() => void)[] = [];
    const onLocalKeydown = (e: KeyboardEvent) => {
      if (viewMode !== 'main') return;
      const keys = [e.ctrlKey && 'ctrl', e.altKey && 'alt', e.shiftKey && 'shift',e.metaKey && 'super', e.code.replace(/^Key/,'').toLowerCase()].filter(Boolean).sort().join('+');
      const combo = settings.shortcuts.voiceToggle.toLowerCase().split('+').map(k => k.trim()).sort().join('+');
      if (!e.repeat && !shortcutsStatus.voice_toggle?.startsWith('Registered') && keys === combo) {
        e.preventDefault();
        if (liveActive || liveConnecting) stopLive();
        else startLive();
      }
    };
    window.addEventListener('keydown', onLocalKeydown);

    (async () => {
      await detectTauriWindowLabel();
      await hydrate().catch(reportWidgetError);

      cleanups.push(
        await listenEvent<ThemePalette>('sage:theme', (p) => {
          palette = p;
          applyPaletteToDom(p, settings.appearance.reducedMotion);
        })
      );
      cleanups.push(
        await listenEvent<FocusSnapshot>('sage:focus-tick', (f) => {
          focus = f;
        })
      );
      cleanups.push(
        await listenEvent<void>('sage:widgets-changed', refreshWidgets)
      );
      cleanups.push(
        await listenEvent<string>('sage:navigate', (t) => {
          if (viewMode === 'main') tab = t as Tab;
        })
      );
      cleanups.push(
        await listenEvent<void>('sage:state-changed', () => {
          hydrate().catch(() => {});
        })
      );
      cleanups.push(
        await listenEvent<{ message: string }[]>('sage:timer-events', (evs) => {
          if (viewMode === 'main' && evs.length > 0) {
            flash(evs.map((e) => e.message).join(' · '));
          }
        })
      );
      if (viewMode === 'system_toast') {
        cleanups.push(await listenEvent<SystemToastItem[]>('sage:toasts', (list) => { systemToasts = list; }));
        cleanups.push(await listenEvent<string>('sage:toast-sound', (kind) => chime(kind)));
      }
      if (viewMode === 'overlay') {
        cleanups.push(await listenEvent<Annotation[]>('sage:annotations', (list) => { annotations = list; }));
      }
      if (viewMode === 'compact') {
        cleanups.push(await listenEvent<FloatingBarSettings>('sage:bar-style', (cfg) => {
          settings = { ...settings, floatingBar: cfg };
        }));
      }
      if (viewMode === 'main' || viewMode === 'compact') {
        cleanups.push(await listenEvent<DictationStatus>('sage:dictation', updateDictation));
        if (isTauri()) await updateDictation(await invokeCmd<DictationStatus>('dictation_status'));
      }
      if (viewMode === 'main') {
        cleanups.push(await listenEvent<string>('sage:notice', flash));
        cleanups.push(await listenEvent<HermesRunRecord>('sage:hermes', updateHermes));
        cleanups.push(await listenEvent<string>('sage:chime', value => chime(value)));
        cleanups.push(await listenEvent<boolean>('sage:ptt', held => {
          if (held && micCtrl) pcmPlayer.interrupt();
        }));
        cleanups.push(await listenEvent<string>('sage:screen-frame', (url) => { if (liveActive) screenPreviewUrl = url; }));
        cleanups.push(await listenEvent<string>('sage:audit-changed', (sid) => { if (!sid || sid === sessionId) refreshSessionAudit().catch(() => {}); }));
        cleanups.push(await listenEvent<void>('sage:dictations-changed', () => { refreshDictations().catch(() => {}); }));
        cleanups.push(await listenEvent<string>('sage:vision', action => {
          tab = 'chat';
          if (action === 'stop') {
            invokeCmd('stop_sharing').catch(() => {});
            sharingActive = false;
            screenPreviewUrl = '';
          } else {
            toggleScreenShare(action === 'once');
          }
        }));
        cleanups.push(await listenEvent<LiveEventPayload>('sage:live-event', handleLiveEvent));
        cleanups.push(
          await listenEvent<string>('sage:toggle-live', (action) => {
            if (action === 'start') {
              startLive();
            } else if (action === 'stop') {
              stopLive();
            } else {
              if (liveActive || liveConnecting) stopLive();
              else startLive();
            }
          })
        );
      }
    })();

    return () => {
      window.removeEventListener('keydown', onLocalKeydown);
      cleanups.forEach((fn) => fn());
      micCtrl?.stop();
      dictMic?.stop();
      pcmPlayer.dispose();
    };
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
    const sentSession = sessionId;
    const sentPrivate = privateMode;
    sending = true;
    try {
      const res = await invokeCmd<{
        navigateTo: string | null;
      }>('send_chat_message', {
        payload: { sessionId, text, workspace: settings.activeWorkspace, privateMode, excludedMemoryIds }
      });
      if (sentSession !== sessionId || sentPrivate !== privateMode) return;
      // The state-changed event may have loaded these IDs before the command returned.
      if (res.navigateTo) tab = res.navigateTo as Tab;
      await hydrate();
    } catch (e) {
      flash(String(e));
    } finally {
      sending = false;
    }
  }

  async function decideApproval(apr: ApprovalRequest, decision: 'allow_once' | 'skip' | 'deny', edited?: string) {
    try {
      const msg = await invokeCmd<string>('decide_approval', { approvalId: apr.id, decision, editedText: edited ?? null });
      flash(msg);
    } catch (e) {
      flash(String(e));
    } finally {
      await hydrate().catch(e => flash(String(e)));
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
      await hydrate();
      flash(String(e));
    }
  }

  async function closeSelf() {
    if (!isTauri()) return;
    await invokeCmd('close_window', { label: currentWindowLabel }).catch(() => {});
  }

  let activeTimersCount = $derived(
    focus.timers.filter((t) => t.state === 'running').length + (focus.eyeCare.enabled && !focus.eyeCare.paused ? 1 : 0)
  );
  let activeWidget = $derived(widgets.find((w) => w.id === targetIdParam) ?? null);
</script>

{#if viewMode === 'compact'}
  <CompactBar
    {barMode}
    barConfig={settings.floatingBar}
    shortcuts={settings.shortcuts}
    voice={settings.voice}
    toolMode={settings.toolExecutionMode}
    {dictation}
    {dictating}
    {runtime}
    {focus}
    muted={micMuted}
    onDictate={toggleDictation}
    onTranslate={toggleTranslate}
    onCancelDictation={() => invokeCmd('cancel_dictation').catch(() => {})}
    onCopyText={(text) => invokeCmd('copy_text_clipboard', { text }).catch(() => {})}
    onToggleAutoInsert={() => saveSettings({ ...settings, voice: { ...settings.voice, autoInsert: !settings.voice.autoInsert } })}
    onCycleTranslateLang={(lang) => saveSettings({ ...settings, voice: { ...settings.voice, translateTo: lang } })}
    onToggleLive={() => invokeCmd('trigger_voice_toggle').catch(() => {})}
    onToggleMute={toggleMute}
    onToggleScreenShare={toggleNativeScreenShare}
    onToggleToolMode={toggleToolMode}
    onTogglePills={() => invokeCmd('set_timer_pills_hidden', { hidden: !focus.pillsHidden }).catch(() => {})}
  />
{:else if viewMode === 'overlay'}
  <OverlayView {annotations} />
{:else if viewMode === 'system_toast'}
  <SystemToast
    toasts={systemToasts}
    onDismiss={(id) => invokeCmd('dismiss_system_toast', { id }).catch(() => {})}
  />
{:else if viewMode === 'timer_pill'}
  <TimerPill
    timerId={targetIdParam ?? ''}
    {focus}
    onManageTimer={(id, action) => invokeCmd('manage_timer', { id, action }).catch(() => {})}
    onDismissTimer={(id) => invokeCmd('dismiss_timer', { id }).catch(() => {})}
    onEyeAction={action => invokeCmd("control_eye_care", {action}).catch(e => flash(String(e)))}
          onResetEyeCare={() => invokeCmd('reset_eye_care').catch(() => {})}
    onHideEyeCarePill={() => invokeCmd('set_eye_care_pill_hidden', { hidden: true }).catch(() => {})}
    onDisableEyeCare={() => invokeCmd('set_strict_eye_care', { enabled: false }).catch(() => {})}
  />
{:else if viewMode === 'widget'}
  <FloatingWidget
    widget={activeWidget}
    {focus}
    themeVersion={palette.version}
    error={widgetError}
    onToggleTask={(widgetId, blockId, itemIndex, expectedRevision) =>
      editWidget('toggle_widget_task', { widgetId, blockId, itemIndex, expectedRevision })}
    onSaveText={(widgetId, blockId, newValue, expectedRevision) =>
      editWidget('update_widget_text', { widgetId, blockId, newValue, expectedRevision })}
    onToggleLock={(w) => saveWidget({ ...w, window: { ...w.window, locked: !w.window.locked } })}
    onClose={closeSelf}
  />
{:else if viewMode === 'blackout'}
  <div style="position:fixed; inset:0; background:#000000; cursor:none;"></div>
{:else}
  <div class="shell">
    <aside class="nav" aria-label="Sage navigation">
      <div class="brand">
        <span class={['brand-dot', { 'live': liveActive }]}></span>
        <div>
          <div class="brand-title">SAGE</div>
          <div class="subtle nav-label" style="font-size:10.5px;">v{runtime.version} · {settings.providers.localOnly ? 'Offline' : liveActive ? 'Live' : 'Default'}</div>
        </div>
      </div>

      <button class="btn btn-sm btn-pill" style="width:100%;" onclick={newSession}>
        <Icon name="plus" size={14} /> <span class="nav-label">New conversation</span>
      </button>

      <nav class="nav-links">
        <button class={['nav-item', { 'active': tab === 'chat' }]} onclick={() => (tab = 'chat')}><Icon name="chat" /> <span class="nav-label">Conversations</span></button>
        <button class={['nav-item', { 'active': tab === 'tasks' }]} onclick={() => (tab = 'tasks')}><Icon name="tasks" /> <span class="nav-label">Tasks</span> {#if approvals.length > 0}<span class="pill">{approvals.length}</span>{/if}</button>
        <button class={['nav-item', { 'active': tab === 'timers' }]} onclick={() => (tab = 'timers')}><Icon name="timer" /> <span class="nav-label">Timers</span> {#if activeTimersCount > 0}<span class="pill">{activeTimersCount}</span>{/if}</button>
        <button class={['nav-item', { 'active': tab === 'widgets' }]} onclick={() => (tab = 'widgets')}><Icon name="widget" /> <span class="nav-label">Widgets</span></button>
        <button class={['nav-item', { 'active': tab === 'memory' }]} onclick={() => (tab = 'memory')}><Icon name="memory" /> <span class="nav-label">Memory</span></button>
        <button class={['nav-item', { 'active': tab === 'connections' }]} onclick={() => (tab = 'connections')}><Icon name="plug" /> <span class="nav-label">Connections</span></button>
        <button class={['nav-item', { 'active': tab === 'settings' }]} onclick={() => (tab = 'settings')}><Icon name="settings" /> <span class="nav-label">Settings</span></button>
      </nav>

      <div class="nav-foot">
        <button
          class={['btn btn-sm btn-pill', { 'btn-primary': !liveActive, 'btn-danger': liveActive }]}
          style="width:100%;"
          onclick={() => (liveActive || liveConnecting ? stopLive() : startLive())}
          disabled={settings.providers.localOnly || dictating}
          title={settings.shortcuts.voiceToggle}
        >
          <Icon name={liveActive ? 'stop' : 'mic'} size={13} />
          <span class="nav-label">{dictating ? "Dictation active" : liveConnecting ? 'Cancel' : liveActive ? 'End Live' : 'Voice · ' + settings.shortcuts.voiceToggle}</span>
        </button>
        <div class="row" style="gap:4px;">
          <button
            class={['btn btn-sm btn-pill', { 'btn-danger': dictating && dictation.mode !== 'translate' }]}
            style="flex:1;padding:5px 7px;"
            title={`Start / finish dictation (${settings.shortcuts.dictation})`}
            disabled={liveActive || (dictating && dictation.mode === 'translate')}
            onclick={toggleDictation}
          >
            <span class="nav-label">{dictating && dictation.mode !== 'translate' ? 'Finish' : 'Dictate'}</span>
          </button>
          <button
            class={['btn btn-sm btn-pill', { 'btn-danger': dictating && dictation.mode === 'translate' }]}
            style="flex:1;padding:5px 7px;"
            title={`Start / finish translation (${settings.shortcuts.translateDictation})`}
            disabled={liveActive || (dictating && dictation.mode !== 'translate')}
            onclick={toggleTranslate}
          >
            <span class="nav-label">{dictating && dictation.mode === 'translate' ? 'Finish' : 'Translate'}</span>
          </button>
        </div>
      </div>
    </aside>

    <main class={["main", {chat:tab === "chat"}]}>
      {#if previewBanner}
        <div class="card preview-banner">
          Preview mode. Open the Windows app to use voice, shortcuts and desktop controls.
        </div>
      {/if}
      {#if toast}
        <div class="toast" role="status">{toast}</div>
      {/if}

      {#if tab === 'chat'}
        {#if visionRequest}
          <div class="card row-wrap">
            <strong>{visionRequest === 'once' ? 'Share one image' : 'Start live vision'}</strong>
            <span class="subtle">Choose what Gemini can see. This starts Live if needed.</span>
            <button class="btn btn-primary" onclick={() => toggleScreenShare(visionRequest === 'once')}>Choose screen</button>
            <button class="btn" onclick={() => visionRequest = ''}>Cancel</button>
          </div>
        {/if}
        {#key sessionId + String(privateMode)}
        <ChatView
          {micConnected}
          shortcuts={settings.shortcuts}
          toolMode={settings.toolExecutionMode}
          {dictation}
          {dictating}
          {dictations}
          {dictationStats}
          {sessions}
          activeSessionId={sessionId}
          {sessionAudit}
          onSelectSession={selectSession}
          onNewSession={newSession}
          onDeleteSession={deleteSession}
          onRefreshSessionAudit={refreshSessionAudit}
          onToggleToolMode={toggleToolMode}
          memoryLimit={settings.memoryLimit}
          onDictate={toggleDictation}
          onTranslate={toggleTranslate}
          onCancelDictation={() => invokeCmd('cancel_dictation')}
          onSearchDictations={refreshDictations}
          onDeleteDictation={async (id) => { await invokeCmd('delete_dictation', { id }); await refreshDictations(); }}
          onClearDictations={async () => { await invokeCmd('clear_dictations'); await refreshDictations(); flash('Dictation history cleared.'); }}
          onExportDictations={async () => {
            try {
              const res = await invokeCmd<{ path: string; count: number }>('export_dictations');
              flash(`Exported ${res.count} dictations to ${res.path}`);
            } catch (e) { flash(String(e)); }
          }}
          onInspect={() => toggleScreenShare(true)}
          {messages}
          workspace={settings.activeWorkspace}
          {privateMode}
          controlMode={runtime.controlMode}
          liveModel={settings.providers.geminiLiveModel}
          {liveActive}
          {liveConnecting}
          {micMuted}
          {micLevel}
          {sharingActive}
          {screenPreviewUrl}
          {liveInputDraft}
          {liveOutputDraft}
          localOnly={settings.providers.localOnly}
          {memories}
          {excludedMemoryIds}
          {approvals}
          tools={toolDescriptors}
          {sending}
          onSend={sendChat}
          onClear={async () => {
            if (liveActive || liveConnecting) await stopLive();
            if (isTauri()) await invokeCmd('clear_session', { sessionId, privateMode });
            messages = []; sessionAudit = []; approvals = []; liveInputDraft = liveOutputDraft = '';
            await hydrate();
          }}
          onTogglePrivate={async () => {
            if (liveActive || liveConnecting) await stopLive();
            privateMode = !privateMode;
            dictQuery = ''; approvals = []; messages = []; sessionAudit = []; liveInputDraft = liveOutputDraft = '';
            await hydrate();
          }}
          onToggleMemory={async (id) => { if (liveActive || liveConnecting) await stopLive(); excludedMemoryIds = excludedMemoryIds.includes(id) ? excludedMemoryIds.filter((x) => x !== id) : [...excludedMemoryIds, id]; }}
          onDecideApproval={decideApproval}
          onSetControlMode={async (mode: ControlMode) => { if (isTauri()) runtime = await invokeCmd<RuntimeSnapshot>('set_control_mode', { mode }); else runtime = { ...runtime, controlMode: mode }; }}
          onToggleLive={() => (liveActive || liveConnecting ? stopLive() : startLive())}
          onToggleMute={toggleMute}
          onToggleScreenShare={() => toggleScreenShare()}
        />
        {/key}
      {:else if tab === 'tasks'}
        <TasksView
          {tasks}
          {hermesRuns}
          {approvals}
          emergencyStopped={runtime.emergencyStopped}
          onEmergencyStop={async () => { const m = await invokeCmd<string>('emergency_stop'); await stopLive(); flash(m); hydrate(); }}
          onResumeStop={async () => { await invokeCmd('resume_from_stop'); hydrate(); }}
          onDecideApproval={decideApproval}
          onManageHermes={manageHermes}
        />
      {:else if tab === 'timers'}
        <TimersView
          {focus}
          onStartTimer={async (label, secs, isReminder) => { await invokeCmd('start_timer', { requestId: null, label, durationSecs: secs, isReminder }); hydrate(); }}
          onStartStopwatch={async () => { await invokeCmd('start_stopwatch', { label: 'Stopwatch' }); hydrate(); }}
          onStartPomodoro={async (fm, bm) => { await invokeCmd('start_pomodoro', { focusMins: fm, breakMins: bm, cycles: 4 }); hydrate(); }}
          onManageTimer={async (id, action) => { await invokeCmd('manage_timer', { id, action }); hydrate(); }}
          onDismissTimer={async (id) => { await invokeCmd('dismiss_timer', { id }); hydrate(); }}
          onPauseAll={async () => { await invokeCmd('pause_all_timers'); hydrate(); }}
          onResumeAll={async () => { await invokeCmd('resume_all_timers'); hydrate(); }}
          onToggleAllPills={async (hidden) => { focus = await invokeCmd<FocusSnapshot>('set_timer_pills_hidden', { hidden }); flash(hidden ? 'Timer pills hidden from screen.' : 'Floating timer pills shown.'); }}
          onStopAll={async () => { const n = await invokeCmd<number>('stop_all_timers'); flash(`Stopped ${n} timer(s). Strict eye breaks excluded.`); hydrate(); }}
          onSetStrictEyeCare={async (enabled) => {
            focus = await invokeCmd<FocusSnapshot>('set_strict_eye_care', { enabled });
            settings = { ...settings, focus: { ...settings.focus, strictEyeCareEnabled: enabled } };
            flash(enabled ? '20-20-20 Eye Care started with floating pill.' : 'Future eye breaks disabled.');
          }}
          onEyeAction={action => invokeCmd("control_eye_care", {action}).catch(e => flash(String(e)))}
          onResetEyeCare={async () => { focus = await invokeCmd<FocusSnapshot>('reset_eye_care'); flash('20-20-20 countdown restarted.'); }}
          onToggleEyeCarePill={async (hidden) => { focus = await invokeCmd<FocusSnapshot>('set_eye_care_pill_hidden', { hidden }); }}
          onOpenSettings={() => (tab = 'settings')}
        />
      {:else if tab === 'widgets'}
        <WidgetsView
          {widgets}
          {focus}
          themeVersion={palette.version}
          {layouts}
          onSaveWidget={saveWidget}
          onUpdateTask={(widgetId, blockId, itemIndex, newText, expectedRevision) =>
            editWidget('update_widget_task', { widgetId, blockId, itemIndex, newText, expectedRevision })}
          onToggleTask={(widgetId, blockId, itemIndex, expectedRevision) =>
            editWidget('toggle_widget_task', { widgetId, blockId, itemIndex, expectedRevision })}
          onUpdateText={(widgetId, blockId, newValue, expectedRevision) =>
            editWidget('update_widget_text', { widgetId, blockId, newValue, expectedRevision })}
          onUndo={(id) => restoreEdit(id, 'undo_widget')}
          onRedo={(id) => restoreEdit(id, 'redo_widget')}
          onDelete={async (id) => { await widgetAction(() => invokeCmd('delete_widget', { id })); }}
          onDetach={async (widget) => {
            await widgetAction(async () => {
              await invokeCmd('open_widget_window', { widget });
              flash(`Floating ${widget.title}.`);
            });
          }}
          onUnlockAll={async () => {
            const n = await widgetAction(() => invokeCmd<number>('unlock_all_panels'));
            if (n !== undefined) flash(`Unlocked ${n} panel(s).`);
          }}
          onRenderPreview={(html, css) => invokeCmd<string>('render_widget_srcdoc', { html, css })}
          onSaveLayout={async (name) => {
            const layout = await widgetAction(() => invokeCmd<BootstrapPayload['layouts'][number]>('save_layout', { name }));
            if (layout) {
              layouts = [layout, ...layouts.filter(l => l.name !== layout.name)];
              flash(`Saved layout "${layout.name}".`);
            }
          }}
          onRestoreLayout={async (name) => {
            const n = await widgetAction(() => invokeCmd<number>('restore_layout', { name }));
            if (n !== undefined) flash(n ? `Restored ${n} panel(s).` : 'No saved panels remain in this layout.');
          }}
        />
      {:else if tab === 'memory'}
        <MemoryView
          workspace={settings.activeWorkspace}
          {memories}
          instructions={settings.assistantInstructions}
          onChangeWorkspace={async (ws) => { if (liveActive || liveConnecting) await stopLive(); settings = { ...settings, activeWorkspace: ws }; await saveSettings(settings); memories = await invokeCmd<MemoryEntry[]>('list_memories', { workspace: ws, query: null }); }}
          onSaveMemory={async (category, content, pinned) => { await invokeCmd('save_memory', { workspace: settings.activeWorkspace, category, content, pinned, privateMode }); memories = await invokeCmd<MemoryEntry[]>('list_memories', { workspace: settings.activeWorkspace, query: null }); }}
          onPin={async (id,pinned) => {await invokeCmd('pin_memory',{workspace:settings.activeWorkspace,id,pinned}); await hydrate();}}
          limit={settings.memoryLimit}
          onLimit={memoryLimit => saveSettings({...settings,memoryLimit})}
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
          onTestGeminiLive={async () => {
            try {
              const r = await invokeCmd<{ message: string }>('test_provider', { provider: 'gemini_live' });
              return r.message;
            } catch (e) {
              return String(e);
            }
          }}
          onListPresetModels={() => isTauri() ? invokeCmd<LiveModelInfo[]>('list_preset_live_models') : Promise.resolve([
            { id: 'gemini-4-live', displayName: 'Gemini 4 Live', description: 'Latest Live audio/video model', source: 'preset', bidiConfirmed: false },
            { id: 'gemini-3.8-live', displayName: 'Gemini 3.8 Live', description: 'Low-latency Live voice/video model', source: 'preset', bidiConfirmed: false },
            { id: 'gemini-live-1', displayName: 'Gemini Live 1', description: 'GA conversational voice model', source: 'preset', bidiConfirmed: false }
          ])}
          onRefreshLiveModels={() => invokeCmd<LiveModelInfo[]>('list_gemini_live_models')}
          onCuaSelfTest={async () => {
            cuaStatus = await invokeCmd('cua_self_test');
            flash(cuaStatus.lastSelfTestMessage || 'CUA self-test finished.');
          }}
          onCuaListWindows={() => isTauri() ? invokeCmd<WindowInfo[]>('cua_list_windows') : Promise.resolve([])}
          onCuaFocusWindow={(query, hwnd) => invokeCmd<CuaExecutionResult>('cua_focus_window', { query, hwnd: hwnd ?? null })}
          onCuaExecute={(action, target) => invokeCmd<CuaExecutionResult>('cua_execute', { action, target })}
          onCuaClearGrant={async () => { runtime = await invokeCmd<RuntimeSnapshot>('cua_clear_grant'); cuaStatus = await invokeCmd('cua_self_test'); flash('Cleared app lock; back in Default unified mode.'); }}
          onPreviewGuide={async (kind) => {
            if (!isTauri()) { flash('Visual guide overlay runs in the Windows desktop app.'); return; }
            await invokeCmd('preview_guide_demo', { kind });
            flash(`Showing click-through ${kind} guide for 6 seconds.`);
          }}
          onClearGuide={async () => {
            if (!isTauri()) return;
            await invokeCmd('clear_guide_overlay');
            flash('Guide overlay cleared.');
          }}
          onSaveMcp={async (srv) => {
            try {
              mcpServers = await invokeCmd('save_mcp_server', { server: srv });
              await hydrate();
              flash('MCP server saved.');
            } catch(e) {flash(String(e));}
          }}
          onDeleteMcp={async (id) => { mcpServers = await invokeCmd('delete_mcp_server', { id }); await hydrate(); }}
          onProbeMcp={async (srv) => { const r = await invokeCmd<{ connected: boolean; tools: McpToolInfo[]; lastError: string | null }>('probe_mcp', { server: srv }); await hydrate(); return r.connected ? `Connected (${r.tools.length} tools)` : `Failed: ${r.lastError}`; }}
          onRunBuiltinTool={async (name, args) => { const res = await invokeCmd<unknown>('call_builtin_mcp_tool', { name, args }); return JSON.stringify(res, null, 2); }}
          onHermesCaps={async () => { try { const c = await invokeCmd<{ missingNotes: string[] }>('hermes_capabilities'); return c.missingNotes.length ? `Connected with notes: ${c.missingNotes.join(' ')}` : 'Connected (all capabilities supported).'; } catch (e) { return String(e); } }}
          onDelegateHermes={async (instruction) => { try { await invokeCmd('delegate_to_hermes', { instruction }); tab = 'tasks'; } catch(e) {flash(String(e));} }}
        />
      {:else if tab === 'settings'}
        <SettingsView
          {settings}
          {focus}
          {palette}
          {shortcutsStatus}
          {audioAssets}
          {settingsCatalog}
          {coverage}
          {toolDescriptors}
          {dictationStats}
          onPreviewAccent={previewAccent}
          onSaveSettings={saveSettings}
          onSetToolMode={setToolMode}
          onStartEyeBreakNow={async (next) => {
            if (!isTauri()) { flash('Break preview runs in the Windows desktop app.'); return; }
            try {
              const enabledNext = { ...next, focus: { ...next.focus, strictEyeCareEnabled: true } };
              await saveSettings(enabledNext);
              await invokeCmd('control_eye_care', { action: 'skip' });
              flash(`Starting ${enabledNext.focus.eyeCareBreakSecs}s eye break…`);
            } catch (e) {
              flash(String(e));
            }
          }}
          onTestSystemAlert={async () => {
            if (!isTauri()) { flash('Test alert runs in the Windows desktop app.'); return; }
            await invokeCmd('test_system_alert').catch((e) => flash(String(e)));
          }}
          onSetAutostart={async (enabled) => { await invokeCmd('set_autostart', { enabled }); settings = { ...settings, launchAtSignIn: enabled }; }}
          onOpenWinSetting={async (uri) => { await invokeCmd('open_windows_setting', { uri }); }}
          onExportProfile={async () => { const p = await invokeCmd<unknown>('export_profile'); return `Export ready (${JSON.stringify(p).length} bytes, credentials excluded).`; }}
          onRequestPower={async (action) => {
            try {
              const ch = await invokeCmd<{ message: string; token:string }>('request_power_action', { action });
              return await invokeCmd<string>('confirm_power_action', { token: ch.token });
            } catch (e) { return String(e); }
          }}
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
    padding: 10px;
    gap: 10px;
  }

  .nav {
    width: 224px;
    flex-shrink: 0;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 20px;
    padding: 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    box-shadow: var(--shadow);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 6px 4px;
  }

  .brand-dot {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    flex-shrink: 0;
    background: linear-gradient(135deg, var(--sage-accent), var(--sage-accent-hover));
    box-shadow: 0 0 14px var(--sage-accent-focus);
  }

  .brand-dot.live {
    animation: brandPulse 1.4s ease-in-out infinite;
  }

  .brand-title {
    font-family: "Segoe UI Variable Display", "Segoe UI Variable", sans-serif;
    font-weight: 700;
    letter-spacing: 0.16em;
    font-size: 14px;
    line-height: 1.1;
  }

  .nav-links {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-radius: 12px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted);
    text-align: left;
    transition: background 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .nav-item:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .nav-item.active {
    background: var(--sage-accent-soft);
    border-color: var(--sage-accent-border);
    color: var(--sage-accent);
    font-weight: 620;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.12), 0 4px 14px rgba(var(--sage-accent-rgb), 0.12);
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
    gap: 7px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  .main.chat {display:flex;flex-direction:column;}
  .main {
    min-width:0;
    flex: 1;
    overflow-y: auto;
    padding: 8px 12px 14px;
    position: relative;
  }

  .preview-banner {
    margin-bottom: 12px;
    border-color: var(--sage-accent-border);
    padding: 9px 14px;
    font-size: 12.2px;
  }

  .toast {
    position: fixed;
    bottom: 20px;
    right: 22px;
    z-index: 60;
    background: var(--bg-panel-strong);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--sage-accent-border);
    border-radius: 14px;
    padding: 10px 16px;
    box-shadow: var(--shadow), var(--shadow-glow);
    max-width: 440px;
    font-size: 12.8px;
  }

  @keyframes brandPulse {
    0%, 100% { transform: scale(1); }
    50% { transform: scale(1.25); }
  }

  @media (max-width: 760px) {
    .shell { padding: 6px; gap: 6px; }
    .nav { width: 64px; align-items: center; padding: 12px 6px; border-radius: 16px; }
    .nav-label, .brand-title { display: none; }
    .nav-item { justify-content: center; padding: 9px; }
  }
</style>
