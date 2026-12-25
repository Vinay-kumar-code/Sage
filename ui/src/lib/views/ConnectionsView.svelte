<script lang="ts">
  import { onMount } from 'svelte';
  import type {
    AppSettings,
    HermesRunRecord,
    KeyStatus,
    LiveModelInfo,
    McpServerConfig,
    McpToolInfo
  } from '../types';

  interface Props {
    settings: AppSettings;
    keyStatuses: KeyStatus[];
    mcpServers: McpServerConfig[];
    builtinTools: McpToolInfo[];
    hermesRuns: HermesRunRecord[];
    cuaStatus: { driverKind: string; connected: boolean; version: string; supportedActions: string[]; targetApp: string | null; lastSelfTest: string | null; lastSelfTestOk: boolean };
    onSaveSettings: (next: AppSettings) => void;
    onSaveSecret: (name: string, val: string) => void;
    onDeleteSecret: (name: string) => void;
    onTestGeminiLive: () => Promise<string>;
    onListPresetModels: () => Promise<LiveModelInfo[]>;
    onRefreshLiveModels: () => Promise<LiveModelInfo[]>;
    onCuaSelfTest: () => void;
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

  const voices = ['Puck', 'Charon', 'Kore', 'Fenrir', 'Aoede', 'Zephyr'];

  onMount(() => {
    onListPresetModels()
      .then((m) => (liveModels = m))
      .catch(() => {});
  });

  function toggleOffline(enabled: boolean) {
    onSaveSettings({
      ...settings,
      providers: {
        ...settings.providers,
        localOnly: enabled
      }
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
      modelsNote = `Loaded ${list.length} option(s) (${confirmed} confirmed bidiGenerateContent by your API key).`;
    } catch (e) {
      modelsNote = String(e);
    }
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
  <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
    <div>
      <h2 style="margin:0;">Connections, Gemini Live & Services</h2>
      <p class="subtle" style="margin:2px 0 0;">Text-only providers (Ollama, OpenRouter, Gemini text, local LLMs, Hugging Face) are removed. API keys live in Windows Credential Manager only.</p>
    </div>
    <label class="row card" style="padding:8px 12px; cursor:pointer; border-color: {settings.providers.localOnly ? 'var(--sage-accent)' : 'var(--border)'};">
      <input
        type="checkbox"
        checked={settings.providers.localOnly}
        onchange={(e) => toggleOffline((e.currentTarget as HTMLInputElement).checked)}
      />
      <strong>Offline mode</strong>
    </label>
  </div>

  <section class="card stack-sm">
    <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
      <h3 style="margin:0;">Gemini Live (Voice + Screen Share)</h3>
      <span class="badge badge-accent">WebSocket BidiGenerateContent</span>
    </div>

    <div class="row-wrap">
      {#each liveModels as m}
        <button
          type="button"
          class="btn btn-sm"
          class:btn-primary={settings.providers.geminiLiveModel === m.id}
          onclick={() => (settings = { ...settings, providers: { ...settings.providers, geminiLiveModel: m.id } })}
          title={m.description}
        >
          {m.id}
          {#if m.bidiConfirmed}
            <span class="subtle" style="color:inherit; opacity:0.8;">✓</span>
          {/if}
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
          Enable microphone echo cancellation & noise suppression
        </label>
      </div>
    </div>

    <div class="row-wrap">
      <button class="btn btn-sm btn-primary" onclick={() => onSaveSettings(settings)}>Save Live settings</button>
      <button class="btn btn-sm" onclick={refreshModels} disabled={settings.providers.localOnly}>Refresh Live models</button>
      <button class="btn btn-sm" onclick={runTest} disabled={settings.providers.localOnly}>Test Gemini Live</button>
    </div>
    {#if modelsNote}<div class="subtle">{modelsNote}</div>{/if}
    {#if testMessage}<div class="subtle">{testMessage}</div>{/if}
  </section>

  <section class="card stack-sm">
    <h3 style="margin:0;">API Keys Vault (Windows Credential Manager / .env fallback)</h3>
    {#each keyStatuses as ks}
      <div class="key-row">
        <div>
          <strong>{ks.label}</strong>
          <div class="subtle mono">{ks.name}</div>
        </div>
        <span class="badge" class:badge-accent={ks.configured}>
          {ks.source === 'vault' ? 'Saved in Vault' : ks.source === 'env' ? 'From .env' : 'Not set'}
        </span>
        <input
          class="input mono"
          type="password"
          placeholder="Enter key (never echoed back)"
          value={secretInputs[ks.name] ?? ''}
          oninput={(e) => (secretInputs[ks.name] = (e.currentTarget as HTMLInputElement).value)}
          style="max-width:260px;"
        />
        <button
          class="btn btn-sm btn-primary"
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
          <button class="btn btn-sm btn-danger" onclick={() => onDeleteSecret(ks.name)}>Remove</button>
        {/if}
      </div>
    {/each}
  </section>

  <div class="grid-2">
    <section class="card stack-sm">
      <div class="row" style="justify-content:space-between;">
        <h3 style="margin:0;">Computer Control (CUA Driver)</h3>
        <span class="badge badge-accent">{cuaStatus.connected ? 'Ready' : 'Disconnected'}</span>
      </div>
      <div class="subtle">Driver: <code class="mono">{cuaStatus.driverKind}</code> v{cuaStatus.version}</div>
      <div class="subtle">Target app: {cuaStatus.targetApp ?? 'None granted'}</div>
      <div class="row-wrap">
        {#each cuaStatus.supportedActions as a}
          <span class="badge mono">{a}</span>
        {/each}
      </div>
      <button class="btn btn-sm" onclick={onCuaSelfTest}>Run self-test</button>
    </section>

    <section class="card stack-sm">
      <h3 style="margin:0;">Hermes Delegation</h3>
      <div class="row">
        <input class="input mono" placeholder="https://hermes.example.com" bind:value={settings.providers.hermesBaseUrl} />
        <input class="input mono" placeholder="profile" bind:value={settings.providers.hermesProfile} style="width:110px;" />
      </div>
      <div class="row-wrap">
        <button class="btn btn-sm" onclick={() => onSaveSettings(settings)}>Save URL</button>
        <button class="btn btn-sm" onclick={async () => (hermesMsg = await onHermesCaps())}>Check capabilities</button>
      </div>
      <div class="row">
        <input class="input" placeholder="Delegate a long-running task…" bind:value={hermesInstruction} />
        <button
          class="btn btn-sm btn-primary"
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
      <div class="subtle">Tracked runs for profile "{settings.providers.hermesProfile}": {hermesRuns.length}</div>
    </section>
  </div>

  <section class="card stack-sm">
    <h3 style="margin:0;">MCP Servers & 5 Built-in Rust Utilities</h3>
    <div class="row-wrap">
      <input class="input" placeholder="Server name" bind:value={mcpName} style="max-width:170px;" />
      <select class="select" bind:value={mcpTransport} style="width:160px;">
        <option value="stdio">stdio</option>
        <option value="streamable_http">Streamable HTTP</option>
        <option value="sse">Legacy SSE</option>
      </select>
      <input class="input mono" placeholder="Command or HTTPS URL" bind:value={mcpEndpoint} style="flex:1; min-width:200px;" />
      <button class="btn btn-sm btn-primary" onclick={addMcp}>Add server</button>
    </div>
    {#each mcpServers as srv}
      <div class="key-row">
        <div>
          <strong>{srv.name}</strong>
          <div class="subtle mono">{srv.transport} · {srv.endpointOrCommand}</div>
        </div>
        <button class="btn btn-sm" onclick={async () => (mcpMessage = await onProbeMcp(srv))}>Test / Refresh</button>
        {#if srv.transport !== 'builtin'}
          <button class="btn btn-sm btn-danger" onclick={() => onDeleteMcp(srv.id)}>Delete</button>
        {/if}
      </div>
    {/each}
    {#if mcpMessage}<div class="subtle">{mcpMessage}</div>{/if}
    <div class="row-wrap" style="margin-top:4px;">
      {#each builtinTools as t}
        <button class="btn btn-sm" onclick={() => testBuiltin(t.name)}>Run {t.name}</button>
      {/each}
    </div>
    {#if utilOutput}
      <pre class="out-box">{utilOutput}</pre>
    {/if}
  </section>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .key-row { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; justify-content: space-between; padding: 8px 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-sm); }
  .out-box { margin: 0; padding: 8px 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-sm); white-space: pre-wrap; font-size: 12px; }
</style>
