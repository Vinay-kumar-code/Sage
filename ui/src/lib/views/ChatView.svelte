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
    routeLabel: string;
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
    onOpenScreenPicker: () => void;
  }

  let {
    messages,
    workspace,
    privateMode,
    controlMode,
    routeLabel,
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
    onOpenScreenPicker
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
      <span class="badge badge-accent">{localOnly ? 'Local only' : routeLabel}</span>
      <span class="badge">{controlMode === 'execute' ? 'Execute' : controlMode === 'guide' ? 'Guide only' : 'Observe'}</span>
    </div>
    <div class="row-wrap">
      <div class="seg" role="group" aria-label="Control mode">
        <button class="btn btn-sm" class:btn-primary={controlMode === 'observe'} onclick={() => onSetControlMode('observe')}>Observe</button>
        <button class="btn btn-sm" class:btn-primary={controlMode === 'guide'} onclick={() => onSetControlMode('guide')}>Guide</button>
        <button class="btn btn-sm" class:btn-primary={controlMode === 'execute'} onclick={() => onSetControlMode('execute')}>Execute</button>
      </div>
      <button class="btn btn-sm" onclick={onOpenScreenPicker} disabled={localOnly} title={localOnly ? 'Disabled in Local only mode' : 'Share a window or frame'}>
        <Icon name="screen" size={14} /> Screen
      </button>
      <button class="btn btn-sm" class:btn-primary={privateMode} onclick={onTogglePrivate}>
        <Icon name="shield" size={14} /> {privateMode ? 'Private ON' : 'Private'}
      </button>
      <button class="btn btn-sm" onclick={onClear}>Clear</button>
    </div>
  </header>

  {#if !privateMode && memories.length > 0}
    <div class="context-bar">
      <button class="ctx-toggle" onclick={() => (showContext = !showContext)}>
        Included in this answer: {memories.filter((m) => !excludedMemoryIds.includes(m.id)).length} of {memories.length} workspace memories {showContext ? '▾' : '▸'}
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
    {#if messages.length === 0}
      <div class="empty card">
        <div style="font-weight:600; margin-bottom:6px;">Ask Sage or try a local offline command</div>
        <p class="muted" style="margin:0 0 12px;">
          Timers, math, system status, notes, widgets, and shortcuts work without a cloud account or API keys.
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
      placeholder="Ask Sage or type / for tools (Up/Down for history)"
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
  .context-bar { background: var(--bg-elevated); border: 1px solid var(--border); border-radius: var(--radius-sm); padding: 8px 12px; }
  .ctx-toggle { background: none; border: none; color: var(--text-muted); font-size: 12.5px; padding: 0; }
  .ctx-list { display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
  .ctx-item { display: flex; align-items: center; gap: 8px; font-size: 12.5px; }
  .messages { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; padding-right: 4px; }
  .empty { max-width: 680px; }
  .msg { padding: 12px 14px; border-radius: var(--radius); border: 1px solid var(--border); background: var(--bg-elevated); }
  .msg.user { border-color: var(--sage-accent-border); background: var(--sage-accent-soft); }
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
