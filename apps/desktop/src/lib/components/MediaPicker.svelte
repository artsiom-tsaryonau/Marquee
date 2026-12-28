<script lang="ts">
  import { onMount } from 'svelte';
  import { musicTime } from '../music.svelte';
  /** Songs or videos to choose for an album. `find` lists those that match a search. */
  type Row = { id: string; name: string; detail: string; length: number | null };
  let { title, noun, empty, busy, find, onadd, onclose }: { title: string; noun: 'song' | 'video'; empty: string; busy: boolean; find: (query: string) => Row[]; onadd: (ids: string[]) => void; onclose: () => void } = $props();
  /** More rows than this make the page slow; a search finds the rest. */
  const SHOWN = 300;
  let query = $state('');
  let chosen = $state<string[]>([]);
  let search: HTMLInputElement;
  const found = $derived(find(query));
  const shown = $derived(found.slice(0, SHOWN));
  const all = $derived(shown.length > 0 && shown.every(song => chosen.includes(song.id)));
  onMount(() => search.focus());
  function toggleAll() {
    const ids = shown.map(song => song.id);
    chosen = all ? chosen.filter(id => !ids.includes(id)) : [...chosen, ...ids.filter(id => !chosen.includes(id))];
  }
</script>

<section class="glass-panel picker" aria-label={`Choose ${noun}s for ${title}`}>
  <h3>Choose {noun}s for “{title}”</h3>
  <p class="hint">They are added in the order you choose them. The files stay where they are.</p>
  <input class="search" data-nav type="search" bind:this={search} bind:value={query} placeholder={`Search ${noun}s or albums`} aria-label={`Search ${noun}s`} />
  {#if shown.length}
    <label class="song everything"><input data-nav type="checkbox" checked={all} onchange={toggleAll} /><span>All {noun}s{query.trim() ? ' found' : ''}</span></label>
    <ul>{#each shown as song (song.id)}
      <li><label class="song"><input data-nav type="checkbox" bind:group={chosen} value={song.id} /><span class="name"><span>{song.name}</span><small>{song.detail}</small></span><small>{song.length ? musicTime(song.length) : ''}</small></label></li>
    {/each}</ul>
    {#if found.length > shown.length}<p class="hint">Showing {shown.length} of {found.length} {noun}s. Search to find the others.</p>{/if}
  {:else}<p>{query.trim() ? `No ${noun} matches “${query}”.` : empty}</p>{/if}
  <div class="actions"><button class="btn primary" data-nav disabled={busy || !chosen.length} onclick={() => onadd([...chosen])}>{chosen.length ? `Add ${chosen.length} ${noun}${chosen.length === 1 ? '' : 's'}` : `Add ${noun}s`}</button><button class="btn glass" data-nav onclick={onclose}>Cancel</button></div>
</section>

<style>
  .picker { border-radius: 18px; padding: 24px; display: grid; gap: 12px; }
  h3, p { margin: 0; } p { line-height: 1.65; color: var(--text-soft); } .hint { color: var(--text-dim); font-size: 12px; }
  .search { padding: 11px; color: var(--text); background: var(--field); border: 1px solid var(--line); border-radius: 8px; min-width: 0; font: inherit; }
  ul { list-style: none; margin: 0; padding: 0; max-height: min(420px, 50vh); overflow: auto; }
  .song { display: flex; align-items: center; gap: 14px; min-height: 48px; padding: 4px 10px; border-radius: 7px; cursor: pointer; font-size: var(--font-small); }
  .song:hover, .song:focus-within { background: var(--field); }
  .song input { width: 18px; height: 18px; flex: 0 0 auto; accent-color: var(--music-accent); }
  .everything { border-bottom: 1px solid var(--line); border-radius: 0; }
  .name { flex: 1; min-width: 0; display: grid; gap: 3px; } .name > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  small { color: var(--text-dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .actions { display: flex; gap: 10px; flex-wrap: wrap; }
  .actions .btn.primary { color: var(--music-ink); background: var(--music-accent); box-shadow: none; border-radius: 24px; }
</style>
