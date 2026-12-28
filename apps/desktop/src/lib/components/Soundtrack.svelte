<script lang="ts">
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { app } from '../state.svelte';
  import { pollWhileActive } from '../activity';
  import { MusicLibrary } from '../musicLibrary.svelte';
  import { music, trackTitle, musicTime } from '../music.svelte';
  import Icon from './Icon.svelte';
  import MediaHeader from './MediaHeader.svelte';
  import MediaSearch from './MediaSearch.svelte';
  import MusicMenu from './MusicMenu.svelte';
  import OtherMedia from './OtherMedia.svelte';
  import MediaPicker from './MediaPicker.svelte';
  import { nearEnd } from '../nearEnd';
  import { above, hasWords, inside, outside } from '../folders';
  import { moved, songsFor } from '../musicSongs';
  import { findVersions, foldVersions, versionAlbums, versionKinds } from '../musicVersions';
  import YoutubeSearch from './YoutubeSearch.svelte';
  import { asError } from '../api/core';
  import type { MusicAlbum, MusicScan, AudioDownload } from '../api/contracts';
  import { mediaContext, BrowseScroll } from '../browseContext';
  import { albumArtwork, albumAvailability } from '../musicArtwork';
  let { gameKey = '', gameTitle = '', library = false }: { gameKey?: string; gameTitle?: string; library?: boolean } = $props();
  const saved=untrack(()=>mediaContext(library,gameKey).soundtrack);
  let scroll:BrowseScroll|undefined;
  let root = $state<HTMLElement>();
  const songRows = (album: MusicAlbum, query: string) => songsFor(album, all, query).map(song => ({
    id: song.id, name: trackTitle(song.name, song.place), length: song.duration_seconds ?? null,
    detail: [song.version === 'Original' ? '' : song.version, song.artist, song.album].filter(Boolean).join(' · '),
  }));
  async function chooseAlbum(id: string) {
    selected = id;
    songsShown = SONGS;
    await tick();
    root?.querySelector<HTMLElement>('[data-album-heading]')?.focus();
  }
  async function backToAlbums() {
    const previous = selected;
    selected = null;
    await tick();
    Array.from(root?.querySelectorAll<HTMLButtonElement>('[data-album-id]') ?? [])
      .find(button => button.dataset.albumId === previous)?.focus();
  }
  let query = $state(saved.query);
  let selected = $state<string | null>(saved.selected);
  /** Long lists are drawn in parts: albums, and songs of the open album. */
  const ALBUMS = 60, SONGS = 200;
  let albumsShown = $state(saved.albums);
  let songsShown = $state(SONGS);
  const collection = new MusicLibrary();
  const all = $derived(collection.all);
  const versions = $derived(findVersions(all));
  $effect(() => { if (collection.loaded) music.versions = versions; });
  const kinds = $derived(library ? versionKinds(versions) : []);
  /** Empty for the albums themselves, or the kind of version to look at. */
  let kind = $state('');
  const albums = $derived(!library ? collection.albums : kind ? versionAlbums(collection.albums, versions, kind) : foldVersions(collection.albums, versions));
  let opened = $state<string | null>(null);
  const folded = $derived(library ? collection.albums.reduce((n, a) => n + a.tracks.length, 0) - foldVersions(collection.albums, versions).reduce((n, a) => n + a.tracks.length, 0) : 0);
  let busy = $state(false);
  let working = $state('');
  let folders = $state<string[]>([]);
  let error = $state('');
  let note = $state('');
  // Remember failures by URL so a replacement cover can load without a reload.
  let failedArtwork = $state<Record<string, string>>({});
  let retriedArtwork = $state<Record<string, string>>({});
  function failArtwork(id: string, url: string) { failedArtwork = { ...failedArtwork, [id]: url }; }
  function retryArtwork(id: string) { retriedArtwork = { ...retriedArtwork, [id]: failedArtwork[id] ?? retriedArtwork[id] }; const next = { ...failedArtwork }; delete next[id]; failedArtwork = next; }
  let editing = $state(false);
  let discovering = $state(false);
  let discoveryTitle = $state(untrack(()=>gameTitle));
  let discoveryAlbumId = $state('');
  let download = $state<AudioDownload|null>(null);
  let downloadError = $state('');
  let disposed=false;let checkingDownload=false;
  async function checkDownload(){
    if(checkingDownload||disposed)return;checkingDownload=true;
    try{const next=await app.api.musicAudioStatus();if(disposed)return;const finished=download?.running&&!next.running;download=next;downloadError='';if(finished)await refresh();}
    catch(e){if(!disposed)downloadError=asError(e).message;}
    finally{checkingDownload=false;}
  }
  function findAudio(title:string,albumId:string){discoveryTitle=title;discoveryAlbumId=albumId;discovering=true;}
  let albumId = $state<string | null>(null);
  let title = $state('');
  let titleInput = $state<HTMLInputElement>();
  let addAlbumButton = $state<HTMLButtonElement>();
  let artist = $state('');
  let source = $state('');
  let existing = $state('');
  const unlinked = $derived(all.filter(a => !albums.some(link => link.id === a.id)));
  const findUrl = $derived(`https://www.youtube.com/results?search_query=${encodeURIComponent(`${gameTitle} official soundtrack OST`)}`);
  const matches = $derived(albums.filter(a => hasWords(`${a.title} ${a.artist} ${a.place ?? ''} ${a.tracks.map(t => t.title).join(' ')}`, query.trim())));
  const displayed = $derived(library ? albums.filter(a => a.id === selected) : albums);
  function forPlayback(album: MusicAlbum) {
    const art = albumArtwork(album, app.games);
    return { ...album, cover_data_url: art?.url, cover_source: art?.label };
  }
  async function chooseArtwork(album: MusicAlbum) {
    await run(async () => { const path = await app.api.pickMusicCover(); if (path) await app.api.musicSetCover(album.id, path); });
  }
  async function refresh() {
    if (library) folders = await app.api.musicFolders().catch(() => folders);
    if (!await collection.load(app.api, library ? undefined : gameKey)) return;
    if(selected&&!albums.some(album=>album.id===selected))selected=null;
    await tick();scroll?.restore();
  }
  async function retryLoading() {
    if (busy) return;
    busy = true;
    try { await refresh(); } finally { busy = false; }
  }
  async function run(action: () => Promise<unknown>) {
    if (busy) return;
    busy = true; error = ''; note = '';
    try { await action(); } catch (err) { if (!disposed) error = asError(err).message; } finally { await refresh(); busy = false; }
  }
  onMount(() => { scroll=new BrowseScroll(saved);void run(async () => {});const stopPolling=pollWhileActive(checkDownload,()=>1500);return stopPolling; });
  onDestroy(()=>{disposed=true;collection.dispose();saved.query=query;saved.selected=selected;saved.albums=albumsShown;scroll?.dispose();});
  async function edit(album?: MusicAlbum) { albumId = album?.id ?? null; title = album?.title ?? (library ? '' : `${gameTitle} — Original soundtrack`); artist = album?.artist ?? ''; source = album?.source_url ?? ''; editing = true; await tick(); titleInput?.focus(); }
  function openSearch(event: MouseEvent) {
    if (app.api.kind === 'desktop') { event.preventDefault(); void run(() => app.api.musicFind(gameTitle)); }
  }
  function openSource(event: MouseEvent, album: MusicAlbum) {
    if (app.api.kind === 'desktop') { event.preventDefault(); void run(() => app.api.musicOpenSource(album.id)); }
  }
  async function toggleAlbum(album: MusicAlbum) {
    if (music.current?.albumId === album.id) await music.toggle(app.api);
    else { const first = album.tracks.find(t => t.available); if (first) await music.play(app.api, forPlayback(album), first.id); }
  }
  async function inFolders(what: string, action: () => Promise<string>) {
    if (busy) return;
    working = what;
    try { await run(async () => { note = await action(); }); } finally { working = ''; }
  }
  function found(scan: MusicScan): string {
    const songs = `${scan.added} ${scan.added === 1 ? 'song' : 'songs'} added${scan.updated ? `, ${scan.updated} updated` : ''}.`;
    return `${scan.added || scan.updated ? songs : 'Nothing new found.'}${scan.unreadable ? ` ${scan.unreadable} could not be read.` : ''}`;
  }
  async function addFolder() {
    const path = await app.api.pickRoot('Choose a folder of music');
    if (path) await inFolders('Reading your music… A large folder takes a few minutes.', async () => found(await app.api.musicAddFolder(path)));
  }
  const scanFolders = () => inFolders('Looking for new music…', async () => found(await app.api.musicScan()));
  const removeFolder = (path: string) => inFolders('Removing the folder…', async () => {
    await app.api.musicRemoveFolder(path);
    return 'Folder removed from Marquee. Your files are unchanged.';
  });
  async function moveFolder(path: string) {
    const to = await app.api.pickRoot('Where is this folder now');
    if (to) await inFolders('Finding your songs in the new place…', async () => { await app.api.musicMoveFolder(path, to); return 'Folder changed. Your albums, names and covers are kept.'; });
  }
  let picking = $state<string | null>(null);
  let deleting = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  let newName = $state('');
  async function addSongs(album: MusicAlbum, ids: string[]) {
    await run(async () => {
      const added = await app.api.musicAddSongs(album.id, ids);
      note = added ? `Added ${added} ${added === 1 ? 'song' : 'songs'}.` : 'These songs are already in this album.';
      picking = null;
    });
  }
  async function deleteAlbum(album: MusicAlbum) {
    await run(async () => { await app.api.musicDeleteAlbum(album.id); deleting = null; note = `“${album.title}” deleted. The audio files are kept.`; });
  }
  async function rename(event: SubmitEvent, album: MusicAlbum, id: string) {
    event.preventDefault();
    await run(async () => { await app.api.musicRenameTrack(album.id, id, newName); renaming = null; });
  }
  function focusButton(node: HTMLButtonElement) { node.focus(); }
  function focusName(node: HTMLInputElement) { node.focus(); node.select(); }
  const moveSong = (album: MusicAlbum, index: number, by: -1 | 1) => run(() => app.api.musicOrder(album.id, moved(album.tracks.map(t => t.id), index, by)));
  async function save(event: SubmitEvent) {
    event.preventDefault();
    await run(async () => { const id = await app.api.musicSaveAlbum({ game_key: gameKey, album_id: albumId, title, artist, source_url: source.trim() }); if (library) { selected = id; if (!albumId && all.some(a => a.tracks.length)) picking = id; } editing = false; });
  }
  async function addFiles(album: MusicAlbum) {
    await run(async () => {
      const paths = await app.api.pickMusic(); if (!paths.length) return;
      paths.sort((a,b) => a.localeCompare(b, undefined, { numeric: true }));
      const added = await app.api.musicImport(album.id, paths);
      note = added ? `Added ${added} ${added === 1 ? 'track' : 'tracks'}.` : 'These tracks are already in this soundtrack.';
    });
  }
</script>

<section bind:this={root} class="soundtrack media-browse" aria-label={library ? 'Music library' : 'Game original soundtracks'}>
  <MediaHeader eyebrow={library ? 'YOUR MEDIA LIBRARY' : 'MUSIC FOR THIS GAME'} title={library ? 'Music' : 'Soundtracks'} description={library ? 'Your albums and soundtracks, together. Keep listening while you browse.' : 'Original, remastered or arranged albums, linked to this game.'}>
    <button class="btn glass" data-nav aria-expanded={discovering} onclick={() => {discoveryTitle=gameTitle;discoveryAlbumId='';discovering = !discovering;}}><Icon name="search" size={16} />{library?'Find audio':'Find soundtrack'}</button>{#if !library}<a class="btn glass" data-nav href={findUrl} onclick={openSearch} target="_blank" rel="noreferrer">YouTube ↗</a>{/if}
    {#if folders.length}<button class="btn glass" data-nav disabled={busy} onclick={scanFolders}><Icon name="refresh" size={16} />Scan again</button>{/if}
    <button class={['btn', library ? 'glass' : 'primary']} data-nav bind:this={addAlbumButton} disabled={busy} onclick={() => edit()}>{library ? 'New album' : 'Add soundtrack'}</button>
    {#if library}<button class="btn primary" data-nav disabled={busy} onclick={addFolder}>Add folder</button>{/if}
  </MediaHeader>
  {#if download?.title}<section class="audio-download glass-panel" aria-label="Soundtrack audio download"><div><strong>{download.title}</strong><p role="status">{download.message}</p>{#if download.error}<p class="error" role="alert">{download.error.message}</p>{/if}</div>{#if download.running}<button class="btn glass small" data-nav onclick={()=>run(async()=>{await app.api.musicAudioCancel();await checkDownload();})}>Cancel download</button>{/if}</section>{/if}
  {#if downloadError}<p class="error" role="alert">Audio download status: {downloadError}</p>{/if}
  {#if discovering}{#key discoveryTitle+discoveryAlbumId}<YoutubeSearch {gameKey} gameTitle={discoveryTitle} targetAlbumId={discoveryAlbumId} audioBusy={!!download?.running} onlinked={async()=>{await refresh();await checkDownload();}} />{/key}{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if collection.error}<div class="load-error"><p class="error" role="alert">{collection.loaded ? 'Could not refresh albums' : 'Could not load albums'}: {collection.error}</p><button class="btn glass small" data-nav disabled={busy} onclick={retryLoading}>Retry loading albums</button></div>{/if}
  {#if note}<p role="status">{note}</p>{/if}
  {#if busy}<p class="hint" role="status">{working || (library ? 'Loading your music…' : 'Updating soundtracks…')}</p>{/if}
  {#if editing}<form class="glass-panel editor" onsubmit={save}>
    <h3>{library ? (albumId ? 'Edit album details' : 'New album') : albumId ? 'Edit soundtrack details' : 'Add a soundtrack'}</h3>
    <label>Album title<input data-nav bind:this={titleInput} bind:value={title} maxlength="300" required disabled={busy} /></label>
    <label>Composer / artist<input data-nav bind:value={artist} maxlength="300" disabled={busy} /></label>
    <label>Source page (optional)<input data-nav type="url" bind:value={source} maxlength="2048" placeholder="https://…" disabled={busy} /></label>
    <p class="hint">A source link records attribution; it does not download or play that page. Shared albums keep the same details across linked games.</p>
    <div class="actions"><button class="btn primary" data-nav disabled={busy}>{library ? 'Save album' : 'Save soundtrack'}</button><button type="button" class="btn glass" data-nav disabled={busy} onclick={() => { editing = false; addAlbumButton?.focus(); }}>Cancel</button></div>
  </form>{/if}
  {#if library && selected}<button class="back-albums" data-nav onclick={backToAlbums}><Icon name="back" size={16} />All albums</button>{/if}
  {#if library && !selected}
    <MediaSearch bind:value={() => query, (text) => { query = text; albumsShown = ALBUMS; }} placeholder="Search albums, artists or tracks" label="Search music"/>
    <p class="media-browse-count" aria-live="polite" aria-atomic="true">{#if collection.loaded}{matches.length} {matches.length === 1 ? 'album' : 'albums'}{:else}{collection.error ? 'Albums unavailable' : 'Loading albums…'}{/if}</p>
    {#if kinds.length}<div class="kinds" role="group" aria-label="Versions to show">{#each ['', ...kinds] as choice}<button class="btn glass small" data-nav aria-pressed={kind === choice} onclick={() => { kind = choice; albumsShown = ALBUMS; }}>{choice === '' ? 'Albums' : choice === 'Instrumental' ? 'Instrumentals' : choice}</button>{/each}</div>
      <p class="hint">{kind ? 'Songs that have this version, with the details of their original album.' : `${folded} ${folded === 1 ? 'version is' : 'versions are'} attached to ${folded === 1 ? 'its' : 'their'} original songs.`}</p>{/if}
    <div class="media-browse-grid">{#each matches.slice(0, albumsShown) as album (album.id)}
      {@const art = albumArtwork(album, app.games)}
      <button class="media-browse-card" data-nav data-album-id={album.id} onclick={() => chooseAlbum(album.id)}>
        <span class="media-browse-art" aria-hidden="true">
          {#if art && failedArtwork[album.id] !== art.url}
            {#key art.url}<img src={art.url} alt="" loading="lazy" decoding="async" onerror={(event) => failArtwork(album.id, event.currentTarget.getAttribute('src') ?? art.url)} />{/key}
          {:else}<span class="artwork-fallback"><Icon name="music" size={44} /><span>{art ? 'Cover unavailable' : 'No cover'}</span></span>{/if}
        </span>
        <strong>{album.title}</strong><span class="media-browse-meta">{album.artist ? `${album.artist} · ` : ''}{above(album) ? `In ${above(album)} · ` : ''}{albumAvailability(album)}</span>
      </button>
    {/each}</div>
    {#if matches.length > albumsShown}{#key albumsShown}<div class="more" use:nearEnd={() => albumsShown += ALBUMS}><button class="btn glass" data-nav onclick={() => albumsShown += ALBUMS}>Show more · {albumsShown} of {matches.length}</button></div>{/key}{/if}
    <OtherMedia kind="albums" {query}/>
    {#if folders.length}<details class="folders"><summary data-nav>Folders ({folders.length})</summary><ul>
      {#each folders as folder}<li><span>{folder}</span><button class="btn glass small" data-nav disabled={busy} title="Use this when you moved or renamed the folder. Your albums, names and covers are kept." onclick={() => moveFolder(folder)}>Change location</button><button class="btn glass small" data-nav disabled={busy} title="Forgets the albums from this folder. Files are kept." onclick={() => removeFolder(folder)}>Remove</button></li>{/each}
    </ul></details>{/if}
    {#if albums.length && !matches.length}<p>No music matches “{query}”. Try an album, artist or track name.</p>{/if}
  {/if}
{#if collection.loaded && !albums.length && !busy && !error && !collection.error && !editing}<div class="glass-panel empty"><span class="disc" aria-hidden="true">♫</span><h3>{library ? 'Build your music library' : 'Give this game a soundtrack'}</h3><p>{library ? 'Add the folder where you keep your music. Files stay where they are, and each folder of songs becomes an album.' : 'Add an album, then choose its local audio files.'} Music keeps playing while you browse Marquee.</p><p class="hint">MP3, FLAC, OGG and WAV are accepted for import; playback depends on the decoder available in your browser or desktop runtime.</p></div>{/if}
  {#if !library && unlinked.length}<form class="reuse" onsubmit={(e) => { e.preventDefault(); if (existing) void run(async () => { await app.api.musicLink(gameKey, existing, true); existing = ''; }); }}><label>Link an existing soundtrack<select data-nav bind:value={existing} disabled={busy}><option value="">Choose album</option>{#each unlinked as album}<option value={album.id}>{album.title}{album.artist ? ` · ${album.artist}` : ''}</option>{/each}</select></label><button class="btn glass" data-nav disabled={busy || !existing}>Link album</button></form>{/if}
  {#each displayed as album (album.id)}
    {@const art = albumArtwork(album, app.games)}
    {@const artFailed = !!art && failedArtwork[album.id] === art.url}
    {@const outer = library ? outside(albums, album) : undefined}
    {@const nested = library ? inside(albums, album) : []}
    {#if outer || nested.length}<div class="inside">
      {#if outer}<button class="btn glass small" data-nav onclick={() => chooseAlbum(outer.id)}><Icon name="back" size={15} />{outer.title}</button>{/if}
      {#if nested.length}<span class="hint">Folders inside:</span>{#each nested as folder (folder.id)}<button class="btn glass small" data-nav onclick={() => chooseAlbum(folder.id)}><Icon name="folder" size={15} />{folder.title}<small>{folder.tracks.length}</small></button>{/each}{/if}
    </div>{/if}
    <article class="glass-panel album">
    <div class="album-head">
      <div class="album-art" aria-hidden="true">{#if art && !artFailed}{#key art.url}<img src={art.url} alt="" decoding="async" onerror={(event) => failArtwork(album.id, event.currentTarget.getAttribute('src') ?? art.url)} />{/key}{:else}<Icon name="music" size={32} />{/if}</div>
      <div class="album-info"><span class="eyebrow">{kind ? kind.toUpperCase() : library ? 'ALBUM' : 'SOUNDTRACK'} · {albumAvailability(album)}</span><h3 data-album-heading tabindex="-1">{album.title}</h3>
        {#if art && !artFailed}<span class="art-credit">{art.label}</span>{/if}
        {#if art && (artFailed || retriedArtwork[album.id] === art.url)}<div class="artwork-notice"><span>{artFailed ? 'Cover unavailable' : 'Cover preview'}</span><button class="btn glass small" type="button" data-nav aria-label={`${artFailed ? 'Retry' : 'Reload'} cover for ${album.title}`} onclick={() => retryArtwork(album.id)}>{artFailed ? 'Retry cover' : 'Reload cover'}</button></div>{/if}
        {#if album.artist}<p>{album.artist}</p>{/if}{#if album.drive}<p class="hint">On {album.drive}{album.tracks.some(t => t.available) ? '' : ', which is not connected'}</p>{/if}{#if album.source_url}<a data-nav href={album.source_url} onclick={(event) => openSource(event, album)} target="_blank" rel="noreferrer">View source ↗</a>{/if}
      </div>
    </div>
    <div class="album-actions">
      <button class="album-play" data-nav aria-label={music.current?.albumId === album.id && (!music.paused || music.loading) ? 'Pause album' : 'Play album'} title={music.current?.albumId === album.id && (!music.paused || music.loading) ? 'Pause album' : 'Play album'} disabled={!album.tracks.some(t => t.available)} onclick={() => toggleAlbum(album)}><Icon name={music.current?.albumId === album.id && (!music.paused || music.loading) ? 'pause' : 'play'} size={25} filled /></button>
      {#if !kind}{#if library && !album.in_folder}<button class="add-tracks" data-nav disabled={busy} title="Choose songs from your other albums and folders" aria-expanded={picking === album.id} onclick={() => picking = picking === album.id ? null : album.id}><Icon name="plus" size={18} />Choose songs</button>{/if}
      <button class="add-tracks" data-nav disabled={busy} title="Copies audio files from this computer into Marquee" onclick={() => addFiles(album)}><Icon name="plus" size={18} />{library ? 'Add files' : 'Add tracks'}</button>
      <button class="btn glass small" data-nav onclick={()=>findAudio(album.title,album.id)}>Find audio</button>
      <MusicMenu label={`Album options for ${album.title}`}><button data-nav disabled={busy} onclick={() => chooseArtwork(album)}><Icon name="image" size={16} />Choose album cover</button>{#if album.cover_data_url}<button data-nav disabled={busy} onclick={() => run(() => app.api.musicSetCover(album.id, null))}>Remove album cover</button>{/if}<button data-nav disabled={busy} onclick={() => edit(album)}><Icon name="settings" size={16} />Edit album details</button>{#if !library}<button data-nav disabled={busy} title="The album stays in Music; audio files are kept." onclick={() => run(() => app.api.musicLink(gameKey, album.id, false))}>Unlink from this game</button>{/if}{#if library && !album.in_folder}<button class="danger" data-nav disabled={busy} onclick={() => deleting = album.id}>Delete album</button>{/if}</MusicMenu>{/if}
    </div>
    {#if deleting === album.id}<div class="confirm" role="alertdialog" aria-label={`Delete ${album.title}`}><p>Delete “{album.title}”?{album.game_keys?.length ? ' It also disappears from the games it is linked to.' : ''} The audio files are kept.</p><div class="actions"><button class="btn glass" data-nav use:focusButton onclick={() => deleting = null}>Keep album</button><button class="btn glass danger" data-nav disabled={busy} onclick={() => deleteAlbum(album)}>Delete album</button></div></div>{/if}
    {#if picking === album.id}<MediaPicker title={album.title} noun="song" empty="There are no other songs yet. In Music, use Add folder to list the folder with your songs." find={(query) => songRows(album, query)} {busy} onadd={(ids) => addSongs(album, ids)} onclose={() => picking = null} />{/if}
    {#if album.tracks.length}
      <div class="list-heading" aria-hidden="true"><span>#</span><span>Title</span><span class="album-column">Album</span><span class="duration-column"><Icon name="clock" size={14} /></span></div>
      <ol class="tracks">{#each album.tracks.slice(0, songsShown) as track, index (track.id)}
        {@const current = music.current?.id === track.id}
        {@const title = trackTitle(track.title, index + 1)}
        {@const duration = current && music.duration > 0 ? music.duration : track.duration_seconds}
        <li class:current aria-current={current ? 'true' : undefined}>
          {#if renaming === track.id}<form class="rename" onsubmit={(event) => rename(event, album, track.id)}><input data-nav aria-label={`New name for ${title}`} bind:value={newName} use:focusName maxlength="300" required disabled={busy} onkeydown={(event) => { if (event.key === 'Escape') { event.stopPropagation(); renaming = null; } }} /><button class="btn primary small" data-nav disabled={busy}>Save</button><button type="button" class="btn glass small" data-nav onclick={() => renaming = null}>Cancel</button></form>
          {:else}<button class="track" data-nav disabled={!track.available} aria-label={`${current && (!music.paused || music.loading) ? 'Pause' : 'Play'} ${title}`} onclick={() => music.select(app.api, forPlayback(album), track.id)}>
            <span class="track-control" aria-hidden="true"><span class="ordinal">{index + 1}</span>{#if current && !music.paused && !music.loading}<span class="equalizer"><i></i><i></i><i></i></span>{/if}<span class="row-icon"><Icon name={current && (!music.paused || music.loading) ? 'pause' : 'play'} size={17} filled /></span></span>
            <span class="track-name"><span class="track-title" title={title}>{title}</span>{#if !track.available}<span class="track-artist">File unavailable{album.artist ? ` · ${album.artist}` : ''}</span>{:else if album.artist}<span class="track-artist">{album.artist}</span>{/if}</span>
            <span class="album-column" title={album.title}>{album.title}</span>
            <span class="duration-column">{duration && duration > 0 ? musicTime(duration) : '—'}</span>
          </button>{/if}
          {#if !kind && versions.has(track.id)}<button class="versions-toggle" data-nav aria-expanded={opened === track.id} onclick={() => opened = opened === track.id ? null : track.id}>{versions.get(track.id)?.length} versions</button>{/if}
          <MusicMenu label={`Options for ${title}`}><button data-nav disabled={!track.available} onclick={() => music.enqueue(forPlayback(album), track.id, true)}>Play next</button><button data-nav disabled={!track.available} onclick={() => music.enqueue(forPlayback(album), track.id)}>Add to queue</button>{#if !kind}<button data-nav disabled={busy} onclick={() => { newName = track.title; renaming = track.id; }}>Rename</button>{#if !album.in_folder}<button data-nav disabled={busy || index === 0} onclick={() => moveSong(album, index, -1)}>Move up</button><button data-nav disabled={busy || index === album.tracks.length - 1} onclick={() => moveSong(album, index, 1)}>Move down</button>{/if}<button class="danger" data-nav disabled={busy} onclick={() => run(async () => { await app.api.musicRemoveTrack(album.id, track.id); music.removed(track.id); })}>Remove from album</button>{/if}</MusicMenu>
          {#if opened === track.id && !kind}<ul class="versions" aria-label={`Versions of ${title}`}>{#each versions.get(track.id) ?? [] as version (version.id)}{@const playing = current && music.playedVersion?.id === version.id}
            <li><button class="version" data-nav aria-current={playing ? 'true' : undefined} onclick={() => music.selectVersion(app.api, forPlayback(album), track.id, version)}><Icon name={playing && (!music.paused || music.loading) ? 'pause' : 'play'} size={15} filled /><span>{version.label}</span>{#if version.unofficial}<small>Unofficial · made from the original</small>{/if}</button></li>
          {/each}</ul>{/if}
        </li>
      {/each}</ol>
      {#if album.tracks.length > songsShown}{#key songsShown}<div class="more" use:nearEnd={() => songsShown += SONGS}><button class="btn glass" data-nav onclick={() => songsShown += SONGS}>Show more · {songsShown} of {album.tracks.length}</button></div>{/key}{/if}
    {:else}<p class="hint">{album.source_url ? 'Source linked. Open View source to listen on the source site, or add local audio files to play in Marquee.' : library ? 'No songs yet. Use Choose songs to pick from your folders and other albums, or Add files.' : 'No audio attached. Add local audio files to play this album in Marquee.'}</p>{/if}
  </article>{/each}

</section>

<style>
  .more { display: grid; justify-items: center; padding: 16px; }
  .kinds { display: flex; flex-wrap: wrap; gap: 8px; } .kinds [aria-pressed='true'] { color: var(--music-ink); background: var(--music-accent); }
  .tracks li { flex-wrap: wrap; } .versions-toggle { border: 1px solid var(--line); border-radius: 14px; padding: 4px 10px; min-height: 28px; background: transparent; color: var(--text-dim); font: inherit; font-size: 12px; cursor: pointer; }
  .versions-toggle:hover, .versions-toggle[aria-expanded='true'] { color: var(--text); border-color: var(--text-dim); } .versions-toggle:focus-visible, .version:focus-visible { outline: 2px solid var(--music-text); outline-offset: 2px; }
  .versions { flex-basis: 100%; list-style: none; margin: 0 0 8px; padding: 0 0 0 48px; } .version { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 40px; padding: 4px 8px; border: 0; border-radius: 6px; background: transparent; color: var(--text-soft); font: inherit; font-size: var(--font-small); text-align: left; cursor: pointer; }
  .version:hover { background: var(--field-strong); } .version[aria-current='true'] { color: var(--music-text); } .version small { color: var(--text-dim); }
  .rename { flex: 1; display: flex; align-items: center; gap: 8px; min-width: 0; padding: 4px; } .rename input { flex: 1; }
  .confirm { margin-top: 16px; padding: 16px; border: 1px solid var(--line); border-radius: 12px; } .confirm p { margin-top: 0; } .confirm .danger { color: var(--bad); }
  .album > :global(.picker) { margin-top: 20px; }
  .inside { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  .inside .btn { gap: 8px; max-width: 100%; overflow-wrap: anywhere; } .inside small { color: var(--text-dim); }
  .folders { color: var(--text-soft); font-size: var(--font-small); }
  .folders summary { cursor: pointer; padding-block: 6px; }
  .folders ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .folders li { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .folders span { overflow-wrap: anywhere; min-width: 0; }
  .audio-download { display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:16px;padding:18px;border-radius:12px; }
  .audio-download>div { min-width:0;flex:1 1 240px;overflow-wrap:anywhere; }
  .audio-download p { margin:6px 0;font-size:var(--font-small); }
  .album-art { position: relative; overflow: hidden; flex-shrink: 0; }
  .album-art img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; display: block; border-radius: inherit; }
  .artwork-fallback { display: grid; justify-items: center; gap: 12px; padding: 16px; text-align: center; color: var(--text-soft); font-size: var(--font-small); }
  .artwork-notice { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 8px 0; color: var(--text-soft); font-size: var(--font-small); }
  .art-credit { display: block; color: var(--text-dim); font-size: var(--font-caption); margin: 6px 0; }
  .back-albums { display: flex; align-items: center; gap: 6px; justify-self: start; border: 0; background: transparent; color: var(--text-soft); font: inherit; cursor: pointer; padding: 8px 0; }

  .album-head { display: flex; align-items: center; gap: 22px; flex-wrap: wrap; }
  h3 { margin: 6px 0 12px; } p { line-height: 1.65; margin: 8px 0; color: var(--text-soft); }
  .eyebrow { color: var(--text-dim); font-size: var(--font-caption); letter-spacing: .06em; } .actions { display: flex; gap: 10px; flex-wrap: wrap; }
  .editor, .album, .empty { border-radius: 18px; padding: 24px; } .editor { display: grid; gap: 16px; max-width: 680px; }
  label { display: grid; gap: 8px; font-size: var(--font-small); } input, select { padding: 11px; color: var(--text); background: var(--field); border: 1px solid var(--line); border-radius: 8px; min-width: 0; }
  .empty { text-align: center; padding: 44px 24px; } .disc { font-size: 48px; color: var(--music-text); }
  .album-art { width: 108px; height: 108px; border-radius: 16px; background: radial-gradient(circle, var(--bg) 9%, var(--music-accent) 10%, var(--surface) 65%); border: 1px solid var(--line); display: grid; place-items: center; font-size: 32px; }
  .album-head { margin-bottom: 24px; } .album-info { flex: 1; min-width: 180px; } .album-info h3 { font-size: 22px; overflow-wrap: anywhere; } a { color: var(--text-soft); }
  .album-actions { display: flex; align-items: center; flex-wrap: wrap; gap: 12px 18px; }
  .album-play { width: var(--music-play-size); height: var(--music-play-size); display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 50%; color: var(--music-ink); background: var(--music-accent); cursor: pointer; }
  .album-play:hover:not(:disabled) { filter: brightness(1.12); transform: scale(1.04); } .album-play:disabled { opacity: .35; cursor: default; }
  .album-play:focus-visible, .add-tracks:focus-visible, .track:focus-visible { outline: 2px solid var(--music-text); outline-offset: 3px; }
  .add-tracks { display: flex; align-items: center; gap: 8px; height: var(--music-control-size); box-sizing: border-box; padding: 0 16px; border-radius: 8px; border: 1px solid var(--line); background: var(--field-strong); color: var(--text); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
  .add-tracks:hover { color: var(--text); border-color: var(--text-dim); } .add-tracks:disabled { opacity: .4; cursor: default; }
  .list-heading { display: grid; grid-template-columns: 36px minmax(0,1fr) minmax(0,.7fr) 56px; gap: 12px; padding: 22px 58px 10px 10px; color: var(--text-dim); font-size: 12px; border-bottom: 1px solid var(--line); }
  .list-heading span:first-child { text-align: center; } .tracks { padding: 6px 0 0; margin: 0; list-style: none; }
  .tracks li { display: flex; align-items: center; gap: 8px; padding: 2px 6px; border-radius: 7px; min-height: 52px; }
  .tracks li:hover, .tracks li:focus-within { background: var(--field); } .tracks li.current { background: color-mix(in srgb, var(--music-accent) 8%, transparent); }
  .track { flex: 1; display: grid; grid-template-columns: 36px minmax(0, 1fr) minmax(0,.7fr) 56px; align-items: center; gap: 12px; min-width: 0; min-height: 48px; text-align: left; color: var(--text-soft); background: none; border: 0; padding: 4px; cursor: pointer; border-radius: 4px; font: inherit; }
  .track-control { position: relative; display: grid; place-items: center; width: 36px; height: 30px; color: var(--text-dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .row-icon { position: absolute; display: none; } .track-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--font-small); }
  .track-name { display: grid; gap: 3px; min-width: 0; } .track-artist { font-size: 12px; color: var(--text-dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .album-column { color: var(--text-dim); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .duration-column { display: flex; justify-content: end; color: var(--text-dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .current .track-title, .current .track-control { color: var(--music-text); }
  .equalizer { position: absolute; display: flex; align-items: end; gap: 2px; height: 15px; }
  .equalizer i { width: 3px; height: 13px; background: currentColor; transform-origin: bottom; animation: level .8s ease-in-out infinite alternate; }
  .equalizer i:nth-child(2) { height: 9px; animation-delay: -.4s; } .equalizer i:nth-child(3) { height: 15px; animation-delay: -.2s; }
  .track-control:has(.equalizer) .row-icon { display: none; }
  .tracks li:hover .equalizer, .tracks li:focus-within .equalizer { display: none; }
  .tracks li:hover .row-icon, .tracks li:focus-within .row-icon { display: flex; }
  @keyframes level { to { transform: scaleY(.35); } }
  .tracks li:hover .row-icon, .tracks li:focus-within .row-icon, .current .row-icon { display: flex; }
  .tracks li:hover .ordinal, .tracks li:focus-within .ordinal, .current .ordinal { visibility: hidden; }
  .tracks li :global(.music-menu > summary) { opacity: 0; }
  .tracks li:hover :global(.music-menu > summary), .tracks li:focus-within :global(.music-menu > summary), .tracks li :global(.music-menu[open] > summary) { opacity: 1; }
  .track:disabled { opacity: .45; cursor: default; }
  @media(hover:none) { .row-icon { display: flex; } .ordinal { visibility: hidden; } .tracks li :global(.music-menu > summary) { opacity: 1; } }
  @media(max-width:700px) { .album-head { align-items: start; flex-wrap: nowrap; gap: 16px; } .album-art { width: 72px; height: 72px; border-radius: 10px; } .album-info { min-width: 0; } .album-info h3 { font-size: 20px; } .album, .editor { padding: 20px; } .album-column { display: none; } .track, .list-heading { grid-template-columns: 36px minmax(0,1fr) 56px; } }
  @media(prefers-reduced-motion:reduce) { .album-play:hover:not(:disabled) { transform: none; } }
  :global(:root[data-motion='reduce']) .album-play:hover:not(:disabled) { transform: none; }
  @media(prefers-reduced-motion:reduce) { .equalizer i { animation: none; } }
  :global(:root[data-motion='reduce']) .equalizer i { animation: none; }
  :global(:root[data-idle='yes']) .equalizer i { animation-play-state: paused; }
  .actions .btn { height: var(--music-control-size); box-sizing: border-box; }
  .actions .btn.primary { color: var(--music-ink); background: var(--music-accent); box-shadow: none; border-radius: 24px; }
  .hint { color: var(--text-dim); font-size: 12px; } .error { color: var(--bad); } .reuse { display: flex; gap: 14px; flex-wrap: wrap; align-items: end; }
</style>
