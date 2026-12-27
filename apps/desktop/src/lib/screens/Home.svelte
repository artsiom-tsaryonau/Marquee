<script lang="ts">
  import { app } from '../state.svelte';
  import { platformLabel, gameSourceLabel } from '../labels';
  import { canPlay, gameStatus } from '../presentation';
  import { groupGames } from '../unified';
  import { cleanTitle, ago, hours } from '../format';
  import Row from '../components/Row.svelte';
  import Logo from '../components/Logo.svelte';
  import Icon from '../components/Icon.svelte';
  import PlatformIcon from '../components/PlatformIcon.svelte';
  import Artwork from '../components/Artwork.svelte';
  import InstallMenu from '../components/InstallMenu.svelte';
  import { homeAtmosphere } from '../art';
  import type { Art } from '../types';
  import { libraryView } from '../libraryView.svelte';
  import { onDestroy } from 'svelte';
  import { canonicalId } from '../unified';
  import { GameArtwork } from '../gameArtwork.svelte';
  import { genreTags } from '../gameMedia';


  const personal = $derived(app.games.filter((g) => g.source !== 'catalogue' && g.source !== 'computer'));
  const unique = (games: typeof app.games) => groupGames(games, app.variantPreferences).map((group) => group.game);
  const continuePlaying = $derived(unique(personal.filter((g) => g.lastPlayed).sort((a, b) => b.lastPlayed!.localeCompare(a.lastPlayed!))).slice(0, 10));
  const recentlyAdded = $derived(unique([...personal].sort((a, b) => b.addedAt.localeCompare(a.addedAt))).slice(0, 12));
  const favorites = $derived(unique(personal.filter((g) => g.favorite)));
  const wanted = $derived(unique(personal.filter((g) => g.wanted)));
  let weekSeconds = $state(0);
  $effect(() => {
    void app.api.playSummary?.().then((summary) => { weekSeconds = summary.week_seconds; }).catch(() => {});
  });
  const stats = $derived([
    { n: unique(personal).length, label: app.shared?.computers.length ? 'games on this computer' : 'games in your library' },
    { n: unique(personal.filter((g) => g.lastPlayed || g.playtimeMin)).length, label: 'played' },
    { n: favorites.length, label: 'favourites' },
  ].filter((x) => x.n > 0));
  const topPlatforms = $derived.by(() => {
    const m = new Map<string, number>();
    const identities = new Map<string, Set<string>>();
    for (const x of personal) if (x.platform !== 'unknown') {
      const ids = identities.get(x.platform) ?? new Set<string>();
      ids.add(x.canonicalId ?? x.id); identities.set(x.platform, ids);
    }
    for (const [platform, ids] of identities) m.set(platform, ids.size);
    return [...m.entries()].sort((a, b) => b[1] - a[1]).slice(0, 4) as [import('../types').Platform, number][];
  });
  function browse(p: import('../types').Platform) { Object.assign(libraryView('all'), { discovery:false, platform:p, query:'', sourceFilter:'', region:'', language:'', revision:'', playerMode:'', missingMetadata:'', installedOnly:false, noFiles:false, favOnly:false, place:'' }); app.go('library'); }

  const g = $derived(app.mode === 'big' && app.hero?.source !== 'catalogue' && app.hero?.source !== 'computer' ? app.hero : app.defaultHero());
  const artwork=new GameArtwork();
  $effect(()=>{if(g)void artwork.load(app.api,canonicalId(g));});
  onDestroy(()=>artwork.dispose());
  // Keep the previous image until the latest selection is decoded. Cancelling
  // the effect prevents a slow earlier request from replacing a newer preview.
  let preview = $state<{ art: Art; url?: string;wide:boolean }>({ art: homeAtmosphere,wide:false });
  let failedImages=$state<string[]>([]);
  $effect(() => {
    const art = g?.art ?? homeAtmosphere;
    const featured=[g?.heroUrl,...(g?.screenshots??[]).map(shot=>shot.url),...artwork.items.map(item=>item.url)].find(url=>url&&!failedImages.includes(url));
    const url = featured ?? (g?.coverUrl&&!failedImages.includes(g.coverUrl)?g.coverUrl:undefined);
    const wide=!!featured;
    let cancelled = false;
    if (url) {
      const image = new Image();
      image.src = url;
      image.decode().then(
        () => { if (!cancelled) preview = { art, url,wide }; },
        () => { if (!cancelled) failedImages=[...failedImages,url]; },
      );
    } else {
      preview = { art,wide:false };
    }
    return () => { cancelled = true; };
  });
  const empty = $derived(!g);
  const wide = $derived(preview.wide);
  const poster = $derived(!wide ? (preview.url ?? undefined) : undefined);
  const addFolder = () => app.addGames();
  const playReady = $derived(!!g && canPlay(g));
  const status = $derived(g ? gameStatus(g) : null);
</script>

<div class="home">
  <div class="hero-art" class:blurred={!wide} aria-hidden="true">
    <div class="hero-layer">
      {#if preview.url}
        <img class="hero-cover" src={preview.url} alt="" />
      {:else}
        <Artwork art={preview.art} />
      {/if}
    </div>
  </div>
  <header class="hero">
    {#if empty && app.libraryStatus==='loading'}
      <div class="info"><h1 class="title">Opening your library</h1><p class="tagline" role="status">Loading games and saved play options…</p></div>
    {:else if empty}
      <div class="info">
        <p class="eyebrow"><span class="pill">Your game library</span></p>
        <Logo game={{ title: 'Marquee', art: homeAtmosphere }} size="xl" />
        <p class="tagline">Bring your games together. Add a folder for your system, then set up any software or firmware it needs.</p>
        {#if app.libraryStatus === 'failed'}
          <p class="tagline">{app.loadError}</p>
        {/if}
        {#if app.installProgress}
          <p class="tagline">{app.installProgress}</p>
        {/if}
        <div class="actions game-actions">
          <button class="btn primary" data-nav onclick={() => app.addGames()}><Icon name="plus" /> Add games</button>
          <button class="btn glass" data-nav onclick={() => app.go('tools')}>Manage tools</button>
        </div>
      </div>
    {:else if g}
      <div class="info">
        <div class="eyebrow">
          <span class="kicker">{g.lastPlayed && g.id === app.defaultHero()?.id ? 'Pick up where you left off' : 'Selected'}</span>
          <span class="pill">{gameSourceLabel(g)}</span>
          {#if g.platform !== 'unknown'}<span class="platform-label"><PlatformIcon platform={g.platform} size={22} />{platformLabel[g.platform]}</span>{/if}
          {#if g.year}<span class="dot">•</span><span>{g.year}</span>{/if}
        </div>
        <h1 class="title" title={g.title}>{cleanTitle(g.title)}</h1>
        {#if g.genre}<div class="genres" aria-label="Genres">{#each genreTags(g.genre) as genre}<span>{genre}</span>{/each}</div>{/if}
        {#if g.description}<p class="tagline">{g.description}</p>{/if}
        {#if status}<p class="availability">{status.label}</p>{/if}
        <div class="meta">
          {#if g.playtimeMin}<span><Icon name="clock" size={16} /> {hours(g.playtimeMin)}</span>{/if}
          {#if g.lastPlayed}<span>Last played {ago(g.lastPlayed)}</span>{/if}
        </div>
        <div class="actions game-actions">
          {#if g.wanted}
            <button class="btn primary" data-nav onclick={() => app.addGames()}><Icon name="folder" /> Add game files</button>
          {:else if g.setupState === 'runner_missing'}
            {#if app.linuxOnly}<button class="btn primary" disabled>Play</button>{:else if g.platform === 'ps2'}<InstallMenu tone="primary" />{:else}<button class="btn primary" data-nav onclick={() => app.go('tools')}>Set up {g.platform === 'ps1' ? 'DuckStation' : g.platform === 'genesis' ? 'BlastEm' : g.platform === 'ds' ? 'melonDS' : g.platform === 'neogeo' ? 'FinalBurn Neo' : 'emulator'}</button>{/if}
          {:else}
            <button
              class="btn primary"
              class:game-play={playReady}
              data-nav
              aria-label={playReady ? 'Play' : undefined}
              onclick={() => {
                if (g.rootOffline || g.mediaMissing || g.source === 'port' && !playReady) app.open(g);
                else if (g.setupState === 'missing') void app.importBios();
                else if (playReady) app.play(g);
                else app.open(g);
              }}
            >
              <Icon name={playReady ? 'play' : 'folder'} size={22} />
              {playReady ? 'Play' : g.rootOffline || g.mediaMissing ? 'Check game files' : g.setupState === 'missing' ? 'Add firmware' : 'View setup'}
            </button>
          {/if}
          <button class="btn glass" data-nav onclick={() => app.open(g)}>Details</button>
          <button class="btn glass icon" data-nav aria-label="Favourite" aria-pressed={g.favorite} disabled={g.source === 'port' || !!g.lutris} onclick={() => app.toggleFavorite(g)}>
            <Icon name="star" filled={g.favorite} />
          </button>
        </div>
      </div>
      {#if poster}<img class="poster" src={poster} alt="" />{/if}
    {/if}
  </header>

  {#if !empty}
    <nav class="strip" aria-label="Library overview">
      <div class="stats">
        {#each stats as s (s.label)}<span><b>{s.n.toLocaleString()}</b> {s.label}</span>{/each}
        {#if weekSeconds >= 60}<span><b>{hours(weekSeconds / 60)}</b> this week</span>{/if}
      </div>
      <div class="plats" data-nav-row>
        {#each topPlatforms as [p, n] (p)}<button class="chip" data-nav onclick={() => browse(p)}><PlatformIcon platform={p} size={22} />{platformLabel[p]} <span>{n}</span></button>{/each}
        <button class="chip all" data-nav onclick={() => app.go('library')}>View library →</button>
      </div>
    </nav>
  {/if}

  <Row title="Continue playing" games={continuePlaying} shape="wide" placeholders={empty && app.libraryStatus==='empty' ? 4 : 0} onPlaceholder={addFolder} />
  <Row title="Favourites" games={favorites} placeholders={empty && app.libraryStatus==='empty' ? 6 : 0} />
  <Row title="Wishlist and games without files" games={wanted} />
  <Row title="Recently added to your library" games={recentlyAdded} placeholders={empty && app.libraryStatus==='empty' ? 8 : 0} onPlaceholder={addFolder} />
</div>

<style>
  .home {
    position: relative;
    --feature-height:clamp(380px,42vw,540px);
  }
  .hero-art {
    position: absolute;
    inset: 0 0 auto 0;
    height: var(--feature-height);
    overflow: hidden;
    z-index: 0;
    -webkit-mask-image:linear-gradient(180deg,#000 70%,transparent);
    mask-image:linear-gradient(180deg,#000 70%,transparent);
  }
  .hero-art::after{content:'';position:absolute;inset:0;background:linear-gradient(90deg,var(--bg) 0%,var(--bg) 45%,color-mix(in srgb,var(--bg) 98%,transparent) 55%,transparent 82%);}
  .hero-layer {
    position: absolute;
    inset: 0;
  }
  /* A cover or generated art is not a wide picture: show it as a dim, soft backdrop and
     keep the sharp version for the poster. */
  .hero-art.blurred .hero-layer { filter: blur(36px) saturate(0.7) brightness(0.3); transform: scale(1.25); }
  .hero-art.blurred { -webkit-mask-image: linear-gradient(180deg, #000 20%, transparent 95%); mask-image: linear-gradient(180deg, #000 20%, transparent 95%); }
  /* Light-theme text needs a light surface even when the cover is very dark. */
  :global(:root[data-theme='light']) .hero-art.blurred { opacity: .35; }
  :global(:root[data-theme='light']) .hero-art.blurred .hero-layer { filter: blur(36px) saturate(.6); }
  .hero-cover {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .hero {
    position: relative;
    z-index: 1;
    min-height: var(--feature-height);
    box-sizing:border-box;
    gap: 32px;
    display: flex;
    align-items: flex-end;
    padding: 64px var(--gutter) 36px;
  }
  .info {
    width: min(580px, 52%);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .title {
    margin: 0;
    font-size: clamp(30px, 4.2vw, 56px);
    line-height: 1.05;
    letter-spacing: -0.02em;
    font-weight: 800;
    color: var(--text);
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    text-wrap: balance;
  }
  .kicker { color: var(--text); letter-spacing: 0.06em; text-transform: uppercase; font-size: 11px; }
  .poster {
    flex: none;
    margin-left: auto;
    align-self: flex-end;
    width: clamp(180px, 25vw, 300px);
    aspect-ratio: 2 / 3;
    object-fit: contain;
    border-radius: var(--radius);
    box-shadow: 0 24px 50px -16px rgb(0 0 0 / 0.9), 0 0 0 1px rgb(255 255 255 / 0.08);
  }
  @media (max-width: 760px) { .poster { display: none; }.info{width:100%;}.hero-art::after{background:linear-gradient(0deg,var(--bg) 5%,var(--bg) 62%,transparent);}.hero{padding-top:150px;} }
  .genres{display:flex;flex-wrap:wrap;gap:6px;}.genres span{padding:4px 8px;border-radius:5px;background:var(--surface-strong);font-size:var(--font-caption);color:var(--text-soft);}
  .strip {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px 24px;
    padding: 8px var(--gutter) 14px;
  }
  .stats { display: flex; flex-wrap: wrap; gap: 6px 22px; font-size: 13px; color: var(--text-dim); }
  .stats b { color: var(--text); font-weight: 700; font-variant-numeric: tabular-nums; }
  .plats { display: flex; flex-wrap: wrap; gap: 8px; }
  .plats .chip span { opacity: 0.6; margin-left: 4px; font-variant-numeric: tabular-nums; }
  .plats .chip.all { color: var(--text-soft); }
  .eyebrow {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-dim);
    font-weight: 600;
    height: 22px;
    flex-shrink: 0;
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
  }
  .dot {
    opacity: 0.5;
  }
  .tagline {
    margin: 0;
    font-size: var(--tagline);
    color: var(--text-soft);
    max-width: 52ch;
    max-height: 2.8em;
    line-height: 1.4;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .availability { margin:0; font-size:14px; color:var(--warn); }
  .meta {
    min-height: 20px;
    display: flex;
    gap: 18px;
    font-size: 13px;
    color: var(--text-dim);
  }
  .meta span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    min-height: 68px;
    gap: 10px;
    margin-top: 6px;
  }
</style>
