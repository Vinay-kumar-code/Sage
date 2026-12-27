<script lang="ts">
  import { onMount } from 'svelte';
  import type { FocusSnapshot, WidgetRecord } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    widget: WidgetRecord | null;
    focus: FocusSnapshot;
    srcdoc: string;
    onToggleTask: (widgetId: string, blockId: string, idx: number, rev: number) => void;
    onSaveText: (widgetId: string, blockId: string, text: string, rev: number) => void;
    onToggleLock: (widget: WidgetRecord) => void;
    onClose: () => void;
  }

  let { widget, focus, srcdoc, onToggleTask, onSaveText, onToggleLock, onClose }: Props = $props();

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
  <div class="float-panel">
    <div class="panel-head" data-tauri-drag-region>
      <strong class="title" data-tauri-drag-region>{widget ? widget.title : 'Widget'}</strong>
      <div class="head-actions">
        {#if widget}
          <span class="subtle">v{widget.revision}</span>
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

    {#if !widget}
      <div class="subtle" style="padding:12px 0;">Widget was removed or has not loaded yet.</div>
    {:else}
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
              {#each b.items as it, idx}
                <li>
                  <label class={['check-row', { 'done': it.done }]}>
                    <input
                      type="checkbox"
                      checked={it.done}
                      disabled={widget.window.locked}
                      onchange={() => onToggleTask(widget.id, b.id, idx, widget.revision)}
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
                    onclick={() => {
                      const val = textDrafts[b.id];
                      onSaveText(widget.id, b.id, val, widget.revision);
                      delete textDrafts[b.id];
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
          {:else if b.kind === 'html'}
            {#if srcdoc}
              <iframe title={widget.title} sandbox="" {srcdoc} class="html-frame"></iframe>
            {:else}
              <div class="subtle">Preparing sandboxed view…</div>
            {/if}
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
    padding: 5px;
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
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(12, 18, 22, 0.80);
    backdrop-filter: blur(26px) saturate(180%);
    -webkit-backdrop-filter: blur(26px) saturate(180%);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.44), inset 0 1px 0 rgba(255, 255, 255, 0.15);
    overflow: hidden;
  }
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
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .big-num {
    font-size: 26px;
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
  .html-frame {
    width: 100%;
    flex: 1;
    min-height: 120px;
    border: 0;
    border-radius: 8px;
    background: transparent;
  }
</style>
