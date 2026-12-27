<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { app } from '../state.svelte';
  import { asError } from '../api/core';
  import { coverSrc } from '../api/map';
  import type { Film, FilmInfo, FilmLibrary, FilmScan } from '../api/contracts';
  import { episodeLabel, episodeName, nextUp, popularNow, quality, runtime, shelves, unfinished, type Shelf } from '../films';
  import Icon from './Icon.svelte';
  import MediaHeader from './MediaHeader.svelte';
  import MediaSearch from './MediaSearch.svelte';
  import MediaVideo from './MediaVideo.svelte';
  import OtherMedia from './OtherMedia.svelte';
  import ShareControl from './ShareControl.svelte';
  import { transferLine } from '../format';

  let library = $state<FilmLibrary | null>(null);
  let query = $state('');
  let openKey = $state('');
  /** A popular title that is not in the library. */
  let elsewhere = $state<FilmInfo | null>(null);
  let popular = $state<FilmInfo[]>([]);
  let looking = false;
  let playing = $state<Film | null>(null);
  let url = $state('');
  let busy = $state('');
  let error = $state('');
  let note = $state('');
  let visible = $state(60);
  let stage = $state<HTMLElement>();
  let details = $state<HTMLElement>();
  let disposed = false;

  let link = $state('');
  let receiving = $state(false);
  /** Films on their way from another device, and how many have arrived. */
  const incoming = $derived((app.transfers?.items ?? []).filter(t => t.kind === 'get' && t.system === 'film'));
  const arrived = $derived(incoming.filter(t => ['complete', 'sharing', 'seeding'].includes(t.state) && !t.publication).length);

  const infoFor = (film: Film) => library?.info[film.info_key];
  const found = $derived(shelves(library?.films ?? [], query));
  const all = $derived(shelves(library?.films ?? []));
  const open = $derived(all.find(shelf => shelf.key === openKey));
  const about = $derived(open ? infoFor(open.films[0]) : elsewhere);
  const trends = $derived(query ? [] : popularNow(popular, library?.info ?? {}, all));
  const started = $derived(query ? [] : unfinished(library?.films ?? []));

  onMount(async () => { await reload(); void lookUp(); });
  onDestroy(() => { disposed = true; });
  $effect(() => { if (app.torrentsOn) return app.watchTransfers(); });
  $effect(() => { if (arrived) void reload().then(lookUp); });
  async function receive() { if (link.trim() && await app.getFromLink(link)) link = ''; }

  async function reload() {
    try {
      const next = await app.api.films();
      if (!disposed) library = next;
    } catch (e) { if (!disposed) error = asError(e).message; }
  }
  /** Posters arrive in batches after the films are already on screen. */
  async function lookUp() {
    if (looking || !library?.films.length) return;
    looking = true;
    try {
      void app.api.filmsPopular().then(list => { if (!disposed) popular = list; }).catch(() => {});
      let left = 1;
      while (left && !disposed) { left = await app.api.filmsLookup(); await reload(); }
    } catch { /* Offline: films play without posters, and the next visit tries again. */ }
    finally { looking = false; }
  }
  async function run(label: string, action: () => Promise<unknown>) {
    if (busy) return;
    busy = label; error = ''; note = '';
    try { await action(); } catch (e) { if (!disposed) error = asError(e).message; }
    finally { await reload(); if (!disposed) busy = ''; }
    void lookUp();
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
    openKey = shelf.key; elsewhere = null;
    void show();
  }
  async function show() {
    await tick();
    details?.focus({ preventScroll: true });
    details?.scrollIntoView({ block: 'nearest', behavior: app.motionReduced ? 'auto' : 'smooth' });
  }
  const back = () => { openKey = ''; elsewhere = null; };
  const placesOf = (films: Film[]) => [...new Set(films.flatMap(f => f.drive ?? []))];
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

  {#if open || elsewhere}
    <button class="back" data-nav onclick={back}><Icon name="back" size={16}/>All films</button>
    <div class="about" tabindex="-1" role="region" aria-label="Film details" bind:this={details}>
      {#if about?.poster}<img src={coverSrc(about.poster)} alt=""/>{/if}
      <div>
        <h3>{about?.title ?? open?.title}</h3>
        <p class="facts">{[about?.year ?? open?.year, open && !open.series ? runtime(open.films[0].duration) : '', open && !open.series ? quality(open.films[0]) : '', about?.rating ? `IMDb ${about.rating}` : '', about?.genres.join(', ')].filter(Boolean).join(' · ')}</p>
        {#if about?.description}<p>{about.description}</p>{/if}
        {#if about?.cast.length}<p class="facts">With {about.cast.join(', ')}</p>{/if}
        {#if !open}<p class="facts">Not in your library.</p>{:else if placesOf(open.films).length}<p class="facts">On {placesOf(open.films).join(' and ')}{open.films.some(f => f.available) ? '' : ', which is not connected'}</p>{/if}
        <div class="actions">
          {#if open && nextUp(open)}{@const next = nextUp(open)!}<button class="btn primary small" data-nav onclick={() => play(next)}><Icon name="play" size={16}/>{next.position > 0 ? 'Resume' : 'Play'} {episodeLabel(next)}</button>
          {:else if open?.films[0].available}<button class="btn primary small" data-nav onclick={() => play(open.films[0])}><Icon name="play" size={16}/>Play again</button>
          {:else if open}<span>File missing</span>{/if}
          {#if about?.trailer}<a class="btn glass small" data-nav href={`https://www.youtube.com/watch?v=${about.trailer}`} target="_blank" rel="noreferrer">Trailer ↗</a>{/if}
          {#if open && !open.series}{@const film = open.films[0]}<button class="btn glass small" data-nav onclick={() => run('', () => app.api.filmsWatched(film.id, !film.watched))}>{film.watched ? 'Mark as not watched' : 'Mark as watched'}</button>
            {#if film.available}<ShareControl id={film.id} start={() => app.shareFilm(film.id)}/>{/if}{/if}
        </div>
      </div>
    </div>
    {#if open?.series}
    <ul class="episodes">
      {#each open.films as film (film.id)}
        <li>
          <button class="episode" data-nav disabled={!film.available} onclick={() => play(film)} aria-label={`Play ${heading(film)}`}>
            <strong>{episodeLabel(film)}</strong>{#if episodeName(film, about ?? undefined)}<span class="name">{episodeName(film, about ?? undefined)}</span>{/if}<span>{film.available ? [runtime(film.duration), quality(film), film.watched && 'Watched'].filter(Boolean).join(' · ') : 'File missing'}</span>
            {#if film.position > 0}<span class="bar" aria-hidden="true"><i style={`width:${progress(film)}%`}></i></span>{/if}
          </button>
          <button class="btn glass small" data-nav onclick={() => run('', () => app.api.filmsWatched(film.id, !film.watched))}>{film.watched ? 'Mark as not watched' : 'Mark as watched'}</button>
        </li>
      {/each}
    </ul>
    {/if}
  {:else if library?.films.length}
    <MediaSearch bind:value={query} placeholder="Search films and series" label="Search films"/>
    {#if started.length}
      <h3>Continue watching</h3>
      <div class="media-browse-grid">{#each started.slice(0, 12) as film (film.id)}{@render card(film.title, [episodeLabel(film), `${runtime(film.duration - film.position)} left`].filter(Boolean).join(' · '), () => play(film), film, true)}{/each}</div>
    {/if}
    {#if started.length}<h3>All films</h3>{/if}
    <p class="media-browse-count" aria-live="polite">{found.length} {found.length === 1 ? 'title' : 'titles'}</p>
    <div class="media-browse-grid">{#each found.slice(0, visible) as shelf (shelf.key)}{@render card(shelf.title, meta(shelf), () => choose(shelf), shelf.films[0], shelf.series || shelf.films[0].available)}{/each}</div>
    {#if found.length > visible}<button class="btn glass more" data-nav onclick={() => visible += 60}>Show more · {visible} of {found.length}</button>{/if}
    {#if !found.length}<div class="empty glass-panel"><h3>No matching films</h3><button class="btn glass small" data-nav onclick={() => query = ''}>Clear search</button></div>{/if}
    {#each [{ name: 'Popular films', list: trends.filter(t => !t.title.series) }, { name: 'Popular series', list: trends.filter(t => t.title.series) }] as row (row.name)}{#if row.list.length}
      <h3>{row.name}</h3>
      <div class="strip">{#each row.list as { title, shelf } (title.imdb)}
        <button class="media-browse-card" data-nav onclick={() => { if (shelf) choose(shelf); else { elsewhere = title; void show(); } }}>
          <span class="media-browse-art film-art" aria-hidden="true">{#if title.poster}<img src={coverSrc(title.poster)} alt="" loading="lazy"/>{:else}<span class="no-cover"><Icon name="play" size={34}/>No cover</span>{/if}{#if shelf}<span class="seen">In your library</span>{/if}</span>
          <strong>{title.title}</strong><span class="media-browse-meta">{title.year ?? ''}</span>
        </button>{/each}</div>
    {/if}{/each}
  {:else if library && !busy}
    <div class="empty glass-panel"><Icon name="tv" size={40}/><h3>{library.folders.length ? 'No films found yet' : 'Your films and series'}</h3><p>{library.folders.length ? 'Put video files in your folder, then scan again.' : 'Add the folder where you keep them. Names like “Film (2001).mkv” and “Show S01E02.mkv” are understood.'}</p></div>
  {/if}

  {#if library && !open && !elsewhere}<OtherMedia kind="films" {query}/>{/if}
  {#if Object.keys(library?.info ?? {}).length}<p class="facts">Posters and descriptions: Cinemeta. Marquee sends it the titles of your films.</p>{/if}
  {#if library?.folders.length}
    <details class="folders" bind:open={receiving}><summary data-nav>From another device</summary>
      {#if app.torrentsOn}
        <form class="receive" onsubmit={event => { event.preventDefault(); void receive(); }}>
          <input data-nav aria-label="Film share link" placeholder="Paste the link from Share → Copy link" bind:value={link} disabled={app.transferLinkBusy}/>
          <button class="btn primary small" data-nav disabled={!link.trim() || app.transferLinkBusy}>{app.transferLinkBusy ? 'Connecting…' : 'Receive film'}</button>
        </form>
        {#if app.transferLinkError}<p class="error" role="alert">{app.transferLinkError}</p>{/if}
        <ul>{#each incoming as transfer (transfer.info_hash)}<li><span>{transfer.name} · {transferLine(transfer)}</span>{#if transfer.state === 'downloading'}<progress max={transfer.total || 1} value={transfer.downloaded} aria-label={`Download progress for ${transfer.name}`}></progress>{/if}</li>{/each}</ul>
        <p class="facts">Films are kept in {library.folders[0]}. Pause and stop are under Games → Downloads.</p>
      {:else}
        <p>Copy films between your own devices on your home network.</p>
        <button class="btn glass small" data-nav disabled={app.torrentSettingsBusy} onclick={() => app.setTorrents({ enabled: true, trackers: false, dht: false, proxy: null })}>Enable local transfers</button>
      {/if}
    </details>
    <details class="folders"><summary data-nav>Folders ({library.folders.length})</summary><ul>
      {#each library.folders as folder}<li><span>{folder}</span><button class="btn glass small" data-nav disabled={!!busy} title="Forgets watch history for this folder. Files are kept." onclick={() => removeFolder(folder)}>Remove</button></li>{/each}
    </ul></details>
  {/if}
</section>

{#snippet card(title: string, detail: string, action: () => void, film: Film, enabled: boolean)}
  <button class="media-browse-card" data-nav disabled={!enabled} onclick={action} aria-label={`${title}. ${detail}`}>
    <span class="media-browse-art film-art" aria-hidden="true">{#if infoFor(film)?.poster}<img src={coverSrc(infoFor(film)?.poster ?? null)} alt="" loading="lazy"/>{:else}<span class="no-cover"><Icon name="play" size={34}/>No cover</span>{/if}{#if film.watched}<span class="seen">Watched</span>{/if}{#if film.position > 0}<span class="bar"><i style={`width:${progress(film)}%`}></i></span>{/if}</span>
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
  .film-art { position: relative; aspect-ratio: 2 / 3; }
  .film-art img { object-fit: cover; }
  .no-cover { display: grid; justify-items: center; gap: 10px; color: var(--text-soft); font-size: var(--font-small); }
  .no-cover :global(svg) { color: var(--music-text); }
  .strip { display: flex; gap: 12px; overflow-x: auto; padding-bottom: 8px; min-width: 0; }
  .strip .media-browse-card { flex: 0 0 150px; }
  .about { display: flex; gap: 24px; align-items: flex-start; scroll-margin-top: 24px; }
  .about:focus { outline: none; }
  .about img { width: clamp(110px, 22vw, 220px); border-radius: 10px; flex-shrink: 0; }
  .about > div { min-width: 0; max-width: 70ch; }
  .actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-top: 14px; }
  .receive { display: flex; flex-wrap: wrap; gap: 10px; margin: 10px 0; }
  .receive input { flex: 1 1 240px; min-width: 0; border: 1px solid var(--line); border-radius: 8px; background: var(--field); color: var(--text); padding: 10px 12px; font: inherit; }
  progress { accent-color: var(--accent); }
  .facts { font-size: var(--font-small); }
  .episode .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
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
