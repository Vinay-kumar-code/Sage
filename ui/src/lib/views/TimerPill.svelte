<script lang="ts">
  import type { FocusSnapshot } from '../types';
  import { formatDuration } from '../api';
  import Icon from '../components/Icon.svelte';

  interface Props {
    timerId: string;
    focus: FocusSnapshot;
    onManageTimer: (id: string, action: string) => void;
    onDismissTimer: (id: string) => void;
    onEyeAction: (action:string) => void;
    onResetEyeCare: () => void;
    onHideEyeCarePill: () => void;
    onDisableEyeCare: () => void;
  }

  let {
    timerId,
    focus,
    onManageTimer,
    onDismissTimer,
    onEyeAction,
    onResetEyeCare,
    onHideEyeCarePill,
    onDisableEyeCare
  }: Props = $props();

  let isEyeCare = $derived(timerId === 'eyecare');
  let timer = $derived(isEyeCare ? null : (focus.timers.find((t) => t.id === timerId) ?? null));

  let eyeRemaining = $derived(
    Math.max(0, focus.eyeCare.intervalSecs - focus.eyeCare.activeElapsedSecs)
  );
  let eyeProgress = $derived(
    focus.eyeCare.intervalSecs > 0
      ? Math.min(100, (focus.eyeCare.activeElapsedSecs / focus.eyeCare.intervalSecs) * 100)
      : 0
  );

  let timerProgress = $derived.by(() => {
    if (!timer) return 0;
    if (timer.kind === 'stopwatch') return (timer.elapsedSecs % 60) * (100 / 60);
    if (timer.totalSecs <= 0) return 0;
    return Math.min(100, ((timer.totalSecs - timer.remainingSecs) / timer.totalSecs) * 100);
  });

  let tagText = $derived.by(() => {
    if (isEyeCare) return focus.eyeCare.paused ? 'II' : 'Eye';
    if (!timer) return 'TMR';
    if (timer.kind === 'stopwatch') return 'SW';
    if (timer.kind === 'pomodoro') {
      const p = timer.phaseLabel === 'Break' ? 'B' : 'F';
      return `${p}${timer.cycle}/${timer.maxCycles}`;
    }
    if (timer.kind === 'reminder') return 'REM';
    return 'TMR';
  });

  let timeText = $derived.by(() => {
    if (isEyeCare) {
      return focus.eyeCare.phase === 'preparing' ? `${eyeRemaining}s` : formatDuration(eyeRemaining);
    }
    if (!timer) return '--:--';
    if (timer.state === 'completed') return 'Done!';
    return formatDuration(timer.kind === 'stopwatch' ? timer.elapsedSecs : timer.remainingSecs);
  });
</script>

<div class="pill-root">
  {#if isEyeCare}
    <div class={['timer-pill', { 'warn': focus.eyeCare.phase === 'preparing' }]} data-tauri-drag-region>
      <div class="progress-bar" style={`width: ${eyeProgress}%;`}></div>
      <div class="left" data-tauri-drag-region>
        <span class="kind-badge" data-tauri-drag-region>{tagText}</span>
        <span class="readout mono tabular" data-tauri-drag-region>{timeText}</span>
      </div>
      <div class="actions">
        <button class="pbtn" onclick={() => onEyeAction(focus.eyeCare.paused ? 'resume' : 'pause')}
          title={focus.eyeCare.paused ? 'Resume eye care' : 'Pause eye care'} aria-label="Pause or resume eye care">
          <Icon name={focus.eyeCare.paused ? 'play' : 'pause'} size={11} />
        </button>
        <button
          class="pbtn"
          disabled={focus.eyeCare.paused || focus.eyeCare.phase === 'blackout' || (focus.eyeCare.strictMode && focus.eyeCare.phase === 'preparing')}
          onclick={() => onEyeAction('skip')}
          title={focus.eyeCare.phase === 'preparing'
            ? focus.eyeCare.strictMode ? 'Strict break starting soon' : 'Skip this rest'
            : 'Rest now'}
          aria-label="Rest now or skip current phase"
        >
          <Icon name="skip" size={11} />
        </button>
        <button
          class="pbtn"
          onclick={onResetEyeCare}
          disabled={focus.eyeCare.phase === 'blackout'}
          title="Restart 20-minute countdown"
          aria-label="Restart eye care countdown"
        >
          <Icon name="reset" size={11} />
        </button>
        <button
          class="pbtn"
          onclick={onHideEyeCarePill}
          title="Hide pill (timer keeps running)"
          aria-label="Hide eye care pill"
        >
          <Icon name="eye-off" size={11} />
        </button>
        <button
          class="pbtn stop"
          onclick={onDisableEyeCare}
          disabled={focus.eyeCare.phase === 'blackout'}
          title="Disable future 20-20-20 breaks"
          aria-label="Disable eye care"
        >
          <Icon name="x" size={11} />
        </button>
      </div>
    </div>
  {:else if timer}
    <div
      class={['timer-pill', { 'paused': timer.state === 'paused', 'done': timer.state === 'completed' }]}
      data-tauri-drag-region
    >
      <div class="progress-bar" style={`width: ${timerProgress}%;`}></div>
      <div class="left" data-tauri-drag-region title={timer.label}>
        <span class="kind-badge" data-tauri-drag-region>{tagText}</span>
        <span class="readout mono tabular" data-tauri-drag-region>{timeText}</span>
      </div>
      <div class="actions">
        {#if timer.state === 'running'}
          <button class="pbtn" onclick={() => onManageTimer(timer.id, 'pause')} title="Pause" aria-label="Pause timer">
            <Icon name="pause" size={11} />
          </button>
        {:else if timer.state === 'paused'}
          <button class="pbtn accent" onclick={() => onManageTimer(timer.id, 'resume')} title="Resume" aria-label="Resume timer">
            <Icon name="play" size={11} />
          </button>
        {/if}

        {#if timer.kind === 'stopwatch' && timer.state === 'running'}
          <button class="pbtn" onclick={() => onManageTimer(timer.id, 'lap')} title="Record lap" aria-label="Lap">
            <Icon name="flag" size={11} />
          </button>
        {:else if timer.kind === 'pomodoro' && timer.state !== 'completed'}
          <button class="pbtn" onclick={() => onManageTimer(timer.id, 'skip_phase')} title="Skip phase" aria-label="Skip phase">
            <Icon name="skip" size={11} />
          </button>
        {:else if timer.kind === 'countdown' || timer.kind === 'reminder'}
          <button class="pbtn" onclick={() => onManageTimer(timer.id, 'add_minute')} title="Add 1 minute" aria-label="Add 1 minute">
            <Icon name="plus" size={11} />
          </button>
        {/if}

        {#if timer.state === 'completed'}
          <button class="pbtn" onclick={() => onManageTimer(timer.id, 'reset')} title="Reset" aria-label="Reset timer">
            <Icon name="reset" size={11} />
          </button>
          <button class="pbtn stop" onclick={() => onDismissTimer(timer.id)} title="Dismiss" aria-label="Dismiss timer">
            <Icon name="x" size={11} />
          </button>
        {:else}
          <button class="pbtn" onclick={() => onManageTimer(timer.id, 'hide')} title="Hide pill (keeps running)" aria-label="Hide timer pill">
            <Icon name="eye-off" size={11} />
          </button>
          <button class="pbtn stop" onclick={() => onManageTimer(timer.id, 'stop')} title="Stop timer" aria-label="Stop timer">
            <Icon name="x" size={11} />
          </button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .pill-root {
    width: 100%;
    height: 100vh;
    padding: 3px;
    display: flex;
    align-items: center;
    background: transparent;
  }

  .timer-pill {
    position: relative;
    width: 100%;
    height: 38px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 3px 6px 3px 10px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(12, 18, 22, 0.80);
    backdrop-filter: blur(24px) saturate(175%);
    -webkit-backdrop-filter: blur(24px) saturate(175%);
    box-shadow: 0 7px 20px rgba(0, 0, 0, 0.38), inset 0 1px 0 rgba(255, 255, 255, 0.14);
    overflow: hidden;
    user-select: none;
  }

  .timer-pill.paused {
    border-color: rgba(255, 255, 255, 0.12);
    opacity: 0.88;
  }

  .timer-pill.warn {
    border-color: rgba(244, 190, 88, 0.65);
    box-shadow: 0 7px 20px rgba(0, 0, 0, 0.38), 0 0 16px rgba(244, 190, 88, 0.28);
  }

  .timer-pill.done {
    border-color: var(--sage-accent-border);
    box-shadow: 0 7px 20px rgba(0, 0, 0, 0.38), 0 0 18px rgba(var(--sage-accent-rgb), 0.36);
    animation: donePulse 1.2s ease-in-out infinite;
  }

  .progress-bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    background: linear-gradient(90deg, var(--sage-accent), var(--sage-accent-hover));
    opacity: 0.85;
    pointer-events: none;
    transition: width 0.5s linear;
  }

  .timer-pill.warn .progress-bar {
    background: var(--warn);
  }

  .left {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
    cursor: grab;
    z-index: 1;
  }

  .left:active {
    cursor: grabbing;
  }

  .kind-badge {
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    padding: 2px 5px;
    border-radius: 999px;
    background: var(--sage-accent-soft);
    border: 1px solid var(--sage-accent-border);
    color: var(--sage-accent);
    white-space: nowrap;
  }

  .timer-pill.warn .kind-badge {
    background: var(--warn-soft);
    border-color: rgba(244, 190, 88, 0.5);
    color: var(--warn);
  }

  .readout {
    font-size: 13.5px;
    font-weight: 700;
    color: #f3f9f8;
    letter-spacing: 0.02em;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    z-index: 1;
  }

  .pbtn {
    width: 22px;
    height: 22px;
    padding: 0;
    border-radius: 999px;
    border: 1px solid transparent;
    background: rgba(255, 255, 255, 0.08);
    color: #e6f2f0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 120ms ease, color 120ms ease;
  }

  .pbtn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.18);
  }

  .pbtn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .pbtn.accent {
    background: var(--sage-accent-soft);
    color: var(--sage-accent);
  }

  .pbtn.stop:hover:not(:disabled) {
    background: rgba(242, 114, 114, 0.25);
    color: var(--danger);
  }

  @keyframes donePulse {
    0%, 100% { filter: brightness(1); }
    50% { filter: brightness(1.16); }
  }
</style>
