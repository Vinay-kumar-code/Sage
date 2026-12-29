<script lang="ts">
  import WidgetMeters from './WidgetMeters.svelte';
  import WidgetFrame from './WidgetFrame.svelte';
  import { onMount } from 'svelte';
  import type { FocusSnapshot, WidgetRecord } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    widgets: WidgetRecord[];
    layouts: { name: string }[];
    themeVersion: number;
    onRestoreLayout: (name: string) => Promise<void>;
    focus: FocusSnapshot;
    onSaveWidget: (w: WidgetRecord) => Promise<WidgetRecord | undefined>;
    onUpdateTask: (widgetId: string, blockId: string, idx: number, text: string, rev: number) => Promise<boolean>;
    onToggleTask: (widgetId: string, blockId: string, idx: number, rev: number) => Promise<boolean>;
    onUpdateText: (widgetId: string, blockId: string, text: string, rev: number) => Promise<boolean>;
    onUndo: (id: string) => Promise<boolean>;
    onRedo: (id: string) => Promise<boolean>;
    onDelete: (id: string) => Promise<void>;
    onDetach: (w: WidgetRecord) => Promise<void>;
    onUnlockAll: () => Promise<void>;
    onRenderPreview: (html: string, css: string) => Promise<string>;
    onSaveLayout: (name: string) => Promise<void>;
  }

  let {
    widgets, layouts, themeVersion, onRestoreLayout,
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
  let cssDraft = $state('.card { border: 1px solid var(--sage-accent-border); border-radius: 10px; padding: 12px; background: var(--sage-surface); color: var(--sage-text); } h4 { color: var(--sage-accent); margin: 0 0 6px; }');
  let htmlTitle = $state('Custom HTML card');
  let panelTitle = $state('Focus panel');
  let panelFirstTask = $state('Review open tasks');
  let previewVisible = $state(false);
  let previewError = $state('');
  let layoutName = $state('Study desk');
  let editingTask: Record<string, string> = $state({});
  let editingText: Record<string, string> = $state({});
  let newChecklistItem: Record<string, string> = $state({});
  let pinning = $state(false);
  let showLoad = $state(false);
  let showAudio = $state(false);
  let nowStr = $state(new Date().toLocaleTimeString());

  onMount(() => {
    const id = window.setInterval(() => {
      nowStr = new Date().toLocaleTimeString();
    }, 1000);
    return () => window.clearInterval(id);
  });

  async function createHtmlWidget() {
    if (pinning) return;
    pinning = true;
    try { await pinCard(); } finally { pinning = false; }
  }

  async function pinCard() {
    const html = htmlDraft, css = cssDraft, title = htmlTitle.trim();
    previewError = '';
    try {
      // Validate markup before saving.
      await onRenderPreview(html, css);
    } catch (e) {
      previewError = String(e);
      return;
    }
    const id = `html-${Date.now()}`;
    const saved = await onSaveWidget({
      id,
      revision: 0,
      kind: 'html',
      title: title || 'Custom card',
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
      blocks: [{ kind: 'html', id: 'body', html, css }],
      grants: [],
      updatedAt: new Date().toISOString()
    });
    if (saved) await onDetach(saved);
  }

  async function createNativePanel() {
    const id = `panel-${Date.now()}`;
    const saved = await onSaveWidget({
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
        ...(showLoad ? [{ kind: 'resource_graph' as const, id: 'load' }] : []),
        ...(showAudio ? [{ kind: 'audio_meter' as const, id: 'mic' }] : []),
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
    if (saved) panelFirstTask = 'Review open tasks';
  }

  async function addChecklistItem(w: WidgetRecord, blockId: string) {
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
    if (await onSaveWidget(updated) && newChecklistItem[key]?.trim() === text) delete newChecklistItem[key];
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

  async function history(w: WidgetRecord, action: (id: string) => Promise<boolean>) {
    if (!await action(w.id)) return;
    for (const drafts of [editingTask, editingText]) {
      for (const key of Object.keys(drafts)) if (key.startsWith(w.id + ':')) delete drafts[key];
    }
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
      {#if layouts.length}
        <select class="input" aria-label="Saved layouts" value="" onchange={e => { layoutName = e.currentTarget.value; e.currentTarget.value = ''; }}>
          <option value="" disabled>Saved layouts</option>
          {#each layouts as layout}<option value={layout.name}>{layout.name}</option>{/each}
        </select>
      {/if}
      <input class="input" bind:value={layoutName} style="width:150px;" aria-label="Layout name" />
      <button class="btn btn-sm" disabled={!layoutName.trim()} onclick={() => onSaveLayout(layoutName)}>{layouts.some(l => l.name === layoutName.trim()) ? 'Update layout' : 'Save layout'}</button>
      <button class="btn btn-sm" disabled={!layouts.some(l => l.name === layoutName.trim())} onclick={() => onRestoreLayout(layoutName.trim())}>Restore layout</button>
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
              <button class="btn btn-sm" onclick={() => history(w, onUndo)}>Undo</button>
              <button class="btn btn-sm" onclick={() => history(w, onRedo)}>Redo</button>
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

          <fieldset disabled={w.window.locked} class="stack-sm">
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
                {#each block.items as item, idx (item.id)}
                  <div class="row">
                    <input
                      type="checkbox"
                      checked={item.done}
                      onchange={async (event) => {
                        const input = event.currentTarget;
                        if (!await onToggleTask(w.id, block.id, idx, w.revision)) input.checked = item.done;
                      }}
                      aria-label={`Mark ${item.text} done`}
                    />
                    <input
                      class="input"
                      style={item.done ? 'text-decoration:line-through; opacity:0.65;' : ''}
                      value={editingTask[`${w.id}:${block.id}:${item.id}`] ?? item.text}
                      oninput={(e) => (editingTask[`${w.id}:${block.id}:${item.id}`] = (e.currentTarget as HTMLInputElement).value)}
                      aria-label={`Checklist item ${idx + 1}`}
                    />
                    <button
                      class="btn btn-sm"
                      onclick={async () => {
                        const k = `${w.id}:${block.id}:${item.id}`;
                        const value = editingTask[k] ?? item.text;
                        if (await onUpdateTask(w.id, block.id, idx, value, w.revision) && editingTask[k] === value) delete editingTask[k];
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
                        const value = editingText[k] ?? block.value;
                        if (await onUpdateText(w.id, block.id, value, w.revision) && editingText[k] === value) delete editingText[k];
                      }}
                    >
                      Save note
                    </button>
                  </div>
                {/if}
              </div>
            {:else if block.kind === 'markdown'}
              <pre style="white-space:pre-wrap; overflow-wrap:anywhere;">{block.content}</pre>
            {:else if block.kind === 'table'}
              <div style="overflow:auto;">
                <table>
                  <thead><tr>{#each block.headers as header}<th>{header}</th>{/each}</tr></thead>
                  <tbody>{#each block.rows as row}<tr>{#each row as cell}<td>{cell}</td>{/each}</tr>{/each}</tbody>
                </table>
              </div>
            {:else if block.kind === 'audio_meter' || block.kind === 'resource_graph'}
              {#key block.kind}<WidgetMeters kind={block.kind} />{/key}
            {:else if block.kind === 'html'}
              <WidgetFrame title={w.title} html={block.html} css={block.css} {themeVersion}
                onSave={async (html, css) => !!await onSaveWidget({
                  ...w,
                  blocks: w.blocks.map(b => b.kind === 'html' && b.id === block.id ? { ...b, html, css } : b)
                })} />
          {/if}
          {/each}
          </fieldset>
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
      <label class="row"><input type="checkbox" bind:checked={showLoad} /> CPU and memory usage</label>
      <label class="row"><input type="checkbox" bind:checked={showAudio} /> Mic level during Live or dictation</label>
      <div class="subtle">Includes live clock, bound active timer, interactive checklist, and editable notes.</div>
    </section>

    <section class="card stack-sm">
      <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
        <h3 style="margin:0;">Isolated HTML/CSS Builder</h3>
        <div class="row">
          <button class="btn btn-sm" onclick={() => { previewVisible = !previewVisible; previewError = ''; }}>{previewVisible ? 'Hide preview' : 'Preview'}</button>
          <button class="btn btn-sm btn-primary" disabled={pinning} onclick={createHtmlWidget}>Pin widget</button>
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
      {#if previewVisible}
        <WidgetFrame title="Isolated widget preview" html={htmlDraft} css={cssDraft} {themeVersion} />
      {/if}
    </section>
  </div>
</div>

<style>
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  select.input { width: auto; max-width: 180px; }
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .stack-xs { display: flex; flex-direction: column; gap: 6px; }
  .win-opts { font-size: 12px; gap: 10px; padding: 6px 8px; background: var(--bg-panel); border-radius: var(--radius-sm); }
  .widget-timer { font-size: 24px; font-weight: 700; color: var(--sage-accent); padding: 8px 12px; background: var(--bg-panel); border-radius: var(--radius-sm); text-align: center; }
  .widget-timer.dim { font-size: 14px; font-weight: 500; color: var(--text-muted); }
</style>
