<script lang="ts">
  import type { FocusSnapshot } from '../types';
  import { formatDuration } from '../api';
  import Icon from '../components/Icon.svelte';

  interface Props {
    focus: FocusSnapshot;
    onStartTimer: (label: string, secs: number, isReminder: boolean) => void;
    onStartStopwatch: () => void;
    onStartPomodoro: (focusMins: number, breakMins: number) => void;
    onManageTimer: (id: string, action: string) => void;
    onDismissTimer: (id: string) => void;
    onPauseAll: () => void;
    onResumeAll: () => void;
    onToggleAllPills: (hidden: boolean) => void;
    onStopAll: () => void;
    onSetStrictEyeCare: (enabled: boolean) => void;
    onEyeAction: (action:string) => void;
    onResetEyeCare: () => void;
    onToggleEyeCarePill: (hidden: boolean) => void;
    onOpenSettings: () => void;
  }

  let {
    focus,
    onStartTimer,
    onStartStopwatch,
    onStartPomodoro,
    onManageTimer,
    onDismissTimer,
    onPauseAll,
    onResumeAll,
    onToggleAllPills,
    onStopAll,
    onSetStrictEyeCare,
    onEyeAction,
    onResetEyeCare,
    onToggleEyeCarePill,
    onOpenSettings
  }: Props = $props();

  let customLabel = $state('Focus timer');
  let customMins = $state(15);
  let pomFocus = $state(25);
  let pomBreak = $state(5);
  let isReminder = $state(false);

  let eyeRemaining = $derived(
    Math.max(0, focus.eyeCare.intervalSecs - focus.eyeCare.activeElapsedSecs)
  );
  let eyePct = $derived(
    focus.eyeCare.intervalSecs > 0
      ? Math.min(100, (focus.eyeCare.activeElapsedSecs / focus.eyeCare.intervalSecs) * 100)
      : 0
  );
  let activeTimers = $derived(
    focus.timers.filter((t) => t.state !== 'stopped')
  );
  function progress(t:FocusSnapshot["timers"][number]) {
    return t.kind === 'stopwatch' ? (t.elapsedSecs % 60) * (100 / 60) : t.totalSecs > 0 ? Math.min(100, ((t.totalSecs - t.remainingSecs) / t.totalSecs) * 100) : 0;
  }
</script>

<div class="stack">
  <div class="row-wrap" style="justify-content:space-between;">
    <div>
      <h2 style="margin:0;">Focus, Timers & Floating Pills</h2>
      <p class="subtle" style="margin:2px 0 0;">Every timer runs in Rust, spawns a compact floating pill, and is controllable from the system tray.</p>
    </div>
    <div class="row-wrap">
      <button
        class={['btn btn-sm btn-pill', { 'btn-primary': !focus.pillsHidden }]}
        onclick={() => onToggleAllPills(!focus.pillsHidden)}
      >
        <Icon name={focus.pillsHidden ? 'eye' : 'eye-off'} size={13} />
        {focus.pillsHidden ? 'Show pills' : 'Hide pills'}
      </button>
      <button class="btn btn-sm btn-pill" onclick={onPauseAll}>Pause all</button>
      <button class="btn btn-sm btn-pill" onclick={onResumeAll}>Resume all</button>
      <button class="btn btn-danger btn-sm btn-pill" onclick={onStopAll}>Stop all</button>
    </div>
  </div>

  <div class="grid-4">
    <section class="card launch-card">
      <div class="row" style="justify-content:space-between;">
        <span class="badge badge-accent"><Icon name="timer" size={12} /> Timer</span>
      </div>
      <div class="row-wrap">
        <button class="btn btn-sm btn-pill" onclick={() => onStartTimer('5-min break', 300, false)}>5m</button>
        <button class="btn btn-sm btn-pill" onclick={() => onStartTimer('10-min focus', 600, false)}>10m</button>
        <button class="btn btn-sm btn-pill btn-primary" onclick={() => onStartTimer('Focus session', 1500, false)}>25m</button>
      </div>
      <div class="row" style="gap:6px;">
        <input class="input" bind:value={customLabel} placeholder="Label" aria-label="Timer label" />
        <input class="input" type="number" min="1" max="480" bind:value={customMins} style="width:68px;" aria-label="Minutes" />
      </div>
      <div class="row" style="justify-content:space-between;">
        <label class="row subtle" style="gap:5px; font-size:11.5px;">
          <input type="checkbox" bind:checked={isReminder} /> Reminder
        </label>
        <button class="btn btn-primary btn-sm btn-pill" onclick={() => onStartTimer(customLabel, Math.max(1, customMins) * 60, isReminder)}>
          Start
        </button>
      </div>
    </section>

    <section class="card launch-card">
      <span class="badge badge-accent"><Icon name="flag" size={12} /> Stopwatch</span>
      <p class="subtle" style="margin:0;">Count up continuously with lap splits and floating pill controls.</p>
      <button class="btn btn-primary btn-sm btn-pill" onclick={onStartStopwatch} style="margin-top:auto;">
        <Icon name="play" size={12} /> Start stopwatch
      </button>
    </section>

    <section class="card launch-card">
      <span class="badge badge-accent"><Icon name="flame" size={12} /> Pomodoro</span>
      <div class="row" style="gap:6px;">
        <input class="input" type="number" min="1" max="120" bind:value={pomFocus} aria-label="Focus minutes" />
        <span class="subtle">/</span>
        <input class="input" type="number" min="1" max="60" bind:value={pomBreak} aria-label="Break minutes" />
      </div>
      <button class="btn btn-primary btn-sm btn-pill" onclick={() => onStartPomodoro(pomFocus, pomBreak)} style="margin-top:auto;">
        Start {pomFocus}/{pomBreak} (4 cycles)
      </button>
    </section>

    <section class="card launch-card" style={focus.eyeCare.enabled ? 'border-color: var(--sage-accent-border);' : ''}>
      <div class="row" style="justify-content:space-between;">
        <span class={['badge', { 'badge-accent': focus.eyeCare.enabled, 'badge-warn': focus.eyeCare.phase === 'preparing' }]}>
          20-20-20
        </span>
        <span class="mono tabular subtle">{formatDuration(eyeRemaining)}</span>
      </div>
      <div class="progress-track">
        <div class={['progress-fill', { 'warn': focus.eyeCare.phase === 'preparing' }]} style={`width:${eyePct}%;`}></div>
      </div>
      <div class="subtle" style="font-size:11.3px;">
        {focus.eyeCare.blankScreen ? 'Blank black screen' : 'Guided message'} ·
        {focus.eyeCare.strictMode ? 'Strict lock' : 'Esc to skip'} ·
        {focus.eyeCare.allowMediaPause ? 'Video pause allowed' : 'Media locked'}.
        {focus.eyeCare.completedBreaks} completed.
      </div>
      <div class="row-wrap" style="margin-top:auto;">
        {#if focus.eyeCare.enabled}
          <button class="btn btn-sm btn-pill" onclick={() => onEyeAction(focus.eyeCare.paused ? 'resume' : 'pause')}>{focus.eyeCare.paused ? 'Resume' : 'Pause'}</button>
          <button
            class="btn btn-sm btn-pill"
            disabled={focus.eyeCare.paused || focus.eyeCare.phase === 'blackout' || (focus.eyeCare.strictMode && focus.eyeCare.phase === 'preparing')}
            onclick={() => onEyeAction('skip')}
          >{focus.eyeCare.phase === 'counting' ? 'Rest now' : focus.eyeCare.strictMode ? 'Locked' : 'Skip rest'}</button>
          <button class="btn btn-sm btn-pill" onclick={onResetEyeCare} disabled={focus.eyeCare.phase === 'blackout'} title="Restart">
            <Icon name="reset" size={12} />
          </button>
          <button class="btn btn-sm btn-pill" onclick={() => onToggleEyeCarePill(!focus.eyeCare.pillHidden)} title={focus.eyeCare.pillHidden ? 'Show pill' : 'Hide pill'}>
            <Icon name={focus.eyeCare.pillHidden ? 'eye' : 'eye-off'} size={12} />
          </button>
          <button class="btn btn-sm btn-pill" onclick={onOpenSettings} title="Configure 20-20-20 settings">
            <Icon name="settings" size={12} />
          </button>
          <button class="btn btn-sm btn-pill btn-danger" onclick={() => onSetStrictEyeCare(false)} disabled={focus.eyeCare.phase === 'blackout'}>
            Off
          </button>
        {:else}
          <button class="btn btn-sm btn-pill btn-primary" onclick={() => onSetStrictEyeCare(true)} style="flex:1;">
            Start 20-20-20
          </button>
          <button class="btn btn-sm btn-pill" onclick={onOpenSettings} title="Configure 20-20-20 settings">
            <Icon name="settings" size={12} />
          </button>
        {/if}
      </div>
    </section>
  </div>

  <section class="card">
    <div class="row" style="justify-content:space-between; margin-bottom:10px;">
      <h3 style="margin:0;">Active timers ({activeTimers.length})</h3>
      <span class="subtle">{focus.pillsHidden ? 'All pills hidden' : 'Floating pills synced'}</span>
    </div>
    {#if activeTimers.length === 0}
      <p class="muted" style="margin:0;">No active timers. Start one above, via chat (`/timer`, `/stopwatch`, `/pomodoro`, `/202020`), voice, or the tray icon.</p>
    {:else}
      <div class="stack-sm">
        {#each activeTimers as t (t.id)}
          <div class="timer-row">
            <div class="progress-under" style={`width:${progress(t)}%;`}></div>
            <div class="row-wrap" style="z-index:1;">
              <strong>{t.label}</strong>
              <span class="badge">{t.kind}</span>
              {#if t.phaseLabel}
                <span class="badge badge-accent">{t.phaseLabel}{t.maxCycles > 0 ? ` ${t.cycle}/${t.maxCycles}` : ''}</span>
              {/if}
              {#if t.hidden}
                <span class="badge">Pill hidden</span>
              {/if}
            </div>
            <div class="mono tabular readout" style="z-index:1;">
              {t.state === 'completed' ? 'Done!' : formatDuration(t.kind === 'stopwatch' ? t.elapsedSecs : t.remainingSecs)}
            </div>
            <div class="row-wrap" style="z-index:1;">
              {#if t.state === 'running'}
                <button class="btn btn-sm btn-pill" onclick={() => onManageTimer(t.id, 'pause')}><Icon name="pause" size={12} /> Pause</button>
              {:else if t.state === 'paused'}
                <button class="btn btn-sm btn-pill btn-primary" onclick={() => onManageTimer(t.id, 'resume')}><Icon name="play" size={12} /> Resume</button>
              {/if}
              {#if t.kind === 'stopwatch'}
                <button class="btn btn-sm btn-pill" onclick={() => onManageTimer(t.id, 'lap')}><Icon name="flag" size={12} /> Lap</button>
              {:else if t.kind === 'pomodoro'}
                <button class="btn btn-sm btn-pill" onclick={() => onManageTimer(t.id, 'skip_phase')}><Icon name="skip" size={12} /> Skip</button>
              {:else}
                <button class="btn btn-sm btn-pill" onclick={() => onManageTimer(t.id, 'add_minute')}>+1m</button>
              {/if}
              <button class="btn btn-sm btn-pill" onclick={() => onManageTimer(t.id, t.hidden ? 'show' : 'hide')} title={t.hidden ? 'Show floating pill' : 'Hide floating pill'}>
                <Icon name={t.hidden ? 'eye' : 'eye-off'} size={12} />
              </button>
              <button class="btn btn-sm btn-pill" onclick={() => onManageTimer(t.id, 'reset')} title="Reset">
                <Icon name="reset" size={12} />
              </button>
              {#if t.state === 'completed'}
                <button class="btn btn-sm btn-pill btn-danger" onclick={() => onDismissTimer(t.id)}>Dismiss</button>
              {:else}
                <button class="btn btn-sm btn-pill btn-danger" onclick={() => onManageTimer(t.id, 'stop')}>Stop</button>
              {/if}
            </div>
          </div>
          {#if t.lapsSecs.length > 0}
            <div class="subtle mono tabular" style="padding-left:10px;">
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
  .stack-sm { display: flex; flex-direction: column; gap: 9px; }
  .launch-card { display: flex; flex-direction: column; gap: 10px; padding: 14px; }
  .progress-track { height: 5px; border-radius: 999px; background: var(--bg-panel); overflow: hidden; }
  .progress-fill { height: 100%; background: var(--sage-accent); transition: width 0.5s linear; }
  .progress-fill.warn { background: var(--warn); }
  .timer-row {
    position: relative;
    overflow: hidden;
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    padding: 12px 14px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 14px;
  }
  .progress-under {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    background: linear-gradient(90deg, var(--sage-accent), var(--sage-accent-hover));
    opacity: 0.78;
    pointer-events: none;
    transition: width 0.5s linear;
  }
  .readout {
    font-size: 22px;
    font-weight: 700;
    color: var(--sage-accent);
  }
</style>
