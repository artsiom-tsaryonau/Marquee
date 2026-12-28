<script lang="ts">
  import { onMount } from 'svelte';
  import type { MusicAlbum } from '../api/contracts';
  import { songsFor } from '../musicSongs';
  import { trackTitle, musicTime } from '../music.svelte';
  let { album, albums, busy, onadd, onclose }: { album: MusicAlbum; albums: MusicAlbum[]; busy: boolean; onadd: (ids: string[]) => void; onclose: () => void } = $props();
  /** More rows than this make the page slow; a search finds the rest. */
  const SHOWN = 300;
  let query = $state('');
  let chosen = $state<string[]>([]);
  let search: HTMLInputElement;
  const found = $derived(songsFor(album, albums, query));
  const shown = $derived(found.slice(0, SHOWN));
  const all = $derived(shown.length > 0 && shown.every(song => chosen.includes(song.id)));
  onMount(() => search.focus());
  function toggleAll() {
    const ids = shown.map(song => song.id);
    chosen = all ? chosen.filter(id => !ids.includes(id)) : [...chosen, ...ids.filter(id => !chosen.includes(id))];
  }
</script>

<section class="glass-panel picker" aria-label={`Choose songs for ${album.title}`}>
  <h3>Choose songs for “{album.title}”</h3>
  <p class="hint">Songs are added in the order you choose them. The files stay where they are.</p>
  <input class="search" data-nav type="search" bind:this={search} bind:value={query} placeholder="Search songs, artists or albums" aria-label="Search songs" />
  {#if shown.length}
    <label class="song everything"><input data-nav type="checkbox" checked={all} onchange={toggleAll} /><span>{query.trim() ? 'All songs found' : 'All songs'}</span></label>
    <ul>{#each shown as song (song.id)}
      <li><label class="song"><input data-nav type="checkbox" bind:group={chosen} value={song.id} /><span class="name"><span>{trackTitle(song.name, song.place)}</span><small>{song.version === 'Original' ? '' : `${song.version} · `}{song.artist ? `${song.artist} · ` : ''}{song.album}</small></span><small>{song.duration_seconds ? musicTime(song.duration_seconds) : ''}</small></label></li>
    {/each}</ul>
    {#if found.length > shown.length}<p class="hint">Showing {shown.length} of {found.length} songs. Search to find the others.</p>{/if}
  {:else}<p>{query.trim() ? `No song matches “${query}”.` : 'There are no other songs yet. In Music, use Add folder to list the folder with your songs.'}</p>{/if}
  <div class="actions"><button class="btn primary" data-nav disabled={busy || !chosen.length} onclick={() => onadd([...chosen])}>{chosen.length ? `Add ${chosen.length} ${chosen.length === 1 ? 'song' : 'songs'}` : 'Add songs'}</button><button class="btn glass" data-nav onclick={onclose}>Cancel</button></div>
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
