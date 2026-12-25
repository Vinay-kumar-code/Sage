<script lang="ts">
  import type { FocusSnapshot } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    focus: FocusSnapshot;
    onStartTimer: (label: string, secs: number, isReminder: boolean) => void;
    onStartStopwatch: () => void;
    onStartPomodoro: (focusMins: number, breakMins: number) => void;
    onManageTimer: (id: string, action: string) => void;
    onStopAll: () => void;
    onSetStrictEyeCare: (enabled: boolean) => void;
  }

  let {
    focus,
    onStartTimer,
    onStartStopwatch,
    onStartPomodoro,
    onManageTimer,
    onStopAll,
    onSetStrictEyeCare
  }: Props = $props();

  let customLabel = $state('Focus timer');
  let customMins = $state(15);
  let pomFocus = $state(25);
  let pomBreak = $state(5);
  let confirmEyeModal = $state(false);
  let isReminder = $state(false);
</script>

<div class="stack">
  <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
    <div>
      <h2 style="margin:0;">Focus, Timers & Eye Breaks</h2>
      <p class="subtle" style="margin:2px 0 0;">Runs inside the Rust scheduler so closing chat keeps every timer alive.</p>
    </div>
    <button class="btn btn-danger btn-sm" onclick={onStopAll}>Stop all timers</button>
  </div>

  <div class="grid-2">
    <section class="card">
      <h3 style="margin:0 0 10px;">Quick start</h3>
      <div class="row-wrap" style="margin-bottom:12px;">
        <button class="btn btn-sm" onclick={() => onStartTimer('5-minute break', 300, false)}>5 min</button>
        <button class="btn btn-sm" onclick={() => onStartTimer('10-minute focus', 600, false)}>10 min</button>
        <button class="btn btn-sm btn-primary" onclick={() => onStartTimer('Focus session', 1500, false)}>25 min</button>
        <button class="btn btn-sm" onclick={onStartStopwatch}>Stopwatch</button>
      </div>
      <div class="row" style="gap:8px; margin-bottom:10px;">
        <input class="input" bind:value={customLabel} placeholder="Label" aria-label="Timer label" />
        <input class="input" type="number" min="1" max="480" bind:value={customMins} style="width:90px;" aria-label="Minutes" />
        <label class="row subtle" style="white-space:nowrap;">
          <input type="checkbox" bind:checked={isReminder} /> Reminder
        </label>
        <button class="btn btn-primary btn-sm" onclick={() => onStartTimer(customLabel, Math.max(1, customMins) * 60, isReminder)}>Start</button>
      </div>
      <div class="row" style="gap:8px;">
        <span class="subtle">Pomodoro:</span>
        <input class="input" type="number" min="1" max="120" bind:value={pomFocus} style="width:70px;" aria-label="Focus minutes" />
        <span class="subtle">/</span>
        <input class="input" type="number" min="1" max="60" bind:value={pomBreak} style="width:70px;" aria-label="Break minutes" />
        <button class="btn btn-sm" onclick={() => onStartPomodoro(pomFocus, pomBreak)}>Start 4 cycles</button>
      </div>
    </section>

    <section class="card" style="border-color: {focus.eyeCare.enabled ? 'var(--sage-accent-border)' : 'var(--border)'};">
      <div class="row" style="justify-content:space-between; margin-bottom:8px;">
        <h3 style="margin:0;">Strict 20-20-20 Eye Care</h3>
        <span class="badge" class:badge-accent={focus.eyeCare.enabled}>
          {focus.eyeCare.phase}
        </span>
      </div>
      <p class="muted" style="margin:0 0 10px; font-size:13px;">
        Every 20 minutes of active desktop use, covers all monitors with pure <code class="mono">#000000</code> for 20 continuous seconds. Cannot be skipped with Escape, clicks, voice, or Stop all timers.
      </p>
      <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
        <div class="subtle">
          Elapsed: {formatDuration(focus.eyeCare.activeElapsedSecs)} / {formatDuration(focus.eyeCare.intervalSecs)}
          · Completed: {focus.eyeCare.completedBreaks}
        </div>
        {#if focus.eyeCare.enabled}
          <button
            class="btn btn-sm btn-danger"
            disabled={focus.eyeCare.phase === 'blackout'}
            onclick={() => onSetStrictEyeCare(false)}
          >
            Disable future breaks
          </button>
        {:else}
          <button class="btn btn-sm btn-primary" onclick={() => (confirmEyeModal = true)}>Enable strict mode…</button>
        {/if}
      </div>
    </section>
  </div>

  {#if confirmEyeModal}
    <div class="card" style="border-color:var(--warn);">
      <h3 style="margin:0 0 6px;">Confirm Strict 20-20-20 blackout</h3>
      <p class="muted" style="margin:0 0 12px;">
        When active, Sage will pause computer control, stop screen sharing, hide the cursor, and fill every normal display with solid black for 20 uninterrupted seconds every 20 minutes. Quiet hours do not suppress this feature.
      </p>
      <div class="row" style="justify-content:flex-end;">
        <button class="btn btn-sm" onclick={() => (confirmEyeModal = false)}>Cancel</button>
        <button
          class="btn btn-sm btn-primary"
          onclick={() => {
            confirmEyeModal = false;
            onSetStrictEyeCare(true);
          }}
        >
          I understand, enable
        </button>
      </div>
    </div>
  {/if}

  <section class="card">
    <h3 style="margin:0 0 10px;">Active & recent timers</h3>
    {#if focus.timers.length === 0}
      <p class="muted" style="margin:0;">No timers running.</p>
    {:else}
      <div class="stack-sm">
        {#each focus.timers as t}
          <div class="timer-row">
            <div>
              <strong>{t.label}</strong>
              {#if t.phaseLabel}
                <span class="badge" style="margin-left:6px;">{t.phaseLabel}{t.maxCycles > 0 ? ` ${t.cycle}/${t.maxCycles}` : ''}</span>
              {/if}
              <span class="badge" style="margin-left:6px;">{t.state}</span>
            </div>
            <div class="mono" style="font-size:20px; font-weight:700; color:var(--sage-accent);">
              {formatDuration(t.kind === 'stopwatch' ? t.elapsedSecs : t.remainingSecs)}
            </div>
            <div class="row-wrap">
              {#if t.state === 'running'}
                <button class="btn btn-sm" onclick={() => onManageTimer(t.id, 'pause')}>Pause</button>
              {:else if t.state === 'paused'}
                <button class="btn btn-sm btn-primary" onclick={() => onManageTimer(t.id, 'resume')}>Resume</button>
              {/if}
              {#if t.kind === 'stopwatch'}
                <button class="btn btn-sm" onclick={() => onManageTimer(t.id, 'lap')}>Lap</button>
              {/if}
              {#if t.kind === 'pomodoro'}
                <button class="btn btn-sm" onclick={() => onManageTimer(t.id, 'skip_phase')}>Skip phase</button>
              {/if}
              <button class="btn btn-sm" onclick={() => onManageTimer(t.id, 'reset')}>Reset</button>
              <button class="btn btn-sm btn-danger" onclick={() => onManageTimer(t.id, 'stop')}>Stop</button>
            </div>
          </div>
          {#if t.lapsSecs.length > 0}
            <div class="subtle mono" style="padding-left:8px;">
              Laps: {t.lapsSecs.map(formatDuration).join(' · ')}
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .timer-row { display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 10px; padding: 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-sm); }
</style>
