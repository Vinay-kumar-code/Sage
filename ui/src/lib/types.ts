export type ThemeMode = 'dark' | 'light' | 'high_contrast';
export type ControlMode = 'default' | 'observe' | 'guide' | 'execute';
export type CursorSpeed = 'instant' | 'adaptive' | 'guided';
export type ProviderRoute = 'gemini_live';
export type ToolExecutionMode = 'normal' | 'turbo';
export type ToolPermissionMode = 'automatic' | 'ask' | 'disabled';
export type CompactBarMode = 'ai' | 'dictation' | 'translate';
export type FloatingBarShape = 'pill' | 'rounded' | 'squircle' | 'sharp' | 'notch';

export interface FloatingBarSettings {
  shape: FloatingBarShape;
  cornerRadius: number;
  widthPx: number;
  heightPx: number;
  opacity: number;
  blur: number;
  showLabels: boolean;
  showFeedbackPill: boolean;
  feedbackMaxWidth: number;
  position: 'top_center' | 'bottom_center' | 'top_right' | string;
  accentTint: boolean;
}

export type AnnotationKind =
  | 'line'
  | 'arrow'
  | 'rect'
  | 'square'
  | 'circle'
  | 'oval'
  | 'emoji'
  | 'text_box'
  | 'pointer'
  | 'spotlight'
  | 'step';

export interface Annotation {
  id: string;
  kind: AnnotationKind;
  monitorId: string;
  x: number;
  y: number;
  width: number;
  height: number;
  strokeWidth: number;
  cornerRadius: number;
  color: string;
  fillColor: string | null;
  opacity: number;
  text: string | null;
  emoji: string | null;
  fontSize: number;
  pulse: boolean;
  anchorId: string | null;
  accessibleLabel: string;
  createdAt: string;
  lifetimeSecs: number | null;
  endX: number | null;
  endY: number | null;
  stepNumber: number | null;
}

export interface ThemePalette {
  version: number;
  mode: ThemeMode;
  accent: string;
  accentHover: string;
  accentActive: string;
  accentSoft: string;
  accentBorder: string;
  accentFocus: string;
  onAccent: string;
  contrastRatioOnAccent: number;
  cssVars: Record<string, string>;
}

export interface ShortcutBindings {
  voiceToggle: string;
  pushToTalk: string;
  screenPicker: string;
  emergencyStop: string;
  dictation: string;
  translateDictation: string;
}

export interface DictationRecord {
  id: string;
  createdAt: string;
  text: string;
  mode: string;
  targetLang: string | null;
  durationMs: number;
  wordCount: number;
  inserted: boolean;
}

export interface DictationStats {
  totalRecords: number;
  totalWords: number;
  totalDurationMs: number;
  avgWpm: number;
  insertedCount: number;
}

export interface AppearanceSettings {
  accentColor: string;
  themeMode: ThemeMode;
  followWindowsAccent: boolean;
  reducedMotion: boolean;
  recentColors: string[];
}

export interface DictationStatus {
  phase: string;
  mode: string;
  preview: string;
  message: string;
}

export interface SystemToast {
  id: string;
  severity: 'warning' | 'info' | 'error' | string;
  category: string;
  title: string;
  message: string;
  metricLabel: string | null;
  createdAtMs: number;
  expiresAtMs: number;
  durationMs: number;
}

export interface AuditEntry {
  id: string;
  sessionId: string | null;
  timestamp: string;
  source: string;
  action: string;
  decision: string;
  durationMs: number;
  status: string;
  summary: string;
}

export interface VoiceSettings {
  dictationModel: string;
  translationModel: string;
  translateTo: string;
  dictationLanguages: string[];
  vocabulary: string[];
  verbatim: boolean;
  autoInsert: boolean;
  copyToClipboard: boolean;
  pasteMultiline: boolean;
  silenceMs: number;
  speakCompletions: boolean;
  enabled: boolean;
  wakeWordEnabled: boolean;
  wakeSensitivity: number;
  noiseCalibration: number;
  echoSuppression: boolean;
  language: string;
  voiceName: string;
  speechSpeed: number;
  chimeEnabled: boolean;
  inputDevice: string | null;
  muted: boolean;
  recognitionMode: string;
}

export interface ProviderSettings {
  activeRoute: ProviderRoute;
  localOnly: boolean;
  geminiLiveModel: string;
  geminiLiveApiVersion: 'auto' | 'v1beta' | 'v1alpha' | string;
  hermesBaseUrl: string;
  hermesProfile: string;
  hermesModel: string | null;
}

export interface LiveModelInfo {
  id: string;
  displayName: string;
  description: string;
  source: 'api' | 'preset' | string;
  bidiConfirmed: boolean;
}

export type LiveEventPayload =
  | { kind: 'ready'; model: string; apiVersion: string; setupMode: string }
  | { kind: 'audio'; data: string; sampleRate: number }
  | { kind: 'input_transcript'; text: string }
  | { kind: 'output_transcript'; text: string }
  | { kind: 'model_text'; text: string }
  | { kind: 'interrupted' }
  | { kind: 'turn_complete' }
  | { kind: 'tool_call'; name: string; summary: string }
  | { kind: 'go_away'; message: string }
  | { kind: 'error'; message: string }
  | { kind: 'closed'; reason: string };

export interface FocusSettings {
  strictEyeCareEnabled: boolean;
  eyeCareIntervalSecs: number;
  eyeCareBreakSecs: number;
  eyeCareWarningSecs: number;
  eyeCareBlankScreen: boolean;
  eyeCareStrictMode: boolean;
  eyeCareAllowMediaPause: boolean;
  pomodoroFocusMins: number;
  pomodoroBreakMins: number;
  timerPillsHidden: boolean;
  healthAlertsEnabled: boolean;
  batteryLowPct: number;
  batteryFullPct: number;
  highRamPct: number;
  highCpuPct: number;
  highTempC: number;
  quietHoursEnabled: boolean;
  quietHoursStart: string;
  quietHoursEnd: string;
  timerChimeEnabled: boolean;
  spokenAlertsEnabled: boolean;
}

export interface AppSettings {
  appearance: AppearanceSettings;
  shortcuts: ShortcutBindings;
  voice: VoiceSettings;
  providers: ProviderSettings;
  focus: FocusSettings;
  floatingBar: FloatingBarSettings;
  launchAtSignIn: boolean;
  notesDir: string;
  outputDir: string;
  approvedFolders: string[];
  siteAliases: Record<string, string>;
  toolExecutionMode: ToolExecutionMode;
  toolPermissions: Record<string, ToolPermissionMode>;
  memoryLimit: number;
  auditRetentionDays: number;
  activeWorkspace: string;
  assistantInstructions: string;
  cursorSpeed: CursorSpeed;
  cuaMaxActions: number;
  cuaMaxDurationSecs: number;
  externalCuaEndpoint: string;
}

export interface KeyStatus {
  name: string;
  label: string;
  source: 'vault' | 'env' | 'missing' | string;
  configured: boolean;
}

export interface RuntimeSnapshot {
  version: string;
  voiceState: string;
  controlMode: ControlMode;
  liveActive: boolean;
  liveModel: string | null;
  liveApiVersion: string | null;
  sharingActive: boolean;
  sharingSource: string | null;
  sharingRecipient: string | null;
  sharingStartedAt: string | null;
  activeWindowTitle: string | null;
  activeProcessName: string | null;
  lastError: string | null;
  emergencyStopped: boolean;
  platform: string;
}

export interface TimerEntry {
  id: string;
  requestId: string;
  kind: 'countdown' | 'reminder' | 'stopwatch' | 'pomodoro';
  label: string;
  state: 'running' | 'paused' | 'completed' | 'stopped';
  hidden: boolean;
  totalSecs: number;
  remainingSecs: number;
  elapsedSecs: number;
  lapsSecs: number[];
  phaseLabel: string | null;
  cycle: number;
  maxCycles: number;
}

export interface EyeCareState {
  paused: boolean;
  enabled: boolean;
  phase: 'disabled' | 'counting' | 'preparing' | 'blackout' | 'restoring';
  intervalSecs: number;
  breakSecs: number;
  warningSecs: number;
  blankScreen: boolean;
  strictMode: boolean;
  allowMediaPause: boolean;
  activeElapsedSecs: number;
  blackoutCoveredSecs: number;
  coverageVerified: boolean;
  lockedOrAsleep: boolean;
  pillHidden: boolean;
  completedBreaks: number;
  interruptedBreaks: number;
}

export interface FocusSnapshot {
  timers: TimerEntry[];
  eyeCare: EyeCareState;
  pillsHidden: boolean;
}

export interface WindowInfo {
  hwnd: number;
  title: string;
  processName: string;
  x: number;
  y: number;
  width: number;
  height: number;
  isForeground: boolean;
}

export interface ScreenMetrics {
  virtualX: number;
  virtualY: number;
  virtualWidth: number;
  virtualHeight: number;
  primaryWidth: number;
  primaryHeight: number;
  cursorX: number;
  cursorY: number;
}

export interface CuaExecutionResult {
  ok: boolean;
  outcome: string;
  summary: string;
  foregroundWindow: string | null;
  foregroundProcess: string | null;
  cursorX: number;
  cursorY: number;
}

export interface ChatMessage {
  id: string;
  sessionId: string;
  role: string;
  content: string;
  route: string | null;
  attachments: string[];
  includedContext: string[];
  createdAt: string;
}

export interface ChatSession {
  id: string;
  title: string;
  workspace: string;
  privateMode: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface ApprovalRequest {
  id: string;
  runId: string;
  stepId: string;
  toolName: string;
  title: string;
  target: string;
  preview: string;
  destination: string | null;
  payloadHash: string;
  editable: boolean;
  expiresAt: string | null;
}

export interface TaskStep {
  id: string;
  seq: number;
  title: string;
  toolName: string;
  status: string;
  detail: string;
  undoToken: string | null;
  approvalId: string | null;
}

export interface TaskRun {
  id: string;
  sessionId: string;
  title: string;
  source: string;
  status: string;
  routeLabel: string;
  steps: TaskStep[];
  createdAt: string;
  updatedAt: string;
}

export interface ChecklistItem {
  id: string;
  text: string;
  done: boolean;
}

export type WidgetBlock =
  | { kind: 'clock'; id: string }
  | { kind: 'timer'; id: string; binding: string }
  | { kind: 'audio_meter'; id: string }
  | { kind: 'resource_graph'; id: string }
  | { kind: 'checklist'; id: string; items: ChecklistItem[] }
  | { kind: 'text'; id: string; label: string | null; editable: boolean; value: string }
  | { kind: 'markdown'; id: string; content: string }
  | { kind: 'table'; id: string; headers: string[]; rows: string[][] }
  | { kind: 'html'; id: string; html: string; css: string };

export interface WidgetWindow {
  monitor: string;
  boundsDip: [number, number, number, number];
  alwaysOnTop: boolean;
  clickThrough: boolean;
  opacity: number;
  locked: boolean;
  visible: boolean;
}

export interface WidgetRecord {
  id: string;
  revision: number;
  kind: 'native' | 'panel' | 'html';
  title: string;
  window: WidgetWindow;
  theme: string;
  blocks: WidgetBlock[];
  grants: string[];
  updatedAt: string;
}

export interface MemoryEntry {
  id: string;
  workspace: string;
  category: string;
  content: string;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface McpServerConfig {
  id: string;
  name: string;
  transport: string;
  endpointOrCommand: string;
  args: string[];
  workingDir: string | null;
  envSecretRefs: Record<string, string>;
  headerSecretRefs: Record<string, string>;
  autoConnect: boolean;
  enabled: boolean;
}

export interface McpToolInfo {
  serverId: string;
  namespacedName: string;
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
}

export interface HermesRunRecord {
  approval: { request_id: string; command?: string; description?: string; choices?: string[] } | null;
  localRequestId: string;
  idempotencyKey: string;
  remoteRunId: string | null;
  profile: string;
  sessionId: string;
  instruction: string;
  status: string;
  lastEventSeq: number;
  outputText: string;
  errorText: string | null;
  artifacts: string[];
  createdAt: string;
  updatedAt: string;
}

export interface WindowsSettingEntry {
  id: string;
  category: string;
  label: string;
  description: string;
  support: 'direct' | 'guided' | 'admin_required' | 'managed_by_policy' | 'unavailable';
  settingsUri: string;
  currentValue: string | null;
  rollbackValue: string | null;
  minBuild: number;
}

export interface SettingsCoverageReport {
  catalogVersion: string;
  totalEntries: number;
  directCount: number;
  guidedCount: number;
  adminRequiredCount: number;
  managedCount: number;
  unavailableCount: number;
  directRatioPct: number;
  targetPct: number;
}

export interface SystemStatusSnapshot {
  sampledAt: string;
  cpuUsagePct: number;
  ramUsedGb: number;
  ramTotalGb: number;
  ramUsagePct: number;
  diskUsedGb: number;
  diskTotalGb: number;
  batteryPct: number | null;
  batteryCharging: boolean | null;
  batteryNote: string;
  tempC: number | null;
  activeInterfaces: string[];
  osName: string;
}

export interface BootstrapPayload {
  settings: AppSettings;
  palette: ThemePalette;
  runtime: RuntimeSnapshot;
  focus: FocusSnapshot;
  widgets: WidgetRecord[];
  layouts: { name: string; savedAt: string }[];
  keyStatuses: KeyStatus[];
  sessions: ChatSession[];
  tasks: TaskRun[];
  mcpServers: McpServerConfig[];
  hermesRuns: HermesRunRecord[];
  audio: {
    state: string;
    muted: boolean;
    wakeEnabled: boolean;
    wakeModelReady: boolean;
    availableInputs: string[];
    assets: { id: string; label: string; kind: string; installed: boolean; local: boolean; sizeMb: number; note: string }[];
  };
  cua: {
    driverKind: string;
    connected: boolean;
    version: string;
    mode: ControlMode;
    supportedActions: string[];
    targetApp: string | null;
    activeWindowTitle: string | null;
    activeProcessName: string | null;
    lastSelfTest: string | null;
    lastSelfTestOk: boolean;
    lastSelfTestMessage: string;
  };
  shortcuts: Record<string, string>;
  toolDescriptors: { name: string; category: string; description: string; cloudRequired: boolean }[];
  pendingApprovals: ApprovalRequest[];
}
