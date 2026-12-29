<script lang="ts">
  import WidgetMeters from './WidgetMeters.svelte';
  import WidgetFrame from './WidgetFrame.svelte';
  import { onMount } from 'svelte';
  import type { FocusSnapshot, WidgetRecord } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    widget: WidgetRecord | null;
    focus: FocusSnapshot;
    themeVersion: number;
    error: string;
    onToggleTask: (widgetId: string, blockId: string, idx: number, rev: number) => Promise<boolean>;
    onSaveText: (widgetId: string, blockId: string, text: string, rev: number) => Promise<boolean>;
    onToggleLock: (widget: WidgetRecord) => void;
    onClose: () => void;
  }

  let { widget, focus, themeVersion, error, onToggleTask, onSaveText, onToggleLock, onClose }: Props = $props();

  const custom = $derived(!widget || widget.kind === 'html');
  let nowStr = $state(new Date().toLocaleTimeString());
  let textDrafts: Record<string, string> = $state({});

  onMount(() => {
    const id = window.setInterval(() => {
      nowStr = new Date().toLocaleTimeString();
    }, 1000);
    return () => window.clearInterval(id);
  });

  function timerText(): string {
    const t = focus.timers.find((x) => x.state === 'running') ?? focus.timers.find((x) => x.state === 'paused');
    if (!t && focus.eyeCare.enabled && !widget?.blocks.some(item=>item.kind==='timer' && item.binding==='timer.eyecare.remaining')) {
      const eye = focus.eyeCare;
      return (eye.paused ? 'Paused · ' : 'Eye care · ') + formatDuration(eye.intervalSecs - eye.activeElapsedSecs);
    }
    if (!t) return 'No active timer';
    return formatDuration(t.kind === 'stopwatch' ? t.elapsedSecs : t.remainingSecs);
  }
</script>

<div class="panel-root" style={`opacity: ${widget?.window.opacity ?? 0.96};`}>
  <div class={["float-panel", { custom }]}>
    <div class={["panel-head", { locked: widget?.window.locked }]} data-tauri-drag-region={!widget?.window.locked || undefined}>
      <strong class="title" data-tauri-drag-region={!widget?.window.locked || undefined}>{widget ? widget.title : 'Widget'}</strong>
      <div class="head-actions">
        {#if widget}
          <button
            class="chip-btn"
            onclick={() => onToggleLock(widget)}
            title={widget.window.locked ? 'Unlock widget' : 'Lock widget'}
          >
            {widget.window.locked ? 'Unlock' : 'Lock'}
          </button>
        {/if}
        <button class="close-btn" onclick={onClose} aria-label="Close widget" title="Close floating widget">×</button>
      </div>
    </div>

    {#if error}<div role="alert">{error}</div>{/if}
    {#if widget}
      <div class="blocks">
        {#each widget.blocks as b}
          {#if b.kind === 'clock'}
            <div class="mono big-num">{nowStr}</div>
          {:else if b.kind === 'timer' && b.binding === 'timer.eyecare.remaining'}
            {#if focus.eyeCare.enabled}
              <div class="badge badge-accent">Eye care · {focus.eyeCare.paused ? 'Paused · ' : ''}{formatDuration(focus.eyeCare.intervalSecs-focus.eyeCare.activeElapsedSecs)}</div>
            {/if}
          {:else if b.kind === 'timer'}
            <div class={['mono big-num', { 'dim': !focus.eyeCare.enabled && !focus.timers.some((x) => x.state === 'running' || x.state === 'paused') }]}>
              {timerText()}
            </div>
          {:else if b.kind === 'checklist'}
            <ul class="checklist">
              {#each b.items as it, idx (it.id)}
                <li>
                  <label class={['check-row', { 'done': it.done }]}>
                    <input
                      type="checkbox"
                      checked={it.done}
                      disabled={widget.window.locked}
                      onchange={async (event) => {
                        const input = event.currentTarget;
                        if (!await onToggleTask(widget.id, b.id, idx, widget.revision)) input.checked = it.done;
                      }}
                    />
                    <span>{it.text}</span>
                  </label>
                </li>
              {/each}
            </ul>
          {:else if b.kind === 'text'}
            <div class="field">
              {#if b.label}<label for={`fw-${b.id}`}>{b.label}</label>{/if}
              <textarea
                id={`fw-${b.id}`}
                class="textarea"
                rows="2"
                value={textDrafts[b.id] ?? b.value}
                readonly={!b.editable || widget.window.locked}
                oninput={(e) => (textDrafts[b.id] = (e.currentTarget as HTMLTextAreaElement).value)}
              ></textarea>
              {#if b.editable && !widget.window.locked && textDrafts[b.id] !== undefined && textDrafts[b.id] !== b.value}
                <div class="row" style="justify-content:flex-end;">
                  <button
                    class="btn btn-sm btn-primary"
                    onclick={async () => {
                      const val = textDrafts[b.id];
                      if (await onSaveText(widget.id, b.id, val, widget.revision) && textDrafts[b.id] === val) delete textDrafts[b.id];
                    }}
                  >
                    Save note
                  </button>
                </div>
              {/if}
            </div>
          {:else if b.kind === 'markdown'}
            <pre class="md-box">{b.content}</pre>
          {:else if b.kind === 'table'}
            <table class="mini-table">
              <thead><tr>{#each b.headers as h}<th>{h}</th>{/each}</tr></thead>
              <tbody>{#each b.rows as r}<tr>{#each r as cell}<td>{cell}</td>{/each}</tr>{/each}</tbody>
            </table>
          {:else if b.kind === 'audio_meter' || b.kind === 'resource_graph'}
              {#key b.kind}<WidgetMeters kind={b.kind} />{/key}
            {:else if b.kind === 'html'}
            <WidgetFrame title={widget.title} html={b.html} css={b.css} {themeVersion} floating />
          {/if}
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .panel-root {
    width: 100%;
    height: 100vh;
    padding: 0;
    background: transparent;
  }
  .float-panel {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 11px 13px;
    border-radius: 18px;
    border: 1px solid var(--border-strong);
    background: var(--bg-panel-strong);
    box-shadow: var(--glass-highlight);
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  /* Only the user's card paints this area. Keep its drag handle outside the iframe. */
  .float-panel.custom {
    background: transparent;
    padding: 0;
    gap: 3px;
    border: 0;
    border-radius: 0;
    box-shadow: none;
  }
  .custom .panel-head {
    align-self: flex-start;
    max-width: 100%;
    padding: 2px 6px 2px 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-panel-strong);
    opacity: 0;
  }
  .custom:hover .panel-head, .custom:focus-within .panel-head { opacity: 1; }
  .panel-head.locked { cursor: default; }
  [role="alert"] { color: var(--danger); background: var(--bg); font-size: 12px; }
  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: grab;
    user-select: none;
    flex-shrink: 0;
  }
  .panel-head:active {
    cursor: grabbing;
  }
  .title {
    color: var(--sage-accent);
    font-size: 13.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .head-actions {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }
  .chip-btn {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 6px;
    border: 1px solid var(--border-strong);
    background: var(--bg-panel);
    color: var(--text-muted);
  }
  .close-btn {
    width: 22px;
    height: 22px;
    border-radius: 999px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 16px;
    line-height: 1;
    padding: 0;
  }
  .close-btn:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .blocks {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .big-num {
    font-size: clamp(18px, 7.5vw, 26px);
    font-weight: 700;
    color: var(--sage-accent);
    text-align: center;
    padding: 6px 8px;
    background: var(--bg-panel);
    border-radius: var(--radius-sm);
  }
  .big-num.dim {
    font-size: 14px;
    font-weight: 500;
    color: var(--text-muted);
  }
  .checklist {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .check-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    cursor: pointer;
  }
  .check-row.done span {
    text-decoration: line-through;
    color: var(--text-muted);
  }
  .md-box {
    margin: 0;
    white-space: pre-wrap;
    font-family: inherit;
    font-size: 12.5px;
  }
  .mini-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  .mini-table th, .mini-table td {
    border: 1px solid var(--border);
    padding: 4px 6px;
    text-align: left;
  }
</style>
