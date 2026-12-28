<script lang="ts">
  import type {
    CompactBarMode,
    DictationStatus,
    FloatingBarSettings,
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
    barConfig: FloatingBarSettings;
    shortcuts: ShortcutBindings;
    voice: VoiceSettings;
    toolMode: ToolExecutionMode;
    dictation: DictationStatus;
    dictating: boolean;
    runtime: RuntimeSnapshot;
    focus: FocusSnapshot;
    muted: boolean;
    preview?: boolean;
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
  }

  let {
    barMode,
    barConfig,
    shortcuts,
    voice,
    toolMode,
    dictation,
    dictating,
    runtime,
    focus,
    muted,
    preview = false,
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
    onTogglePills
  }: Props = $props();

  const targetLangs = ['en', 'hi', 'te', 'ta', 'es', 'fr', 'de', 'ja'];
  let copiedFlash = $state(false);
  let feedbackEl: HTMLDivElement | undefined = $state();

  let activeTimer = $derived(focus.timers.find((t) => t.state === 'running') ?? null);
  let hasTimers = $derived(
    focus.timers.some((t) => t.state === 'running' || t.state === 'paused') || focus.eyeCare.enabled
  );

  let isMyDictationActive = $derived(
    dictating && (barMode === 'translate' ? dictation.mode === 'translate' : dictation.mode !== 'translate')
  );
  let isOtherDictationActive = $derived(dictating && !isMyDictationActive);
  let matchesMyMode = $derived(
    barMode === 'translate' ? dictation.mode === 'translate' : dictation.mode !== 'translate'
  );
  let myPreview = $derived(matchesMyMode ? dictation.preview : '');
  let myStatus = $derived(matchesMyMode ? dictation : null);

  let showFeedback = $derived(
    barMode !== 'ai' &&
      barConfig.showFeedbackPill &&
      (preview ||
        Boolean(myPreview) ||
        (myStatus !== null &&
          ['connecting', 'listening', 'processing', 'done', 'error'].includes(myStatus.phase)))
  );

  let currentLang = $derived((voice.translateTo.trim() || 'en').toLowerCase());
  let barRadius = $derived.by(() => {
    switch (barConfig.shape) {
      case 'pill':
        return '999px';
      case 'rounded':
        return `${Math.min(20, Math.max(8, barConfig.cornerRadius || 14))}px`;
      case 'squircle':
        return `${Math.min(16, Math.max(6, barConfig.cornerRadius || 11))}px`;
      case 'sharp':
        return `${Math.min(6, Math.max(0, barConfig.cornerRadius || 2))}px`;
      case 'notch':
        return `0 0 ${Math.min(24, Math.max(8, barConfig.cornerRadius || 16))}px ${Math.min(24, Math.max(8, barConfig.cornerRadius || 16))}px`;
      default:
        return `${barConfig.cornerRadius}px`;
    }
  });

  let barW = $derived(Math.min(320, Math.max(156, barConfig.widthPx)) + (barConfig.showLabels ? 34 : 0));
  let barH = $derived(Math.min(56, Math.max(32, barConfig.heightPx)));
  let feedbackMaxW = $derived(Math.min(520, Math.max(220, barConfig.feedbackMaxWidth)));
  let isBottom = $derived(barConfig.position === 'bottom_center');

  let barBg = $derived(`rgba(12, 18, 22, ${Math.min(1, Math.max(0.25, barConfig.opacity)).toFixed(2)})`);
  let barBlur = $derived(`blur(${Math.min(40, Math.max(0, barConfig.blur))}px) saturate(185%)`);
  let borderStyle = $derived(
    barConfig.accentTint
      ? barMode === 'dictation'
        ? 'rgba(56, 189, 248, 0.42)'
        : barMode === 'translate'
          ? 'rgba(167, 139, 250, 0.44)'
          : toolMode === 'turbo'
            ? 'rgba(244, 190, 88, 0.56)'
            : 'var(--sage-accent-border)'
      : 'rgba(255, 255, 255, 0.16)'
  );

  let aiStatusText = $derived(
    runtime.liveActive
      ? muted
        ? 'Muted'
        : runtime.sharingActive
          ? 'Screen'
          : runtime.voiceState === 'speaking'
            ? 'Speak'
            : 'Live'
      : activeTimer
        ? formatDuration(activeTimer.kind === 'stopwatch' ? activeTimer.elapsedSecs : activeTimer.remainingSecs)
        : runtime.voiceState === 'thinking'
          ? '…'
          : barConfig.showLabels
            ? 'AI'
            : ''
  );

  $effect(() => {
    // Keep live dictation tail scrolled into view as new words stream in.
    if (myPreview && feedbackEl) {
      feedbackEl.scrollTop = feedbackEl.scrollHeight;
    }
  });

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

  let dragAttr = $derived(preview ? undefined : '');
</script>

<div
  class={['bar-root', { 'is-preview': preview, 'from-bottom': isBottom, 'is-notch': barConfig.shape === 'notch' && !preview }]}
>
  <div
    class={[
      'compact-pill',
      barMode,
      {
        'is-live': barMode === 'ai' ? runtime.liveActive : isMyDictationActive,
        'is-turbo': barMode === 'ai' && toolMode === 'turbo',
        'notch-edge': barConfig.shape === 'notch'
      }
    ]}
    style={`width:${barW}px; height:${barH}px; border-radius:${barRadius}; background:${barBg}; border-color:${borderStyle}; backdrop-filter:${barBlur}; -webkit-backdrop-filter:${barBlur};`}
    data-tauri-drag-region={dragAttr}
  >
    {#if barMode === 'ai'}
      <div class="drag-cluster" data-tauri-drag-region={dragAttr} title={`Sage AI · ${shortcuts.voiceToggle} to start/stop`}>
        <span
          class={['orb', { 'live': runtime.liveActive && !muted, 'speaking': runtime.voiceState === 'speaking', 'sharing': runtime.sharingActive }]}
          data-tauri-drag-region={dragAttr}
        ></span>
        {#if aiStatusText}
          <span class={['status tabular', { 'accent': runtime.liveActive || Boolean(activeTimer) }]} data-tauri-drag-region={dragAttr}>
            {aiStatusText}
          </span>
        {/if}
      </div>

      <div class="controls">
        <button
          class={['icon-btn voice-btn', { 'active': runtime.liveActive }]}
          onclick={onToggleLive}
          disabled={dictating}
          title={(runtime.liveActive ? 'Stop AI & close · ' : 'Start AI · ') + shortcuts.voiceToggle}
          aria-label={runtime.liveActive ? 'Stop voice session' : 'Start voice session'}
        >
          <Icon name={runtime.liveActive ? 'stop' : 'mic'} size={12} />
        </button>

        <button
          class={['icon-btn', { 'warn': muted }]}
          onclick={onToggleMute}
          title={muted ? 'Unmute microphone' : 'Mute microphone'}
          aria-label={muted ? 'Unmute microphone' : 'Mute microphone'}
        >
          <Icon name={muted ? 'mic-off' : 'mic'} size={12} />
        </button>

        <button
          class={['icon-btn', { 'share-on': runtime.sharingActive }]}
          onclick={onToggleScreenShare}
          disabled={dictating}
          title={runtime.sharingActive ? 'Stop full-screen share' : `Start full-screen share · ${shortcuts.screenPicker}`}
          aria-label={runtime.sharingActive ? 'Stop screen sharing' : 'Start full-screen sharing'}
        >
          <Icon name="screen" size={12} />
        </button>

        <button
          class={['mode-chip', { 'turbo': toolMode === 'turbo' }]}
          onclick={onToggleToolMode}
          title={toolMode === 'turbo' ? 'Turbo mode (no prompts). Click for Normal.' : 'Normal mode (asks consent). Click for Turbo.'}
          aria-label="Toggle Normal or Turbo tool mode"
        >
          {#if toolMode === 'turbo'}<Icon name="bolt" size={10} />{/if}
          {#if barConfig.showLabels}{toolMode === 'turbo' ? 'Turbo' : 'Norm'}{:else}{toolMode === 'turbo' ? 'T' : 'N'}{/if}
        </button>

        {#if hasTimers}
          <button
            class={['icon-btn', { 'dim': focus.pillsHidden }]}
            onclick={onTogglePills}
            title={focus.pillsHidden ? 'Show timer pills' : 'Hide timer pills'}
            aria-label="Toggle timer pills"
          >
            <Icon name={focus.pillsHidden ? 'eye-off' : 'timer'} size={12} />
          </button>
        {/if}
      </div>

    {:else if barMode === 'dictation'}
      <div class="drag-cluster" data-tauri-drag-region={dragAttr} title={`Sage Dictation · ${shortcuts.dictation} to start/stop`}>
        <span class={['orb dictate-orb', { 'live': isMyDictationActive }]} data-tauri-drag-region={dragAttr}></span>
        {#if isMyDictationActive}
          <span class="wave" aria-hidden="true"><i></i><i></i><i></i></span>
        {/if}
        {#if barConfig.showLabels}
          <span class="status dictate-accent" data-tauri-drag-region={dragAttr}>Dict</span>
        {:else if isOtherDictationActive}
          <span class="status" data-tauri-drag-region={dragAttr}>Busy</span>
        {/if}
      </div>

      <div class="controls">
        <button
          class={['icon-btn', { 'active-soft': voice.autoInsert, 'dim': !voice.autoInsert }]}
          onclick={onToggleAutoInsert}
          title={voice.autoInsert ? 'Auto-insert ON (pastes into active text box)' : 'Auto-insert OFF (copies only)'}
          aria-label="Toggle auto-insert"
        >
          <Icon name="cursor" size={11} />
        </button>

        {#if isMyDictationActive}
          <button class="icon-btn danger" onclick={onCancelDictation} title="Cancel dictation without inserting" aria-label="Cancel dictation">
            <Icon name="trash" size={11} />
          </button>
        {/if}

        <button
          class={['icon-btn dict-btn', { 'active': isMyDictationActive }]}
          disabled={runtime.liveActive || isOtherDictationActive || dictation.phase === 'processing'}
          onclick={onDictate}
          title={(isMyDictationActive ? 'Finish & paste · ' : 'Start dictation · ') + shortcuts.dictation}
          aria-label={isMyDictationActive ? 'Finish dictation' : 'Start dictation'}
        >
          <Icon name={isMyDictationActive ? 'stop' : 'dictate'} size={13} />
        </button>
      </div>

    {:else}
      <div class="drag-cluster" data-tauri-drag-region={dragAttr} title={`Sage Translate · ${shortcuts.translateDictation} to start/stop`}>
        <span class={['orb translate-orb', { 'live': isMyDictationActive }]} data-tauri-drag-region={dragAttr}></span>
        {#if isMyDictationActive}
          <span class="wave translate-wave" aria-hidden="true"><i></i><i></i><i></i></span>
        {/if}
        {#if barConfig.showLabels}
          <span class="status translate-accent" data-tauri-drag-region={dragAttr}>Tr</span>
        {:else if isOtherDictationActive}
          <span class="status" data-tauri-drag-region={dragAttr}>Busy</span>
        {/if}
      </div>

      <div class="controls">
        <button
          class="lang-chip mono"
          onclick={cycleLang}
          disabled={isMyDictationActive}
          title="Cycle target translation language"
          aria-label={`Target language ${currentLang}`}
        >
          →{currentLang.toUpperCase()}
        </button>

        {#if isMyDictationActive}
          <button class="icon-btn danger" onclick={onCancelDictation} title="Cancel translation" aria-label="Cancel translation">
            <Icon name="trash" size={11} />
          </button>
        {/if}

        <button
          class={['icon-btn translate-btn', { 'active': isMyDictationActive }]}
          disabled={runtime.liveActive || isOtherDictationActive || dictation.phase === 'processing'}
          onclick={onTranslate}
          title={(isMyDictationActive ? 'Finish & paste · ' : 'Start translate · ') + shortcuts.translateDictation}
          aria-label={isMyDictationActive ? 'Finish translation' : 'Start translation'}
        >
          <Icon name={isMyDictationActive ? 'stop' : 'globe'} size={13} />
        </button>
      </div>
    {/if}
  </div>

  {#if showFeedback}
    <div
      class={['feedback-pill', barMode, { 'is-error': myStatus?.phase === 'error', 'is-done': myStatus?.phase === 'done' }]}
      style={`max-width:${feedbackMaxW}px; background:${barBg}; backdrop-filter:${barBlur}; -webkit-backdrop-filter:${barBlur}; border-color:${borderStyle};`}
      role="status"
      aria-live="polite"
    >
      <div class="feedback-text" bind:this={feedbackEl}>
        {#if preview && !myPreview}
          <span class="placeholder">Listening… your live {barMode === 'translate' ? 'translation' : 'speech'} appears here</span>
        {:else if myPreview}
          {myPreview}
        {:else}
          <span class="placeholder">{myStatus?.message || (barMode === 'translate' ? 'Translating…' : 'Listening…')}</span>
        {/if}
      </div>
      {#if myStatus?.phase === 'done' && myStatus.message}
        <span class="feedback-tag">{myStatus.message}</span>
      {/if}
      {#if myPreview}
        <button class="mini-copy" onclick={copyPreview} title="Copy text" aria-label="Copy text">
          <Icon name={copiedFlash ? 'check' : 'copy'} size={11} />
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .bar-root {
    width: 100%;
    height: 100vh;
    padding: 4px 6px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-start;
    gap: 6px;
    background: transparent;
    pointer-events: none;
  }

  .bar-root.is-notch {
    padding-top: 0;
  }

  .bar-root.from-bottom {
    flex-direction: column-reverse;
    justify-content: flex-start;
  }

  .bar-root.is-preview {
    height: auto;
    min-height: 92px;
    padding: 10px 8px;
    justify-content: center;
  }

  .compact-pill {
    pointer-events: auto;
    max-width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 3px 5px 3px 9px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.44), inset 0 1px 0 rgba(255, 255, 255, 0.15);
    user-select: none;
    overflow: hidden;
    flex-shrink: 0;
    transition: width 160ms ease, height 160ms ease, border-radius 160ms ease, border-color 140ms ease;
  }

  .compact-pill.notch-edge {
    border-top: none;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.52);
  }

  .compact-pill.is-live {
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.44), 0 0 16px rgba(var(--sage-accent-rgb), 0.30), inset 0 1px 0 rgba(255, 255, 255, 0.18);
  }
  .compact-pill.dictation.is-live {
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.44), 0 0 16px rgba(56, 189, 248, 0.32);
  }
  .compact-pill.translate.is-live {
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.44), 0 0 16px rgba(167, 139, 250, 0.32);
  }

  .drag-cluster {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
    cursor: grab;
    padding: 2px 0;
  }
  .drag-cluster:active { cursor: grabbing; }

  .orb {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--sage-accent);
    box-shadow: 0 0 8px rgba(var(--sage-accent-rgb), 0.72);
  }
  .dictate-orb { background: #38bdf8; box-shadow: 0 0 8px rgba(56, 189, 248, 0.72); }
  .translate-orb { background: #a78bfa; box-shadow: 0 0 8px rgba(167, 139, 250, 0.72); }
  .orb.live { animation: orbPulse 1.3s ease-in-out infinite; }
  .orb.speaking { animation: orbPulse 0.7s ease-in-out infinite; }
  .orb.sharing { outline: 1.5px solid var(--warn); outline-offset: 2px; }

  .wave {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 12px;
    flex-shrink: 0;
  }
  .wave i {
    display: block;
    width: 2px;
    height: 5px;
    border-radius: 999px;
    background: #38bdf8;
    animation: waveBar 0.85s ease-in-out infinite;
  }
  .translate-wave i { background: #a78bfa; }
  .wave i:nth-child(2) { animation-delay: 0.16s; height: 10px; }
  .wave i:nth-child(3) { animation-delay: 0.32s; height: 7px; }

  .status {
    font-size: 10.6px;
    font-weight: 680;
    color: var(--text-muted);
    letter-spacing: 0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .status.accent { color: var(--sage-accent); }
  .dictate-accent { color: #7dd3fc; }
  .translate-accent { color: #c4b5fd; }

  .controls {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .mode-chip, .lang-chip {
    height: 22px;
    min-width: 22px;
    padding: 0 6px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.08);
    color: #eef5f4;
    font-size: 9.8px;
    font-weight: 750;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
    white-space: nowrap;
  }
  .mode-chip.turbo {
    background: rgba(244, 190, 88, 0.24);
    border-color: rgba(244, 190, 88, 0.65);
    color: var(--warn);
  }
  .lang-chip {
    background: rgba(167, 139, 250, 0.18);
    border-color: rgba(167, 139, 250, 0.45);
    color: #ddd6fe;
  }

  .icon-btn {
    width: 24px;
    height: 24px;
    padding: 0;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: rgba(255, 255, 255, 0.07);
    color: #eef5f4;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 110ms ease, border-color 110ms ease, transform 110ms ease;
  }
  .icon-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.17);
    border-color: var(--sage-accent-border);
    transform: scale(1.05);
  }
  .icon-btn:disabled { opacity: 0.35; cursor: not-allowed; }

  .voice-btn {
    background: rgba(var(--sage-accent-rgb), 0.22);
    border-color: var(--sage-accent-border);
    color: var(--sage-accent);
  }
  .dict-btn {
    background: rgba(56, 189, 248, 0.20);
    border-color: rgba(56, 189, 248, 0.48);
    color: #7dd3fc;
  }
  .translate-btn {
    background: rgba(167, 139, 250, 0.22);
    border-color: rgba(167, 139, 250, 0.50);
    color: #c4b5fd;
  }
  .icon-btn.active {
    background: rgba(242, 114, 114, 0.26);
    border-color: rgba(242, 114, 114, 0.62);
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
    border-color: rgba(242, 114, 114, 0.52);
    color: var(--danger);
  }
  .icon-btn.dim { opacity: 0.45; }

  .feedback-pill {
    pointer-events: auto;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 6px 12px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.42), inset 0 1px 0 rgba(255, 255, 255, 0.12);
    color: #eef5f4;
    font-size: 11.4px;
    line-height: 1.35;
    animation: pillIn 140ms ease-out;
  }
  .feedback-pill.is-error { border-color: rgba(242, 114, 114, 0.65); color: #fecaca; }
  .feedback-pill.is-done { border-color: var(--sage-accent-border); }

  .feedback-text {
    max-height: 50px;
    overflow-y: auto;
    overflow-x: hidden;
    unicode-bidi: plaintext;
    word-break: break-word;
    scrollbar-width: none;
  }
  .feedback-text::-webkit-scrollbar { display: none; }
  .placeholder { color: rgba(226, 238, 236, 0.68); font-style: italic; }

  .feedback-tag {
    font-size: 9.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    padding: 2px 6px;
    border-radius: 999px;
    background: var(--sage-accent-soft);
    color: var(--sage-accent);
    flex-shrink: 0;
  }

  .mini-copy {
    width: 20px;
    height: 20px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgba(255, 255, 255, 0.08);
    color: #eef5f4;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    flex-shrink: 0;
  }
  .mini-copy:hover { background: rgba(255, 255, 255, 0.18); }

  @keyframes orbPulse {
    0%, 100% { transform: scale(1); opacity: 1; }
    50% { transform: scale(1.26); opacity: 0.78; }
  }
  @keyframes waveBar {
    0%, 100% { transform: scaleY(0.5); opacity: 0.65; }
    50% { transform: scaleY(1.25); opacity: 1; }
  }
  @keyframes pillIn {
    from { opacity: 0; transform: translateY(-4px) scale(0.97); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }
</style>
