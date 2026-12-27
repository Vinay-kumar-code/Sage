<script lang="ts">
  import type {
    CompactBarMode,
    DictationStatus,
    FocusSnapshot,
    RuntimeSnapshot,
    ShortcutBindings,
    ToolExecutionMode,
    VoiceSettings
  } from '../types';
  import { formatDuration } from '../api';
  import Icon from '../components/Icon.svelte';

  interface Props {
    barMode: CompactBarMode;
    shortcuts: ShortcutBindings;
    voice: VoiceSettings;
    toolMode: ToolExecutionMode;
    dictation: DictationStatus;
    dictating: boolean;
    runtime: RuntimeSnapshot;
    focus: FocusSnapshot;
    muted: boolean;
    onDictate: () => void;
    onTranslate: () => void;
    onCancelDictation: () => void;
    onCopyText: (text: string) => void;
    onToggleAutoInsert: () => void;
    onCycleTranslateLang: (lang: string) => void;
    onToggleLive: () => void;
    onToggleMute: () => void;
    onToggleScreenShare: () => void;
    onToggleToolMode: () => void;
    onTogglePills: () => void;
    onClose: () => void;
  }

  let {
    barMode,
    shortcuts,
    voice,
    toolMode,
    dictation,
    dictating,
    runtime,
    focus,
    muted,
    onDictate,
    onTranslate,
    onCancelDictation,
    onCopyText,
    onToggleAutoInsert,
    onCycleTranslateLang,
    onToggleLive,
    onToggleMute,
    onToggleScreenShare,
    onToggleToolMode,
    onTogglePills,
    onClose
  }: Props = $props();

  const targetLangs = ['en', 'hi', 'te', 'ta', 'es', 'fr', 'de', 'ja'];
  let copiedFlash = $state(false);
  let activeTimer = $derived(focus.timers.find((t) => t.state === 'running') ?? null);
  let hasTimers = $derived(
    focus.timers.some((t) => t.state === 'running' || t.state === 'paused') || focus.eyeCare.enabled
  );

  let isMyDictationActive = $derived(
    dictating && (barMode === 'translate' ? dictation.mode === 'translate' : dictation.mode !== 'translate')
  );
  let isOtherDictationActive = $derived(dictating && !isMyDictationActive);
  let myPreview = $derived(
    (barMode === 'translate' ? dictation.mode === 'translate' : dictation.mode !== 'translate')
      ? dictation.preview
      : ''
  );
  let myStatus = $derived(
    (barMode === 'translate' ? dictation.mode === 'translate' : dictation.mode !== 'translate')
      ? dictation
      : null
  );

  let currentLang = $derived((voice.translateTo.trim() || 'en').toLowerCase());

  function cycleLang() {
    const idx = targetLangs.indexOf(currentLang);
    const next = targetLangs[(idx + 1) % targetLangs.length];
    onCycleTranslateLang(next);
  }

  function copyPreview() {
    if (!myPreview) return;
    onCopyText(myPreview);
    copiedFlash = true;
    window.setTimeout(() => { copiedFlash = false; }, 1200);
  }

  let aiStatusText = $derived(
    runtime.liveActive
      ? muted
        ? 'Muted'
        : runtime.sharingActive
          ? 'Live + Screen'
          : runtime.voiceState === 'speaking'
            ? 'Speaking'
            : 'Live'
      : activeTimer
        ? formatDuration(activeTimer.kind === 'stopwatch' ? activeTimer.elapsedSecs : activeTimer.remainingSecs)
        : runtime.voiceState === 'thinking'
          ? 'Connecting…'
          : shortcuts.voiceToggle
  );
</script>

<div class="bar-root">
  {#if barMode === 'ai'}
    <div class={['compact-pill ai', { 'is-live': runtime.liveActive, 'is-turbo': toolMode === 'turbo' }]} data-tauri-drag-region>
      <div class="drag-cluster" data-tauri-drag-region title={`Sage AI · ${shortcuts.summon} bar · ${shortcuts.voiceToggle} voice`}>
        <span class={['orb', { 'live': runtime.liveActive && !muted, 'speaking': runtime.voiceState === 'speaking', 'sharing': runtime.sharingActive }]} data-tauri-drag-region></span>
        <span class="mode-tag" data-tauri-drag-region>AI</span>
        <span class={['status mono tabular', { 'accent': runtime.liveActive || Boolean(activeTimer) }]} data-tauri-drag-region>
          {aiStatusText}
        </span>
      </div>

      <div class="controls">
        <button
          class={['icon-btn voice-btn', { 'active': runtime.liveActive }]}
          onclick={onToggleLive}
          disabled={dictating}
          title={(runtime.liveActive ? 'End voice · ' : 'Start voice · ') + shortcuts.voiceToggle}
          aria-label={runtime.liveActive ? 'End voice session' : 'Start voice session'}
        >
          <Icon name={runtime.liveActive ? 'stop' : 'mic'} size={13} />
        </button>

        <button
          class={['icon-btn', { 'warn': muted }]}
          onclick={onToggleMute}
          title={muted ? 'Unmute microphone' : 'Mute microphone'}
          aria-label={muted ? 'Unmute microphone' : 'Mute microphone'}
        >
          <Icon name={muted ? 'mic-off' : 'mic'} size={13} />
        </button>

        <button
          class={['icon-btn', { 'share-on': runtime.sharingActive }]}
          onclick={onToggleScreenShare}
          disabled={dictating}
          title={runtime.sharingActive ? 'Stop full-screen share' : `Start full-screen share · ${shortcuts.screenPicker}`}
          aria-label={runtime.sharingActive ? 'Stop screen sharing' : 'Start full-screen sharing'}
        >
          <Icon name="screen" size={13} />
        </button>

        <button
          class={['mode-pill', { 'turbo': toolMode === 'turbo' }]}
          onclick={onToggleToolMode}
          title={toolMode === 'turbo' ? 'Turbo mode: tool calls run immediately with no prompts. Click for Normal.' : 'Normal mode: asks consent for sensitive tools. Click for Turbo.'}
          aria-label="Toggle Normal or Turbo tool mode"
        >
          {#if toolMode === 'turbo'}<Icon name="bolt" size={11} />{/if}
          {toolMode === 'turbo' ? 'Turbo' : 'Normal'}
        </button>

        {#if hasTimers}
          <button
            class={['icon-btn', { 'dim': focus.pillsHidden }]}
            onclick={onTogglePills}
            title={focus.pillsHidden ? 'Show timer pills' : 'Hide timer pills'}
            aria-label={focus.pillsHidden ? 'Show timer pills' : 'Hide timer pills'}
          >
            <Icon name={focus.pillsHidden ? 'eye-off' : 'timer'} size={13} />
          </button>
        {/if}

        <button class="icon-btn close" onclick={onClose} title={`Hide AI bar (${shortcuts.summon})`} aria-label="Hide AI bar">
          <Icon name="x" size={12} />
        </button>
      </div>
    </div>

  {:else if barMode === 'dictation'}
    <div class={['compact-pill dictate', { 'is-live': isMyDictationActive }]} data-tauri-drag-region>
      <div class="drag-cluster" data-tauri-drag-region title={`Sage Dictation · ${shortcuts.dictationBar} bar · ${shortcuts.dictation} start/stop`}>
        <span class={['orb dictate-orb', { 'live': isMyDictationActive }]} data-tauri-drag-region></span>
        <span class="mode-tag dictate-tag" data-tauri-drag-region>Dictate</span>
        {#if myStatus && (isMyDictationActive || myStatus.phase === 'done' || myStatus.phase === 'error')}
          <div class="dict-copy" data-tauri-drag-region>
            <strong>{myStatus.message}</strong>
            {#if myPreview}<span>{myPreview.slice(-46)}</span>{/if}
          </div>
        {:else if isOtherDictationActive}
          <span class="status mono" data-tauri-drag-region>Translate busy</span>
        {:else if runtime.liveActive}
          <span class="status mono" data-tauri-drag-region>Voice active</span>
        {:else}
          <span class="status mono" data-tauri-drag-region>{shortcuts.dictation}</span>
        {/if}
      </div>

      <div class="controls">
        <button
          class={['icon-btn dict-btn', { 'active': isMyDictationActive }]}
          disabled={runtime.liveActive || isOtherDictationActive || dictation.phase === 'processing'}
          onclick={onDictate}
          title={(isMyDictationActive ? 'Finish dictation · ' : 'Start dictation · ') + shortcuts.dictation}
          aria-label={isMyDictationActive ? 'Finish dictation' : 'Start dictation'}
        >
          <Icon name={isMyDictationActive ? 'stop' : 'dictate'} size={15} />
        </button>

        {#if isMyDictationActive}
          <button class="icon-btn danger" onclick={onCancelDictation} title="Cancel dictation" aria-label="Cancel dictation">
            <Icon name="x" size={12} />
          </button>
        {/if}

        {#if myPreview}
          <button class="icon-btn" onclick={copyPreview} title="Copy transcript" aria-label="Copy transcript">
            <Icon name={copiedFlash ? 'check' : 'copy'} size={13} />
          </button>
        {/if}

        <button
          class={['icon-btn', { 'active-soft': voice.autoInsert, 'dim': !voice.autoInsert }]}
          onclick={onToggleAutoInsert}
          title={voice.autoInsert ? 'Auto-insert ON (types into focused app)' : 'Auto-insert OFF (copies only)'}
          aria-label="Toggle auto-insert"
        >
          <Icon name="cursor" size={12} />
        </button>

        <button class="icon-btn close" onclick={onClose} title={`Hide Dictation bar (${shortcuts.dictationBar})`} aria-label="Hide Dictation bar">
          <Icon name="x" size={12} />
        </button>
      </div>
    </div>

  {:else}
    <div class={['compact-pill translate', { 'is-live': isMyDictationActive }]} data-tauri-drag-region>
      <div class="drag-cluster" data-tauri-drag-region title={`Sage Translate · ${shortcuts.translateBar} bar · ${shortcuts.translateDictation} start/stop`}>
        <span class={['orb translate-orb', { 'live': isMyDictationActive }]} data-tauri-drag-region></span>
        <span class="mode-tag translate-tag" data-tauri-drag-region>Translate</span>
        {#if myStatus && (isMyDictationActive || myStatus.phase === 'done' || myStatus.phase === 'error')}
          <div class="dict-copy" data-tauri-drag-region>
            <strong>{myStatus.message}</strong>
            {#if myPreview}<span>{myPreview.slice(-46)}</span>{/if}
          </div>
        {:else if isOtherDictationActive}
          <span class="status mono" data-tauri-drag-region>Dictation busy</span>
        {:else if runtime.liveActive}
          <span class="status mono" data-tauri-drag-region>Voice active</span>
        {:else}
          <span class="status mono" data-tauri-drag-region>{shortcuts.translateDictation}</span>
        {/if}
      </div>

      <div class="controls">
        <button
          class="lang-pill mono"
          onclick={cycleLang}
          disabled={isMyDictationActive}
          title="Click to cycle target translation language"
          aria-label={`Target language ${currentLang}`}
        >
          → {currentLang.toUpperCase()}
        </button>

        <button
          class={['icon-btn translate-btn', { 'active': isMyDictationActive }]}
          disabled={runtime.liveActive || isOtherDictationActive || dictation.phase === 'processing'}
          onclick={onTranslate}
          title={(isMyDictationActive ? 'Finish translation · ' : 'Start translation · ') + shortcuts.translateDictation}
          aria-label={isMyDictationActive ? 'Finish translation' : 'Start translation'}
        >
          <Icon name={isMyDictationActive ? 'stop' : 'globe'} size={14} />
        </button>

        {#if isMyDictationActive}
          <button class="icon-btn danger" onclick={onCancelDictation} title="Cancel translation" aria-label="Cancel translation">
            <Icon name="x" size={12} />
          </button>
        {/if}

        {#if myPreview}
          <button class="icon-btn" onclick={copyPreview} title="Copy translation" aria-label="Copy translation">
            <Icon name={copiedFlash ? 'check' : 'copy'} size={13} />
          </button>
        {/if}

        <button class="icon-btn close" onclick={onClose} title={`Hide Translate bar (${shortcuts.translateBar})`} aria-label="Hide Translate bar">
          <Icon name="x" size={12} />
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .bar-root {
    width: 100%;
    height: 100vh;
    padding: 4px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: transparent;
  }

  .compact-pill {
    width: 100%;
    height: 46px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 6px 4px 12px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(12, 18, 22, 0.84);
    backdrop-filter: blur(26px) saturate(185%);
    -webkit-backdrop-filter: blur(26px) saturate(185%);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.44), inset 0 1px 0 rgba(255, 255, 255, 0.16);
    user-select: none;
    overflow: hidden;
  }

  .compact-pill.dictate { border-color: rgba(56, 189, 248, 0.28); }
  .compact-pill.translate { border-color: rgba(167, 139, 250, 0.30); }
  .compact-pill.is-turbo { border-color: rgba(244, 190, 88, 0.50); }

  .compact-pill.is-live {
    border-color: var(--sage-accent-border);
    box-shadow:
      0 8px 24px rgba(0, 0, 0, 0.44),
      0 0 18px rgba(var(--sage-accent-rgb), 0.30),
      inset 0 1px 0 rgba(255, 255, 255, 0.20);
  }
  .compact-pill.dictate.is-live {
    border-color: rgba(56, 189, 248, 0.65);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.44), 0 0 18px rgba(56, 189, 248, 0.28);
  }
  .compact-pill.translate.is-live {
    border-color: rgba(167, 139, 250, 0.65);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.44), 0 0 18px rgba(167, 139, 250, 0.28);
  }

  .drag-cluster {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
    cursor: grab;
    padding: 2px 0;
  }
  .drag-cluster:active { cursor: grabbing; }

  .orb {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--sage-accent);
    box-shadow: 0 0 8px rgba(var(--sage-accent-rgb), 0.65);
  }
  .dictate-orb { background: #38bdf8; box-shadow: 0 0 8px rgba(56, 189, 248, 0.65); }
  .translate-orb { background: #a78bfa; box-shadow: 0 0 8px rgba(167, 139, 250, 0.65); }

  .orb.live { animation: orbPulse 1.4s ease-in-out infinite; }
  .orb.speaking { animation: orbPulse 0.72s ease-in-out infinite; }
  .orb.sharing { outline: 1.5px solid var(--warn); outline-offset: 2px; }

  .mode-tag {
    font-size: 9.5px;
    font-weight: 750;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    padding: 2px 6px;
    border-radius: 999px;
    background: var(--sage-accent-soft);
    border: 1px solid var(--sage-accent-border);
    color: var(--sage-accent);
    flex-shrink: 0;
  }
  .dictate-tag {
    background: rgba(56, 189, 248, 0.14);
    border-color: rgba(56, 189, 248, 0.42);
    color: #7dd3fc;
  }
  .translate-tag {
    background: rgba(167, 139, 250, 0.15);
    border-color: rgba(167, 139, 250, 0.44);
    color: #c4b5fd;
  }

  .dict-copy { min-width: 0; display: grid; gap: 1px; pointer-events: none; flex: 1; }
  .dict-copy strong, .dict-copy span { font-size: 10.8px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .dict-copy strong { color: #eef5f4; }
  .dict-copy span { color: var(--text-muted); unicode-bidi: plaintext; }

  .status {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    letter-spacing: 0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .status.accent { color: var(--sage-accent); }

  .controls {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .mode-pill, .lang-pill {
    height: 26px;
    padding: 0 8px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.08);
    color: #eef5f4;
    font-size: 10.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    white-space: nowrap;
    transition: background 120ms ease, border-color 120ms ease;
  }
  .mode-pill:hover, .lang-pill:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
    border-color: var(--sage-accent-border);
  }
  .mode-pill.turbo {
    background: rgba(244, 190, 88, 0.22);
    border-color: rgba(244, 190, 88, 0.65);
    color: var(--warn);
  }
  .lang-pill {
    background: rgba(167, 139, 250, 0.16);
    border-color: rgba(167, 139, 250, 0.45);
    color: #ddd6fe;
  }

  .icon-btn {
    width: 29px;
    height: 29px;
    padding: 0;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: rgba(255, 255, 255, 0.07);
    color: #eef5f4;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 120ms ease, border-color 120ms ease, transform 120ms ease;
  }
  .icon-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
    border-color: var(--sage-accent-border);
    transform: scale(1.04);
  }
  .icon-btn:disabled { opacity: 0.36; cursor: not-allowed; }

  .voice-btn {
    background: rgba(var(--sage-accent-rgb), 0.22);
    border-color: var(--sage-accent-border);
    color: var(--sage-accent);
  }
  .dict-btn {
    background: rgba(56, 189, 248, 0.18);
    border-color: rgba(56, 189, 248, 0.45);
    color: #7dd3fc;
  }
  .translate-btn {
    background: rgba(167, 139, 250, 0.20);
    border-color: rgba(167, 139, 250, 0.48);
    color: #c4b5fd;
  }
  .icon-btn.active {
    background: rgba(242, 114, 114, 0.24);
    border-color: rgba(242, 114, 114, 0.55);
    color: var(--danger);
  }
  .icon-btn.share-on {
    background: var(--warn-soft);
    border-color: rgba(244, 190, 88, 0.60);
    color: var(--warn);
  }
  .icon-btn.active-soft {
    background: rgba(56, 189, 248, 0.16);
    border-color: rgba(56, 189, 248, 0.40);
    color: #7dd3fc;
  }
  .icon-btn.warn {
    background: var(--warn-soft);
    border-color: rgba(244, 190, 88, 0.5);
    color: var(--warn);
  }
  .icon-btn.danger {
    background: var(--danger-soft);
    border-color: rgba(242, 114, 114, 0.5);
    color: var(--danger);
  }
  .icon-btn.dim { opacity: 0.48; }

  .icon-btn.close {
    width: 24px;
    height: 24px;
    background: transparent;
    border-color: transparent;
    color: rgba(235, 244, 242, 0.58);
  }
  .icon-btn.close:hover {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  @keyframes orbPulse {
    0%, 100% { transform: scale(1); opacity: 1; }
    50% { transform: scale(1.25); opacity: 0.80; }
  }
</style>
