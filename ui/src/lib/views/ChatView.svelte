<script lang="ts">
  import { tick } from 'svelte';
  import type {
    ApprovalRequest,
    AuditEntry,
    ChatMessage,
    ChatSession,
    ControlMode,
    DictationRecord,
    DictationStats,
    MemoryEntry,
    ShortcutBindings,
    ToolExecutionMode
  } from '../types';
  import Icon from '../components/Icon.svelte';
  import MessageContent from '../components/MessageContent.svelte';

  interface Props {
    shortcuts: ShortcutBindings;
    toolMode: ToolExecutionMode;
    dictation: import('../types').DictationStatus;
    dictating: boolean;
    dictations: DictationRecord[];
    dictationStats: DictationStats;
    sessions: ChatSession[];
    activeSessionId: string;
    sessionAudit: AuditEntry[];
    onSelectSession: (id: string) => void;
    onNewSession: () => void;
    onDeleteSession: (id: string) => void;
    onRefreshSessionAudit: () => void;
    onToggleToolMode: () => void;
    onDictate: () => void;
    onTranslate: () => void;
    onCancelDictation: () => void;
    onSearchDictations: (query: string) => void;
    onDeleteDictation: (id: string) => void;
    onClearDictations: () => void;
    onExportDictations: () => void;
    onInspect: () => void;
    messages: ChatMessage[];
    workspace: string;
    privateMode: boolean;
    controlMode: ControlMode;
    liveModel: string;
    liveActive: boolean;
    liveConnecting: boolean;
    micConnected: boolean;
    micMuted: boolean;
    micLevel: number;
    sharingActive: boolean;
    screenPreviewUrl: string;
    liveInputDraft: string;
    liveOutputDraft: string;
    localOnly: boolean;
    memoryLimit: number;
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
    shortcuts,
    toolMode,
    dictation,
    dictating,
    dictations,
    dictationStats,
    sessions,
    activeSessionId,
    sessionAudit,
    onSelectSession,
    onNewSession,
    onDeleteSession,
    onRefreshSessionAudit,
    onToggleToolMode,
    onDictate,
    onTranslate,
    onCancelDictation,
    onSearchDictations,
    onDeleteDictation,
    onClearDictations,
    onExportDictations,
    onInspect,
    messages,
    workspace,
    privateMode,
    controlMode,
    liveModel,
    liveActive,
    liveConnecting,
    micConnected,
    micMuted,
    micLevel,
    sharingActive,
    screenPreviewUrl,
    liveInputDraft,
    liveOutputDraft,
    localOnly,
    memoryLimit,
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
  let showDictHistory = $state(false);
  let showSessions = $state(false);
  let showAuditPanel = $state(false);
  let showSearch = $state(false);
  let msgQuery = $state('');
  let dictSearch = $state('');
  let auditQuery = $state('');
  let auditFilter: 'all' | 'ok' | 'blocked' = $state('all');
  let expandedAuditId = $state<string | null>(null);
  let editDrafts: Record<string, string> = $state({});
  let copyFeedback = $state('');
  let messagesEl: HTMLDivElement | undefined = $state();
  let composerEl: HTMLTextAreaElement | undefined = $state();
  let nearBottom = $state(true);

  let activeSessionTitle = $derived(
    privateMode
      ? 'Private chat'
      : sessions.find((s) => s.id === activeSessionId)?.title || workspace
  );

  let filteredMessages = $derived.by(() => {
    const q = msgQuery.trim().toLowerCase();
    if (!q) return messages;
    return messages.filter(
      (m) => m.content.toLowerCase().includes(q) || (m.route?.toLowerCase().includes(q) ?? false)
    );
  });

  let filteredAudit = $derived.by(() => {
    const q = auditQuery.trim().toLowerCase();
    return sessionAudit.filter((a) => {
      if (auditFilter === 'ok' && a.status !== 'ok' && a.status !== 'allowed') return false;
      if (auditFilter === 'blocked' && (a.status === 'ok' || a.status === 'allowed')) return false;
      if (!q) return true;
      return (
        a.action.toLowerCase().includes(q) ||
        a.summary.toLowerCase().includes(q) ||
        a.decision.toLowerCase().includes(q)
      );
    });
  });

  let blockedCount = $derived(
    sessionAudit.filter((a) => a.status !== 'ok' && a.status !== 'allowed').length
  );

  function autoSizeComposer() {
    if (!composerEl) return;
    composerEl.style.height = 'auto';
    composerEl.style.height = `${Math.min(composerEl.scrollHeight, 140)}px`;
  }

  function handleScroll() {
    if (!messagesEl) return;
    const dist = messagesEl.scrollHeight - messagesEl.scrollTop - messagesEl.clientHeight;
    nearBottom = dist < 80;
  }

  async function jumpToLatest() {
    await tick();
    if (messagesEl) {
      messagesEl.scrollTop = messagesEl.scrollHeight;
      nearBottom = true;
    }
  }

  $effect(() => {
    // Track message count and live drafts to scroll gently when already following the bottom.
    void messages.length;
    void liveInputDraft;
    void liveOutputDraft;
    if (nearBottom) {
      tick().then(() => {
        if (messagesEl) messagesEl.scrollTop = messagesEl.scrollHeight;
      });
    }
  });

  function submit() {
    const trimmed = draft.trim();
    if (!trimmed || sending) return;
    history = [trimmed, ...history.slice(0, 49)];
    historyIdx = -1;
    draft = '';
    if (composerEl) composerEl.style.height = 'auto';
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
      tick().then(autoSizeComposer);
    } else if (e.key === 'ArrowDown' && historyIdx >= 0) {
      e.preventDefault();
      historyIdx -= 1;
      draft = historyIdx < 0 ? '' : history[historyIdx];
      tick().then(autoSizeComposer);
    } else if (e.key === 'Escape') {
      showTools = false;
      showSearch = false;
    }
  }

  async function copyText(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copyFeedback = 'Copied to clipboard';
    } catch {
      copyFeedback = 'Select the text and press Ctrl+C';
    }
    window.setTimeout(() => { copyFeedback = ''; }, 2400);
  }

  function fmtTime(iso: string): string {
    try {
      return new Date(iso).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    } catch {
      return '';
    }
  }

  const quickPrompts = [
    { label: 'Focus for 25 min', icon: 'timer', text: 'Start a 25-minute timer' },
    { label: 'Start stopwatch', icon: 'play', text: '/stopwatch Deep work' },
    { label: 'Pomodoro', icon: 'flame', text: '/pomodoro 25/5' },
    { label: 'Eye care', icon: 'eye', text: '/202020' },
    { label: 'System status', icon: 'cursor', text: '/status' }
  ];
</script>

<div class="chat-shell">
  <header class="chat-head card">
    <div class="row-wrap" style="gap:7px;">
      <button
        type="button"
        class={['btn btn-sm btn-pill', { 'btn-primary': showSessions }]}
        onclick={() => { showSessions = !showSessions; }}
        title="Switch saved conversations"
      >
        <Icon name="history" size={13} />
        <span class="head-title">{activeSessionTitle}</span>
      </button>

      <button
        type="button"
        class={['badge tool-mode-badge', { 'turbo': toolMode === 'turbo' }]}
        onclick={onToggleToolMode}
        title={toolMode === 'turbo' ? 'Turbo mode: tool calls run immediately without prompts. Click for Normal.' : 'Normal mode: sensitive tools ask consent. Click for Turbo.'}
      >
        {#if toolMode === 'turbo'}<Icon name="bolt" size={11} />{/if}
        {toolMode === 'turbo' ? 'TURBO' : 'Normal'}
      </button>

      <span class={['badge', { 'badge-accent': liveActive }]}>
        {localOnly ? 'Offline' : liveActive ? `Live · ${liveModel}` : liveModel}
      </span>

      {#if controlMode !== 'default'}
        <button
          type="button"
          class="badge"
          onclick={() => onSetControlMode('default')}
          title="Click to return to unified Default mode"
        >
          {controlMode} → Default
        </button>
      {/if}
    </div>

    <div class="row-wrap" style="gap:6px;">
      <button
        class={['btn btn-sm btn-pill', { 'btn-primary': showAuditPanel }]}
        onclick={() => { showAuditPanel = !showAuditPanel; if (showAuditPanel) onRefreshSessionAudit(); }}
        title="Inspect tool calls used in this conversation only"
      >
        <Icon name="wrench" size={13} />
        Tools ({sessionAudit.length})
        {#if blockedCount > 0}<span class="dot-warn" aria-label={`${blockedCount} blocked or failed`}></span>{/if}
      </button>

      <button
        class={['btn btn-sm btn-pill', { 'btn-primary': showSearch }]}
        onclick={() => { showSearch = !showSearch; if (!showSearch) msgQuery = ''; }}
        title="Search messages in this conversation"
        aria-label="Search conversation"
      >
        <Icon name="search" size={13} />
      </button>

      <button
        class={['btn btn-sm btn-pill', { 'btn-primary': showDictHistory }]}
        onclick={() => { showDictHistory = !showDictHistory; if (showDictHistory) onSearchDictations(dictSearch); }}
        title="Dictation history and stats"
      >
        <Icon name="dictate" size={13} />
        {dictationStats.totalRecords > 0 ? dictationStats.totalRecords : 'Dictations'}
      </button>

      <button
        class={['btn btn-sm btn-pill', { 'btn-danger': liveActive, 'btn-primary': !liveActive }]}
        onclick={onToggleLive}
        disabled={localOnly || dictating}
        title={shortcuts.voiceToggle}
      >
        <Icon name={liveActive ? 'stop' : 'mic'} size={13} />
        {liveConnecting ? 'Cancel' : liveActive ? 'End Live' : 'Voice'}
      </button>

      <button
        class={['btn btn-sm btn-pill', { 'btn-primary': dictating }]}
        onclick={onDictate}
        disabled={localOnly || liveActive || liveConnecting || dictation.phase === 'processing'}
        title={shortcuts.dictation}
      >
        <Icon name={dictating ? 'stop' : 'dictate'} size={13} />
      </button>

      {#if !dictating}
        <button
          class="btn btn-sm btn-pill"
          onclick={onTranslate}
          disabled={localOnly || liveActive || liveConnecting || dictation.phase === 'processing'}
          title={'Live translate · ' + shortcuts.translateDictation}
          aria-label="Translate speech"
        >
          <Icon name="globe" size={13} />
        </button>
      {/if}

      {#if liveActive || micMuted}
        <button class={['btn btn-sm btn-pill', { 'btn-danger': micMuted }]} onclick={onToggleMute} title={micMuted ? 'Unmute mic' : 'Mute mic'}>
          <Icon name={micMuted ? 'mic-off' : 'mic'} size={13} />
        </button>
      {/if}

      <button
        class={['btn btn-sm btn-pill', { 'btn-danger': sharingActive }]}
        onclick={onToggleScreenShare}
        disabled={localOnly || dictating}
        title="Toggle native full-screen share (changed frames every 2s)"
      >
        <Icon name="screen" size={13} />
        {sharingActive ? 'Stop' : 'Share'}
      </button>

      {#if !sharingActive}
        <button class="btn btn-sm btn-pill" onclick={onInspect} disabled={localOnly || dictating} title="Capture & send one full-screen frame now">
          Snap
        </button>
      {/if}

      <button class={['btn btn-sm btn-pill', { 'btn-primary': privateMode }]} onclick={onTogglePrivate} title="Chat messages and tool history stay in memory. Dictations, saved notes and external actions are separate.">
        <Icon name="shield" size={13} />
      </button>

      <button class="btn btn-sm btn-pill" onclick={onClear} title="Clear messages and tool log for this conversation">
        <Icon name="trash" size={13} />
      </button>
    </div>
  </header>

  {#if showSessions}
    <section class="card sub-drawer">
      <div class="row-wrap" style="justify-content:space-between;">
        <strong>Saved conversations ({sessions.length})</strong>
        <div class="row" style="gap:6px;">
          <button class="btn btn-sm btn-primary" onclick={() => { onNewSession(); showSessions = false; }}>
            <Icon name="plus" size={12} /> New
          </button>
          <button class="btn btn-sm" onclick={() => (showSessions = false)}>Close</button>
        </div>
      </div>
      <div class="sess-list">
        {#if sessions.length === 0}
          <div class="subtle">No saved conversations yet. Start a voice session or send a command.</div>
        {:else}
          {#each sessions as s (s.id)}
            <div class={['sess-item', { 'active': s.id === activeSessionId && !privateMode }]}>
              <button
                type="button"
                class="sess-select"
                onclick={() => { onSelectSession(s.id); showSessions = false; }}
              >
                <strong class="sess-title">{s.title || 'Untitled conversation'}</strong>
                <span class="subtle">{s.workspace} · {new Date(s.updatedAt).toLocaleString()}</span>
              </button>
              <button
                type="button"
                class="btn btn-sm btn-danger"
                aria-label={`Delete conversation ${s.title}`}
                onclick={() => onDeleteSession(s.id)}
              >
                <Icon name="trash" size={12} />
              </button>
            </div>
          {/each}
        {/if}
      </div>
    </section>
  {/if}

  {#if showSearch}
    <div class="card search-bar row">
      <Icon name="search" size={14} />
      <input
        class="composer-input"
        placeholder="Filter messages in this conversation…"
        bind:value={msgQuery}
      />
      {#if msgQuery}
        <span class="subtle">{filteredMessages.length}/{messages.length}</span>
        <button class="btn btn-sm" onclick={() => (msgQuery = '')}>Clear</button>
      {/if}
    </div>
  {/if}

  {#if copyFeedback}<div class="subtle" role="status" style="padding:0 4px;">{copyFeedback}</div>{/if}

  {#if dictating || dictation.preview || dictation.phase === 'error'}
    <section class="card transcript" aria-live="polite">
      <div class="row-wrap">
        <Icon name="dictate" size={16} />
        <strong>{dictation.message}</strong>
        {#if dictating}
          <meter min="0" max="1" value={micLevel} aria-label="Microphone level"></meter>
          <button class="btn btn-sm btn-pill" onclick={onCancelDictation}>Cancel</button>
        {:else if dictation.preview}
          <button class="btn btn-sm btn-pill" onclick={() => copyText(dictation.preview)}>Copy</button>
          <button class="btn btn-sm btn-pill" onclick={() => { draft = dictation.preview; tick().then(autoSizeComposer); }}>Use</button>
        {/if}
      </div>
      {#if dictation.preview}<div class="dict-text">{dictation.preview}</div>{/if}
    </section>
  {/if}

  {#if showDictHistory}
    <section class="card dict-history">
      <div class="row-wrap" style="justify-content:space-between;">
        <div class="row-wrap" style="gap:8px;">
          <strong>Dictation History</strong>
          <span class="badge badge-accent">{dictationStats.totalRecords} clips · {dictationStats.totalWords} words</span>
          {#if dictationStats.avgWpm > 0}<span class="badge">{dictationStats.avgWpm} WPM avg</span>{/if}
          <span class="badge">{dictationStats.insertedCount} inserted</span>
        </div>
        <div class="row-wrap">
          <button class="btn btn-sm" onclick={onExportDictations} disabled={dictations.length === 0}>Export JSON</button>
          <button class="btn btn-sm btn-danger" onclick={onClearDictations} disabled={dictations.length === 0}>Clear all</button>
          <button class="btn btn-sm" onclick={() => (showDictHistory = false)}>Close</button>
        </div>
      </div>
      <div class="row">
        <input
          class="input"
          placeholder="Search transcripts (literal text)…"
          bind:value={dictSearch}
          oninput={(e) => onSearchDictations(e.currentTarget.value)}
        />
      </div>
      <div class="dict-list">
        {#if dictations.length === 0}
          <div class="subtle" style="padding:10px 4px;">No saved transcripts yet. Press {shortcuts.dictation} to dictate or {shortcuts.translateDictation} to translate.</div>
        {:else}
          {#each dictations as item (item.id)}
            <article class="dict-item">
              <div class="row-wrap" style="justify-content:space-between; font-size:11.5px;">
                <div class="row-wrap" style="gap:6px;">
                  <span class="badge">{item.mode.toUpperCase()}{item.targetLang ? ` → ${item.targetLang}` : ''}</span>
                  <span class="subtle">{new Date(item.createdAt).toLocaleString()}</span>
                  <span class="subtle">{item.wordCount} words · {(item.durationMs / 1000).toFixed(1)}s</span>
                  <span class="badge">{item.inserted ? 'Inserted' : 'Saved'}</span>
                </div>
                <div class="row-wrap" style="gap:4px;">
                  <button class="btn btn-sm" onclick={() => copyText(item.text)}>Copy</button>
                  <button class="btn btn-sm" onclick={() => { draft = item.text; showDictHistory = false; tick().then(autoSizeComposer); }}>Use</button>
                  <button class="btn btn-sm btn-danger" onclick={() => onDeleteDictation(item.id)}>Delete</button>
                </div>
              </div>
              <div class="dict-item-body">{item.text}</div>
            </article>
          {/each}
        {/if}
      </div>
    </section>
  {/if}

  {#if liveActive || sharingActive}
    <div class="card live-strip">
      <div class="row-wrap" style="justify-content:space-between; width:100%;">
        <div class="row" style="gap:10px;">
          <span class="live-dot"></span>
          <div>
            <strong>{liveActive ? 'Gemini Live connected' : 'Screen sharing active'}</strong>
            <div class="subtle">
              {!micConnected ? 'Mic off' : micMuted ? 'Mic muted' : 'Streaming 16 kHz PCM'} · {sharingActive ? 'Full-screen share active (2s dedup)' : 'Screen share off'} · {shortcuts.voiceToggle}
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
          <div class="subtle">Streaming full-screen frames to {liveModel}</div>
        </div>
      {/if}
    </div>
  {/if}

  {#if !privateMode && memories.length > 0}
    <div class="context-bar card-subtle">
      <button class="ctx-toggle" onclick={() => (showContext = !showContext)}>
        Workspace memories · {Math.min(memoryLimit, memories.filter((m) => !excludedMemoryIds.includes(m.id)).length)} of {memories.length} included {showContext ? '▾' : '▸'}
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

  <div class={['workspace-split', { 'with-audit': showAuditPanel }]}>
    <div class="messages-wrap">
      <div class="messages" bind:this={messagesEl} onscroll={handleScroll} aria-live="polite">
        {#if filteredMessages.length === 0 && !liveInputDraft && !liveOutputDraft && !dictating && !dictation.preview}
          {#if msgQuery.trim()}
            <div class="card-subtle" style="text-align:center; margin:auto; padding:24px;">
              No messages match <strong>“{msgQuery}”</strong>.
            </div>
          {:else}
            <section class="welcome">
              <div class="halo" aria-hidden="true">
                <div class="signal">
                  {#each [9, 16, 26, 17, 35, 49, 29, 18, 40, 28, 17, 23, 11] as height}
                    <i style:height={height + 'px'}></i>
                  {/each}
                </div>
              </div>
              <h1>{liveActive ? 'Listening' : 'Conversation & Tool Inspector'}</h1>
              {#if localOnly}
                <p>Offline mode active. Local commands still run immediately.</p>
              {:else if liveActive}
                <p>{micMuted ? 'Your microphone is muted.' : 'Speak naturally or open Tools above to watch every call live.'}</p>
              {:else}
                <p>
                  AI voice <kbd class="kbd">{shortcuts.voiceToggle}</kbd>
                  <span>·</span>
                  Dictate <kbd class="kbd">{shortcuts.dictation}</kbd>
                  <span>·</span>
                  Translate <kbd class="kbd">{shortcuts.translateDictation}</kbd>
                </p>
              {/if}
              <div class="quick">
                {#each quickPrompts as p}
                  <button class="btn btn-pill" onclick={() => onSend(p.text)}><Icon name={p.icon} size={15} />{p.label}</button>
                {/each}
              </div>
            </section>
          {/if}
        {/if}

        {#each filteredMessages as msg (msg.id)}
          <article class={['msg', { 'user': msg.role === 'user', 'sys': msg.role === 'system' || msg.role === 'tool' }]}>
            <div class="msg-meta">
              <strong class="role-label">{msg.role === 'user' ? 'You' : msg.role === 'tool' ? 'Tool' : msg.role === 'system' ? 'Action' : 'Sage'}</strong>
              {#if msg.route}
                <span class="badge route-chip">{msg.route}</span>
              {/if}
              <span class="subtle mono">{fmtTime(msg.createdAt)}</span>
              <button class="copy-btn subtle" onclick={() => copyText(msg.content)}>Copy</button>
            </div>
            <MessageContent content={msg.content} onCopy={copyText} />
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

      {#if !nearBottom && messages.length > 0}
        <button type="button" class="jump-btn btn btn-sm btn-pill" onclick={jumpToLatest}>
          <Icon name="arrow-down" size={12} /> Jump to latest
        </button>
      {/if}
    </div>

    {#if showAuditPanel}
      <aside class="card audit-panel" aria-label="Tool calls in this conversation">
        <div class="row-wrap" style="justify-content:space-between;">
          <div>
            <strong>Tool calls</strong>
            <div class="subtle">This conversation only · {privateMode ? 'in-memory' : 'saved'}</div>
          </div>
          <div class="row" style="gap:4px;">
            <button class="btn btn-sm" onclick={onRefreshSessionAudit} title="Refresh">
              <Icon name="refresh" size={12} />
            </button>
            <button class="btn btn-sm" onclick={() => (showAuditPanel = false)} aria-label="Close tool calls panel">
              <Icon name="x" size={12} />
            </button>
          </div>
        </div>

        <input class="input" placeholder="Filter tool name or details…" bind:value={auditQuery} />

        <div class="row-wrap" style="gap:5px;">
          <button class={['btn btn-sm btn-pill', { 'btn-primary': auditFilter === 'all' }]} onclick={() => (auditFilter = 'all')}>All ({sessionAudit.length})</button>
          <button class={['btn btn-sm btn-pill', { 'btn-primary': auditFilter === 'ok' }]} onclick={() => (auditFilter = 'ok')}>OK ({sessionAudit.length - blockedCount})</button>
          <button class={['btn btn-sm btn-pill', { 'btn-danger': auditFilter === 'blocked' }]} onclick={() => (auditFilter = 'blocked')}>Blocked ({blockedCount})</button>
        </div>

        <div class="audit-list">
          {#if filteredAudit.length === 0}
            <div class="subtle" style="padding:12px 4px;">No matching tool calls recorded in this conversation yet.</div>
          {:else}
            {#each filteredAudit as item (item.id)}
              <article class="audit-item">
                <button
                  type="button"
                  class="audit-head"
                  onclick={() => (expandedAuditId = expandedAuditId === item.id ? null : item.id)}
                >
                  <div class="row-wrap" style="gap:5px;">
                    <span class="mono audit-name">{item.action}</span>
                    <span class={['badge', { 'badge-accent': item.status === 'ok' || item.status === 'allowed', 'badge-danger': item.status !== 'ok' && item.status !== 'allowed' && item.status !== 'pending', 'badge-warn': item.status === 'pending' }]}>
                      {item.status}
                    </span>
                  </div>
                  <div class="row-wrap subtle" style="gap:6px; font-size:11px;">
                    <span>{item.source}</span>
                    <span class={item.decision.includes('Turbo') ? 'turbo-txt' : ''}>{item.decision}</span>
                    <span class="mono">{item.durationMs}ms</span>
                    <span class="mono">{fmtTime(item.timestamp)}</span>
                  </div>
                </button>
                {#if expandedAuditId === item.id}
                  <div class="audit-detail">
                    <pre class="preview-box mono">{item.summary || 'No extra details recorded.'}</pre>
                    <button class="btn btn-sm" onclick={() => copyText(`${item.action} (${item.status}, ${item.decision}, ${item.durationMs}ms)\n${item.summary}`)}>
                      <Icon name="copy" size={12} /> Copy details
                    </button>
                  </div>
                {/if}
              </article>
            {/each}
          {/if}
        </div>
      </aside>
    {/if}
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
              composerEl?.focus();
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
    <textarea
      bind:this={composerEl}
      rows="1"
      class="composer-input"
      placeholder={liveActive ? 'Type into Live (Enter to send, Shift+Enter newline)…' : 'Enter sends · Shift+Enter newline · Try /status, /timer, /help'}
      bind:value={draft}
      oninput={autoSizeComposer}
      onkeydown={onKeydown}
      disabled={sending}
      aria-label="Message Sage"
    ></textarea>
    {#if draft.length > 0}
      <span class="subtle mono char-hint">{draft.length}</span>
    {/if}
    <button
      type="button"
      class={['btn btn-sm btn-pill', { 'btn-danger': liveActive }]}
      onclick={onToggleLive}
      disabled={localOnly || dictating}
      title={shortcuts.voiceToggle}
    >
      <Icon name={liveActive ? 'stop' : 'mic'} size={14} />
    </button>
    <button type="submit" class="btn btn-primary btn-sm btn-pill" disabled={sending || !draft.trim()}>
      {sending ? '…' : 'Send'}
    </button>
  </form>
</div>

<style>
  .chat-shell { display: flex; flex-direction: column; flex: 1; min-height: 0; gap: 10px; }
  .chat-head { display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 8px; padding: 9px 12px; }
  .head-title { max-width: 190px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tool-mode-badge { cursor: pointer; font-weight: 700; }
  .tool-mode-badge.turbo {
    background: var(--warn-soft);
    border-color: rgba(244, 190, 88, 0.65);
    color: var(--warn);
  }
  .dot-warn {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--warn);
    display: inline-block;
  }

  .sub-drawer { display: flex; flex-direction: column; gap: 8px; padding: 11px 13px; max-height: 240px; }
  .sess-list { display: flex; flex-direction: column; gap: 5px; overflow-y: auto; max-height: 170px; }
  .sess-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--bg-panel);
  }
  .sess-item.active { border-color: var(--sage-accent-border); background: var(--sage-accent-soft); }
  .sess-select {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    padding: 0;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sess-title { font-size: 12.6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .search-bar { padding: 7px 12px; border-radius: 999px; }

  .transcript { border-color: var(--sage-accent-border); background: linear-gradient(105deg, var(--sage-accent-soft), var(--bg-panel)); padding: 10px 14px; }
  .transcript strong { flex: 1; }
  .dict-text { margin-top: 6px; line-height: 1.5; white-space: pre-wrap; overflow: auto; max-height: 110px; overflow-wrap: anywhere; user-select: text; }
  .dict-history { max-height: 290px; display: flex; flex-direction: column; gap: 10px; padding: 12px 14px; border-color: var(--sage-accent-border); }
  .dict-list { overflow-y: auto; display: flex; flex-direction: column; gap: 8px; max-height: 185px; padding-right: 4px; }
  .dict-item { padding: 9px 11px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 12px; display: flex; flex-direction: column; gap: 6px; }
  .dict-item-body { white-space: pre-wrap; overflow-wrap: anywhere; font-size: 12.8px; line-height: 1.5; user-select: text; }

  .live-strip { display: flex; flex-direction: column; gap: 8px; padding: 9px 13px; border-color: var(--sage-accent-border); box-shadow: var(--shadow-sm), var(--shadow-glow); }
  .live-dot { width: 10px; height: 10px; border-radius: 50%; background: var(--sage-accent); box-shadow: 0 0 12px var(--sage-accent); }
  .meter-wrap { width: 120px; height: 7px; border-radius: 999px; background: var(--bg-panel); border: 1px solid var(--border); overflow: hidden; }
  .meter-fill { height: 100%; background: linear-gradient(90deg, var(--sage-accent), var(--sage-accent-hover)); transition: width 70ms linear; }
  .share-preview { display: flex; align-items: center; gap: 10px; }
  .share-preview img { width: 136px; max-height: 80px; object-fit: cover; border-radius: 10px; border: 1px solid var(--border-strong); }

  .context-bar { padding: 7px 12px; }
  .ctx-toggle { background: none; border: none; color: var(--text-muted); font-size: 12px; padding: 0; }
  .ctx-list { max-height: 150px; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
  .ctx-item { display: flex; align-items: center; gap: 8px; font-size: 12.2px; }

  .workspace-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr;
    gap: 10px;
  }
  .workspace-split.with-audit {
    grid-template-columns: minmax(0, 1fr) 330px;
  }
  @media (max-width: 980px) {
    .workspace-split.with-audit {
      grid-template-columns: 1fr;
      grid-template-rows: minmax(0, 1fr) 260px;
    }
  }

  .messages-wrap { position: relative; min-height: 0; display: flex; flex-direction: column; }
  .messages { flex: 1; min-height: 100px; overflow-y: auto; display: flex; flex-direction: column; gap: 9px; padding-right: 4px; }
  .jump-btn {
    position: absolute;
    bottom: 10px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 5;
    box-shadow: var(--shadow);
  }

  .audit-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    min-height: 0;
    overflow: hidden;
    border-color: var(--sage-accent-border);
  }
  .audit-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 7px; padding-right: 2px; }
  .audit-item {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg-panel);
    overflow: hidden;
  }
  .audit-head {
    width: 100%;
    text-align: left;
    background: transparent;
    border: 0;
    padding: 8px 9px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .audit-name { font-size: 12px; font-weight: 650; word-break: break-all; }
  .turbo-txt { color: var(--warn); font-weight: 600; }
  .audit-detail {
    padding: 0 9px 9px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-top: 1px solid var(--border);
  }

  .welcome { text-align: center; margin: auto; padding: 20px 0; isolation: isolate; }
  .halo { display: grid; place-items: center; position: relative; }
  .halo::before { content: ""; position: absolute; z-index: -1; width: 100%; height: 280px; background: radial-gradient(ellipse, var(--sage-accent-soft), transparent 66%); }
  .signal {
    display: flex; align-items: center; justify-content: center; gap: 4px; width: 100px; height: 100px; border-radius: 50%;
    background: linear-gradient(135deg, var(--sage-accent-soft), var(--bg-elevated));
    border: 1px solid var(--sage-accent-border);
    box-shadow: inset 2px 3px 12px var(--sage-accent-soft), 0 0 0 9px rgba(var(--sage-accent-rgb), 0.04), 0 0 0 20px rgba(var(--sage-accent-rgb), 0.025);
  }
  .signal i { width: 2.5px; border-radius: 4px; background: linear-gradient(var(--sage-accent-hover), var(--sage-accent)); box-shadow: 0 0 9px var(--sage-accent-focus); }
  .welcome h1 { margin: 26px auto 8px; font-size: clamp(20px, 2.5vw, 30px); letter-spacing: -0.04em; font-weight: 620; }
  .welcome p { margin: 0; line-height: 2; color: var(--text-muted); font-size: 13px; }
  .welcome p span { padding: 0 4px; }
  .quick { display: flex; justify-content: center; flex-wrap: wrap; gap: 7px; max-width: 540px; margin: 20px auto 0; }
  .quick :global(svg) { color: var(--sage-accent); }
  .kbd { padding: 1px 6px; border-radius: 6px; border: 1px solid var(--border-strong); background: var(--bg-panel); font-family: "Cascadia Code", monospace; font-size: 11px; }

  .msg {
    padding: 11px 14px;
    border-radius: 15px;
    border: 1px solid var(--border);
    background: var(--bg-elevated);
    backdrop-filter: var(--glass-blur-sm);
    box-shadow: var(--shadow-sm);
  }
  .msg.user { border-color: var(--sage-accent-border); background: var(--sage-accent-soft); }
  .msg.sys { padding: 7px 12px; background: var(--bg-panel); font-size: 12.2px; color: var(--text-muted); }
  .msg.draft { opacity: 0.9; border-style: dashed; }
  .msg-meta { display: flex; align-items: center; gap: 7px; margin-bottom: 5px; font-size: 11.4px; }
  .role-label { font-weight: 650; }
  .route-chip { padding: 1px 7px; font-size: 10.2px; }
  .copy-btn { margin-left: auto; background: none; border: none; padding: 0 4px; }
  .msg-body { white-space: pre-wrap; word-break: break-word; }

  .approval-card { display: flex; flex-direction: column; gap: 10px; border-color: rgba(244, 190, 88, 0.5); }
  .preview-box { margin: 0; padding: 8px 10px; background: rgba(0, 0, 0, 0.22); border-radius: var(--radius-sm); white-space: pre-wrap; word-break: break-word; font-size: 11.6px; }
  .tool-menu { max-height: 200px; overflow-y: auto; padding: 10px; }
  .tool-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 6px; }
  .tool-chip { display: flex; justify-content: space-between; align-items: center; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 10px; padding: 6px 9px; text-align: left; }
  .tool-chip:hover { border-color: var(--sage-accent); }

  .composer { display: flex; gap: 8px; align-items: flex-end; padding: 7px 10px; border-radius: 20px; }
  .composer-input {
    flex: 1;
    background: transparent;
    border: 0;
    outline: none;
    color: var(--text);
    padding: 5px 6px;
    resize: none;
    line-height: 1.45;
    max-height: 140px;
  }
  .char-hint { font-size: 10.5px; padding-bottom: 6px; }
</style>
