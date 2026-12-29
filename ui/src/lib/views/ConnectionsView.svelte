<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type {
    AppSettings,
    ControlMode,
    CuaExecutionResult,
    HermesRunRecord,
    KeyStatus,
    LiveModelInfo,
    McpServerConfig,
    McpToolInfo,
    WindowInfo
  } from '../types';
  import Icon from '../components/Icon.svelte';

  interface Props {
    settings: AppSettings;
    keyStatuses: KeyStatus[];
    mcpServers: McpServerConfig[];
    builtinTools: McpToolInfo[];
    hermesRuns: HermesRunRecord[];
    cuaStatus: {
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
    onSaveSettings: (next: AppSettings) => void;
    onSaveSecret: (name: string, val: string) => void;
    onDeleteSecret: (name: string) => void;
    onTestGeminiLive: () => Promise<string>;
    onListPresetModels: () => Promise<LiveModelInfo[]>;
    onRefreshLiveModels: () => Promise<LiveModelInfo[]>;
    onCuaSelfTest: () => void;
    onCuaListWindows: () => Promise<WindowInfo[]>;
    onCuaFocusWindow: (query: string, hwnd?: number) => Promise<CuaExecutionResult>;
    onCuaExecute: (action: Record<string, unknown>, target?: WindowInfo) => Promise<CuaExecutionResult>;
    onCuaClearGrant: () => void;
    onPreviewGuide: (kind: 'pointer' | 'arrow' | 'spotlight') => Promise<void>;
    onClearGuide: () => Promise<void>;
    onSaveMcp: (srv: McpServerConfig) => void;
    onDeleteMcp: (id: string) => void;
    onProbeMcp: (srv: McpServerConfig) => Promise<string>;
    onRunBuiltinTool: (name: string, args: Record<string, unknown>) => Promise<string>;
    onHermesCaps: () => Promise<string>;
    onDelegateHermes: (instruction: string) => Promise<void>;
  }

  let {
    settings,
    keyStatuses,
    mcpServers,
    builtinTools,
    hermesRuns,
    cuaStatus,
    onSaveSettings,
    onSaveSecret,
    onDeleteSecret,
    onTestGeminiLive,
    onListPresetModels,
    onRefreshLiveModels,
    onCuaSelfTest,
    onCuaListWindows,
    onCuaFocusWindow,
    onCuaExecute,
    onCuaClearGrant,
    onPreviewGuide,
    onClearGuide,
    onSaveMcp,
    onDeleteMcp,
    onProbeMcp,
    onRunBuiltinTool,
    onHermesCaps,
    onDelegateHermes
  }: Props = $props();

  let secretInputs: Record<string, string> = $state({});
  let testMessage = $state('');
  let liveModels: LiveModelInfo[] = $state([]);
  let modelsNote = $state('');
  let mcpName = $state('');
  let mcpTransport = $state('stdio');
  let mcpEndpoint = $state('');
  let mcpMessage = $state('');
  let hermesInstruction = $state('');
  let hermesMsg = $state('');
  let utilOutput = $state('');

  // CUA live controls state
  let openWindows: WindowInfo[] = $state([]);
  let cuaMsg = $state('');
  let testX = $state(500);
  let testY = $state(400);
  let testText = $state('');

  let typingTimer = $state<number | null>(null);
  function cancelTypingTest() {
    if (typingTimer !== null) clearTimeout(typingTimer);
    typingTimer = null;
    cuaMsg = 'Typing test cancelled.';
  }
  onDestroy(cancelTypingTest);

  function testTyping(target: WindowInfo) {
    if (typingTimer !== null || !testText) return;
    const text = testText;
    const started = Date.now();
    cuaMsg = 'Focus a text field in “' + target.title + '” within 4 seconds.';
    typingTimer = window.setTimeout(() => {
      typingTimer = null;
      if (Date.now() - started > 4800) return cancelTypingTest();
      void runCua({ action: 'type_text', text }, target);
    }, 4000);
  }

  const voices = ['Puck', 'Charon', 'Kore', 'Fenrir', 'Aoede', 'Zephyr'];

  onMount(() => {
    onListPresetModels()
      .then((m) => (liveModels = m))
      .catch(() => {});
  });

  function toggleOffline(enabled: boolean) {
    onSaveSettings({
      ...settings,
      providers: { ...settings.providers, localOnly: enabled }
    });
  }

  async function runTest() {
    testMessage = `Testing ${settings.providers.geminiLiveModel}…`;
    testMessage = await onTestGeminiLive();
  }

  async function refreshModels() {
    modelsNote = 'Querying Google /v1beta/models…';
    try {
      const list = await onRefreshLiveModels();
      liveModels = list;
      const confirmed = list.filter((m) => m.bidiConfirmed).length;
      modelsNote = `Loaded ${list.length} option(s) (${confirmed} confirmed bidiGenerateContent).`;
    } catch (e) {
      modelsNote = String(e);
    }
  }

  async function loadWindows() {
    try {
      openWindows = await onCuaListWindows();
      cuaMsg = `Found ${openWindows.length} visible window(s).`;
    } catch (e) {
      cuaMsg = String(e);
    }
  }

  async function runCua(action: Record<string, unknown>, target?: WindowInfo) {
    try {
      const res = await onCuaExecute(action, target);
      cuaMsg = `${res.outcome}: ${res.summary}`;
    } catch (e) {
      cuaMsg = String(e);
    }
  }

  let mcpJson = $state('');
  let editing = $state(false);
  function editMcp(srv?: McpServerConfig) {
    editing = true;
    mcpJson = JSON.stringify(srv ?? {
      id:'my-server',name:'My server',transport:'streamable_http',url:'http://localhost:8080/mcp',
      args:[],envSecretRefs:{},headerSecretRefs:{},autoConnect:false,enabled:false
    },null,2);
  }

  async function saveServer(config: McpServerConfig) {
    if (config.autoConnect && config.enabled &&
        !(await window.confirm('Trust this server and start it automatically when Sage launches?'))) return;
    onSaveMcp(config);
  }

  function applyJson() {
    try {
      const config = JSON.parse(mcpJson);
      if (!config?.id || !config?.name || !config?.transport || config.transport === 'builtin') throw Error('Supply an external server with id, name and transport.');
      void saveServer(config);
    } catch (error) { mcpMessage = String(error); }
  }

  async function testServer(srv:McpServerConfig) {
    mcpMessage = 'Connecting…';
    try { mcpMessage = await onProbeMcp(srv); }
    catch(e) { mcpMessage = String(e); }
  }

  function addMcp() {
    if (!mcpName.trim() || !mcpEndpoint.trim()) return;
    onSaveMcp({
      id: `mcp-${Date.now()}`,
      name: mcpName.trim(),
      transport: mcpTransport,
      endpointOrCommand: mcpEndpoint.trim(),
      args: [],
      workingDir: null,
      envSecretRefs: {},
      headerSecretRefs: {},
      autoConnect: false,
      enabled: true
    });
    mcpName = '';
    mcpEndpoint = '';
  }

  async function testBuiltin(name: string) {
    const sampleArgs: Record<string, Record<string, unknown>> = {
      world_clock: { zoneA: 'UTC', zoneB: 'Asia/Tokyo' },
      top_processes: { limit: 5 },
      network_summary: {},
      unit_convert: { value: 0, from: 'celsius', to: 'fahrenheit' },
      format_json: { raw: '{"sage":"ready","accent":"#58B994"}' }
    };
    utilOutput = await onRunBuiltinTool(name, sampleArgs[name] ?? {});
  }
</script>

<div class="stack">
  <div class="row-wrap" style="justify-content:space-between;">
    <div>
      <h2 style="margin:0;">Connections, Live & Computer Control</h2>
      <p class="subtle" style="margin:2px 0 0;">API keys stay in Windows Credential Manager. Win32 CUA runs directly in unified Default mode.</p>
    </div>
    <label class="row card" style="padding:8px 14px; border-radius:999px; cursor:pointer; border-color: {settings.providers.localOnly ? 'var(--sage-accent)' : 'var(--border)'};">
      <input
        type="checkbox"
        checked={settings.providers.localOnly}
        onchange={(e) => toggleOffline((e.currentTarget as HTMLInputElement).checked)}
      />
      <strong>Offline mode</strong>
    </label>
  </div>

  <section class="card stack-sm">
    <div class="row-wrap" style="justify-content:space-between;">
      <div class="row">
        <Icon name="mic" size={16} />
        <h3 style="margin:0;">Gemini Live (Voice + Screen Share)</h3>
      </div>
      <span class="badge badge-accent">{settings.shortcuts.voiceToggle} · Gemini Live</span>
    </div>

    <div class="row-wrap">
      {#each liveModels as m}
        <button
          type="button"
          class={['btn btn-sm btn-pill', { 'btn-primary': settings.providers.geminiLiveModel === m.id }]}
          onclick={() => (settings = { ...settings, providers: { ...settings.providers, geminiLiveModel: m.id } })}
          title={m.description}
        >
          {m.id}
          {#if m.bidiConfirmed} ✓{/if}
        </button>
      {/each}
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="g-live">Live model ID (preset or custom)</label>
        <input id="g-live" class="input mono" bind:value={settings.providers.geminiLiveModel} placeholder="gemini-4-live" />
      </div>
      <div class="field">
        <label for="g-ver">API version routing</label>
        <select id="g-ver" class="select" bind:value={settings.providers.geminiLiveApiVersion}>
          <option value="auto">Auto (try v1beta, fallback v1alpha)</option>
          <option value="v1beta">v1beta only</option>
          <option value="v1alpha">v1alpha only (recommended if 3.8 returns 404)</option>
        </select>
      </div>
      <div class="field">
        <label for="g-voice">Live voice</label>
        <select id="g-voice" class="select" bind:value={settings.voice.voiceName}>
          {#each voices as v}
            <option value={v}>{v}</option>
          {/each}
        </select>
      </div>
      <div class="field" style="justify-content:flex-end;">
        <label class="row subtle" style="cursor:pointer;">
          <input type="checkbox" bind:checked={settings.voice.echoSuppression} />
          Echo cancellation & noise suppression
        </label>
      </div>
    </div>

    <div class="row-wrap">
      <button class="btn btn-sm btn-pill btn-primary" onclick={() => onSaveSettings(settings)}>Save Live settings</button>
      <button class="btn btn-sm btn-pill" onclick={refreshModels} disabled={settings.providers.localOnly}>Refresh Live models</button>
      <button class="btn btn-sm btn-pill" onclick={runTest} disabled={settings.providers.localOnly}>Test Gemini Live</button>
    </div>
    {#if modelsNote}<div class="subtle">{modelsNote}</div>{/if}
    {#if testMessage}<div class="subtle">{testMessage}</div>{/if}
  </section>

  <section class="card stack-sm">
    <div class="row-wrap" style="justify-content:space-between;">
      <div class="row">
        <Icon name="cursor" size={16} />
        <h3 style="margin:0;">Computer Use Driver (UI Automation + SendInput)</h3>
      </div>
      <span class={['badge', { 'badge-accent': cuaStatus.connected }]}>
        {cuaStatus.mode === 'default' ? 'Default unified' : cuaStatus.mode} · {cuaStatus.connected ? 'Ready' : 'Desktop-only'}
      </span>
    </div>

    <div class="subtle">{cuaStatus.lastSelfTestMessage}</div>
    <div class="row-wrap subtle">
      <span>Driver: <code class="mono">{cuaStatus.driverKind}</code> v{cuaStatus.version}</span>
      <span>Active: <code class="mono">{cuaStatus.activeProcessName ?? '—'}</code> {cuaStatus.activeWindowTitle ? `(${cuaStatus.activeWindowTitle})` : ''}</span>
      {#if cuaStatus.targetApp}
        <span class="badge badge-warn">Locked to: {cuaStatus.targetApp}</span>
      {/if}
    </div>

    <div class="row-wrap">
      <button class="btn btn-sm btn-pill btn-primary" onclick={onCuaSelfTest}>Run self-test</button>
      <button class="btn btn-sm btn-pill" onclick={loadWindows}><Icon name="refresh" size={12} /> Observe windows</button>
      <button class="btn btn-sm btn-pill" onclick={() => onPreviewGuide('pointer')}>Guide: Pointer</button>
      <button class="btn btn-sm btn-pill" onclick={() => onPreviewGuide('arrow')}>Guide: Arrow</button>
      <button class="btn btn-sm btn-pill" onclick={() => onPreviewGuide('spotlight')}>Guide: Spotlight</button>
      <button class="btn btn-sm btn-pill" onclick={onClearGuide}>Clear guide</button>
      {#if cuaStatus.mode !== 'default' || cuaStatus.targetApp}
        <button class="btn btn-sm btn-pill" onclick={onCuaClearGrant}>Reset to Default mode</button>
      {/if}
    </div>

    <div class="row-wrap">
      <span class="subtle">Cursor speed:</span>
      {#each [['instant', 'Instant'], ['adaptive', 'Adaptive'], ['guided', 'Guided']] as [value, label]}
        <button
          class={['btn btn-sm btn-pill', { 'btn-primary': (settings.cursorSpeed ?? 'adaptive') === value }]}
          onclick={() => onSaveSettings({ ...settings, cursorSpeed: value as AppSettings['cursorSpeed'] })}
        >{label}</button>
      {/each}
    </div>

    <div class="row-wrap">
      <input class="input mono" type="number" bind:value={testX} style="width:90px;" aria-label="X coordinate" placeholder="X" />
      <input class="input mono" type="number" bind:value={testY} style="width:90px;" aria-label="Y coordinate" placeholder="Y" />
      <button class="btn btn-sm btn-pill" onclick={() => runCua({ action: 'move', x: testX, y: testY })}>Move cursor</button>
      <button class="btn btn-sm btn-pill" onclick={() => runCua({ action: 'click', x: testX, y: testY, button: 'left' })}>Click</button>
      <input class="input" bind:value={testText} disabled={typingTimer !== null} aria-label="Test text" style="flex:1; min-width:150px;" placeholder="Test text for a window below…" />
      {#if typingTimer !== null}
        <button class="btn btn-sm btn-danger" onclick={cancelTypingTest}>Cancel typing</button>
      {/if}
    </div>

    {#if testText && typingTimer === null}
      <div class="subtle">Choose Observe windows, then Type in 4s beside the intended window. Focus a plain text field in that window before the test starts.</div>
    {/if}
    {#if cuaMsg}<div role="status" class="subtle">{cuaMsg}</div>{/if}

    {#if openWindows.length > 0}
      <div class="win-list">
        {#each openWindows.slice(0, 14) as w}
          <div class="key-row">
            <div style="min-width:0; flex:1;">
              <strong style="font-size:12.5px;">{w.title}</strong>
              <div class="subtle mono">{w.processName || 'app'} · {w.width}×{w.height} @ ({w.x},{w.y}) {w.isForeground ? '· ACTIVE' : ''}</div>
            </div>
            {#if testText && !w.isForeground}
              <button class="btn btn-sm btn-pill" disabled={typingTimer !== null} onclick={() => testTyping(w)}>Type in 4s</button>
            {/if}
            <button class="btn btn-sm btn-pill" onclick={async () => { const r = await onCuaFocusWindow(w.title, w.hwnd); cuaMsg = r.summary; }}>Focus</button>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="card stack-sm">
    <h3 style="margin:0;">API Keys Vault (Windows Credential Manager)</h3>
    {#each keyStatuses as ks}
      <div class="key-row">
        <div>
          <strong>{ks.label}</strong>
          <div class="subtle mono">{ks.name}</div>
        </div>
        <span class={['badge', { 'badge-accent': ks.configured }]}>
          {ks.source === 'vault' ? 'Saved in Vault' : ks.source === 'env' ? 'From .env' : 'Not set'}
        </span>
        <input
          class="input mono"
          type="password"
          placeholder="Enter key (never echoed back)"
          value={secretInputs[ks.name] ?? ''}
          oninput={(e) => (secretInputs[ks.name] = (e.currentTarget as HTMLInputElement).value)}
          style="max-width:250px;"
        />
        <button
          class="btn btn-sm btn-pill btn-primary"
          onclick={() => {
            if (secretInputs[ks.name]?.trim()) {
              onSaveSecret(ks.name, secretInputs[ks.name].trim());
              secretInputs[ks.name] = '';
            }
          }}
        >
          Save
        </button>
        {#if ks.source === 'vault'}
          <button class="btn btn-sm btn-pill btn-danger" onclick={() => onDeleteSecret(ks.name)}>Remove</button>
        {/if}
      </div>
    {/each}
  </section>

  <div class="grid-2">
    <section class="card stack-sm">
      <h3 style="margin:0;">Hermes Delegation</h3>
      <div class="row-wrap">
        <input class="input mono" placeholder="https://hermes.example.com" bind:value={settings.providers.hermesBaseUrl} />
        <input class="input mono" placeholder="Model (optional)" bind:value={settings.providers.hermesModel} style="max-width:220px;" />
        <input class="input mono" placeholder="profile" bind:value={settings.providers.hermesProfile} style="width:110px;" />
      </div>
      <div class="row-wrap">
        <button class="btn btn-sm btn-pill" onclick={() => onSaveSettings(settings)}>Save Hermes settings</button>
        <button class="btn btn-sm btn-pill" onclick={async () => (hermesMsg = await onHermesCaps())}>Check capabilities</button>
      </div>
      <div class="row">
        <input class="input" placeholder="Delegate a long-running task…" bind:value={hermesInstruction} />
        <button
          class="btn btn-sm btn-pill btn-primary"
          disabled={!hermesInstruction.trim() || settings.providers.localOnly}
          onclick={async () => {
            await onDelegateHermes(hermesInstruction.trim());
            hermesInstruction = '';
          }}
        >
          Submit
        </button>
      </div>
      {#if hermesMsg}<div class="subtle">{hermesMsg}</div>{/if}
      <div class="subtle">Tracked runs: {hermesRuns.length}</div>
    </section>

    <section class="card stack-sm">
      <h3 style="margin:0;">MCP Servers & Built-in Utilities</h3>
      <div class="row-wrap">
        <input class="input" placeholder="Server name" bind:value={mcpName} style="max-width:140px;" />
        <select class="select" bind:value={mcpTransport} style="width:130px;">
          <option value="stdio">stdio</option>
          <option value="streamable_http">HTTP</option>
          <option value="sse">SSE</option>
        </select>
        <input class="input mono" placeholder="Command or URL" bind:value={mcpEndpoint} style="flex:1; min-width:140px;" />
        <button class="btn btn-sm btn-pill btn-primary" onclick={addMcp}>Add</button>
      </div>
      <div class="row-wrap">
        <button class="btn btn-sm" onclick={() => editMcp()}>Add with JSON</button>
        <span class="subtle">Test enabled servers to load their tools for the next Live session.</span>
      </div>
      {#if editing}
        <div class="subtle">One server per entry. Use command with args for stdio or url for HTTP and SSE. Use secret reference names only. Testing stdio starts a program on this PC.</div>
        <textarea class="textarea mono" aria-label="Server JSON" rows="9" bind:value={mcpJson}></textarea>
        <div class="row"><button class="btn btn-sm btn-primary" onclick={applyJson}>Save JSON</button>
          <button class="btn btn-sm" onclick={() => editing=false}>Close editor</button></div>
      {/if}
      {#each mcpServers as srv}
        <div class="key-row">
          <div>
            <strong style="font-size:12.5px;">{srv.name}</strong>
            <div class="subtle mono">{srv.transport} · {srv.endpointOrCommand}</div>
          </div>
          <div class="row">
            <button class="btn btn-sm btn-pill" disabled={!srv.enabled} onclick={() => testServer(srv)}>Test</button>
            {#if srv.transport !== 'builtin'}
              <button class="btn btn-sm btn-pill" onclick={() => editMcp(srv)}>Edit</button>
              <button class="btn btn-sm btn-pill" onclick={() => saveServer({...srv,enabled:!srv.enabled})}>{srv.enabled ? 'Disable' : 'Enable'}</button>
              <button class="btn btn-sm btn-pill btn-danger" onclick={() => onDeleteMcp(srv.id)}>Delete</button>
            {/if}
          </div>
        </div>
      {/each}
      {#if mcpMessage}<div class="subtle">{mcpMessage}</div>{/if}
      <div class="row-wrap">
        {#each builtinTools as t}
          <button class="btn btn-sm btn-pill" onclick={() => testBuiltin(t.name)}>{t.name}</button>
        {/each}
      </div>
      {#if utilOutput}
        <pre class="out-box">{utilOutput}</pre>
      {/if}
    </section>
  </div>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .win-list { display: flex; flex-direction: column; gap: 6px; max-height: 210px; overflow-y: auto; }
  .key-row { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; justify-content: space-between; padding: 8px 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 11px; }
  .out-box { margin: 0; padding: 8px 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 10px; white-space: pre-wrap; font-size: 11.8px; }
</style>
