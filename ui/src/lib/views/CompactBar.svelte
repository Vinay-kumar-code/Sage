<script lang="ts">
  import type { FocusSnapshot, RuntimeSnapshot } from '../types';
  import { formatDuration } from '../api';
  import Icon from '../components/Icon.svelte';

  interface Props {
    runtime: RuntimeSnapshot;
    focus: FocusSnapshot;
    muted: boolean;
    onToggleMute: () => void;
    onStopLive: () => void;
    onStopSharing: () => void;
    onStop: () => void;
    onOpenMain: () => void;
    onClose: () => void;
  }

  let {
    runtime,
    focus,
    muted,
    onToggleMute,
    onStopLive,
    onStopSharing,
    onStop,
    onOpenMain,
    onClose
  }: Props = $props();

  let activeTimer = $derived(focus.timers.find((t) => t.state === 'running') ?? null);
  let stateLabel = $derived(
    runtime.liveActive
      ? muted
        ? 'Muted'
        : runtime.voiceState === 'speaking'
          ? 'Speaking'
          : 'Listening'
      : runtime.voiceState
  );
</script>

<div class="bar-root">
  <div class="compact-bar" data-tauri-drag-region>
    <div class="left" data-tauri-drag-region>
      <span class="dot" class:live={runtime.liveActive && !muted} class:speaking={runtime.voiceState === 'speaking'}></span>
      <strong class="brand" data-tauri-drag-region>SAGE</strong>
      <span class="badge" class:badge-accent={runtime.liveActive} data-tauri-drag-region>{stateLabel}</span>
      {#if activeTimer}
        <span class="badge mono" data-tauri-drag-region>
          {formatDuration(activeTimer.kind === 'stopwatch' ? activeTimer.elapsedSecs : activeTimer.remainingSecs)}
        </span>
      {:else if runtime.sharingActive}
        <span class="badge badge-warn" data-tauri-drag-region>Sharing</span>
      {/if}
    </div>

    <div class="actions">
      <button class="btn btn-sm icon-btn" onclick={onToggleMute} title={muted ? 'Unmute microphone' : 'Mute microphone'}>
        {muted ? 'Unmute' : 'Mute'}
      </button>
      {#if runtime.sharingActive}
        <button class="btn btn-sm btn-danger" onclick={onStopSharing} title="Stop screen sharing">Stop share</button>
      {/if}
      {#if runtime.liveActive}
        <button class="btn btn-sm btn-danger" onclick={onStopLive} title="End Gemini Live">End Live</button>
      {:else if runtime.controlMode === 'execute' || runtime.emergencyStopped}
        <button class="btn btn-sm btn-danger" onclick={onStop} title="Emergency stop">Stop</button>
      {/if}
      <button class="btn btn-sm btn-primary" onclick={onOpenMain}>
        <Icon name="chat" size={13} /> Chat
      </button>
      <button class="close-btn" onclick={onClose} aria-label="Close compact bar" title="Close compact bar">×</button>
    </div>
  </div>
</div>

<style>
  .bar-root {
    width: 100%;
    height: 100vh;
    padding: 6px;
    display: flex;
    align-items: center;
    background: transparent;
  }
  .compact-bar {
    width: 100%;
    min-height: 56px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px 8px 14px;
    border-radius: 16px;
    border: 1px solid var(--sage-accent-border);
    background: color-mix(in srgb, var(--bg-elevated) 95%, transparent);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.38);
    user-select: none;
  }
  .left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
    cursor: grab;
  }
  .left:active {
    cursor: grabbing;
  }
  .brand {
    letter-spacing: 0.1em;
    font-size: 13px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .icon-btn {
    white-space: nowrap;
  }
  .close-btn {
    width: 26px;
    height: 26px;
    border-radius: 999px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 18px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .close-btn:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--sage-accent);
  }
  .dot.live {
    box-shadow: 0 0 0 4px var(--sage-accent-soft), 0 0 12px var(--sage-accent-focus);
    animation: pulse 1.6s ease-in-out infinite;
  }
  .dot.speaking {
    box-shadow: 0 0 0 6px var(--sage-accent-soft), 0 0 16px var(--sage-accent);
    animation: pulse 0.8s ease-in-out infinite;
  }
  @keyframes pulse {
    0%, 100% { transform: scale(1); opacity: 1; }
    50% { transform: scale(1.22); opacity: 0.82; }
  }
</style>
