<script lang="ts">
  import { invokeCmd } from '../api';
  let { title, html, css, themeVersion, floating = false, onSave }: {
    title: string;
    html: string;
    css: string;
    themeVersion: number;
    floating?: boolean;
    onSave?: (html: string, css: string) => Promise<boolean>;
  } = $props();
  let srcdoc = $state('');
  let error = $state('');
  let draft = $state<{html: string; css: string; originalHtml: string; originalCss: string} | null>(null);
  let saving = $state(false);
  const conflict = $derived(draft && (draft.originalHtml !== html || draft.originalCss !== css));

  async function applyEdit() {
    if (!draft || !onSave || saving || conflict) return;
    saving = true;
    try {
      if (await onSave(draft.html, draft.css)) draft = null;
    } finally { saving = false; }
  }

  $effect(() => {
    // The host injects the current palette. Discard old responses on theme changes or edits.
    void themeVersion;
    let current = true;
    error = '';
    const input = { html: draft?.html ?? html, css: draft?.css ?? css };
    const timer = window.setTimeout(() => {
      invokeCmd<string>('render_widget_srcdoc', input)
        .then(doc => { if (current) srcdoc = doc; })
        .catch(e => { if (current) error = String(e); });
    }, draft ? 200 : 0);
    return () => { current = false; window.clearTimeout(timer); };
  });
</script>

{#if error}
  <div role="alert">{error}</div>
{:else if srcdoc}
  <iframe {title} sandbox="" {srcdoc} class={{ floating }}></iframe>
{/if}

{#if onSave}
  {#if draft}
    <label>HTML<textarea aria-label="Card HTML" class="textarea mono" rows="4" disabled={saving} bind:value={draft.html}></textarea></label>
    <label>CSS<textarea aria-label="Card CSS" class="textarea mono" rows="4" disabled={saving} bind:value={draft.css}></textarea></label>
    <div class="subtle">Use <code>var(--sage-surface)</code> for a themed card or <code>transparent</code> for no fill.</div>
    {#if conflict && !saving}<div role="alert">This card changed. Copy your draft before reopening the editor.</div>{/if}
    <div class="row">
      <button class="btn btn-sm btn-primary" disabled={saving || !!conflict || !!error} onclick={applyEdit}>Save card</button>
      <button class="btn btn-sm" disabled={saving} onclick={() => { draft = null; }}>Cancel</button>
    </div>
  {:else}
    <button class="btn btn-sm" onclick={() => { draft = { html, css, originalHtml: html, originalCss: css }; }}>Edit HTML and CSS</button>
  {/if}
{/if}

<style>
  iframe {
    display: block;
    width: 100%;
    height: 140px;
    border: 0;
    background: transparent;
  }
  iframe.floating { flex: 1 0 100%; min-height: 0; height: 100%; }
  [role="alert"] { background: var(--bg); color: var(--danger); overflow-wrap: anywhere; }
</style>
