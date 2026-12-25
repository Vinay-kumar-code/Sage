<script lang="ts">
  import type { FocusSnapshot, WidgetRecord } from '../types';
  import { formatDuration } from '../api';

  interface Props {
    widget: WidgetRecord | null;
    focus: FocusSnapshot;
    srcdoc: string;
  }
  let { widget, focus, srcdoc }: Props = $props();

  function remaining(): string {
    const t = focus.timers.find((x) => x.state === 'running' || x.state === 'paused');
    return t ? formatDuration(t.kind === 'stopwatch' ? t.elapsedSecs : t.remainingSecs) : '25:00';
  }
</script>

<div class="float-panel" data-tauri-drag-region>
  {#if !widget}
    <div class="subtle">Widget not found.</div>
  {:else}
    <div class="row" style="justify-content:space-between; margin-bottom:8px;" data-tauri-drag-region>
      <strong style="color:var(--sage-accent);">{widget.title}</strong>
      <span class="subtle">rev {widget.revision}</span>
    </div>
    {#each widget.blocks as b}
      {#if b.kind === 'timer'}
        <div class="mono" style="font-size:28px; font-weight:700; text-align:center; padding:8px 0;">{remaining()}</div>
      {:else if b.kind === 'checklist'}
        <ul class="list">
          {#each b.items as it}
            <li>{it.done ? '✓' : '○'} {it.text}</li>
          {/each}
        </ul>
      {:else if b.kind === 'text'}
        <div class="subtle" style="margin-top:6px;">{b.value}</div>
      {:else if b.kind === 'html' && srcdoc}
        <iframe title={widget.title} sandbox="" {srcdoc} style="width:100%; height:140px; border:0;"></iframe>
      {/if}
    {/each}
  {/if}
</div>

<style>
  .float-panel {
    height: 100%;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--sage-accent-border);
    background: rgba(20, 26, 24, 0.94);
    box-shadow: var(--shadow);
    overflow: auto;
  }
  .list { margin: 4px 0; padding-left: 18px; }
</style>
