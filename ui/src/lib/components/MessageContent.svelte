<script lang="ts">
  interface Props {
    content: string;
    onCopy?: (text: string) => void;
  }

  let { content, onCopy }: Props = $props();

  type Block = { kind: 'text'; value: string } | { kind: 'code'; lang: string; value: string };
  type Inline = { kind: 'text' | 'bold' | 'code'; value: string };

  function splitBlocks(src: string): Block[] {
    const blocks: Block[] = [];
    const fence = /```([a-zA-Z0-9_-]*)\n?([\s\S]*?)```/g;
    let last = 0;
    let m: RegExpExecArray | null;
    while ((m = fence.exec(src)) !== null) {
      if (m.index > last) blocks.push({ kind: 'text', value: src.slice(last, m.index) });
      blocks.push({ kind: 'code', lang: m[1] || '', value: m[2].replace(/\n$/, '') });
      last = fence.lastIndex;
    }
    if (last < src.length) blocks.push({ kind: 'text', value: src.slice(last) });
    return blocks;
  }

  function splitInline(src: string): Inline[] {
    const parts: Inline[] = [];
    const re = /(\*\*[^*]+\*\*|`[^`]+`)/g;
    let last = 0;
    let m: RegExpExecArray | null;
    while ((m = re.exec(src)) !== null) {
      if (m.index > last) parts.push({ kind: 'text', value: src.slice(last, m.index) });
      const tok = m[0];
      if (tok.startsWith('**') && tok.endsWith('**')) {
        parts.push({ kind: 'bold', value: tok.slice(2, -2) });
      } else {
        parts.push({ kind: 'code', value: tok.slice(1, -1) });
      }
      last = re.lastIndex;
    }
    if (last < src.length) parts.push({ kind: 'text', value: src.slice(last) });
    return parts;
  }

  let blocks = $derived(splitBlocks(content));
</script>

<div class="mc">
  {#each blocks as block}
    {#if block.kind === 'code'}
      <div class="code-wrap">
        <div class="code-head">
          <span class="mono">{block.lang || 'code'}</span>
          {#if onCopy}
            <button type="button" class="copy-chip" onclick={() => onCopy?.(block.value)}>Copy</button>
          {/if}
        </div>
        <pre class="code-block mono">{block.value}</pre>
      </div>
    {:else}
      <div class="text-block">
        {#each splitInline(block.value) as seg}
          {#if seg.kind === 'bold'}<strong>{seg.value}</strong>{:else if seg.kind === 'code'}<code class="inline-code mono">{seg.value}</code>{:else}{seg.value}{/if}
        {/each}
      </div>
    {/if}
  {/each}
</div>

<style>
  .mc { display: flex; flex-direction: column; gap: 6px; user-select: text; }
  .text-block { white-space: pre-wrap; word-break: break-word; line-height: 1.5; }
  .inline-code {
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    font-size: 0.9em;
  }
  .code-wrap {
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.28);
    overflow: hidden;
  }
  .code-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 4px 10px;
    border-bottom: 1px solid var(--border);
    font-size: 11px;
    color: var(--text-subtle);
  }
  .copy-chip {
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 1px 7px;
    font-size: 11px;
    color: var(--text-muted);
  }
  .copy-chip:hover { color: var(--text); border-color: var(--sage-accent-border); }
  .code-block {
    margin: 0;
    padding: 9px 11px;
    font-size: 12px;
    overflow-x: auto;
    white-space: pre;
    line-height: 1.45;
  }
</style>
