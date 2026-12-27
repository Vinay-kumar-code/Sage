<script lang="ts">
  import { onMount } from 'svelte';
  import type { SystemToast } from '../types';
  import Icon from '../components/Icon.svelte';

  interface Props {
    toasts: SystemToast[];
    onDismiss: (id: string) => void;
  }

  let { toasts, onDismiss }: Props = $props();
  let nowMs = $state(Date.now());

  onMount(() => {
    const id = window.setInterval(() => {
      nowMs = Date.now();
    }, 100);
    return () => window.clearInterval(id);
  });

  function remainingPct(t: SystemToast): number {
    const total = Math.max(1000, t.durationMs || 10000);
    const left = Math.max(0, t.expiresAtMs - nowMs);
    return Math.min(100, (left / total) * 100);
  }

  function remainingSecs(t: SystemToast): number {
    return Math.max(0, Math.ceil((t.expiresAtMs - nowMs) / 1000));
  }
</script>

<div class="toast-stack" role="status" aria-live="polite">
  {#each toasts as t (t.id)}
    <article class={['sys-toast', t.severity]}>
      <div class="accent-bar"></div>
      <div class="body">
        <div class="head">
          <span class="ico">
            <Icon name={t.severity === 'warning' || t.severity === 'error' ? 'bell' : 'check'} size={14} />
          </span>
          <strong class="title">{t.title}</strong>
          {#if t.metricLabel}
            <span class="metric mono">{t.metricLabel}</span>
          {/if}
          <span class="secs mono">{remainingSecs(t)}s</span>
          <button type="button" class="x-btn" onclick={() => onDismiss(t.id)} aria-label="Dismiss notification">
            <Icon name="x" size={12} />
          </button>
        </div>
        <div class="msg">{t.message}</div>
      </div>
      <div class="progress-track">
        <div class="progress-fill" style={`width:${remainingPct(t)}%;`}></div>
      </div>
    </article>
  {/each}
</div>

<style>
  .toast-stack {
    width: 100%;
    height: 100vh;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    background: transparent;
  }

  .sys-toast {
    position: relative;
    overflow: hidden;
    display: flex;
    border-radius: 15px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(12, 18, 22, 0.90);
    backdrop-filter: blur(26px) saturate(185%);
    -webkit-backdrop-filter: blur(26px) saturate(185%);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.48), inset 0 1px 0 rgba(255, 255, 255, 0.14);
    color: #f2f7f6;
    animation: slideIn 180ms ease-out;
  }

  .sys-toast.warning {
    border-color: rgba(244, 190, 88, 0.55);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.48), 0 0 18px rgba(244, 190, 88, 0.18);
  }

  .sys-toast.error {
    border-color: rgba(242, 114, 114, 0.60);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.48), 0 0 18px rgba(242, 114, 114, 0.22);
  }

  .accent-bar {
    width: 4px;
    flex-shrink: 0;
    background: var(--sage-accent);
  }
  .sys-toast.warning .accent-bar { background: var(--warn); }
  .sys-toast.error .accent-bar { background: var(--danger); }

  .body {
    flex: 1;
    min-width: 0;
    padding: 10px 11px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .ico {
    display: inline-flex;
    color: var(--sage-accent);
    flex-shrink: 0;
  }
  .sys-toast.warning .ico { color: var(--warn); }
  .sys-toast.error .ico { color: var(--danger); }

  .title {
    font-size: 12.6px;
    font-weight: 660;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 1;
  }

  .metric {
    font-size: 10.5px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.09);
    border: 1px solid rgba(255, 255, 255, 0.12);
    white-space: nowrap;
  }
  .sys-toast.warning .metric {
    background: var(--warn-soft);
    border-color: rgba(244, 190, 88, 0.45);
    color: var(--warn);
  }
  .sys-toast.error .metric {
    background: var(--danger-soft);
    border-color: rgba(242, 114, 114, 0.45);
    color: var(--danger);
  }

  .secs {
    font-size: 10.5px;
    color: rgba(235, 244, 242, 0.56);
    flex-shrink: 0;
  }

  .x-btn {
    width: 22px;
    height: 22px;
    padding: 0;
    border-radius: 999px;
    border: 0;
    background: transparent;
    color: rgba(235, 244, 242, 0.65);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .x-btn:hover { background: rgba(255, 255, 255, 0.14); color: #fff; }

  .msg {
    font-size: 12px;
    line-height: 1.4;
    color: rgba(238, 245, 244, 0.86);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .progress-track {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgba(255, 255, 255, 0.08);
  }
  .progress-fill {
    height: 100%;
    background: var(--sage-accent);
    transition: width 90ms linear;
  }
  .sys-toast.warning .progress-fill { background: var(--warn); }
  .sys-toast.error .progress-fill { background: var(--danger); }

  @keyframes slideIn {
    from { opacity: 0; transform: translateX(18px); }
    to { opacity: 1; transform: translateX(0); }
  }
</style>
