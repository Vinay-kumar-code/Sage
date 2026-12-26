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
    'Start a 25-minute timer',
    '/stopwatch Deep work',
    '/pomodoro 25/5',
    '/202020',
    'sqrt(144) + 25 * 4',
    '/status'
  ];
</script>

<div class="chat-shell">
  <header class="chat-head card">
    <div class="row-wrap">
      <h2 style="margin:0; font-size:17px;">{privateMode ? 'Private chat' : workspace}</h2>
      <span class="badge" class:badge-accent={liveActive}>
        {localOnly ? 'Offline' : liveActive ? `Live · ${liveModel}` : liveModel}
      </span>
      <button
        type="button"
        class="badge"
        class:badge-accent={controlMode === 'default'}
        onclick={() => onSetControlMode('default')}
        title="Default mode keeps Observe, Guide, and Execute tools active together"
      >
        {controlMode === 'default' ? 'Unified · Observe / Guide / Execute' : `Mode: ${controlMode} (click for Default)`}
      </button>
    </div>

    <div class="row-wrap">
      <button
        class="btn btn-sm btn-pill"
        class:btn-danger={liveActive}
        class:btn-primary={!liveActive}
        onclick={onToggleLive}
        disabled={localOnly || liveConnecting}
        title="Global shortcut: Alt+J"
      >
        <Icon name={liveActive ? 'stop' : 'mic'} size={13} />
        {liveConnecting ? 'Connecting…' : liveActive ? 'End Live (Alt+J)' : 'Start Live (Alt+J)'}
      </button>

      {#if liveActive}
        <button class="btn btn-sm btn-pill" class:btn-danger={micMuted} onclick={onToggleMute}>
          <Icon name={micMuted ? 'mic-off' : 'mic'} size={13} />
          {micMuted ? 'Unmute' : 'Mute'}
        </button>
      {/if}

      <button
        class="btn btn-sm btn-pill"
        class:btn-danger={sharingActive}
        onclick={onToggleScreenShare}
        disabled={localOnly}
        title="Stream screen frames (1 FPS JPEG) to Gemini Live"
      >
        <Icon name="screen" size={13} />
        {sharingActive ? 'Stop share' : 'Share'}
      </button>

      <button class="btn btn-sm btn-pill" class:btn-primary={privateMode} onclick={onTogglePrivate}>
        <Icon name="shield" size={13} /> {privateMode ? 'Private ON' : 'Private'}
      </button>
      <button class="btn btn-sm btn-pill" onclick={onClear}>Clear</button>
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
              {micMuted ? 'Mic muted' : 'Streaming 16 kHz PCM'} · {sharingActive ? 'Screen share active (1 FPS JPEG)' : 'Screen share off'} · Alt+J to toggle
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
          <div class="subtle">Streaming live frames to {liveModel}</div>
        </div>
      {/if}
    </div>
  {/if}

  {#if !privateMode && memories.length > 0}
    <div class="context-bar card-subtle">
      <button class="ctx-toggle" onclick={() => (showContext = !showContext)}>
        Workspace memories: {memories.filter((m) => !excludedMemoryIds.includes(m.id)).length} of {memories.length} active {showContext ? '▾' : '▸'}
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
        <div class="row" style="gap:8px; margin-bottom:6px;">
          <span class="hero-orb"></span>
          <strong style="font-size:16px;">Ready in unified Default mode</strong>
        </div>
        <p class="muted" style="margin:0 0 14px;">
          Press <kbd class="kbd">Alt+J</kbd> anywhere to start Gemini Live voice with screen sharing, observe, highlight, and computer control active together. Or launch any timer below.
        </p>
        <div class="row-wrap">
          {#each quickPrompts as p}
            <button class="btn btn-sm btn-pill" onclick={() => onSend(p)}>{p}</button>
          {/each}
        </div>
      </div>
    {/if}

    {#each messages as msg}
      <article class="msg" class:user={msg.role === 'user'} class:sys={msg.role === 'system'}>
        <div class="msg-meta">
          <strong>{msg.role === 'user' ? 'You' : msg.role === 'system' ? 'Action' : 'Sage'}</strong>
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
      <div class="subtle" style="margin-bottom:6px;">Local & connected commands</div>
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

  <form class="composer card" onsubmit={(e) => { e.preventDefault(); submit(); }}>
    <button type="button" class="btn btn-sm btn-pill" onclick={() => (showTools = !showTools)} title="Browse commands">/</button>
    <input
      class="composer-input"
      placeholder={liveActive ? 'Type into live session, or press Alt+J to end voice' : 'Command Sage (/timer, /stopwatch, /pomodoro, /202020) or Alt+J for voice'}
      bind:value={draft}
      onkeydown={onKeydown}
      disabled={sending}
      aria-label="Message Sage"
    />
    <button
      type="button"
      class="btn btn-sm btn-pill"
      class:btn-danger={liveActive}
      onclick={onToggleLive}
      disabled={localOnly || liveConnecting}
      title="Toggle Gemini Live voice (Alt+J)"
    >
      <Icon name={liveActive ? 'stop' : 'mic'} size={14} />
    </button>
    <button type="submit" class="btn btn-primary btn-sm btn-pill" disabled={sending || !draft.trim()}>
      {sending ? '…' : 'Send'}
    </button>
  </form>
</div>

<style>
  .chat-shell { display: flex; flex-direction: column; height: 100%; gap: 10px; }
  .chat-head { display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 10px; padding: 11px 14px; }
  .live-strip { display: flex; flex-direction: column; gap: 10px; padding: 10px 14px; border-color: var(--sage-accent-border); box-shadow: var(--shadow-sm), var(--shadow-glow); }
  .live-dot { width: 10px; height: 10px; border-radius: 50%; background: var(--sage-accent); box-shadow: 0 0 12px var(--sage-accent); }
  .hero-orb { width: 12px; height: 12px; border-radius: 50%; background: var(--sage-accent); box-shadow: 0 0 16px var(--sage-accent); }
  .kbd { padding: 1px 6px; border-radius: 6px; border: 1px solid var(--border-strong); background: var(--bg-panel); font-family: "Cascadia Code", monospace; font-size: 11.5px; }
  .meter-wrap { width: 124px; height: 7px; border-radius: 999px; background: var(--bg-panel); border: 1px solid var(--border); overflow: hidden; }
  .meter-fill { height: 100%; background: linear-gradient(90deg, var(--sage-accent), var(--sage-accent-hover)); transition: width 70ms linear; }
  .share-preview { display: flex; align-items: center; gap: 10px; }
  .share-preview img { width: 140px; max-height: 82px; object-fit: cover; border-radius: 10px; border: 1px solid var(--border-strong); }
  .context-bar { padding: 8px 12px; }
  .ctx-toggle { background: none; border: none; color: var(--text-muted); font-size: 12px; padding: 0; }
  .ctx-list { display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
  .ctx-item { display: flex; align-items: center; gap: 8px; font-size: 12.2px; }
  .messages { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; padding-right: 4px; }
  .empty { max-width: 720px; margin: 12px 0; }
  .msg {
    padding: 12px 15px;
    border-radius: 16px;
    border: 1px solid var(--border);
    background: var(--bg-elevated);
    backdrop-filter: var(--glass-blur-sm);
    box-shadow: var(--shadow-sm);
  }
  .msg.user { border-color: var(--sage-accent-border); background: var(--sage-accent-soft); }
  .msg.sys { padding: 8px 13px; background: var(--bg-panel); font-size: 12.2px; color: var(--text-muted); }
  .msg.draft { opacity: 0.9; border-style: dashed; }
  .msg-meta { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; font-size: 11.8px; }
  .copy-btn { margin-left: auto; background: none; border: none; padding: 0 4px; }
  .msg-body { white-space: pre-wrap; word-break: break-word; }
  .approval-card { display: flex; flex-direction: column; gap: 10px; border-color: rgba(244, 190, 88, 0.5); }
  .preview-box { margin: 0; padding: 8px 10px; background: var(--bg-panel); border-radius: var(--radius-sm); white-space: pre-wrap; font-size: 12.2px; }
  .tool-menu { max-height: 200px; overflow-y: auto; padding: 10px; }
  .tool-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 6px; }
  .tool-chip { display: flex; justify-content: space-between; align-items: center; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 10px; padding: 6px 9px; text-align: left; }
  .tool-chip:hover { border-color: var(--sage-accent); }
  .composer { display: flex; gap: 8px; align-items: center; padding: 7px 10px; border-radius: 999px; }
  .composer-input { flex: 1; background: transparent; border: 0; outline: none; color: var(--text); padding: 4px 6px; }
</style>
