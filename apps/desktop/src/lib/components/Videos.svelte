<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { app } from '../state.svelte';
  import { asError } from '../api/core';
  import type { FilmScan, OwnVideo, VideoAlbum, VideoLibrary } from '../api/contracts';
  import { mediaContext } from '../browseContext';
  import { above, hasWords, inside, outside } from '../folders';
  import { VideoControls } from '../mediaControls';
  import { MediaUrls } from '../mediaUrls.svelte';
  import { musicTime } from '../music.svelte';
  import { moved } from '../musicSongs';
  import { nearEnd } from '../nearEnd';
  import { VideoQueue } from '../videoQueue.svelte';
  import { clips, preferred, single, type Clip, type Take } from '../videoVersions';
  import Icon from './Icon.svelte';
  import MediaHeader from './MediaHeader.svelte';
  import MediaPicker from './MediaPicker.svelte';
  import MediaSearch from './MediaSearch.svelte';
  import MediaVideo from './MediaVideo.svelte';
  import MusicMenu from './MusicMenu.svelte';

  /** `watching`: an album or a video is open, so the page is about that alone. */
  let { watching = $bindable(false) }: { watching?: boolean } = $props();
  /** Shorter videos always start at the beginning. */
  const RESUMES = 600;
  const PART = 48;
  const saved = mediaContext(true).videos;
  let library = $state.raw<VideoLibrary | null>(null);
  let query = $state(saved.query);
  let openId = $state(saved.album);
  let shown = $state(PART);
  let busy = $state('');
  let error = $state('');
  let note = $state('');
  let picking = $state(false);
  /** What the name form is for: a new album, the open album, or a video. */
  let naming = $state<{ kind: 'new' | 'album' | 'video'; id: string } | null>(null);
  let name = $state('');
  let nameInput = $state<HTMLInputElement>();
  let stage = $state<HTMLElement>();
  let heading = $state<HTMLElement>();
  let disposed = false;

  type Shown = VideoAlbum & { clips: Clip[] };
  const videos = $derived(new Map((library?.videos ?? []).map(video => [video.id, video])));
  const albums = $derived<Shown[]>((library?.albums ?? []).map(album => {
    const list = album.videos.flatMap(id => videos.get(id) ?? []);
    return { ...album, clips: album.in_folder ? clips(list) : list.map(single) };
  }));
  const open = $derived(albums.find(album => album.id === openId));
  const searching = $derived(!!query.trim());
  const found = $derived(albums.filter(album => hasWords(`${album.title} ${album.place ?? ''}`, query.trim())));
  const all = $derived(albums.filter(album => album.in_folder).flatMap(album => album.clips));
  const foundClips = $derived(searching ? all.filter(clip => hasWords(`${clip.title} ${clip.video.file}`, query.trim())) : []);
  const listed = $derived(open ? open.clips : foundClips);

  const stills = new MediaUrls(async id => `${await app.api.filmUrl(id)}&still=1`);
  $effect(() => {
    const wanted = [...listed.slice(0, shown), ...(open ? [] : found.flatMap(album => cover(album) ?? []))].map(clip => clip.video);
    untrack(() => { void stills.load(wanted); });
  });
  const cover = (album: Shown) => album.clips.find(clip => clip.video.available);

  const queue = new VideoQueue();
  /** The videos that play one after another, as they were listed when it began. */
  let playlist = $state.raw<{ title: string; clips: Map<string, Clip> } | null>(null);
  let playing = $state.raw<{ clip: Clip; take: Take; video: OwnVideo; url: string; from: number } | null>(null);
  let version = $state('');
  let ticket = 0;
  const keys = new VideoControls(typeof navigator === 'undefined' ? undefined : navigator.mediaSession, by => void step(by));
  $effect(() => { watching = !!open || !!playing; });

  onMount(() => {
    try {
      version = localStorage.getItem('marquee.videos.version') ?? '';
      queue.setShuffle(localStorage.getItem('marquee.videos.shuffle') === 'true');
      const repeat = localStorage.getItem('marquee.videos.repeat');
      if (repeat === 'all' || repeat === 'one') queue.repeat = repeat;
    } catch { /* keep defaults when storage is unavailable */ }
    const started = (event: Event) => {
      if (playing && playlist && event.target instanceof Node && stage?.contains(event.target)) keys.take(playing.clip.title, playlist.title);
      else keys.lost();
    };
    document.addEventListener('play', started, true);
    void reload();
    return () => document.removeEventListener('play', started, true);
  });
  onDestroy(() => { disposed = true; Object.assign(saved, { query, album: openId }); keys.release(); stills.dispose(); });

  function remember(key: string, value: string) { try { localStorage.setItem(`marquee.videos.${key}`, value); } catch { /* optional */ } }
  async function reload() {
    try { const next = await app.api.videos(); if (!disposed) library = next; }
    catch (e) { if (!disposed) error = asError(e).message; }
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
    const path = await app.api.pickRoot('Choose a folder with your videos');
    if (path) await run('Reading your videos…', async () => report(await app.api.videosAddFolder(path)));
  }
  async function moveFolder(folder: string) {
    const to = await app.api.pickRoot('Choose where this folder is now');
    if (to) await run('Reading your videos…', async () => { await app.api.videosMoveFolder(folder, to); note = 'The folder has its new location. Names and albums are kept.'; });
  }
  const scan = () => run('Looking for new videos…', async () => report(await app.api.videosScan()));
  const removeFolder = (folder: string) => run('Removing the folder…', async () => {
    await app.api.filmsRemoveFolder(folder);
    note = 'Folder removed from Marquee. Your files are unchanged.';
  });

  async function show(id: string) {
    openId = id; shown = PART; picking = false; naming = null; note = '';
    await tick();
    heading?.focus({ preventScroll: true });
    window.scrollTo(0, 0);
  }
  async function ask(kind: 'new' | 'album' | 'video', id: string, now: string) {
    naming = { kind, id }; name = now; picking = false;
    await tick();
    nameInput?.focus(); nameInput?.scrollIntoView({ block: 'nearest' });
  }
  async function saveName(event: SubmitEvent) {
    event.preventDefault();
    const what = naming;
    if (!what) return;
    await run('', async () => {
      if (what.kind === 'video') await app.api.videosRename(what.id, name);
      else {
        const id = await app.api.videosSaveAlbum(name, what.kind === 'album' ? what.id : undefined);
        if (what.kind === 'new') { await reload(); await show(id); picking = true; }
      }
      naming = null;
    });
  }
  const setAlbum = (album: VideoAlbum, ids: string[]) => run('', () => app.api.videosSetAlbum(album.id, ids));
  const deleteAlbum = (album: VideoAlbum) => run('', async () => { await app.api.videosDeleteAlbum(album.id); openId = ''; note = 'Album deleted. Its videos stay in their folders.'; });
  /** Every file on its own, so that one version can be chosen. */
  function rows(query: string) {
    return albums.filter(album => album.in_folder).flatMap(album => album.clips.flatMap(clip => clip.takes.flatMap(take => {
      const video = videos.get(take.id);
      if (!video || open?.videos.includes(take.id)) return [];
      return hasWords(`${clip.title} ${take.label} ${video.file} ${album.title}`, query.trim()) ? [{ id: take.id, name: clip.title, detail: `${take.label} · ${album.title}`, length: video.duration }] : [];
    })));
  }

  async function play(list: Clip[], clip: Clip, title: string, take?: Take) {
    const ready = list.filter(one => one.video.available);
    playlist = { title, clips: new Map(ready.map(one => [one.id, one])) };
    queue.start(ready.map(one => one.id), clip.id);
    await load(take);
    await tick();
    stage?.focus({ preventScroll: true });
    stage?.scrollIntoView({ block: 'nearest', behavior: app.motionReduced ? 'auto' : 'smooth' });
  }
  async function load(chosen?: Take, at?: number) {
    const clip = playlist?.clips.get(queue.current ?? '');
    if (!clip) return;
    const mine = ++ticket;
    error = '';
    const take = chosen ?? preferred(clip, version);
    const video = videos.get(take.id) ?? clip.video;
    try {
      const url = await app.api.filmUrl(video.id);
      if (mine !== ticket || disposed) return;
      playing = { clip, take, video, url, from: at ?? (video.duration >= RESUMES ? video.position : 0) };
    } catch (e) { if (mine === ticket) error = asError(e).message; }
  }
  function changed() { remember('shuffle', String(queue.shuffle)); remember('repeat', queue.repeat); }
  async function step(by: 1 | -1) { if (queue.step(by)) await load(); }
  /** The same moment in another version; later videos use it too when they have it. */
  async function choose(take: Take, at: number) {
    if (!playing || take.id === playing.take.id) return;
    version = take.id === playing.clip.takes[0].id ? '' : take.label;
    remember('version', version);
    await load(take, at);
  }
  async function close() {
    ticket++;
    if (document.fullscreenElement) await document.exitFullscreen().catch(() => {});
    playing = null; playlist = null; keys.release();
    await reload();
  }
  function save(id: string, position: number) {
    const video = videos.get(id);
    if (!video || video.duration < RESUMES) return;
    void app.api.filmsPosition(id, position).then(() => { if (!disposed) return reload(); }).catch(() => {});
  }
  const counted = (count: number) => `${count} ${count === 1 ? 'video' : 'videos'}`;
  const about = (clip: Clip) => clip.video.available
    ? clip.takes.length > 1 ? `${clip.takes.length} versions` : clip.takes[0].label : 'File missing';
</script>

<section class="media-library media-browse" aria-label="Your videos">
  {#if !open}
    <MediaHeader eyebrow="YOUR MEDIA LIBRARY" title="Videos" description="Your recordings, renders and clips, from your own folders. Files stay where they are.">
      {#if library?.folders.length}<button class="btn glass" data-nav disabled={!!busy} onclick={scan}><Icon name="refresh" size={16}/>Scan again</button>
        <button class="btn glass" data-nav disabled={!!busy} aria-expanded={naming?.kind === 'new'} onclick={() => ask('new', '', '')}><Icon name="plus" size={16}/>New album</button>{/if}
      <button class="btn primary" data-nav disabled={!!busy} onclick={addFolder}>Add folder</button>
    </MediaHeader>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if busy}<p role="status">{busy}</p>{:else if note}<p role="status">{note}</p>{/if}

  {#if playing}
    <div class="stage viewer glass-panel" role="region" aria-label="Video player" tabindex="-1" bind:this={stage}>
      <div class="head"><h3>{playing.clip.title}</h3><button class="btn glass small" data-nav onclick={close}>Close</button></div>
      {#key playing}
        <MediaVideo asset={{ id: playing.video.id, position: playing.from, spoiler: false }} url={playing.url} onposition={() => {}}
          onerror={() => { error = 'This video could not play.'; }}
          film={{ direct: playing.video.direct, duration: playing.video.duration, canEnhance: playing.video.can_enhance, save }}
          list={{ queue, frame: stage, versions: playing.clip.takes, choose, step, changed }}/>
      {/key}
    </div>
  {/if}

  {#if open}
    <button class="back" data-nav onclick={() => { const last = openId; openId = ''; shown = PART; picking = false; naming = null; void tick().then(() => document.querySelector<HTMLElement>(`[data-video-album="${CSS.escape(last)}"]`)?.focus()); }}><Icon name="back" size={16}/>All videos</button>
    <div class="head">
      <div tabindex="-1" bind:this={heading}><h2>{open.title}</h2><p class="facts">{counted(open.clips.length)}{open.in_folder ? ' · A folder on this computer' : ''}</p></div>
      <div class="actions">
        {#if cover(open)}<button class="btn primary" data-nav onclick={() => { const list = open.clips.filter(clip => clip.video.available); void play(list, queue.shuffle ? list[Math.floor(Math.random() * list.length)] : list[0], open.title); }}><Icon name="play" size={16}/>Play all</button>{/if}
        {#if !open.in_folder}
          <button class="btn glass" data-nav disabled={!!busy} aria-expanded={picking} onclick={() => { picking = !picking; naming = null; }}><Icon name="plus" size={16}/>Choose videos</button>
          <MusicMenu label={`Album options for ${open.title}`}><button data-nav onclick={() => ask('album', open.id, open.title)}>Rename album</button><button class="danger" data-nav disabled={!!busy} onclick={() => deleteAlbum(open)}>Delete album</button></MusicMenu>
        {/if}
      </div>
    </div>
  {/if}

  {#if naming}
    <form class="naming glass-panel" onsubmit={saveName}>
      <label>{naming.kind === 'video' ? 'Name of the video' : 'Name of the album'}<input data-nav bind:this={nameInput} bind:value={name} maxlength="300" required={naming.kind !== 'video'} placeholder={naming.kind === 'video' ? 'Empty: the name of its file' : ''}/></label>
      <button class="btn primary small" data-nav disabled={!!busy || (naming.kind !== 'video' && !name.trim())}>{naming.kind === 'new' ? 'Create album' : 'Save'}</button>
      <button type="button" class="btn glass small" data-nav onclick={() => naming = null}>Cancel</button>
    </form>
  {/if}

  {#if open}
    {@const outer = outside(albums, open)}
    {@const nested = inside(albums, open)}
    {#if outer || nested.length}<div class="inside">
      {#if outer}<button class="btn glass small" data-nav onclick={() => show(outer.id)}><Icon name="back" size={15}/>{outer.title}</button>{/if}
      {#if nested.length}<span class="facts">Folders inside:</span>{#each nested as folder (folder.id)}<button class="btn glass small" data-nav onclick={() => show(folder.id)}><Icon name="folder" size={15}/>{folder.title}<small>{folder.clips.length}</small></button>{/each}{/if}
    </div>{/if}
    {#if picking}<MediaPicker title={open.title} noun="video" empty="There are no other videos. Use Add folder to list a folder with your videos." busy={!!busy} find={rows} onadd={async ids => { await setAlbum(open, [...open.videos, ...ids]); picking = false; }} onclose={() => picking = false}/>{/if}
    {@render grid(open.clips, open.title, open)}
    {#if !open.clips.length && !picking}<p>No videos yet. Use Choose videos to pick from your folders.</p>{/if}
  {:else if library?.folders.length}
    <MediaSearch bind:value={query} placeholder="Search your videos and albums" label="Search your videos"/>
    <p class="media-browse-count" aria-live="polite">{searching ? `${counted(foundClips.length)} and ${found.length} ${found.length === 1 ? 'album' : 'albums'} found` : `${found.length} ${found.length === 1 ? 'album' : 'albums'} · ${counted(all.length)}`}</p>
    <div class="media-browse-grid wide">
      {#each found as album (album.id)}{@const first = cover(album)}
        <button class="media-browse-card" data-nav data-video-album={album.id} onclick={() => show(album.id)}>
          {@render picture(first, counted(album.clips.length))}
          <strong>{album.title}</strong><span class="media-browse-meta">{album.in_folder ? (above(album) ? `In ${above(album)}` : 'Folder') : 'Your album'}</span>
        </button>
      {/each}
    </div>
    {#if foundClips.length}<h3>Videos</h3>{@render grid(foundClips, 'Search')}{/if}
    <details class="folders"><summary data-nav>Folders ({library.folders.length})</summary><ul>
      {#each library.folders as folder}<li><span>{folder}</span><button class="btn glass small" data-nav disabled={!!busy} title="Use this when you moved or renamed the folder. Your albums and names are kept." onclick={() => moveFolder(folder)}>Change location</button><button class="btn glass small" data-nav disabled={!!busy} title="Forgets the videos from this folder, their names and their places in albums. Files are kept." onclick={() => removeFolder(folder)}>Remove</button></li>{/each}
    </ul></details>
  {:else if library && !busy}
    <div class="empty glass-panel"><h3>Watch your own videos here</h3><p>Add the folder where you keep them. Every folder inside becomes an album, and smaller copies or other versions of a video are kept together with it.</p><button class="btn primary small" data-nav onclick={addFolder}>Add folder</button></div>
  {/if}
</section>

{#snippet picture(clip: Clip | undefined, badge: string)}
  <span class="media-browse-art still" aria-hidden="true">{#if clip && stills.urls[clip.id]}<img src={stills.urls[clip.id]} alt="" loading="lazy" decoding="async" onerror={() => stills.fail(clip.id)}/>{:else}<Icon name="play" size={34}/>{/if}<span class="badge">{badge}</span></span>
{/snippet}

{#snippet grid(list: Clip[], title: string, album?: Shown)}
  <div class="media-browse-grid wide">
    {#each list.slice(0, shown) as clip, at (clip.id)}
      <div class="clip" class:current={playing?.clip.id === clip.id}>
        <button class="media-browse-card" data-nav disabled={!clip.video.available} aria-label={`Play ${clip.title}. ${about(clip)}`} onclick={() => play(list, clip, title)}>
          {@render picture(clip, musicTime(clip.video.duration))}
          <strong title={clip.video.file}>{clip.title}</strong><span class="media-browse-meta">{about(clip)}</span>
        </button>
        <div class="options"><MusicMenu label={`Options for ${clip.title}`}>
          {#if clip.takes.length > 1}{#each clip.takes as take (take.id)}<button data-nav onclick={() => play(list, clip, title, take)}><Icon name="play" size={15}/>{take.label}</button>{/each}{/if}
          <button data-nav disabled={!!busy} onclick={() => ask('video', clip.id, clip.title)}><Icon name="edit" size={15}/>Rename</button>
          {#if album && !album.in_folder}
            <button data-nav disabled={!!busy || at === 0} onclick={() => setAlbum(album, moved(album.videos, at, -1))}>Move earlier</button>
            <button data-nav disabled={!!busy || at === list.length - 1} onclick={() => setAlbum(album, moved(album.videos, at, 1))}>Move later</button>
            <button class="danger" data-nav disabled={!!busy} onclick={() => setAlbum(album, album.videos.filter(id => id !== clip.id))}>Remove from album</button>
          {/if}
        </MusicMenu></div>
      </div>
    {/each}
  </div>
  {#if list.length > shown}{#key shown}<button class="btn glass more" data-nav use:nearEnd={() => shown += PART} onclick={() => shown += PART}>Show more · {shown} of {list.length}</button>{/key}{/if}
{/snippet}

<style>
  h2 { margin: 0; font-size: var(--font-page-title); overflow-wrap: anywhere; }
  h3 { margin: 6px 0; overflow-wrap: anywhere; }
  p { color: var(--text-soft); margin: 8px 0; }
  .error { color: var(--danger); }
  .facts { font-size: var(--font-small); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; min-width: 0; }
  .head > div:focus, .stage:focus { outline: none; }
  .actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .actions .btn { height: var(--music-control-size); box-sizing: border-box; }
  .stage { display: grid; gap: 12px; padding: 16px; border-radius: 12px; scroll-margin-top: 24px; }
  .stage:fullscreen { display: flex; flex-direction: column; padding: 0; border: 0; border-radius: 0; background: #06080c; }
  .stage:fullscreen .head { display: none; }
  .wide { grid-template-columns: repeat(auto-fill, minmax(min(230px, 100%), 1fr)); }
  .still { aspect-ratio: 16 / 9; }
  .still img { object-fit: cover; }
  .badge { position: absolute; right: 7px; bottom: 7px; padding: 3px 7px; border-radius: 5px; background: #101621d9; color: #fff; font-size: var(--font-caption); font-variant-numeric: tabular-nums; }
  .clip { position: relative; display: grid; min-width: 0; border-radius: 12px; }
  .clip strong { padding-right: 34px; }
  .clip.current { background: var(--field-strong); }
  .clip .media-browse-card:disabled { opacity: .55; cursor: default; }
  .options { position: absolute; right: 4px; bottom: 6px; }
  .naming { display: flex; align-items: end; gap: 10px; flex-wrap: wrap; padding: 16px; border-radius: 12px; }
  .naming label { flex: 1 1 260px; display: grid; gap: 6px; font-size: var(--font-small); color: var(--text-soft); }
  .naming input { padding: 10px 12px; min-width: 0; border: 1px solid var(--line); border-radius: 8px; background: var(--field); color: var(--text); font: inherit; }
  .back { display: flex; align-items: center; gap: 6px; justify-self: start; border: 0; padding: 8px 0; background: transparent; color: var(--text-soft); font: inherit; cursor: pointer; }
  .inside { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  .inside .btn { gap: 8px; max-width: 100%; overflow-wrap: anywhere; } .inside small { color: var(--text-dim); }
  .folders { color: var(--text-soft); font-size: var(--font-small); }
  .folders summary { cursor: pointer; padding-block: 6px; }
  .folders ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .folders li { display: flex; align-items: center; gap: 12px; }
  .folders span { flex: 1; overflow-wrap: anywhere; min-width: 0; }
  .empty { display: grid; justify-items: center; gap: 10px; padding: 40px 24px; border-radius: 18px; text-align: center; }
  .empty p { max-width: 60ch; }
  .more { justify-self: center; }
  button:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
</style>
