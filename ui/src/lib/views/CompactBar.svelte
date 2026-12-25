<script lang="ts">
  import type { RuntimeSnapshot } from '../types';
  interface Props {
    runtime: RuntimeSnapshot;
    onStop: () => void;
    onOpenMain: () => void;
    onStopSharing: () => void;
  }
  let { runtime, onStop, onOpenMain, onStopSharing }: Props = $props();
</script>

<div class="compact-bar" data-tauri-drag-region>
  <div class="row" style="justify-content:space-between;" data-tauri-drag-region>
    <div class="row" data-tauri-drag-region>
      <span class="dot"></span>
      <strong style="letter-spacing:0.06em;">SAGE</strong>
      <span class="badge badge-accent">{runtime.voiceState}</span>
      <span class="subtle">{runtime.controlMode === 'execute' ? 'Execute' : runtime.controlMode === 'guide' ? 'Guide only' : 'Observe'}</span>
    </div>
    <div class="row">
      {#if runtime.sharingActive}
        <button class="btn btn-sm btn-danger" onclick={onStopSharing}>Stop sharing</button>
      {/if}
      <button class="btn btn-sm btn-danger" onclick={onStop}>Stop</button>
      <button class="btn btn-sm btn-primary" onclick={onOpenMain}>Chat</button>
    </div>
  </div>
</div>

<style>
  .compact-bar {
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 12px 16px;
    border-radius: 14px;
    border: 1px solid var(--sage-accent-border);
    background: rgba(13, 17, 16, 0.94);
    box-shadow: var(--shadow);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--sage-accent);
  }
</style>
