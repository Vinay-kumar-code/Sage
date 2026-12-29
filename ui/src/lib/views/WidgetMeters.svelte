<script lang="ts">
  import { onMount } from 'svelte';
  import { invokeCmd, listenEvent } from '../api';

  let { kind }: { kind: 'audio_meter' | 'resource_graph' } = $props();
  let values = $state<number[]>([]);
  let error = $state(false);
  const labels = $derived(kind === 'audio_meter' ? ['Mic'] : ['CPU', 'RAM']);
  const percent = (n: number) => Math.min(100, Math.max(0, Math.round(n)));

  onMount(() => {
    let disposed = false;
    let timer: number | undefined;
    let unlisten: (() => void) | undefined;

    async function sample() {
      if (!document.hidden) {
        try {
          const load = await invokeCmd<number[]>('widget_load');
          if (!disposed) { values = load.map(percent); error = false; }
        } catch { error = true; }
      }
      if (!disposed) timer = window.setTimeout(sample, 3000);
    }

    if (kind === 'resource_graph') void sample();
    else {
      listenEvent<number>('sage:widget-level', level => {
        values = [percent(level * 100)];
        window.clearTimeout(timer);
        timer = window.setTimeout(() => { values = []; }, 650);
      }).then(stop => { if (disposed) stop(); else unlisten = stop; })
        .catch(() => { error = true; });
    }
    return () => { disposed = true; window.clearTimeout(timer); unlisten?.(); };
  });
</script>

<div class="readings">
  {#if error}
    <span class="subtle">Meter unavailable</span>
  {:else}
    {#each labels as label, i}
      <div class="reading">
        <span>{label}</span>
        <meter aria-label={label} min="0" max="100" value={values[i] ?? 0}></meter>
        <span class="mono">{values[i] !== undefined ? values[i] + '%' : kind === 'audio_meter' ? 'Idle' : '…'}</span>
      </div>
    {/each}
  {/if}
</div>

<style>
  .readings { display: grid; gap: 4px; font-size: 12px; }
  .reading { display: grid; grid-template-columns: 3em 1fr 4em; gap: 6px; align-items: center; }
  .mono { text-align: right; }
  meter { width: 100%; height: 14px; }
  meter::-webkit-meter-bar { background: var(--bg-hover); border: none; }
  meter::-webkit-meter-optimum-value { background: var(--sage-accent); }
</style>
