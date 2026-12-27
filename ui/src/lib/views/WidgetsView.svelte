<script lang="ts">
  import { onMount } from 'svelte';
  import type { FocusSnapshot, WidgetRecord } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    widgets: WidgetRecord[];
    focus: FocusSnapshot;
    onSaveWidget: (w: WidgetRecord) => Promise<void>;
    onUpdateTask: (widgetId: string, blockId: string, idx: number, text: string, rev: number) => Promise<void>;
    onToggleTask: (widgetId: string, blockId: string, idx: number, rev: number) => Promise<void>;
    onUpdateText: (widgetId: string, blockId: string, text: string, rev: number) => Promise<void>;
    onUndo: (id: string) => Promise<void>;
    onRedo: (id: string) => Promise<void>;
    onDelete: (id: string) => Promise<void>;
    onDetach: (w: WidgetRecord) => Promise<void>;
    onUnlockAll: () => Promise<void>;
    onRenderPreview: (html: string, css: string) => Promise<string>;
    onSaveLayout: (name: string) => Promise<void>;
  }

  let {
    widgets,
    focus,
    onSaveWidget,
    onUpdateTask,
    onToggleTask,
    onUpdateText,
    onUndo,
    onRedo,
    onDelete,
    onDetach,
    onUnlockAll,
    onRenderPreview,
    onSaveLayout
  }: Props = $props();

  let htmlDraft = $state('<div class="card"><h4>Study Focus</h4><p>Uses shared accent color automatically.</p></div>');
  let cssDraft = $state('.card { border: 1px solid var(--sage-accent-border); border-radius: 10px; padding: 12px; background: rgba(25,33,31,0.9); } h4 { color: var(--sage-accent); margin: 0 0 6px; }');
  let htmlTitle = $state('Custom HTML card');
  let panelTitle = $state('Focus panel');
  let panelFirstTask = $state('Review open tasks');
  let previewSrcdoc = $state('');
  let previewError = $state('');
  let layoutName = $state('Study desk');
  let editingTask: Record<string, string> = $state({});
  let editingText: Record<string, string> = $state({});
  let newChecklistItem: Record<string, string> = $state({});
  let cardPreviews: Record<string, string> = $state({});
  let nowStr = $state(new Date().toLocaleTimeString());

  onMount(() => {
    const id = window.setInterval(() => {
      nowStr = new Date().toLocaleTimeString();
    }, 1000);
    return () => window.clearInterval(id);
  });

  $effect(() => {
    const htmlWidgets = widgets.filter((w) => w.blocks.some((b) => b.kind === 'html'));
    for (const w of htmlWidgets) {
      const block = w.blocks.find((b) => b.kind === 'html');
      if (block && block.kind === 'html') {
        const key = `${w.id}:${w.revision}`;
        if (!(key in cardPreviews)) {
          onRenderPreview(block.html, block.css)
            .then((doc) => {
              cardPreviews = { ...cardPreviews, [key]: doc };
            })
            .catch(() => {});
        }
      }
    }
  });

  async function refreshPreview() {
    previewError = '';
    try {
      previewSrcdoc = await onRenderPreview(htmlDraft, cssDraft);
    } catch (e) {
      previewError = String(e);
    }
  }

  async function createHtmlWidget() {
    previewError = '';
    try {
      // Validate markup before saving.
      await onRenderPreview(htmlDraft, cssDraft);
    } catch (e) {
      previewError = String(e);
      return;
    }
    const id = `html-${Date.now()}`;
    await onSaveWidget({
      id,
      revision: 0,
      kind: 'html',
      title: htmlTitle.trim() || 'Custom card',
      window: {
        monitor: 'primary',
        boundsDip: [80, 120, 340, 240],
        alwaysOnTop: true,
        clickThrough: false,
        opacity: 0.96,
        locked: false,
        visible: true
      },
      theme: 'inherit',
      blocks: [{ kind: 'html', id: 'body', html: htmlDraft, css: cssDraft }],
      grants: [],
      updatedAt: new Date().toISOString()
    });
  }

  async function createNativePanel() {
    const id = `panel-${Date.now()}`;
    await onSaveWidget({
      id,
      revision: 0,
      kind: 'panel',
      title: panelTitle.trim() || 'Focus panel',
      window: {
        monitor: 'primary',
        boundsDip: [60, 100, 340, 310],
        alwaysOnTop: true,
        clickThrough: false,
        opacity: 0.96,
        locked: false,
        visible: true
      },
      theme: 'inherit',
      blocks: [
        { kind: 'clock', id: 'clock' },
        { kind: 'timer', id: 'timer', binding: 'timer.focus.remaining' },
        { kind:'timer', id:'eye', binding:'timer.eyecare.remaining' },
        {
          kind: 'checklist',
          id: 'tasks',
          items: [{ id: `item-${Date.now()}`, text: panelFirstTask.trim() || 'First task', done: false }]
        },
        { kind: 'text', id: 'notes', label: 'Notes', editable: true, value: '' }
      ],
      grants: ['timer.focus.read','timer.eyecare.read'],
      updatedAt: new Date().toISOString()
    });
    panelFirstTask = 'Review open tasks';
  }

  function addChecklistItem(w: WidgetRecord, blockId: string) {
    const key = `${w.id}:${blockId}`;
    const text = (newChecklistItem[key] ?? '').trim();
    if (!text) return;
    const updated: WidgetRecord = {
      ...w,
      blocks: w.blocks.map((b) =>
        b.kind === 'checklist' && b.id === blockId
          ? { ...b, items: [...b.items, { id: `item-${Date.now()}`, text, done: false }] }
          : b
      )
    };
    delete newChecklistItem[key];
    onSaveWidget(updated);
  }

  function removeChecklistItem(w: WidgetRecord, blockId: string, idx: number) {
    const updated: WidgetRecord = {
      ...w,
      blocks: w.blocks.map((b) =>
        b.kind === 'checklist' && b.id === blockId
          ? { ...b, items: b.items.filter((_, i) => i !== idx) }
          : b
      )
    };
    onSaveWidget(updated);
  }

  function firstTimerLabel(widget: WidgetRecord): string {
    const t = focus.timers.find((x) => x.state === 'running') ?? focus.timers.find((x) => x.state === 'paused');
    if (!t && focus.eyeCare.enabled && !widget.blocks.some(item=>item.kind==='timer' && item.binding==='timer.eyecare.remaining')) {
      const eye = focus.eyeCare;
      return (eye.paused ? 'Paused · ' : 'Eye care · ') + formatDuration(eye.intervalSecs - eye.activeElapsedSecs);
    }
    if (!t) return 'No active timer';
    return formatDuration(t.kind === 'stopwatch' ? t.elapsedSecs : t.remainingSecs);
  }
</script>

<div class="stack">
  <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
    <div>
      <h2 style="margin:0;">Widgets & Floating Panels</h2>
      <p class="subtle" style="margin:2px 0 0;">Pin frameless panels on your desktop. Custom HTML runs in a sandboxed iframe with zero scripts or IPC.</p>
    </div>
    <div class="row-wrap">
      <input class="input" bind:value={layoutName} style="width:150px;" aria-label="Layout name" />
      <button class="btn btn-sm" onclick={() => onSaveLayout(layoutName)}>Save layout</button>
      <button class="btn btn-sm" onclick={onUnlockAll}>Unlock panels</button>
    </div>
  </div>

  {#if widgets.length === 0}
    <div class="card subtle">No widgets yet. Create a native panel or sandboxed HTML widget below.</div>
  {:else}
    <div class="grid-2">
      {#each widgets as w (w.id)}
        <article class="card stack-sm">
          <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
            <div>
              <strong>{w.title}</strong>
              <span class="badge" style="margin-left:6px;">{w.kind} · rev {w.revision}</span>
            </div>
            <div class="row-wrap">
              <button class="btn btn-sm" onclick={async () => { await onUndo(w.id); editingTask = {}; editingText = {}; }}>Undo</button>
              <button class="btn btn-sm" onclick={async () => { await onRedo(w.id); editingTask = {}; editingText = {}; }}>Redo</button>
              <button class="btn btn-sm btn-primary" onclick={() => onDetach(w)}>Float</button>
              <button class="btn btn-sm btn-danger" onclick={() => onDelete(w.id)}>Remove</button>
            </div>
          </div>

          <div class="row-wrap subtle win-opts">
            <label class="row"><input type="checkbox" checked={w.window.alwaysOnTop} onchange={(e) => onSaveWidget({ ...w, window: { ...w.window, alwaysOnTop: (e.currentTarget as HTMLInputElement).checked } })} /> Always on top</label>
            <label class="row"><input type="checkbox" checked={w.window.locked} onchange={(e) => onSaveWidget({ ...w, window: { ...w.window, locked: (e.currentTarget as HTMLInputElement).checked } })} /> Locked</label>
            <label class="row"><input type="checkbox" checked={w.window.clickThrough} onchange={(e) => onSaveWidget({ ...w, window: { ...w.window, clickThrough: (e.currentTarget as HTMLInputElement).checked } })} /> Click-through</label>
            <label class="row">
              Opacity
              <input
                type="range"
                min="0.35"
                max="1"
                step="0.05"
                value={w.window.opacity}
                onchange={(e) => onSaveWidget({ ...w, window: { ...w.window, opacity: Number((e.currentTarget as HTMLInputElement).value) } })}
                style="width:74px;"
              />
            </label>
          </div>

          {#each w.blocks as block}
            {#if block.kind === 'clock'}
              <div class="widget-timer mono">{nowStr}</div>
            {:else if block.kind === 'timer' && block.binding === 'timer.eyecare.remaining'}
            {#if focus.eyeCare.enabled}
              <div class="badge badge-accent">Eye care · {focus.eyeCare.paused ? 'Paused · ' : ''}{formatDuration(focus.eyeCare.intervalSecs-focus.eyeCare.activeElapsedSecs)}</div>
            {/if}
          {:else if block.kind === 'timer'}
              <div class={['widget-timer mono', { 'dim': !focus.eyeCare.enabled && !focus.timers.some((x) => x.state === 'running' || x.state === 'paused') }]}>
                {firstTimerLabel(w)}
              </div>
            {:else if block.kind === 'checklist'}
              <div class="stack-xs">
                {#each block.items as item, idx}
                  <div class="row">
                    <input
                      type="checkbox"
                      checked={item.done}
                      onchange={() => onToggleTask(w.id, block.id, idx, w.revision)}
                      aria-label={`Mark ${item.text} done`}
                    />
                    <input
                      class="input"
                      style={item.done ? 'text-decoration:line-through; opacity:0.65;' : ''}
                      value={editingTask[`${w.id}:${block.id}:${idx}`] ?? item.text}
                      oninput={(e) => (editingTask[`${w.id}:${block.id}:${idx}`] = (e.currentTarget as HTMLInputElement).value)}
                      aria-label={`Checklist item ${idx + 1}`}
                    />
                    <button
                      class="btn btn-sm"
                      onclick={async () => {
                        const k = `${w.id}:${block.id}:${idx}`;
                        await onUpdateTask(w.id, block.id, idx, editingTask[k] ?? item.text, w.revision);
                        delete editingTask[k];
                      }}
                    >
                      Save
                    </button>
                    <button class="btn btn-sm btn-danger" onclick={() => removeChecklistItem(w, block.id, idx)} title="Remove item">×</button>
                  </div>
                {/each}
                <div class="row">
                  <input
                    class="input"
                    placeholder="Add checklist item…"
                    value={newChecklistItem[`${w.id}:${block.id}`] ?? ''}
                    oninput={(e) => (newChecklistItem[`${w.id}:${block.id}`] = (e.currentTarget as HTMLInputElement).value)}
                    onkeydown={(e) => { if (e.key === 'Enter') addChecklistItem(w, block.id); }}
                  />
                  <button class="btn btn-sm" onclick={() => addChecklistItem(w, block.id)}>Add</button>
                </div>
              </div>
            {:else if block.kind === 'text'}
              <div class="field">
                {#if block.label}<label for={`${w.id}-${block.id}`}>{block.label}</label>{/if}
                <textarea
                  id={`${w.id}-${block.id}`}
                  class="textarea"
                  rows="2"
                  value={editingText[`${w.id}:${block.id}`] ?? block.value}
                  oninput={(e) => (editingText[`${w.id}:${block.id}`] = (e.currentTarget as HTMLTextAreaElement).value)}
                  readonly={!block.editable}
                ></textarea>
                {#if block.editable}
                  <div class="row" style="justify-content:flex-end;">
                    <button
                      class="btn btn-sm"
                      onclick={async () => {
                        const k = `${w.id}:${block.id}`;
                        await onUpdateText(w.id, block.id, editingText[k] ?? block.value, w.revision);
                        delete editingText[k];
                      }}
                    >
                      Save note
                    </button>
                  </div>
                {/if}
              </div>
            {:else if block.kind === 'html'}
              {#if cardPreviews[`${w.id}:${w.revision}`]}
                <iframe
                  title={w.title}
                  sandbox=""
                  srcdoc={cardPreviews[`${w.id}:${w.revision}`]}
                  class="preview-frame"
                ></iframe>
              {:else}
                <div class="subtle">Sandboxed HTML/CSS block ({block.html.length} chars)</div>
              {/if}
            {/if}
          {/each}
        </article>
      {/each}
    </div>
  {/if}

  <div class="grid-2">
    <section class="card stack-sm">
      <div class="row" style="justify-content:space-between;">
        <h3 style="margin:0;">New Native Panel</h3>
        <button class="btn btn-sm btn-primary" onclick={createNativePanel}>Create panel</button>
      </div>
      <div class="field">
        <label for="panel-title">Title</label>
        <input id="panel-title" class="input" bind:value={panelTitle} />
      </div>
      <div class="field">
        <label for="panel-task">First checklist item</label>
        <input id="panel-task" class="input" bind:value={panelFirstTask} />
      </div>
      <div class="subtle">Includes live clock, bound active timer, interactive checklist, and editable notes.</div>
    </section>

    <section class="card stack-sm">
      <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
        <h3 style="margin:0;">Isolated HTML/CSS Builder</h3>
        <div class="row">
          <button class="btn btn-sm" onclick={refreshPreview}>Preview</button>
          <button class="btn btn-sm btn-primary" onclick={createHtmlWidget}>Pin widget</button>
        </div>
      </div>
      <input class="input" bind:value={htmlTitle} placeholder="Widget title" aria-label="Widget title" />
      <div class="grid-2">
        <div class="field">
          <label for="html-editor">HTML (no script/iframe/external URLs)</label>
          <textarea id="html-editor" class="textarea mono" rows="4" bind:value={htmlDraft}></textarea>
        </div>
        <div class="field">
          <label for="css-editor">CSS (supports --sage-accent)</label>
          <textarea id="css-editor" class="textarea mono" rows="4" bind:value={cssDraft}></textarea>
        </div>
      </div>
      {#if previewError}
        <div class="badge badge-danger">{previewError}</div>
      {/if}
      {#if previewSrcdoc}
        <iframe title="Isolated widget preview" sandbox="" srcdoc={previewSrcdoc} class="preview-frame"></iframe>
      {/if}
    </section>
  </div>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .stack-xs { display: flex; flex-direction: column; gap: 6px; }
  .win-opts { font-size: 12px; gap: 10px; padding: 6px 8px; background: var(--bg-panel); border-radius: var(--radius-sm); }
  .widget-timer { font-size: 24px; font-weight: 700; color: var(--sage-accent); padding: 8px 12px; background: var(--bg-panel); border-radius: var(--radius-sm); text-align: center; }
  .widget-timer.dim { font-size: 14px; font-weight: 500; color: var(--text-muted); }
  .preview-frame { width: 100%; height: 140px; border: 1px solid var(--border); border-radius: var(--radius-sm); background: #0d1110; }
</style>
