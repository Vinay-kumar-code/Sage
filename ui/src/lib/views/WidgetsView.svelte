<script lang="ts">
  import type { FocusSnapshot, WidgetRecord } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    widgets: WidgetRecord[];
    focus: FocusSnapshot;
    onSaveWidget: (w: WidgetRecord) => void;
    onUpdateTask: (widgetId: string, blockId: string, idx: number, text: string, rev: number) => void;
    onUndo: (id: string) => void;
    onRedo: (id: string) => void;
    onDelete: (id: string) => void;
    onDetach: (w: WidgetRecord) => void;
    onUnlockAll: () => void;
    onRenderPreview: (html: string, css: string) => Promise<string>;
    onSaveLayout: (name: string) => void;
  }

  let {
    widgets,
    focus,
    onSaveWidget,
    onUpdateTask,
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
  let previewSrcdoc = $state('');
  let previewError = $state('');
  let layoutName = $state('Study desk');
  let editingTask: Record<string, string> = $state({});

  async function refreshPreview() {
    previewError = '';
    try {
      previewSrcdoc = await onRenderPreview(htmlDraft, cssDraft);
    } catch (e) {
      previewError = String(e);
    }
  }

  function createHtmlWidget() {
    const id = `html-${Date.now()}`;
    onSaveWidget({
      id,
      revision: 0,
      kind: 'html',
      title: htmlTitle.trim() || 'Custom card',
      window: {
        monitor: 'primary',
        boundsDip: [80, 120, 320, 220],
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

  function firstTimerRemaining(): string {
    const t = focus.timers.find((x) => x.state === 'running' || x.state === 'paused');
    return t ? formatDuration(t.kind === 'stopwatch' ? t.elapsedSecs : t.remainingSecs) : '25:00';
  }
</script>

<div class="stack">
  <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
    <div>
      <h2 style="margin:0;">Widgets & Floating Panels</h2>
      <p class="subtle" style="margin:2px 0 0;">Pin independent panels outside chat. Custom HTML runs in a sandboxed iframe with zero scripts or IPC.</p>
    </div>
    <div class="row-wrap">
      <input class="input" bind:value={layoutName} style="width:150px;" aria-label="Layout name" />
      <button class="btn btn-sm" onclick={() => onSaveLayout(layoutName)}>Save layout</button>
      <button class="btn btn-sm" onclick={onUnlockAll}>Unlock panels</button>
    </div>
  </div>

  <div class="grid-2">
    {#each widgets as w}
      <article class="card stack-sm">
        <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
          <div>
            <strong>{w.title}</strong>
            <span class="badge" style="margin-left:6px;">{w.kind} · rev {w.revision}</span>
          </div>
          <div class="row-wrap">
            <button class="btn btn-sm" onclick={() => onUndo(w.id)}>Undo</button>
            <button class="btn btn-sm" onclick={() => onRedo(w.id)}>Redo</button>
            <button class="btn btn-sm btn-primary" onclick={() => onDetach(w)}>Detach</button>
            <button class="btn btn-sm btn-danger" onclick={() => onDelete(w.id)}>Remove</button>
          </div>
        </div>

        {#each w.blocks as block}
          {#if block.kind === 'timer'}
            <div class="widget-timer mono">{firstTimerRemaining()}</div>
          {:else if block.kind === 'checklist'}
            <div class="stack-xs">
              {#each block.items as item, idx}
                <div class="row">
                  <input
                    class="input"
                    value={editingTask[`${w.id}:${block.id}:${idx}`] ?? item.text}
                    oninput={(e) => (editingTask[`${w.id}:${block.id}:${idx}`] = (e.currentTarget as HTMLInputElement).value)}
                    aria-label={`Checklist item ${idx + 1}`}
                  />
                  <button
                    class="btn btn-sm"
                    onclick={() =>
                      onUpdateTask(
                        w.id,
                        block.id,
                        idx,
                        editingTask[`${w.id}:${block.id}:${idx}`] ?? item.text,
                        w.revision
                      )}
                  >
                    Save
                  </button>
                </div>
              {/each}
            </div>
          {:else if block.kind === 'text'}
            <div class="field">
              {#if block.label}<label for={block.id}>{block.label}</label>{/if}
              <textarea id={block.id} class="textarea" rows="2" value={block.value} readonly={!block.editable}></textarea>
            </div>
          {:else if block.kind === 'html'}
            <div class="subtle">Sandboxed HTML/CSS block ({block.html.length} chars)</div>
          {/if}
        {/each}
      </article>
    {/each}
  </div>

  <section class="card stack-sm">
    <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
      <h3 style="margin:0;">Isolated HTML/CSS Widget Builder</h3>
      <div class="row">
        <button class="btn btn-sm" onclick={refreshPreview}>Preview sanitized</button>
        <button class="btn btn-sm btn-primary" onclick={createHtmlWidget}>Pin widget</button>
      </div>
    </div>
    <input class="input" bind:value={htmlTitle} placeholder="Widget title" aria-label="Widget title" />
    <div class="grid-2">
      <div class="field">
        <label for="html-editor">HTML (no script/iframe/external URLs)</label>
        <textarea id="html-editor" class="textarea mono" rows="5" bind:value={htmlDraft}></textarea>
      </div>
      <div class="field">
        <label for="css-editor">CSS (supports --sage-accent & --sage-on-accent)</label>
        <textarea id="css-editor" class="textarea mono" rows="5" bind:value={cssDraft}></textarea>
      </div>
    </div>
    {#if previewError}
      <div class="badge badge-danger">{previewError}</div>
    {/if}
    {#if previewSrcdoc}
      <iframe
        title="Isolated widget preview"
        sandbox=""
        srcdoc={previewSrcdoc}
        style="width:100%; height:140px; border:1px solid var(--border); border-radius:var(--radius-sm); background:#0d1110;"
      ></iframe>
    {/if}
  </section>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .stack-xs { display: flex; flex-direction: column; gap: 6px; }
  .widget-timer { font-size: 28px; font-weight: 700; color: var(--sage-accent); padding: 8px 12px; background: var(--bg-panel); border-radius: var(--radius-sm); text-align: center; }
</style>
