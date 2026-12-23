<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { app } from '../state.svelte';
  import { asError } from '../api/core';
  import type { Film, FilmLibrary, FilmScan } from '../api/contracts';
  import { episodeLabel, nextUp, quality, runtime, shelves, unfinished, type Shelf } from '../films';
  import Icon from './Icon.svelte';
  import MediaHeader from './MediaHeader.svelte';
  import MediaSearch from './MediaSearch.svelte';
  import MediaVideo from './MediaVideo.svelte';

  let library = $state<FilmLibrary | null>(null);
  let query = $state('');
  let openKey = $state('');
  let playing = $state<Film | null>(null);
  let url = $state('');
  let busy = $state('');
  let error = $state('');
  let note = $state('');
  let visible = $state(60);
  let stage = $state<HTMLElement>();
  let disposed = false;

  const found = $derived(shelves(library?.films ?? [], query));
  const open = $derived(shelves(library?.films ?? []).find(shelf => shelf.key === openKey));
  const started = $derived(query ? [] : unfinished(library?.films ?? []));

  onMount(() => { void reload(); });
  onDestroy(() => { disposed = true; });

  async function reload() {
    try {
      const next = await app.api.films();
      if (!disposed) library = next;
    } catch (e) { if (!disposed) error = asError(e).message; }
  }
  async function run(label: string, action: () => Promise<unknown>) {
    if (busy) return;
    busy = label; error = ''; note = '';
    try { await action(); } catch (e) { if (!disposed) error = asError(e).message; }
    finally { await reload(); if (!disposed) busy = ''; }
  }
  function report(scan: FilmScan) {
    note = scan.added || scan.updated ? `${scan.added} added, ${scan.updated} updated.` : 'Nothing new found.';
    if (scan.unreadable) note += ` ${scan.unreadable} could not be read as video.`;
  }
  async function addFolder() {
    const path = await app.api.pickRoot('Choose a folder of films or series');
    if (path) await run('Reading your films…', async () => report(await app.api.filmsAddFolder(path)));
  }
  const scan = () => run('Looking for new films…', async () => report(await app.api.filmsScan()));
  const removeFolder = (path: string) => run('Removing the folder…', async () => {
    await app.api.filmsRemoveFolder(path);
    note = 'Folder removed from Marquee. Your files are unchanged.';
  });
  async function play(film: Film) {
    error = ''; playing = null; url = '';
    try {
      url = await app.api.filmUrl(film.id);
      // The latest position: the list may be older than the last playback.
      playing = library?.films.find(f => f.id === film.id) ?? film;
      await tick();
      stage?.focus({ preventScroll: true });
      stage?.scrollIntoView({ block: 'nearest', behavior: app.motionReduced ? 'auto' : 'smooth' });
    } catch (e) { error = asError(e).message; }
  }
  function save(id: string, position: number) {
    void app.api.filmsPosition(id, position).then(() => { if (!disposed) return reload(); }).catch(() => {});
  }
  async function close() { playing = null; url = ''; await tick(); await reload(); }
  function choose(shelf: Shelf) {
    if (shelf.series) { openKey = shelf.key; return; }
    void play(shelf.films[0]);
  }
  const heading = (film: Film) => [film.title, film.episode === null ? (film.year ? `(${film.year})` : '') : episodeLabel(film)].filter(Boolean).join(' ');
  const progress = (film: Film) => film.duration ? Math.min(100, film.position / film.duration * 100) : 0;
  function meta(shelf: Shelf) {
    if (shelf.series) {
      const left = shelf.films.filter(f => !f.watched).length;
      return `${shelf.films.length} ${shelf.films.length === 1 ? 'episode' : 'episodes'}${left ? ` · ${left} to watch` : ' · Watched'}`;
    }
    const film = shelf.films[0];
    if (!film.available) return 'File missing';
    return [film.year, runtime(film.duration), quality(film)].filter(Boolean).join(' · ');
  }
</script>

<section class="media-library media-browse" aria-label="Films and series">
  <MediaHeader eyebrow="YOUR MEDIA LIBRARY" title="Films" description="Films and series from your own folders. Files stay where they are.">
    {#if library?.folders.length}<button class="btn glass" data-nav disabled={!!busy} onclick={scan}><Icon name="refresh" size={16}/>Scan again</button>{/if}
    <button class="btn primary" data-nav disabled={!!busy} onclick={addFolder}>Add folder</button>
  </MediaHeader>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if busy}<p role="status">{busy}</p>{:else if note}<p role="status">{note}</p>{/if}

  {#if playing && url}
    <div class="stage glass-panel" role="region" aria-label="Film player" tabindex="-1" bind:this={stage}>
      <div class="head"><h3>{heading(playing)}</h3><button class="btn glass small" data-nav onclick={close}>Close</button></div>
      {#key playing.id}
        <MediaVideo asset={{ id: playing.id, position: playing.position, spoiler: false }} {url} onposition={() => {}}
          onerror={() => { error = 'This film could not play.'; }}
          film={{ direct: playing.direct, duration: playing.duration, canEnhance: playing.can_enhance, save }}/>
      {/key}
    </div>
  {/if}

  {#if open}
    <button class="back" data-nav onclick={() => openKey = ''}><Icon name="back" size={16}/>All films</button>
    <div class="head"><h3>{open.title}</h3>{#if nextUp(open)}{@const next = nextUp(open)!}<button class="btn primary small" data-nav onclick={() => play(next)}><Icon name="play" size={16}/>{next.position > 0 ? 'Resume' : 'Play'} {episodeLabel(next)}</button>{/if}</div>
    <ul class="episodes">
      {#each open.films as film (film.id)}
        <li>
          <button class="episode" data-nav disabled={!film.available} onclick={() => play(film)} aria-label={`Play ${heading(film)}`}>
            <strong>{episodeLabel(film)}</strong><span>{film.available ? [runtime(film.duration), quality(film)].filter(Boolean).join(' · ') : 'File missing'}</span>
            {#if film.position > 0}<span class="bar" aria-hidden="true"><i style={`width:${progress(film)}%`}></i></span>{/if}
          </button>
          <button class="btn glass small" data-nav aria-pressed={film.watched} onclick={() => run('', () => app.api.filmsWatched(film.id, !film.watched))}>{film.watched ? 'Watched' : 'Mark watched'}</button>
        </li>
      {/each}
    </ul>
  {:else if library?.films.length}
    <MediaSearch bind:value={query} placeholder="Search films and series" label="Search films"/>
    {#if started.length}
      <h3>Continue watching</h3>
      <div class="media-browse-grid">{#each started.slice(0, 12) as film (film.id)}{@render card(film.title, [episodeLabel(film), `${runtime(film.duration - film.position)} left`].filter(Boolean).join(' · '), () => play(film), film, true)}{/each}</div>
      <h3>All films</h3>
    {/if}
    <p class="media-browse-count" aria-live="polite">{found.length} {found.length === 1 ? 'title' : 'titles'}</p>
    <div class="media-browse-grid">{#each found.slice(0, visible) as shelf (shelf.key)}{@render card(shelf.title, meta(shelf), () => choose(shelf), shelf.films[0], shelf.series || shelf.films[0].available)}{/each}</div>
    {#if found.length > visible}<button class="btn glass more" data-nav onclick={() => visible += 60}>Show more · {visible} of {found.length}</button>{/if}
    {#if !found.length}<div class="empty glass-panel"><h3>No matching films</h3><button class="btn glass small" data-nav onclick={() => query = ''}>Clear search</button></div>{/if}
  {:else if library && !busy}
    <div class="empty glass-panel"><Icon name="tv" size={40}/><h3>{library.folders.length ? 'No films found yet' : 'Your films and series'}</h3><p>{library.folders.length ? 'Put video files in your folder, then scan again.' : 'Add the folder where you keep them. Names like “Film (2001).mkv” and “Show S01E02.mkv” are understood.'}</p></div>
  {/if}

  {#if library?.folders.length}
    <details class="folders"><summary data-nav>Folders ({library.folders.length})</summary><ul>
      {#each library.folders as folder}<li><span>{folder}</span><button class="btn glass small" data-nav disabled={!!busy} title="Forgets watch history for this folder. Files are kept." onclick={() => removeFolder(folder)}>Remove</button></li>{/each}
    </ul></details>
  {/if}
</section>

{#snippet card(title: string, detail: string, action: () => void, film: Film, enabled: boolean)}
  <button class="media-browse-card" data-nav disabled={!enabled} onclick={action} aria-label={`${title}. ${detail}`}>
    <span class="media-browse-art film-art" aria-hidden="true"><Icon name="play" size={34}/>{#if film.watched}<span class="seen">Watched</span>{/if}{#if film.position > 0}<span class="bar"><i style={`width:${progress(film)}%`}></i></span>{/if}</span>
    <strong {title}>{title}</strong><span class="media-browse-meta">{detail}</span>
  </button>
{/snippet}

<style>
  h3 { margin: 6px 0; overflow-wrap: anywhere; }
  p { color: var(--text-soft); margin: 8px 0; }
  .error { color: var(--danger); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .stage { display: grid; gap: 12px; padding: 16px; border-radius: 12px; scroll-margin-top: 24px; }
  .stage:focus { outline: none; }
  .film-art { position: relative; }
  .seen { position: absolute; top: 7px; right: 7px; padding: 3px 7px; border-radius: 5px; background: #101621d9; color: #fff; font-size: var(--font-caption); }
  .bar { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; background: var(--field-strong); }
  .bar i { display: block; height: 100%; background: var(--accent); }
  .back { display: flex; align-items: center; gap: 6px; justify-self: start; border: 0; padding: 8px 0; background: transparent; color: var(--text-soft); font: inherit; cursor: pointer; }
  .episodes, .folders ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .episodes li, .folders li { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .episode { position: relative; flex: 1; min-width: 0; display: flex; gap: 16px; padding: 12px 14px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: var(--field); color: var(--text); font: inherit; font-size: var(--font-small); text-align: left; cursor: pointer; }
  .episode:hover:not(:disabled) { border-color: var(--accent); }
  .episode:disabled { cursor: default; opacity: .6; }
  .episode > span:not(.bar) { color: var(--text-soft); }
  .folders { color: var(--text-soft); font-size: var(--font-small); }
  .folders summary { cursor: pointer; padding-block: 6px; }
  .folders span { overflow-wrap: anywhere; min-width: 0; }
  .empty { display: grid; justify-items: center; gap: 10px; padding: 40px 24px; border-radius: 18px; text-align: center; }
  .more { justify-self: center; }
  button:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
</style>
