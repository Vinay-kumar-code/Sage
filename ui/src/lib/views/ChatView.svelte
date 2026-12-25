<script lang="ts">
  import type {
    ApprovalRequest,
    ChatMessage,
    ControlMode,
    MemoryEntry
  } from '../types';
  import Icon from '../components/Icon.svelte';

  interface Props {
    messages: ChatMessage[];
    workspace: string;
    privateMode: boolean;
    controlMode: ControlMode;
    liveModel: string;
    liveActive: boolean;
    liveConnecting: boolean;
    micMuted: boolean;
    micLevel: number;
    sharingActive: boolean;
    screenPreviewUrl: string;
    liveInputDraft: string;
    liveOutputDraft: string;
    localOnly: boolean;
    memories: MemoryEntry[];
    excludedMemoryIds: string[];
    approvals: ApprovalRequest[];
    tools: { name: string; category: string; description: string; cloudRequired: boolean }[];
    sending: boolean;
    onSend: (text: string) => void;
    onClear: () => void;
    onTogglePrivate: () => void;
    onToggleMemory: (id: string) => void;
    onDecideApproval: (apr: ApprovalRequest, decision: 'allow_once' | 'skip' | 'deny', edited?: string) => void;
    onSetControlMode: (mode: ControlMode) => void;
    onToggleLive: () => void;
    onToggleMute: () => void;
    onToggleScreenShare: () => void;
  }

  let {
    messages,
    workspace,
    privateMode,
    controlMode,
    liveModel,
    liveActive,
    liveConnecting,
    micMuted,
    micLevel,
    sharingActive,
    screenPreviewUrl,
    liveInputDraft,
    liveOutputDraft,
    localOnly,
    memories,
    excludedMemoryIds,
    approvals,
    tools,
    sending,
    onSend,
    onClear,
    onTogglePrivate,
    onToggleMemory,
    onDecideApproval,
    onSetControlMode,
    onToggleLive,
    onToggleMute,
    onToggleScreenShare
  }: Props = $props();

  let draft = $state('');
  let history: string[] = $state([]);
  let historyIdx = $state(-1);
  let showTools = $state(false);
  let showContext = $state(false);
  let editDrafts: Record<string, string> = $state({});

  function submit() {
    const trimmed = draft.trim();
    if (!trimmed || sending) return;
    history = [trimmed, ...history.slice(0, 49)];
    historyIdx = -1;
    draft = '';
    showTools = false;
    onSend(trimmed);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      submit();
    } else if (e.key === 'ArrowUp' && !draft && history.length > 0) {
      e.preventDefault();
      historyIdx = Math.min(historyIdx + 1, history.length - 1);
      draft = history[historyIdx];
    } else if (e.key === 'ArrowDown' && historyIdx >= 0) {
      e.preventDefault();
      historyIdx -= 1;
      draft = historyIdx < 0 ? '' : history[historyIdx];
    } else if (e.key === 'Escape') {
      showTools = false;
      draft = '';
    }
  }

  function copyText(text: string) {
    navigator.clipboard?.writeText(text).catch(() => {});
  }

  const quickPrompts = [
    'Start a 25-minute timer and save my plan: Plan morning sprint and review open issues.',
    'sqrt(144) + 25 * 4',
    '/status',
    '/time'
  ];
</script>

<div class="chat-shell">
  <header class="chat-head">
    <div class="row-wrap">
      <h2 style="margin:0; font-size:17px;">{privateMode ? 'Private chat' : `Workspace: ${workspace}`}</h2>
      <span class="badge" class:badge-accent={liveActive}>
        {localOnly ? 'Offline mode' : liveActive ? `Live · ${liveModel}` : `Gemini Live (${liveModel})`}
      </span>
      <span class="badge">{controlMode === 'execute' ? 'Execute' : controlMode === 'guide' ? 'Guide only' : 'Observe'}</span>
    </div>

    <div class="row-wrap">
      <div class="seg" role="group" aria-label="Control mode">
        <button class="btn btn-sm" class:btn-primary={controlMode === 'observe'} onclick={() => onSetControlMode('observe')}>Observe</button>
        <button class="btn btn-sm" class:btn-primary={controlMode === 'guide'} onclick={() => onSetControlMode('guide')}>Guide</button>
        <button class="btn btn-sm" class:btn-primary={controlMode === 'execute'} onclick={() => onSetControlMode('execute')}>Execute</button>
      </div>

      <button
        class="btn btn-sm"
        class:btn-danger={liveActive}
        class:btn-primary={!liveActive}
        onclick={onToggleLive}
        disabled={localOnly || liveConnecting}
        title={localOnly ? 'Turn off Offline mode in Connections first' : 'Start or stop bidirectional Gemini Live voice'}
      >
        <Icon name="mic" size={14} />
        {liveConnecting ? 'Connecting…' : liveActive ? 'End Live' : 'Start Live'}
      </button>

      {#if liveActive}
        <button class="btn btn-sm" class:btn-danger={micMuted} onclick={onToggleMute}>
          {micMuted ? 'Unmute' : 'Mute'}
        </button>
      {/if}

      <button
        class="btn btn-sm"
        class:btn-danger={sharingActive}
        onclick={onToggleScreenShare}
        disabled={localOnly}
        title={localOnly ? 'Disabled in Offline mode' : 'Stream screen frames (1 FPS JPEG) to Gemini Live'}
      >
        <Icon name="screen" size={14} />
        {sharingActive ? 'Stop screen' : 'Share screen'}
      </button>

      <button class="btn btn-sm" class:btn-primary={privateMode} onclick={onTogglePrivate}>
        <Icon name="shield" size={14} /> {privateMode ? 'Private ON' : 'Private'}
      </button>
      <button class="btn btn-sm" onclick={onClear}>Clear</button>
    </div>
  </header>

  {#if liveActive || sharingActive}
    <div class="card live-strip">
      <div class="row-wrap" style="justify-content:space-between; width:100%;">
        <div class="row" style="gap:10px;">
          <span class="live-dot"></span>
          <div>
            <strong>{liveActive ? 'Gemini Live connected' : 'Preparing screen share'}</strong>
            <div class="subtle">
              {micMuted ? 'Microphone muted' : 'Streaming 16 kHz PCM audio'} · {sharingActive ? 'Sharing screen (1 FPS JPEG)' : 'Screen share off'}
            </div>
          </div>
        </div>
        <div class="meter-wrap" title="Microphone input level">
          <div class="meter-fill" style={`width: ${Math.round(micLevel * 100)}%;`}></div>
        </div>
      </div>

      {#if sharingActive && screenPreviewUrl}
        <div class="share-preview">
          <img src={screenPreviewUrl} alt="Live screen share preview" />
          <div class="subtle">Sending 1 FPS JPEG to {liveModel}</div>
        </div>
      {/if}
    </div>
  {/if}

  {#if !privateMode && memories.length > 0}
    <div class="context-bar">
      <button class="ctx-toggle" onclick={() => (showContext = !showContext)}>
        Included in this session: {memories.filter((m) => !excludedMemoryIds.includes(m.id)).length} of {memories.length} workspace memories {showContext ? '▾' : '▸'}
      </button>
      {#if showContext}
        <div class="ctx-list">
          {#each memories as mem}
            <label class="ctx-item">
              <input
                type="checkbox"
                checked={!excludedMemoryIds.includes(mem.id)}
                onchange={() => onToggleMemory(mem.id)}
              />
              <span class="badge">{mem.category}</span>
              <span>{mem.content}</span>
            </label>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  <div class="messages" aria-live="polite">
    {#if messages.length === 0 && !liveInputDraft && !liveOutputDraft}
      <div class="empty card">
        <div style="font-weight:600; margin-bottom:6px;">Start Gemini Live voice or run a local offline command</div>
        <p class="muted" style="margin:0 0 12px;">
          Text-only models are removed. Click <strong>Start Live</strong> for real-time voice and screen sharing with Gemini Live, or use offline commands right here.
        </p>
        <div class="row-wrap">
          {#each quickPrompts as p}
            <button class="btn btn-sm" onclick={() => onSend(p)}>{p}</button>
          {/each}
        </div>
      </div>
    {/if}

    {#each messages as msg}
      <article class="msg" class:user={msg.role === 'user'}>
        <div class="msg-meta">
          <strong>{msg.role === 'user' ? 'You' : 'Sage'}</strong>
          {#if msg.route}
            <span class="subtle">{msg.route}</span>
          {/if}
          <button class="copy-btn subtle" onclick={() => copyText(msg.content)}>Copy</button>
        </div>
        <div class="msg-body">{msg.content}</div>
      </article>
    {/each}

    {#if liveInputDraft}
      <article class="msg user draft">
        <div class="msg-meta"><strong>You</strong><span class="subtle">Live transcript…</span></div>
        <div class="msg-body">{liveInputDraft}</div>
      </article>
    {/if}

    {#if liveOutputDraft}
      <article class="msg draft">
        <div class="msg-meta"><strong>Sage</strong><span class="subtle">Speaking live…</span></div>
        <div class="msg-body">{liveOutputDraft}</div>
      </article>
    {/if}

    {#each approvals as apr}
      <div class="card approval-card">
        <div class="row" style="justify-content:space-between;">
          <div>
            <span class="badge badge-warn">Needs approval</span>
            <strong style="margin-left:8px;">{apr.title}</strong>
          </div>
          <span class="subtle">{apr.target}</span>
        </div>
        {#if apr.editable}
          <textarea
            class="textarea"
            rows="2"
            value={editDrafts[apr.id] ?? apr.preview}
            oninput={(e) => (editDrafts[apr.id] = (e.currentTarget as HTMLTextAreaElement).value)}
            aria-label="Edit content before approving"
          ></textarea>
        {:else}
          <pre class="preview-box">{apr.preview}</pre>
        {/if}
        <div class="row" style="justify-content:flex-end;">
          <button class="btn btn-sm" onclick={() => onDecideApproval(apr, 'skip')}>Skip</button>
          <button class="btn btn-sm btn-danger" onclick={() => onDecideApproval(apr, 'deny')}>Deny</button>
          <button
            class="btn btn-sm btn-primary"
            onclick={() => onDecideApproval(apr, 'allow_once', editDrafts[apr.id] ?? apr.preview)}
          >
            Allow once
          </button>
        </div>
      </div>
    {/each}
  </div>

  {#if showTools || draft.startsWith('/')}
    <div class="card tool-menu">
      <div class="subtle" style="margin-bottom:6px;">Available local & connected tools</div>
      <div class="tool-grid">
        {#each tools.filter((t) => !draft.startsWith('/') || t.name.includes(draft.slice(1).toLowerCase())) as t}
          <button
            class="tool-chip"
            onclick={() => {
              draft = `/${t.name} `;
              showTools = false;
            }}
          >
            <span class="mono">{t.name}</span>
            <span class="subtle">{t.cloudRequired ? 'Cloud' : 'Local'}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <form class="composer" onsubmit={(e) => { e.preventDefault(); submit(); }}>
    <button type="button" class="btn btn-sm" onclick={() => (showTools = !showTools)} title="Browse tools">/</button>
    <input
      class="input"
      placeholder={liveActive ? 'Type to send into active Gemini Live session, or / for tools' : 'Type a local command (/timer, /calc, /status) or click Start Live'}
      bind:value={draft}
      onkeydown={onKeydown}
      disabled={sending}
      aria-label="Message Sage"
    />
    <button type="submit" class="btn btn-primary" disabled={sending || !draft.trim()}>
      {sending ? 'Working…' : 'Send'}
    </button>
  </form>
</div>

<style>
  .chat-shell { display: flex; flex-direction: column; height: 100%; gap: 12px; }
  .chat-head { display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 10px; }
  .seg { display: inline-flex; gap: 4px; }
  .live-strip { display: flex; flex-direction: column; gap: 10px; padding: 10px 14px; border-color: var(--sage-accent-border); }
  .live-dot { width: 10px; height: 10px; border-radius: 50%; background: var(--sage-accent); box-shadow: 0 0 10px var(--sage-accent); }
  .meter-wrap { width: 120px; height: 8px; border-radius: 999px; background: var(--bg-panel); border: 1px solid var(--border); overflow: hidden; }
  .meter-fill { height: 100%; background: var(--sage-accent); transition: width 70ms linear; }
  .share-preview { display: flex; align-items: center; gap: 10px; }
  .share-preview img { width: 140px; max-height: 82px; object-fit: cover; border-radius: 8px; border: 1px solid var(--border-strong); }
  .context-bar { background: var(--bg-elevated); border: 1px solid var(--border); border-radius: var(--radius-sm); padding: 8px 12px; }
  .ctx-toggle { background: none; border: none; color: var(--text-muted); font-size: 12.5px; padding: 0; }
  .ctx-list { display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
  .ctx-item { display: flex; align-items: center; gap: 8px; font-size: 12.5px; }
  .messages { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; padding-right: 4px; }
  .empty { max-width: 680px; }
  .msg { padding: 12px 14px; border-radius: var(--radius); border: 1px solid var(--border); background: var(--bg-elevated); }
  .msg.user { border-color: var(--sage-accent-border); background: var(--sage-accent-soft); }
  .msg.draft { opacity: 0.88; border-style: dashed; }
  .msg-meta { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; font-size: 12px; }
  .copy-btn { margin-left: auto; background: none; border: none; padding: 0 4px; }
  .msg-body { white-space: pre-wrap; word-break: break-word; }
  .approval-card { display: flex; flex-direction: column; gap: 10px; border-color: rgba(240, 180, 73, 0.5); }
  .preview-box { margin: 0; padding: 8px 10px; background: var(--bg-panel); border-radius: var(--radius-sm); white-space: pre-wrap; font-size: 12.5px; }
  .tool-menu { max-height: 200px; overflow-y: auto; padding: 10px; }
  .tool-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 6px; }
  .tool-chip { display: flex; justify-content: space-between; align-items: center; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-sm); padding: 6px 8px; text-align: left; }
  .tool-chip:hover { border-color: var(--sage-accent); }
  .composer { display: flex; gap: 8px; align-items: center; }
</style>
