<script lang="ts">
  import type { Annotation } from '../types';

  interface Props {
    annotations: Annotation[];
  }

  let { annotations }: Props = $props();

  function arrowEnd(a: Annotation): { x: number; y: number } {
    return {
      x: a.endX ?? a.x + a.width,
      y: a.endY ?? a.y + a.height
    };
  }

  function safeColor(c: string | null | undefined): string {
    return c && /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(c) ? c : '#58B994';
  }

  function arrowGeom(a: Annotation) {
    const end = arrowEnd(a);
    const dx = end.x - a.x;
    const dy = end.y - a.y;
    const len = Math.max(1, Math.hypot(dx, dy));
    const ux = dx / len;
    const uy = dy / len;
    const headLen = 16;
    const headW = 7.5;
    const tipBackX = end.x - ux * headLen;
    const tipBackY = end.y - uy * headLen;
    const p1x = tipBackX - uy * headW;
    const p1y = tipBackY + ux * headW;
    const p2x = tipBackX + uy * headW;
    const p2y = tipBackY - ux * headW;
    return {
      endX: end.x,
      endY: end.y,
      tipBackX,
      tipBackY,
      points: `${end.x},${end.y} ${p1x},${p1y} ${p2x},${p2y}`
    };
  }

  function boxDims(a: Annotation): { w: number; h: number } {
    const w = Math.max(a.kind === 'circle' || a.kind === 'oval' ? 36 : 40, a.width);
    const h = a.kind === 'circle' || a.kind === 'square' ? w : Math.max(28, a.height);
    return { w, h };
  }

  let prepared = $derived(
    annotations.map((a) => ({
      a,
      col: safeColor(a.color),
      sw: Math.max(2, a.strokeWidth || 3),
      arrow: arrowGeom(a),
      dims: boxDims(a)
    }))
  );
</script>

<div class="overlay-stage" aria-hidden="true">
  <svg class="overlay-svg" width="100%" height="100%" preserveAspectRatio="none">
    <defs>
      <filter id="sage-glow" x="-40%" y="-40%" width="180%" height="180%">
        <feGaussianBlur stdDeviation="4" result="blur" />
        <feMerge>
          <feMergeNode in="blur" />
          <feMergeNode in="SourceGraphic" />
        </feMerge>
      </filter>

      {#each annotations.filter((a) => a.kind === 'spotlight') as sp (sp.id)}
        <mask id={`mask-${sp.id}`}>
          <rect x="0" y="0" width="100%" height="100%" fill="white" />
          <rect
            x={sp.x}
            y={sp.y}
            width={Math.max(40, sp.width)}
            height={Math.max(28, sp.height)}
            rx={sp.cornerRadius || 14}
            fill="black"
          />
        </mask>
      {/each}
    </defs>

    {#each prepared as { a, col, sw, arrow } (a.id)}
      {#if a.kind === 'spotlight'}
        <rect
          x="0"
          y="0"
          width="100%"
          height="100%"
          fill="rgba(0, 0, 0, 0.56)"
          mask={`url(#mask-${a.id})`}
        />
        <rect
          x={a.x}
          y={a.y}
          width={Math.max(40, a.width)}
          height={Math.max(28, a.height)}
          rx={a.cornerRadius || 14}
          fill="none"
          stroke={col}
          stroke-width={sw}
          filter="url(#sage-glow)"
          opacity={a.opacity}
          class={{ 'pulse-stroke': a.pulse }}
        />
      {:else if a.kind === 'arrow'}
        <g opacity={a.opacity} filter="url(#sage-glow)">
          <circle cx={a.x} cy={a.y} r="5.5" fill={col} />
          <line
            x1={a.x}
            y1={a.y}
            x2={arrow.tipBackX}
            y2={arrow.tipBackY}
            stroke={col}
            stroke-width={sw + 0.5}
            stroke-linecap="round"
          />
          <polygon points={arrow.points} fill={col} />
        </g>
        <circle
          cx={arrow.endX}
          cy={arrow.endY}
          r="14"
          fill="none"
          stroke={col}
          stroke-width="2.2"
          opacity={0.75}
          class={{ 'pulse-ring-svg': a.pulse }}
        />
      {:else if a.kind === 'line'}
        <line
          x1={a.x}
          y1={a.y}
          x2={arrow.endX}
          y2={arrow.endY}
          stroke={col}
          stroke-width={sw}
          stroke-linecap="round"
          opacity={a.opacity}
          filter="url(#sage-glow)"
        />
      {/if}
    {/each}
  </svg>

  {#each prepared as { a, col, dims } (a.id)}
    {#if a.kind === 'pointer'}
      <div
        class="pointer-node"
        style={`left:${a.x}px; top:${a.y}px; --guide-color:${col}; opacity:${a.opacity};`}
      >
        <div class={['ring', { 'pulse-ring': a.pulse }]}></div>
        <div class={['ring inner', { 'pulse-ring delayed': a.pulse }]}></div>
        <div class="pointer-dot"></div>
        <svg class="cursor-glyph" width="26" height="26" viewBox="0 0 24 24" fill="none">
          <path
            d="M4 3l7.2 17 2.4-7.1L20.8 10.5 4 3z"
            fill={col}
            stroke="#06100d"
            stroke-width="1.6"
            stroke-linejoin="round"
          />
        </svg>
        {#if a.stepNumber}
          <span class="step-chip">{a.stepNumber}</span>
        {/if}
        {#if a.text}
          <div class="callout pointer-callout">{a.text}</div>
        {/if}
      </div>
    {:else if a.kind === 'circle' || a.kind === 'oval'}
      <div
        class={['shape-box oval', { 'pulse-box': a.pulse }]}
        style={`left:${a.x}px; top:${a.y}px; width:${dims.w}px; height:${dims.h}px; --guide-color:${col}; border-width:${Math.max(2, a.strokeWidth || 3)}px; opacity:${a.opacity};`}
      >
        {#if a.stepNumber}
          <span class="step-chip corner">{a.stepNumber}</span>
        {/if}
        {#if a.text}
          <div class="callout below-callout">{a.text}</div>
        {/if}
      </div>
    {:else if a.kind === 'rect' || a.kind === 'square'}
      <div
        class={['shape-box rect', { 'pulse-box': a.pulse }]}
        style={`left:${a.x}px; top:${a.y}px; width:${dims.w}px; height:${dims.h}px; border-radius:${a.cornerRadius || 10}px; --guide-color:${col}; border-width:${Math.max(2, a.strokeWidth || 3)}px; opacity:${a.opacity};`}
      >
        {#if a.stepNumber}
          <span class="step-chip corner">{a.stepNumber}</span>
        {/if}
        {#if a.text}
          <div class="callout below-callout">{a.text}</div>
        {/if}
      </div>
    {:else if a.kind === 'spotlight'}
      <div
        class="spotlight-meta"
        style={`left:${a.x}px; top:${a.y + Math.max(28, a.height) + 12}px; --guide-color:${col}; opacity:${a.opacity};`}
      >
        {#if a.stepNumber}
          <span class="step-inline">{a.stepNumber}</span>
        {/if}
        {#if a.text}
          <div class="callout static">{a.text}</div>
        {/if}
      </div>
    {:else if a.kind === 'arrow'}
      <div
        class="arrow-meta"
        style={`left:${a.x}px; top:${a.y - 38}px; --guide-color:${col}; opacity:${a.opacity};`}
      >
        {#if a.stepNumber}
          <span class="step-inline">{a.stepNumber}</span>
        {/if}
        {#if a.text}
          <div class="callout static">{a.text}</div>
        {/if}
      </div>
    {:else if a.kind === 'step'}
      <div
        class="step-badge-node"
        style={`left:${a.x}px; top:${a.y}px; --guide-color:${col}; opacity:${a.opacity};`}
      >
        <div class={['step-circle', { 'pulse-box': a.pulse }]}>{a.stepNumber ?? 1}</div>
        {#if a.text}
          <div class="callout static">{a.text}</div>
        {/if}
      </div>
    {:else if a.kind === 'text_box'}
      <div
        class="text-card"
        style={`left:${a.x}px; top:${a.y}px; --guide-color:${col}; font-size:${Math.max(12, a.fontSize || 14)}px; opacity:${a.opacity};`}
      >
        {a.text ?? ''}
      </div>
    {:else if a.kind === 'emoji'}
      <div
        class="emoji-node"
        style={`left:${a.x}px; top:${a.y}px; font-size:${Math.max(24, a.fontSize || 32)}px; opacity:${a.opacity};`}
      >
        {a.emoji ?? '👆'}
      </div>
    {/if}
  {/each}
</div>

<style>
  .overlay-stage {
    position: fixed;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    background: transparent;
    user-select: none;
  }

  .overlay-svg {
    position: fixed;
    inset: 0;
    pointer-events: none;
  }

  .pointer-node {
    position: fixed;
    width: 0;
    height: 0;
    pointer-events: none;
    animation: popIn 180ms cubic-bezier(0.2, 0.9, 0.3, 1.2);
  }

  .ring {
    position: absolute;
    left: -28px;
    top: -28px;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    border: 2.5px solid var(--guide-color);
    box-shadow: 0 0 18px var(--guide-color), inset 0 0 12px color-mix(in srgb, var(--guide-color) 40%, transparent);
  }

  .ring.inner {
    left: -17px;
    top: -17px;
    width: 34px;
    height: 34px;
    opacity: 0.72;
  }

  .pointer-dot {
    position: absolute;
    left: -5px;
    top: -5px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--guide-color);
    box-shadow: 0 0 12px var(--guide-color);
  }

  .cursor-glyph {
    position: absolute;
    left: 2px;
    top: 2px;
    filter: drop-shadow(0 4px 10px rgba(0, 0, 0, 0.65));
    animation: nudge 1.15s ease-in-out infinite;
  }

  .pointer-callout {
    position: absolute;
    left: 30px;
    top: -18px;
    white-space: nowrap;
  }

  .shape-box {
    position: fixed;
    border-style: solid;
    border-color: var(--guide-color);
    box-shadow: 0 0 18px color-mix(in srgb, var(--guide-color) 65%, transparent), inset 0 0 12px color-mix(in srgb, var(--guide-color) 16%, transparent);
    animation: popIn 180ms ease-out;
  }
  .shape-box.oval { border-radius: 50%; }

  .below-callout {
    position: absolute;
    left: 0;
    top: calc(100% + 10px);
    white-space: nowrap;
  }

  .spotlight-meta,
  .arrow-meta {
    position: fixed;
    display: flex;
    align-items: center;
    gap: 8px;
    pointer-events: none;
    animation: popIn 180ms ease-out;
  }

  .step-badge-node {
    position: fixed;
    display: flex;
    align-items: center;
    gap: 8px;
    transform: translate(-18px, -18px);
    animation: popIn 180ms ease-out;
  }

  .step-circle {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--guide-color);
    color: #06100d;
    font-weight: 800;
    font-size: 15px;
    display: flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 0 20px var(--guide-color), 0 4px 14px rgba(0, 0, 0, 0.5);
  }

  .step-chip {
    position: absolute;
    left: -36px;
    top: -36px;
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--guide-color);
    color: #06100d;
    font-size: 12px;
    font-weight: 800;
    display: flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.5);
  }
  .step-chip.corner {
    left: -10px;
    top: -12px;
  }

  .step-inline {
    min-width: 24px;
    height: 24px;
    padding: 0 7px;
    border-radius: 999px;
    background: var(--guide-color);
    color: #06100d;
    font-size: 12px;
    font-weight: 800;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.55);
  }

  .callout {
    padding: 6px 12px;
    border-radius: 999px;
    border: 1.5px solid var(--guide-color);
    background: rgba(10, 15, 19, 0.90);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    color: #f4f8f7;
    font-size: 12.8px;
    font-weight: 650;
    letter-spacing: 0.01em;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55), 0 0 14px color-mix(in srgb, var(--guide-color) 32%, transparent);
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .text-card {
    position: fixed;
    padding: 9px 14px;
    border-radius: 12px;
    border: 1.5px solid var(--guide-color);
    background: rgba(10, 15, 19, 0.90);
    color: #f4f8f7;
    font-weight: 600;
    max-width: 320px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.52);
  }

  .emoji-node {
    position: fixed;
    transform: translate(-50%, -50%);
    filter: drop-shadow(0 4px 12px rgba(0, 0, 0, 0.55));
    animation: nudge 1.1s ease-in-out infinite;
  }

  .pulse-ring {
    animation: ringPulse 1.35s ease-out infinite;
  }
  .pulse-ring.delayed {
    animation-delay: 0.35s;
  }
  .pulse-ring-svg {
    transform-box: fill-box;
    transform-origin: center;
    animation: ringPulse 1.35s ease-out infinite;
  }
  .pulse-box,
  .pulse-stroke {
    animation: boxGlow 1.5s ease-in-out infinite;
  }

  @keyframes popIn {
    from { opacity: 0; transform: scale(0.86); }
    to { opacity: 1; transform: scale(1); }
  }
  @keyframes ringPulse {
    0% { transform: scale(0.75); opacity: 0.95; }
    100% { transform: scale(1.42); opacity: 0; }
  }
  @keyframes boxGlow {
    0%, 100% { opacity: 0.96; }
    50% { opacity: 0.65; }
  }
  @keyframes nudge {
    0%, 100% { transform: translate(0, 0); }
    50% { transform: translate(4px, 4px); }
  }
</style>
