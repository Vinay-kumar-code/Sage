<script lang="ts">
  import type { MemoryEntry } from '../types';

  interface Props {
    workspace: string;
    memories: MemoryEntry[];
    instructions: string;
    onChangeWorkspace: (ws: string) => void;
    onSaveMemory: (category: string, content: string, pinned: boolean) => void;
    limit: number;
    onPin: (id:string,pinned:boolean) => void;
    onLimit: (n:number) => void;
    onDeleteMemory: (id: string) => void;
    onClearWorkspace: () => void;
    onSaveInstructions: (text: string) => void;
  }

  let {
    workspace,
    memories,
    instructions,
    onChangeWorkspace,
    onSaveMemory,
    onPin, limit, onLimit,
    onDeleteMemory,
    onClearWorkspace,
    onSaveInstructions
  }: Props = $props();

  let newWorkspace = $state('');
  let category = $state('preference');
  let content = $state('');
  let pinned = $state(false);
  let search = $state('');
  let confirmClear = $state(false);
  let localInstructions = $state('');

  $effect(() => {
    localInstructions = instructions;
  });

  function add() {
    if (!content.trim()) return;
    onSaveMemory(category, content.trim(), pinned);
    content = '';
    pinned = false;
  }

  let filtered = $derived(
    memories.filter(
      (m) =>
        !search.trim() ||
        m.content.toLowerCase().includes(search.toLowerCase()) ||
        m.category.toLowerCase().includes(search.toLowerCase())
    )
  );
</script>

<div class="stack">
  <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
    <div>
      <h2 style="margin:0;">Project Memory</h2>
      <p class="subtle" style="margin:2px 0 0;">Memories stay isolated to their workspace. Private chats never read or write them.</p>
    </div>
    <div class="row">
      <select class="select" value={workspace} onchange={(e) => onChangeWorkspace((e.currentTarget as HTMLSelectElement).value)} style="width:140px;" aria-label="Workspace">
        <option value="Default">Default</option>
        <option value="Atlas">Atlas</option>
        <option value="Work">Work</option>
      </select>
      <input class="input" placeholder="Switch/create…" bind:value={newWorkspace} style="width:130px;" />
      <button class="btn btn-sm" onclick={() => { if (newWorkspace.trim()) { onChangeWorkspace(newWorkspace.trim()); newWorkspace = ''; } }}>Use</button>
    </div>
  </div>

  <section class="card stack-sm">
    <label class="row-wrap">Memories to include when Live starts
      <input class="input" style="width:86px" type="number" min="0" max="24" value={limit}
        onchange={e => onLimit(Math.max(0, Math.min(24, Math.floor(Number(e.currentTarget.value)))))} />
      <span class="subtle">Pinned first. Set to 0 to include none.</span>
    </label>
    <h3 style="margin:0;">Assistant instructions</h3>
    <textarea class="textarea" rows="2" bind:value={localInstructions} aria-label="Assistant instructions"></textarea>
    <div class="row" style="justify-content:flex-end;">
      <button class="btn btn-sm btn-primary" onclick={() => onSaveInstructions(localInstructions)}>Save instructions</button>
    </div>
  </section>

  <section class="card stack-sm">
    <h3 style="margin:0;">Add memory to "{workspace}"</h3>
    <div class="row-wrap">
      <select class="select" bind:value={category} style="width:140px;">
        <option value="preference">preference</option>
        <option value="notes">notes</option>
        <option value="project">project</option>
      </select>
      <input class="input" style="flex:1; min-width:200px;" bind:value={content} placeholder="e.g. Save notes in the Atlas folder" />
      <label class="row subtle"><input type="checkbox" bind:checked={pinned} /> Pin</label>
      <button class="btn btn-sm btn-primary" onclick={add}>Save</button>
    </div>
  </section>

  <section class="card stack-sm">
    <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
      <input class="input" bind:value={search} placeholder="Search memories…" style="max-width:280px;" />
      {#if !confirmClear}
        <button class="btn btn-sm btn-danger" onclick={() => (confirmClear = true)}>Clear workspace</button>
      {:else}
        <div class="row">
          <button class="btn btn-sm" onclick={() => (confirmClear = false)}>Cancel</button>
          <button class="btn btn-sm btn-danger" onclick={() => { confirmClear = false; onClearWorkspace(); }}>Confirm delete all</button>
        </div>
      {/if}
    </div>
    {#if filtered.length === 0}
      <p class="muted" style="margin:0;">No memories saved in "{workspace}".</p>
    {:else}
      {#each filtered as mem}
        <div class="mem-row">
          <div class="row-wrap">
            {#if mem.pinned}<span class="badge badge-accent">Pinned</span>{/if}
            <span class="badge">{mem.category}</span>
            <span>{mem.content}</span>
          </div>
          <button class="btn btn-sm" onclick={() => onPin(mem.id,!mem.pinned)}>{mem.pinned ? 'Unpin' : 'Pin'}</button>
          <button class="btn btn-sm btn-danger" onclick={() => onDeleteMemory(mem.id)}>Delete</button>
        </div>
      {/each}
    {/if}
  </section>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .mem-row { display: flex; justify-content: space-between; align-items: center; gap: 10px; padding: 9px 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-sm); }
</style>
