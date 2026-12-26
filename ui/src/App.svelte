<script lang="ts">
  import { onMount } from 'svelte';
  import { applyPaletteToDom, invokeCmd, isTauri, listenEvent } from './lib/api';
  import {
    PcmPlayer,
    startMicCapture,
    startScreenShare,
    type MicCaptureController,
    type ScreenShareController
  } from './lib/liveClient';
  import type {
    AppSettings,
    ApprovalRequest,
    BootstrapPayload,
    ChatMessage,
    ControlMode,
    CuaExecutionResult,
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
    TaskRun,
    ThemeMode,
    ThemePalette,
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

  type Tab = 'chat' | 'tasks' | 'timers' | 'widgets' | 'memory' | 'connections' | 'settings';
  type ViewMode = 'main' | 'compact' | 'widget' | 'timer_pill' | 'blackout';

  function detectInitialView(): { mode: ViewMode; targetId: string | null } {
    if (typeof window === 'undefined') {
      return { mode: 'main', targetId: null };
    }
    if (window.__SAGE_VIEW__) {
      const id = window.__SAGE_VIEW__ === 'timer_pill' ? window.__SAGE_TIMER_ID__ ?? null : window.__SAGE_WIDGET_ID__ ?? null;
      return { mode: window.__SAGE_VIEW__, targetId: id };
    }
    const searchParams = new URLSearchParams(window.location.search);
    const viewQ = searchParams.get('view');
    if (viewQ === 'compact' || viewQ === 'widget' || viewQ === 'timer_pill' || viewQ === 'blackout') {
      return { mode: viewQ, targetId: searchParams.get('id') };
    }
    return { mode: 'main', targetId: null };
  }

  const initial = detectInitialView();
  let viewMode: ViewMode = $state(initial.mode);
  let targetIdParam: string | null = $state(initial.targetId);
  let currentWindowLabel = $state(
    initial.mode === 'compact'
      ? 'compact'
      : initial.mode === 'widget' && initial.targetId
        ? `widget-${initial.targetId}`
        : initial.mode === 'timer_pill' && initial.targetId
          ? `timer-${initial.targetId}`
          : 'main'
  );

  if (initial.mode === 'compact' || initial.mode === 'widget' || initial.mode === 'timer_pill') {
    document.documentElement.classList.add('transparent-window');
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
  let micCtrl: MicCaptureController | null = null;
  let screenCtrl: ScreenShareController | null = null;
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
    shortcuts: { summon: 'Ctrl+Alt+Space', voiceToggle: 'Alt+J', pushToTalk: 'Ctrl+Alt+V', screenPicker: 'Ctrl+Alt+G', emergencyStop: 'Ctrl+Alt+End', legacyAltJ: false },
    voice: { enabled: true, wakeWordEnabled: false, wakeSensitivity: 0.55, noiseCalibration: 0.4, echoSuppression: true, language: 'en-US', voiceName: 'Puck', speechSpeed: 1, chimeEnabled: true, inputDevice: null, muted: false, recognitionMode: 'local' },
    providers: { activeRoute: 'gemini_live', localOnly: false, geminiLiveModel: 'gemini-4-live', geminiLiveApiVersion: 'auto', hermesBaseUrl: '', hermesProfile: 'default', hermesModel: null },
    focus: { strictEyeCareEnabled: false, eyeCareIntervalSecs: 1200, eyeCareBreakSecs: 20, eyeCareWarningSecs: 15, pomodoroFocusMins: 25, pomodoroBreakMins: 5, timerPillsHidden: false, healthAlertsEnabled: true, batteryLowPct: 20, batteryFullPct: 95, highRamPct: 90, highCpuPct: 92, quietHoursEnabled: false, quietHoursStart: '22:00', quietHoursEnd: '07:00', timerChimeEnabled: true, spokenAlertsEnabled: false },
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
    version: '0.1.2',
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
    eyeCare: { enabled: false, phase: 'disabled', intervalSecs: 1200, breakSecs: 20, warningSecs: 15, activeElapsedSecs: 0, blackoutCoveredSecs: 0, coverageVerified: false, lockedOrAsleep: false, pillHidden: false, completedBreaks: 0, interruptedBreaks: 0 },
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
  let shortcutsStatus: Record<string, string> = $state({});
  let audioAssets: BootstrapPayload['audio']['assets'] = $state([]);
  let cuaStatus: BootstrapPayload['cua'] = $state({
    driverKind: 'win32_sendinput',
    connected: true,
    version: '0.1.2',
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
  let floatingSrcdoc = $state('');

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

  async function refreshFloatingSrcdoc() {
    if (viewMode !== 'widget' || !targetIdParam || !isTauri()) return;
    const target = widgets.find((w) => w.id === targetIdParam);
    const htmlBlock = target?.blocks.find((bl) => bl.kind === 'html');
    if (htmlBlock && htmlBlock.kind === 'html') {
      try {
        floatingSrcdoc = await invokeCmd<string>('render_widget_srcdoc', {
          html: htmlBlock.html,
          css: htmlBlock.css
        });
      } catch {
        floatingSrcdoc = '';
      }
    } else {
      floatingSrcdoc = '';
    }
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
    micMuted = b.audio.muted;
    liveActive = b.runtime.liveActive;
    sharingActive = b.runtime.sharingActive;
    applyPaletteToDom(palette, settings.appearance.reducedMotion);

    if (viewMode === 'main') {
      if (!b.runtime.liveActive && micCtrl) {
        micCtrl.stop();
        micCtrl = null;
        pcmPlayer.interrupt();
      }
      if (!b.runtime.sharingActive && screenCtrl) {
        screenCtrl.stop();
        screenCtrl = null;
        screenPreviewUrl = '';
      }
    }

    if (viewMode === 'compact' || viewMode === 'timer_pill') {
      return;
    }
    if (viewMode === 'widget') {
      await refreshFloatingSrcdoc();
      return;
    }

    keyStatuses = b.keyStatuses;
    tasks = b.tasks;
    mcpServers = b.mcpServers;
    hermesRuns = b.hermesRuns;
    shortcutsStatus = b.shortcuts;
    audioAssets = b.audio.assets;
    cuaStatus = b.cua;
    toolDescriptors = b.toolDescriptors;
    approvals = b.pendingApprovals;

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
  }

  async function detectTauriWindowLabel() {
    if (!isTauri()) return;
    try {
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      const win = getCurrentWebviewWindow();
      currentWindowLabel = win.label;
      if (win.label === 'compact') {
        viewMode = 'compact';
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

  async function startLive(): Promise<boolean> {
    if (!isTauri()) {
      flash('Gemini Live runs inside the Windows desktop app.');
      return false;
    }
    if (settings.providers.localOnly) {
      flash('Offline mode is enabled. Turn it off in Connections to start Gemini Live.');
      return false;
    }
    if (liveActive || liveConnecting) return liveActive;

    liveConnecting = true;
    try {
      const info = await invokeCmd<{ model: string; apiVersion: string; setupMode: string }>('live_start', {
        workspace: settings.activeWorkspace,
        privateMode,
        excludedMemoryIds
      });
      liveActive = true;
      liveInputDraft = '';
      liveOutputDraft = '';

      try {
        micCtrl = await startMicCapture(
          settings.voice.echoSuppression,
          (base64, rate) => {
            invokeCmd('live_send_audio', { data: base64, sampleRate: rate }).catch(() => {});
          },
          (rms) => {
            micLevel = rms;
          },
          () => micMuted
        );
      } catch (micErr) {
        flash(`Connected to ${info.model}, but microphone failed: ${String(micErr)}. Check Windows microphone permissions.`);
      }

      flash(
        info.setupMode === 'full'
          ? `Live connected: ${info.model} (${info.apiVersion})`
          : `Live connected: ${info.model} (${info.apiVersion}, minimal setup)`
      );
      await hydrate();
      return true;
    } catch (e) {
      liveActive = false;
      flash(String(e));
      return false;
    } finally {
      liveConnecting = false;
    }
  }

  async function stopLive() {
    flushLiveDrafts();
    micCtrl?.stop();
    micCtrl = null;
    micLevel = 0;
    if (screenCtrl) {
      screenCtrl.stop();
      screenCtrl = null;
    }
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

  async function stopScreenSharingOnly() {
    if (screenCtrl) {
      const ctrl = screenCtrl;
      screenCtrl = null;
      ctrl.stop();
    }
    screenPreviewUrl = '';
    sharingActive = false;
    if (isTauri()) {
      await invokeCmd('stop_sharing').catch(() => {});
    }
  }

  async function toggleScreenShare() {
    if (sharingActive || screenCtrl) {
      await stopScreenSharingOnly();
      flash('Screen sharing stopped.');
      return;
    }
    if (!isTauri()) {
      flash('Screen sharing runs inside the Windows desktop app.');
      return;
    }
    if (settings.providers.localOnly) {
      flash('Offline mode is enabled. Turn it off in Connections to share your screen.');
      return;
    }
    if (!liveActive) {
      const ok = await startLive();
      if (!ok) return;
    }
    try {
      const ctrl = await startScreenShare(
        (base64, previewUrl) => {
          screenPreviewUrl = previewUrl;
          invokeCmd('live_send_video', { data: base64, mimeType: 'image/jpeg' }).catch(() => {});
        },
        () => {
          screenCtrl = null;
          screenPreviewUrl = '';
          sharingActive = false;
          invokeCmd('stop_sharing').catch(() => {});
        },
        1
      );
      screenCtrl = ctrl;
      sharingActive = true;
      await invokeCmd('start_sharing_metadata', {
        source: {
          id: 'display-media',
          kind: 'display',
          title: ctrl.label,
          x: 0,
          y: 0,
          width: ctrl.width,
          height: ctrl.height,
          dpiScale: window.devicePixelRatio || 1
        },
        recipientModel: settings.providers.geminiLiveModel
      }).catch(() => {});
      flash(`Sharing screen with ${settings.providers.geminiLiveModel} (1 FPS JPEG).`);
    } catch (e) {
      sharingActive = false;
      screenPreviewUrl = '';
      flash(`Screen share cancelled or blocked: ${String(e)}`);
    }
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
        pushLiveChatMessage('system', `Tool ${ev.name}: ${ev.summary}`);
        hydrate().catch(() => {});
        break;
      case 'go_away':
        flash(ev.message);
        break;
      case 'error':
        flash(ev.message);
        break;
      case 'closed':
        flushLiveDrafts();
        micCtrl?.stop();
        micCtrl = null;
        micLevel = 0;
        if (screenCtrl) {
          const ctrl = screenCtrl;
          screenCtrl = null;
          ctrl.stop();
        }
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
      const vtStatus = shortcutsStatus['voice_toggle'] ?? '';
      const globalRegistered = vtStatus.startsWith('Registered');
      if (!globalRegistered && e.altKey && !e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'j') {
        e.preventDefault();
        if (liveActive) stopLive();
        else startLive();
      }
    };
    window.addEventListener('keydown', onLocalKeydown);

    (async () => {
      await detectTauriWindowLabel();
      await hydrate().catch((e) => flash(String(e)));

      cleanups.push(
        await listenEvent<ThemePalette>('sage:theme', (p) => {
          palette = p;
          applyPaletteToDom(p, settings.appearance.reducedMotion);
          refreshFloatingSrcdoc();
        })
      );
      cleanups.push(
        await listenEvent<FocusSnapshot>('sage:focus-tick', (f) => {
          focus = f;
        })
      );
      cleanups.push(
        await listenEvent<void>('sage:widgets-changed', async () => {
          if (!isTauri()) return;
          widgets = await invokeCmd<WidgetRecord[]>('list_widgets').catch(() => widgets);
          await refreshFloatingSrcdoc();
        })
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
      if (viewMode === 'main') {
        cleanups.push(await listenEvent<LiveEventPayload>('sage:live-event', handleLiveEvent));
        cleanups.push(
          await listenEvent<string>('sage:toggle-live', (action) => {
            if (action === 'start') {
              startLive();
            } else if (action === 'stop') {
              stopLive();
            } else {
              if (liveActive) stopLive();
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
      screenCtrl?.stop();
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

  async function closeSelf() {
    if (!isTauri()) return;
    await invokeCmd('close_window', { label: currentWindowLabel }).catch(() => {});
  }

  let activeTimersCount = $derived(
    focus.timers.filter((t) => t.state === 'running').length + (focus.eyeCare.enabled ? 1 : 0)
  );
  let activeWidget = $derived(widgets.find((w) => w.id === targetIdParam) ?? null);
</script>

{#if viewMode === 'compact'}
  <CompactBar
    {runtime}
    {focus}
    muted={micMuted}
    onToggleLive={() => invokeCmd('trigger_voice_toggle').catch(() => {})}
    onToggleMute={toggleMute}
    onStopSharing={() => invokeCmd('stop_sharing').catch(() => {})}
    onTogglePills={() => invokeCmd('set_timer_pills_hidden', { hidden: !focus.pillsHidden }).catch(() => {})}
    onOpenMain={() => invokeCmd('show_window', { label: 'main' }).catch(() => {})}
    onClose={closeSelf}
  />
{:else if viewMode === 'timer_pill'}
  <TimerPill
    timerId={targetIdParam ?? ''}
    {focus}
    onManageTimer={(id, action) => invokeCmd('manage_timer', { id, action }).catch(() => {})}
    onDismissTimer={(id) => invokeCmd('dismiss_timer', { id }).catch(() => {})}
    onResetEyeCare={() => invokeCmd('reset_eye_care').catch(() => {})}
    onHideEyeCarePill={() => invokeCmd('set_eye_care_pill_hidden', { hidden: true }).catch(() => {})}
    onDisableEyeCare={() => invokeCmd('set_strict_eye_care', { enabled: false }).catch(() => {})}
  />
{:else if viewMode === 'widget'}
  <FloatingWidget
    widget={activeWidget}
    {focus}
    srcdoc={floatingSrcdoc}
    onToggleTask={async (widgetId, blockId, idx, rev) => {
      await invokeCmd('toggle_widget_task', { widgetId, blockId, itemIndex: idx, expectedRevision: rev }).catch(() => {});
    }}
    onSaveText={async (widgetId, blockId, value, rev) => {
      await invokeCmd('update_widget_text', { widgetId, blockId, newValue: value, expectedRevision: rev }).catch(() => {});
    }}
    onToggleLock={async (w) => {
      await invokeCmd('save_widget', { widget: { ...w, window: { ...w.window, locked: !w.window.locked } } }).catch(() => {});
    }}
    onClose={closeSelf}
  />
{:else if viewMode === 'blackout'}
  <div style="position:fixed; inset:0; background:#000000; cursor:none;"></div>
{:else}
  <div class="shell">
    <aside class="nav" aria-label="Sage navigation">
      <div class="brand">
        <span class="brand-dot" class:live={liveActive}></span>
        <div>
          <div class="brand-title">SAGE</div>
          <div class="subtle nav-label" style="font-size:10.5px;">v{runtime.version} · {settings.providers.localOnly ? 'Offline' : liveActive ? 'Live' : 'Default'}</div>
        </div>
      </div>

      <button class="btn btn-sm btn-pill" style="width:100%;" onclick={() => { sessionId = `sess_${Date.now()}`; messages = []; tab = 'chat'; }}>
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
        <button
          class="btn btn-sm btn-pill"
          class:btn-primary={!liveActive}
          class:btn-danger={liveActive}
          style="width:100%;"
          onclick={() => (liveActive ? stopLive() : startLive())}
          disabled={settings.providers.localOnly || liveConnecting}
          title="Shortcut: Alt+J"
        >
          <Icon name={liveActive ? 'stop' : 'mic'} size={13} />
          <span class="nav-label">{liveActive ? 'End Live' : 'Voice (Alt+J)'}</span>
        </button>
        <button class="btn btn-sm btn-pill" style="width:100%;" onclick={() => invokeCmd('show_window', { label: 'compact' }).catch((e) => flash(String(e)))}>
          <Icon name="sparkles" size={13} /> <span class="nav-label">Compact bar</span>
        </button>
      </div>
    </aside>

    <main class="main">
      {#if previewBanner}
        <div class="card preview-banner">
          UI preview mode. All native Win32 CUA control, SQLite, Credential Manager, Alt+J global shortcut, floating timer pills, tray controls, Gemini Live, and blackout features run inside the Windows executable built by GitHub Actions.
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
          onClear={async () => { messages = []; liveInputDraft = ''; liveOutputDraft = ''; if (isTauri()) await invokeCmd('clear_session', { sessionId, privateMode }); }}
          onTogglePrivate={() => { privateMode = !privateMode; messages = []; }}
          onToggleMemory={(id) => { excludedMemoryIds = excludedMemoryIds.includes(id) ? excludedMemoryIds.filter((x) => x !== id) : [...excludedMemoryIds, id]; }}
          onDecideApproval={decideApproval}
          onSetControlMode={async (mode: ControlMode) => { if (isTauri()) runtime = await invokeCmd<RuntimeSnapshot>('set_control_mode', { mode }); else runtime = { ...runtime, controlMode: mode }; }}
          onToggleLive={() => (liveActive ? stopLive() : startLive())}
          onToggleMute={toggleMute}
          onToggleScreenShare={toggleScreenShare}
        />
      {:else if tab === 'tasks'}
        <TasksView
          {tasks}
          {hermesRuns}
          {approvals}
          emergencyStopped={runtime.emergencyStopped}
          onEmergencyStop={async () => { const m = await invokeCmd<string>('emergency_stop'); await stopLive(); flash(m); hydrate(); }}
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
          onDismissTimer={async (id) => { await invokeCmd('dismiss_timer', { id }); hydrate(); }}
          onPauseAll={async () => { await invokeCmd('pause_all_timers'); hydrate(); }}
          onResumeAll={async () => { await invokeCmd('resume_all_timers'); hydrate(); }}
          onToggleAllPills={async (hidden) => { focus = await invokeCmd<FocusSnapshot>('set_timer_pills_hidden', { hidden }); flash(hidden ? 'Timer pills hidden from screen.' : 'Floating timer pills shown.'); }}
          onStopAll={async () => { const n = await invokeCmd<number>('stop_all_timers'); flash(`Stopped ${n} timer(s). Strict eye breaks excluded.`); hydrate(); }}
          onSetStrictEyeCare={async (enabled) => { focus = await invokeCmd<FocusSnapshot>('set_strict_eye_care', { enabled }); flash(enabled ? '20-20-20 Eye Care started with floating pill.' : 'Future eye breaks disabled.'); }}
          onResetEyeCare={async () => { focus = await invokeCmd<FocusSnapshot>('reset_eye_care'); flash('20-20-20 countdown restarted.'); }}
          onToggleEyeCarePill={async (hidden) => { focus = await invokeCmd<FocusSnapshot>('set_eye_care_pill_hidden', { hidden }); }}
        />
      {:else if tab === 'widgets'}
        <WidgetsView
          {widgets}
          {focus}
          onSaveWidget={async (w) => {
            try {
              await invokeCmd('save_widget', { widget: w });
              flash('Widget saved.');
              await hydrate();
            } catch (e) {
              flash(String(e));
            }
          }}
          onUpdateTask={async (widgetId, blockId, idx, text, rev) => {
            const out = await invokeCmd<{ applied: boolean; conflict: string | null }>('update_widget_task', { widgetId, blockId, itemIndex: idx, newText: text, expectedRevision: rev });
            flash(out.applied ? 'Task updated without resetting timer.' : out.conflict ?? 'Conflict.');
            await hydrate();
          }}
          onToggleTask={async (widgetId, blockId, idx, rev) => {
            const out = await invokeCmd<{ applied: boolean; conflict: string | null }>('toggle_widget_task', { widgetId, blockId, itemIndex: idx, expectedRevision: rev });
            if (!out.applied && out.conflict) flash(out.conflict);
            await hydrate();
          }}
          onUpdateText={async (widgetId, blockId, newValue, rev) => {
            const out = await invokeCmd<{ applied: boolean; conflict: string | null }>('update_widget_text', { widgetId, blockId, newValue, expectedRevision: rev });
            flash(out.applied ? 'Note saved.' : out.conflict ?? 'Conflict.');
            await hydrate();
          }}
          onUndo={async (id) => { await invokeCmd('undo_widget', { id }); await hydrate(); }}
          onRedo={async (id) => { await invokeCmd('redo_widget', { id }); await hydrate(); }}
          onDelete={async (id) => { await invokeCmd('delete_widget', { id }); await hydrate(); }}
          onDetach={async (w) => {
            try {
              await invokeCmd('open_widget_window', { widget: w });
              flash(`Floating ${w.title}.`);
            } catch (e) {
              flash(String(e));
            }
          }}
          onUnlockAll={async () => { const n = await invokeCmd<number>('unlock_all_panels'); flash(`Unlocked ${n} panel(s).`); await hydrate(); }}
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
          onCuaExecute={(action) => invokeCmd<CuaExecutionResult>('cua_execute', { action })}
          onCuaClearGrant={async () => { runtime = await invokeCmd<RuntimeSnapshot>('cua_clear_grant'); cuaStatus = await invokeCmd('cua_self_test'); flash('Cleared app lock; back in Default unified mode.'); }}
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

  .main {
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
