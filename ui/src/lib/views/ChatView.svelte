<script lang="ts">
  import type {
    ApprovalRequest,
    ChatMessage,
    ControlMode,
    DictationRecord,
    DictationStats,
    MemoryEntry
  } from '../types';
  import Icon from '../components/Icon.svelte';

  interface Props {
    shortcuts: import('../types').ShortcutBindings;
    dictation: import('../types').DictationStatus;
    dictating: boolean;
    dictations: DictationRecord[];
    dictationStats: DictationStats;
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
    shortcuts, dictation, dictating, dictations, dictationStats,
    onDictate, onTranslate, onCancelDictation, onSearchDictations,
    onDeleteDictation, onClearDictations, onExportDictations, onInspect,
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
    memoryLimit, memories,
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
  let dictSearch = $state('');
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

  let copyFeedback = $state('');
  async function copyText(text: string) {
    try { await navigator.clipboard.writeText(text); copyFeedback = 'Copied'; }
    catch { copyFeedback = 'Select the text and press Ctrl+C'; }
    window.setTimeout(() => { copyFeedback = ''; }, 3000);
  }

  const quickPrompts = [
    {label:'Focus for 25 min', icon:'timer', text:'Start a 25-minute timer'},
    {label:'Start stopwatch', icon:'play', text:'/stopwatch Deep work'},
    {label:'Pomodoro', icon:'flame', text:'/pomodoro 25/5'},
    {label:'Eye care', icon:'eye', text:'/202020'},
    {label:'System status', icon:'cursor', text:'/status'}
  ];
</script>

<div class="chat-shell">
  <header class="chat-head card">
    <div class="row-wrap">
      <h2 style="margin:0; font-size:17px;">{privateMode ? 'Private chat' : workspace}</h2>
      <span class={['badge', { 'badge-accent': liveActive }]}>
        {localOnly ? 'Offline' : liveActive ? `Live · ${liveModel}` : liveModel}
      </span>
      <button
        type="button"
        class={['badge', { 'badge-accent': controlMode === 'default' }]}
        onclick={() => onSetControlMode('default')}
        title="Default mode keeps Observe, Guide, and Execute tools active together"
      >
        {controlMode === 'default' ? 'Computer control' : `Mode: ${controlMode} (click for Default)`}
      </button>
    </div>

    <div class="row-wrap">
      <button
        class={['btn btn-sm btn-pill', { 'btn-danger': liveActive, 'btn-primary': !liveActive }]}
        onclick={onToggleLive}
        disabled={localOnly || liveConnecting || dictating}
        title={shortcuts.voiceToggle}
      >
        <Icon name={liveActive ? 'stop' : 'mic'} size={13} />
        {liveConnecting ? 'Connecting…' : liveActive ? 'End voice' : 'Voice'}
      </button>

      <button class={['btn btn-sm btn-pill', { 'btn-primary': dictating }]}
        onclick={onDictate} disabled={localOnly || liveActive || liveConnecting || dictation.phase === 'processing'}
        title={shortcuts.dictation}>
        <Icon name={dictating ? 'stop' : 'dictate'} size={14}/>
        {dictating ? 'Finish' : 'Dictate'}
      </button>
      {#if !dictating}
        <button class="btn btn-sm btn-pill"
          onclick={onTranslate} disabled={localOnly || liveActive || liveConnecting || dictation.phase === 'processing'}
          title={'Live translate · ' + shortcuts.translateDictation}>
          <Icon name="globe" size={13}/> Translate
        </button>
      {/if}
      <button class={['btn btn-sm btn-pill', { 'btn-primary': showDictHistory }]}
        onclick={() => { showDictHistory = !showDictHistory; if (showDictHistory) onSearchDictations(dictSearch); }}
        title="Dictation history and stats">
        <Icon name="history" size={13}/>
        {dictationStats.totalRecords > 0 ? dictationStats.totalRecords : 'History'}
      </button>
      {#if liveActive || micMuted}
        <button class={['btn btn-sm btn-pill', { 'btn-danger': micMuted }]} onclick={onToggleMute}>
          <Icon name={micMuted ? 'mic-off' : 'mic'} size={13} />
          {micMuted ? 'Unmute' : 'Mute'}
        </button>
      {/if}

      <button
        class={['btn btn-sm btn-pill', { 'btn-danger': sharingActive }]}
        onclick={onToggleScreenShare}
        disabled={localOnly || dictating}
        title="Send changed frames every two seconds to Gemini Live"
      >
        <Icon name="screen" size={13} />
        {sharingActive ? 'Stop share' : 'Share'}
      </button>

      {#if !sharingActive}
        <button class="btn btn-sm btn-pill" onclick={onInspect} disabled={localOnly || dictating} title="Share one image with Gemini Live">Inspect once</button>
      {/if}
      <button class={['btn btn-sm btn-pill', { 'btn-primary': privateMode }]} onclick={onTogglePrivate}>
        <Icon name="shield" size={13} /> {privateMode ? 'Private ON' : 'Private'}
      </button>
      <button class="btn btn-sm btn-pill" onclick={onClear}>Clear</button>
    </div>
  </header>

  {#if copyFeedback}<div class="subtle" role="status">{copyFeedback}</div>{/if}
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
          <button class="btn btn-sm btn-pill" onclick={() => draft = dictation.preview}>Use in chat</button>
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
          oninput={() => onSearchDictations(dictSearch)}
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
                  <button class="btn btn-sm" onclick={() => { draft = item.text; showDictHistory = false; }}>Use</button>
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
            <strong>{liveActive ? 'Gemini Live connected' : 'Preparing screen share'}</strong>
            <div class="subtle">
              {micMuted ? 'Mic muted' : 'Streaming 16 kHz PCM'} · {sharingActive ? 'Screen share active (changed frames)' : 'Screen share off'} · {shortcuts.voiceToggle} to toggle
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
        Workspace memories · {Math.min(memoryLimit,memories.filter((m) => !excludedMemoryIds.includes(m.id)).length)} of {memories.length} included at next start {showContext ? '▾' : '▸'}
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
    {#if messages.length === 0 && !liveInputDraft && !liveOutputDraft && !dictating && !dictation.preview}
      <section class="welcome">
        <div class="halo" aria-hidden="true">
          <div class="signal">
            {#each [9,16,26,17,35,49,29,18,40,28,17,23,11] as height}
              <i style:height={height+'px'}></i>
            {/each}
          </div>
        </div>
        <h1>{liveActive ? 'Listening' : 'How can I help?'}</h1>
        {#if localOnly}
          <p>Try a timer, a calculation or a local command.</p>
        {:else if liveActive}
          <p>{micMuted ? 'Your microphone is muted.' : 'Speak naturally or type a message below.'}</p>
        {:else}
          <p>Talk to Sage <kbd class="kbd">{shortcuts.voiceToggle}</kbd> <span>or</span> dictate in an app <kbd class="kbd">{shortcuts.dictation}</kbd></p>
        {/if}
        <div class="quick">
          {#each quickPrompts as p}
            <button class="btn btn-pill" onclick={() => onSend(p.text)}><Icon name={p.icon} size={15}/>{p.label}</button>
          {/each}
        </div>
      </section>
    {/if}

    {#each messages as msg}
      <article class={['msg', { 'user': msg.role === 'user', 'sys': msg.role === 'system' }]}>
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
      placeholder={liveActive ? 'Type into Live or end voice with ' + shortcuts.voiceToggle : 'Try /timer, /stopwatch, /pomodoro, /202020 or use voice'}
      bind:value={draft}
      onkeydown={onKeydown}
      disabled={sending}
      aria-label="Message Sage"
    />
    <button
      type="button"
      class={['btn btn-sm btn-pill', { 'btn-danger': liveActive }]}
      onclick={onToggleLive}
      disabled={localOnly || liveConnecting || dictating}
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
  .transcript { border-color: var(--sage-accent-border); background: linear-gradient(105deg,var(--sage-accent-soft),var(--bg-panel)); padding: 12px 16px; }
  .transcript strong { flex:1; }
  .dict-text { margin-top:8px; line-height:1.6; white-space:pre-wrap; overflow:auto; max-height:120px; overflow-wrap:anywhere; user-select:text; }
  .dict-history { max-height: 290px; display: flex; flex-direction: column; gap: 10px; padding: 12px 14px; border-color: var(--sage-accent-border); }
  .dict-list { overflow-y: auto; display: flex; flex-direction: column; gap: 8px; max-height: 185px; padding-right: 4px; }
  .dict-item { padding: 9px 11px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 12px; display: flex; flex-direction: column; gap: 6px; }
  .dict-item-body { white-space: pre-wrap; overflow-wrap: anywhere; font-size: 12.8px; line-height: 1.5; user-select: text; }

  .chat-shell { display: flex; flex-direction: column; flex:1; min-height:0; gap: 12px; }
  .chat-head { display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 10px; padding: 11px 14px; }
  .live-strip { display: flex; flex-direction: column; gap: 10px; padding: 10px 14px; border-color: var(--sage-accent-border); box-shadow: var(--shadow-sm), var(--shadow-glow); }
  .live-dot { width: 10px; height: 10px; border-radius: 50%; background: var(--sage-accent); box-shadow: 0 0 12px var(--sage-accent); }
  .welcome { text-align:center; margin:auto; padding:24px 0; isolation:isolate; }
  .halo { display:grid; place-items:center; position:relative; }
  .halo::before { content:""; position:absolute; z-index:-1; width:100%; height:330px; background:radial-gradient(ellipse,var(--sage-accent-soft),transparent 66%); }
  .signal { display:flex; align-items:center; justify-content:center; gap:4px; width:112px; height:112px; border-radius:50%;
    background:linear-gradient(135deg,var(--sage-accent-soft),var(--bg-elevated)); border:1px solid var(--sage-accent-border);
    box-shadow: inset 2px 3px 12px var(--sage-accent-soft),0 0 0 9px rgba(var(--sage-accent-rgb),.04),0 0 0 20px rgba(var(--sage-accent-rgb),.025); }
  .signal i { width:2.5px; border-radius:4px; background:linear-gradient(var(--sage-accent-hover),var(--sage-accent)); box-shadow:0 0 9px var(--sage-accent-focus); }
  .welcome h1 { margin:34px auto 10px; font-size:clamp(23px,3vw,35px); letter-spacing:-.045em; font-weight:600; }
  .welcome p { margin:0; line-height:2; color:var(--text-muted); }
  .welcome p span { padding:0 4px; }
  .quick { display:flex; justify-content:center; flex-wrap:wrap; gap:8px; max-width:530px; margin:26px auto 0; }
  .quick :global(svg) { color:var(--sage-accent); }
  @media (max-height:630px) { .signal { width:82px;height:82px;gap:3px; } .welcome h1{ margin:20px 0 4px; } .quick{margin-top:14px} }
  .kbd { padding: 1px 6px; border-radius: 6px; border: 1px solid var(--border-strong); background: var(--bg-panel); font-family: "Cascadia Code", monospace; font-size: 11.5px; }
  .meter-wrap { width: 124px; height: 7px; border-radius: 999px; background: var(--bg-panel); border: 1px solid var(--border); overflow: hidden; }
  .meter-fill { height: 100%; background: linear-gradient(90deg, var(--sage-accent), var(--sage-accent-hover)); transition: width 70ms linear; }
  .share-preview { display: flex; align-items: center; gap: 10px; }
  .share-preview img { width: 140px; max-height: 82px; object-fit: cover; border-radius: 10px; border: 1px solid var(--border-strong); }
  .context-bar { padding: 8px 12px; }
  .ctx-toggle { background: none; border: none; color: var(--text-muted); font-size: 12px; padding: 0; }
  .ctx-list { max-height:160px; overflow-y:auto; display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
  .ctx-item { display: flex; align-items: center; gap: 8px; font-size: 12.2px; }
  .messages { flex: 1; min-height:100px; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; padding-right: 4px; }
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
