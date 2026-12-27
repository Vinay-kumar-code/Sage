<script lang="ts">
  import type { FocusSnapshot, RuntimeSnapshot } from '../types';
  import { formatDuration } from '../api';
  import Icon from '../components/Icon.svelte';

  interface Props {
    shortcuts: import('../types').ShortcutBindings;
    dictation: import('../types').DictationStatus;
    dictating: boolean;
    onDictate: () => void;
    onTranslate: () => void;
    runtime: RuntimeSnapshot;
    focus: FocusSnapshot;
    muted: boolean;
    onToggleLive: () => void;
    onToggleMute: () => void;
    onStopSharing: () => void;
    onTogglePills: () => void;
    onOpenMain: () => void;
    onClose: () => void;
  }

  let {
    shortcuts, dictation, dictating, onDictate, onTranslate,
    runtime,
    focus,
    muted,
    onToggleLive,
    onToggleMute,
    onStopSharing,
    onTogglePills,
    onOpenMain,
    onClose
  }: Props = $props();

  let activeTimer = $derived(focus.timers.find((t) => t.state === 'running') ?? null);
  let statusText = $derived(
    runtime.liveActive
      ? muted
        ? 'Muted'
        : runtime.voiceState === 'speaking'
          ? 'Speaking'
          : 'Live'
      : activeTimer
        ? formatDuration(activeTimer.kind === 'stopwatch' ? activeTimer.elapsedSecs : activeTimer.remainingSecs)
        : runtime.voiceState === 'thinking' ? 'Connecting…' : 'Sage · ' + shortcuts.voiceToggle
  );
  let hasTimers = $derived(
    focus.timers.some((t) => t.state === 'running' || t.state === 'paused') || focus.eyeCare.enabled
  );
</script>

<div class="bar-root">
  <div class={['compact-pill', { 'is-live': runtime.liveActive || dictating }]} data-tauri-drag-region>
    <div class="drag-cluster" data-tauri-drag-region title={"Drag to reposition · " + shortcuts.voiceToggle + " toggles voice"}>
      <span
        class={['orb', { 'live': dictating || (runtime.liveActive && !muted), 'speaking': runtime.voiceState === 'speaking', 'sharing': runtime.sharingActive }]}
        data-tauri-drag-region
      ></span>
      {#if dictating || (!runtime.liveActive && (dictation.phase === 'error' || dictation.phase === 'done'))}
        <div class="dict-copy" title={dictation.message} data-tauri-drag-region>
          <strong>{dictation.message}</strong>
          {#if dictating && dictation.preview}<span>{dictation.preview.slice(-50)}</span>{/if}
        </div>
      {:else}
      <span class={['status mono tabular', { 'accent': runtime.liveActive || Boolean(activeTimer) }]} data-tauri-drag-region>
        {statusText}
      </span>
      {/if}
    </div>

    <div class="controls">
      {#if !runtime.liveActive}
        <button class={['icon-btn', { 'active': dictating }]} disabled={dictation.phase === 'processing'}
          title={(dictating ? 'Finish dictation · ' : 'Dictate · ') + shortcuts.dictation}
          aria-label={dictating ? 'Finish dictation' : 'Dictate'} onclick={onDictate}>
          <Icon name={dictating ? 'stop' : 'dictate'} size={15}/>
        </button>
        {#if !dictating}
          <button class="icon-btn" title={'Translate · ' + shortcuts.translateDictation}
            aria-label="Translate speech" onclick={onTranslate}>
            <Icon name="globe" size={14}/>
          </button>
        {/if}
      {/if}
      <button
        class={['icon-btn voice-btn', { 'active': runtime.liveActive }]}
        onclick={onToggleLive}
        disabled={dictating} title={(runtime.liveActive ? 'End voice · ' : 'Start voice · ') + shortcuts.voiceToggle}
        aria-label={runtime.liveActive ? 'End voice session' : 'Start voice session'}
      >
        <Icon name={runtime.liveActive ? 'stop' : 'mic'} size={13} />
      </button>

      {#if runtime.liveActive || muted}
        <button
          class={['icon-btn', { 'warn': muted }]}
          onclick={onToggleMute}
          title={muted ? 'Unmute microphone' : 'Mute microphone'}
          aria-label={muted ? 'Unmute microphone' : 'Mute microphone'}
        >
          <Icon name={muted ? 'mic-off' : 'mic'} size={13} />
        </button>
      {/if}

      {#if runtime.sharingActive}
        <button
          class="icon-btn danger"
          onclick={onStopSharing}
          title="Stop screen sharing"
          aria-label="Stop screen sharing"
        >
          <Icon name="screen" size={13} />
        </button>
      {/if}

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

      <button class="icon-btn" onclick={onOpenMain} title="Open Sage workspace" aria-label="Open Sage">
        <Icon name="chat" size={13} />
      </button>

      <button class="icon-btn close" onclick={onClose} title="Hide compact bar" aria-label="Close compact bar">
        <Icon name="x" size={12} />
      </button>
    </div>
  </div>
</div>

<style>
  .dict-copy { min-width:0; display:grid; gap:1px; pointer-events:none; }
  .dict-copy strong, .dict-copy span { font-size:11px; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .dict-copy strong { color:var(--sage-accent); }
  .dict-copy span { color:var(--text); text-align:left; unicode-bidi:plaintext; }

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
    height: 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 6px 4px 12px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(12, 18, 22, 0.80);
    backdrop-filter: blur(26px) saturate(185%);
    -webkit-backdrop-filter: blur(26px) saturate(185%);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.42), inset 0 1px 0 rgba(255, 255, 255, 0.16);
    user-select: none;
    overflow: hidden;
  }

  .compact-pill.is-live {
    border-color: var(--sage-accent-border);
    box-shadow:
      0 8px 24px rgba(0, 0, 0, 0.42),
      0 0 18px rgba(var(--sage-accent-rgb), 0.28),
      inset 0 1px 0 rgba(255, 255, 255, 0.20);
  }

  .drag-cluster {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
    cursor: grab;
    padding: 2px 0;
  }

  .drag-cluster:active {
    cursor: grabbing;
  }

  .orb {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--sage-accent);
    box-shadow: 0 0 8px rgba(var(--sage-accent-rgb), 0.65);
  }

  .orb.live {
    animation: orbPulse 1.5s ease-in-out infinite;
    box-shadow: 0 0 0 3px var(--sage-accent-soft), 0 0 14px var(--sage-accent);
  }

  .orb.speaking {
    animation: orbPulse 0.72s ease-in-out infinite;
    box-shadow: 0 0 0 5px var(--sage-accent-soft), 0 0 18px var(--sage-accent);
  }

  .orb.sharing {
    outline: 1.5px solid var(--warn);
    outline-offset: 2px;
  }

  .status {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-muted);
    letter-spacing: 0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status.accent {
    color: var(--sage-accent);
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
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

  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.16);
    border-color: var(--sage-accent-border);
    transform: scale(1.05);
  }

  .voice-btn {
    background: rgba(var(--sage-accent-rgb), 0.22);
    border-color: var(--sage-accent-border);
    color: var(--sage-accent);
  }

  .voice-btn.active {
    background: rgba(242, 114, 114, 0.24);
    border-color: rgba(242, 114, 114, 0.55);
    color: var(--danger);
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

  .icon-btn.dim {
    opacity: 0.55;
  }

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
    50% { transform: scale(1.24); opacity: 0.82; }
  }
</style>
