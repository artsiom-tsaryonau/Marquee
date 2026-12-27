<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { flip } from 'svelte/animate';
  import { scale } from 'svelte/transition';
  import { app } from '../state.svelte';
  import { platformLabel, sourceLabel } from '../labels';
  import PlatformIcon from '../components/PlatformIcon.svelte';
  import { fuzzy } from '../format';
  import { libraryView, PAGE } from '../libraryView.svelte';
  import { canonicalId, groupGames, launchMethod, matchesVariant, methodLabel } from '../unified';
  import type { Platform } from '../types';
  import Cover from '../components/Cover.svelte';
  import Row from '../components/Row.svelte';
  import { platformShelves } from '../coverLayout';
  import { platformShortcuts } from '../platformBrowse';
  import { metadataFields, metadataMissing } from '../metadataCoverage';
  import { gameDetailContext } from '../browseContext';
  import GhostCover from '../components/GhostCover.svelte';
  import Icon from '../components/Icon.svelte';
  import InstallMenu from '../components/InstallMenu.svelte';
  import CatalogueImport from '../components/CatalogueImport.svelte';
  import NativeDiscovery from '../components/NativeDiscovery.svelte';
  import { computerLabel, placesOf } from '../computers';
  import { metadataMatches, playerModeLabel, regionValues, versions, providerScore } from '../metadata';

  let { collection = null }: { collection?: 'ps2' | null } = $props();
  // Search, filters, sort and scroll position survive opening a game and coming back.
  // svelte-ignore state_referenced_locally
  const view = libraryView(collection ?? 'all');
  const inScope = $derived(app.games.filter((g) => (!collection || g.platform === collection) && (view.discovery ? g.source === 'catalogue' : g.source !== 'catalogue')));
  const regions = $derived([...new Set(inScope.flatMap((g) => regionValues(g.region)))].sort());
  const languages = $derived([...new Set(inScope.flatMap((g) => g.languages ?? []))].sort());
  const revisions = $derived([...new Set(inScope.flatMap(versions))].sort());
  const playerModes = $derived((['single', 'multi', 'coop'] as const).filter((mode) => inScope.some((g) => {
    const n = g.players ?? g.metadata?.players;
    if (n === undefined || n === null) return false;
    return mode === 'single' ? n <= 1 : n >= 2;
  })));
  const counts = $derived.by(() => { const m = new Map<Platform, number>(); const ids = new Map<Platform, Set<string>>(); for (const g of inScope) { const set = ids.get(g.platform) ?? new Set<string>(); set.add(canonicalId(g)); ids.set(g.platform, set); } for (const [platform, set] of ids) m.set(platform, set.size); return m; });
  // Biggest first, "Other" (store games, unrecognised files) last: it is the catch-all, not a platform.
  const platforms = $derived([...counts.keys()].sort((a, b) => (a === 'unknown' ? 1 : b === 'unknown' ? -1 : (counts.get(b) ?? 0) - (counts.get(a) ?? 0) || platformLabel[a].localeCompare(platformLabel[b]))));
  const chipLabel = (p: Platform) => (p === 'unknown' ? 'Other' : platformLabel[p]);
  const shortcuts = $derived(platformShortcuts(platforms, view.platform));
  // Only offer sorts that can do something with this library.
  const canSort = $derived({
    critic: inScope.some((g) => g.ratings.critic !== null),
    short: inScope.some((g) => g.timeToBeat),
    source: inScope.some((g) => providerScore(g.metadata) !== null),
    recent: inScope.some((g) => g.lastPlayed),
    playtime: inScope.some((g) => g.playtimeMin > 0),
  });
  let search = $state<HTMLInputElement>();
  let addMenu: HTMLDetailsElement;

  const allSources = $derived([...new Set(inScope.map((g) => g.source))]);
  const noFilesCount = $derived(inScope.filter((g) => g.wanted || g.mediaMissing).length);
  const secondaryActive = $derived([view.sourceFilter, view.region, view.language, view.revision, view.playerMode, view.missingMetadata].filter(Boolean).length);
  const missingLabel = $derived(metadataFields.find(([id])=>id===view.missingMetadata)?.[1]);
  function reviewMetadata(game: typeof app.games[number]) { const details=gameDetailContext(canonicalId(game));details.tab='metadata';details.metadataProvider=view.missingMetadata==='cover'?'artwork':'details';app.open(game); }

  const computers = $derived(app.shared?.computers.filter((c) => !c.ended) ?? []);
  const machines = $derived(computers.filter((c) => !computers.some((other) => other.id === c.same_as)));
  // A computer that was removed no longer filters.
  const place = $derived(view.place === 'here' && machines.length || machines.some((c) => c.id === view.place) ? view.place : '');

  const shown = $derived.by(() => {
    let list = inScope.filter(
      (g) =>
        (!collection || g.platform === collection) &&
        matchesVariant(g, view.platform, '') &&
        metadataMatches(g, view.region, view.language, view.revision, view.playerMode) &&
        (!view.missingMetadata || g.source !== 'computer' && metadataMissing(g, view.missingMetadata)) &&
        (!view.sourceFilter || g.source === view.sourceFilter) &&
        (!view.installedOnly || g.installed) &&
        (!view.noFiles || !!g.wanted || !!g.mediaMissing) &&
        (!view.favOnly || g.favorite) &&
        (!place || placesOf(g, app.sharedGame(g), computers).has(place)),
    );
    const query = view.query;
    if (query.trim()) {
      return list
        .map((g) => ({ g, s: Math.max(fuzzy(query, g.title), fuzzy(query, `${g.genre} ${g.editionLabel ?? ""} ${platformLabel[g.platform]} ${methodLabel[launchMethod(g)]} ${g.region ?? ''} ${g.languages?.join(' ') ?? ''} ${versions(g).join(' ')} ${g.serial ?? ''}`) - 5) }))
        .filter((x) => x.s >= 0)
        .sort((a, b) => b.s - a.s)
        .map((x) => x.g);
    }
    const by = {
      title: (a: typeof list[0], b: typeof list[0]) => a.title.localeCompare(b.title),
      recent: (a: typeof list[0], b: typeof list[0]) => (b.lastPlayed ?? '').localeCompare(a.lastPlayed ?? ''),
      playtime: (a: typeof list[0], b: typeof list[0]) => b.playtimeMin - a.playtimeMin,
      added: (a: typeof list[0], b: typeof list[0]) => b.addedAt.localeCompare(a.addedAt),
      critic: (a: typeof list[0], b: typeof list[0]) => (b.ratings.critic ?? -1) - (a.ratings.critic ?? -1),
      short: (a: typeof list[0], b: typeof list[0]) => (a.timeToBeat?.[0] ?? 999) - (b.timeToBeat?.[0] ?? 999),
      source: (a: typeof list[0], b: typeof list[0]) => (providerScore(b.metadata) ?? -1) - (providerScore(a.metadata) ?? -1),
    }[view.sort];
    return [...list].sort(by);
  });

  // Typing anywhere jumps into search, like a console launcher.
  function onKey(e: KeyboardEvent) {
    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey && document.activeElement !== search) {
      if (!e.key.trim() || (e.target instanceof HTMLElement && e.target.closest('input, textarea, select, [contenteditable=true]'))) return;
      search?.focus();
    }
  }
  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && view.query) { view.query = ''; e.stopPropagation(); }
  }

  // A changed search or filter starts again at the top; a restored one must not.
  $effect(() => {
    const signature = JSON.stringify([view.discovery, view.query, view.platform, view.sourceFilter, view.region, view.language, view.revision, view.playerMode, view.missingMetadata, view.installedOnly, view.noFiles, view.favOnly, view.place, view.sort, collection]);
    untrack(() => { if (view.signature !== signature) { view.signature = signature; view.visibleCount = PAGE; } });
  });
  const grouped = $derived(groupGames(shown, app.variantPreferences));
  const shelves = $derived(platformShelves(grouped.map(g => g.game)));
  const showShelves = $derived(app.libraryLayout === 'platform' && !view.platform && !view.query.trim() && !view.discovery && !view.missingMetadata && grouped.length > 0);

  const filtering = $derived(!!view.query || !!view.platform || !!view.sourceFilter || !!view.region || !!view.language || !!view.revision || !!view.playerMode || !!view.missingMetadata || view.installedOnly || view.noFiles || view.favOnly || !!place);
  function changeScope(discovery: boolean) { clearFilters(); view.discovery = discovery; }
  function clearFilters() { Object.assign(view, { query: '', platform: '', sourceFilter: '', region: '', language: '', revision: '', playerMode: '', missingMetadata:'', installedOnly: false, noFiles: false, favOnly: false, place: '' }); }
  const dur = $derived(app.motionReduced || app.visualEffects === 'balanced' ? 0 : 260);

  // Cards load as the end of the list comes near; the button stays as a fallback.
  function nearEnd(node: HTMLElement) {
    if (typeof IntersectionObserver === 'undefined') return;
    const io = new IntersectionObserver((entries) => { if (entries.some((e) => e.isIntersecting)) view.visibleCount += PAGE; }, { rootMargin: '900px' });
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }

  let frame = 0;
  function onScroll() {
    if (frame) return;
    frame = requestAnimationFrame(() => { frame = 0; view.scrollY = window.scrollY; });
  }
  onMount(() => {
    if (view.scrollY > 0) requestAnimationFrame(() => window.scrollTo(0, view.scrollY));
    const close = (e: MouseEvent) => { if (addMenu?.open && !addMenu.contains(e.target as Node)) addMenu.open = false; };
    window.addEventListener('click', close);
    return () => window.removeEventListener('click', close);
  });

  let adding = $state(false);
  let draft = $state({ title: '', system: 'ps2', status: 'wishlist' as 'wishlist' | 'owned' });
  let savingGame = $state(false);
  const systemOptions = $derived(app.systems.map(s => ({ id:s.id, label:s.display_name })));
  async function saveGame() {
    if (!draft.title.trim() || savingGame) return;
    savingGame = true;
    const id = await app.addWantedGame(draft.system, draft.title, draft.status);
    savingGame = false;
    if (id) { draft.title = ''; adding = false; view.noFiles = true; }
  }
  const addTargets = $derived(app.systems.filter(s => s.supported_extensions.length).map(s => ({ id:s.id, label:s.display_name })));
  function addFolder(system: string) { addMenu.open = false; void app.addSystemFolder(system); }
  function startAddGame() { addMenu.open = false; adding = true; }
</script>

<svelte:window onkeydown={onKey} onscroll={onScroll} />

<div class="library">
  <header class="library-heading">
    <div><span class="eyebrow">{view.discovery ? 'Catalogue discovery' : 'Your collection'}</span><h1>{collection === 'ps2' ? 'PlayStation 2' : 'Library'}</h1><p>{view.discovery ? 'Find native projects to install, or explore imported game references.' : 'Your games and saved play options, together.'}</p></div>
    <div class="heading-actions">
      <button class="btn glass small" data-nav onclick={() => app.go('tools')}><Icon name="controller" size={16} /> Tools & launchers</button>
      <details class="add-menu" bind:this={addMenu} bind:open={view.addMenuOpen}>
        <summary class="btn primary small" data-nav><Icon name="plus" size={16} /> Add games</summary>
        <div class="add-list glass-panel" role="menu" aria-label="Add games">
          <button class="add-item" role="menuitem" data-nav onclick={() => { addMenu.open = false; app.adds.open = true; }}>Add files or folders…</button>
          <hr />
          <span class="add-hint">Or keep a folder where it is: pick its system, then the folder.</span>
          {#each addTargets as t (t.id)}<button class="add-item" role="menuitem" data-nav onclick={() => addFolder(t.id)}>{t.label}</button>{/each}
          <button class="add-item" role="menuitem" data-nav onclick={() => { addMenu.open = false; app.intakeOpen = true; }}>Downloads and archives{app.downloadCount ? ` · ${app.downloadCount} to review` : ''}</button>
          <button class="add-item" role="menuitem" data-nav onclick={() => app.go('tools')}>Set up a native port…</button>
          <button class="add-item" role="menuitem" data-nav onclick={() => { addMenu.open = false; changeScope(!view.discovery); }}>{view.discovery ? 'Your library' : 'Discover games'}</button>
          <hr />
          <span class="add-hint">Don't have the files yet?</span>
          <button class="add-item" role="menuitem" data-nav onclick={startAddGame}>Add a game without files…</button>
        </div>
      </details>
    </div>
  </header>
  <div class="scope" data-nav-row aria-label="Library scope">
    <button class="chip" class:on={!view.discovery} data-nav aria-pressed={!view.discovery} onclick={() => changeScope(false)}>Your library</button>
    <button class="chip" class:on={view.discovery} data-nav aria-pressed={view.discovery} onclick={() => changeScope(true)}>Discover games</button>
  </div>
  <div class="archive-entry"><button class="btn glass small" data-nav onclick={() => (app.adds.open = true)}><Icon name="plus" size={16} />{app.adds.adding ? app.adds.progress : 'Add files or folders'}</button><button class="btn glass small" data-nav onclick={() => (app.intakeOpen = true)}><Icon name="download" size={16} />{app.downloadCount ? `${app.downloadCount} downloads to review` : 'Downloads'}</button><span>{app.api.kind === 'desktop' ? 'Choose or drop any download; Marquee says what it is first.' : 'Adding uses paths on the Marquee computer.'}</span></div>
  {#if adding}
    <form class="add-game glass-panel" onsubmit={(e) => { e.preventDefault(); void saveGame(); }}>
      <strong>Add a game without files</strong>
      <p>It appears in your library with an Add game files action. Its cover and details are looked up by name, and the files attach by themselves when you scan or import a matching game.</p>
      <div class="add-fields">
        <label>Title<input data-nav bind:value={draft.title} placeholder="e.g. Super Metroid" maxlength="200" required /></label>
        <label>System<select class="ui-select" data-nav bind:value={draft.system}>{#each systemOptions as o (o.id)}<option value={o.id}>{o.label}</option>{/each}</select></label>
        <label>Status<select class="ui-select" data-nav bind:value={draft.status}><option value="wishlist">Wishlist</option><option value="owned">I own it (files elsewhere)</option></select></label>
      </div>
      <div class="add-actions"><button class="btn primary small" data-nav type="submit" disabled={savingGame || !draft.title.trim()}>Add game</button><button class="btn glass small" data-nav type="button" onclick={() => (adding = false)}>Cancel</button></div>
    </form>
  {/if}
  {#if view.discovery}
    <div class="scope" aria-label="Discovery catalogue">
      <button class="chip" class:on={view.discoveryKind === 'native'} data-nav aria-pressed={view.discoveryKind === 'native'} onclick={() => view.discoveryKind = 'native'}>Native games & ports</button>
      <button class="chip" class:on={view.discoveryKind === 'reference'} data-nav aria-pressed={view.discoveryKind === 'reference'} onclick={() => view.discoveryKind = 'reference'}>Game references</button>
    </div>
  {/if}
  {#if view.discovery && view.discoveryKind === 'native'}
    <NativeDiscovery />
  {:else}
  <div class="categories" data-nav-row aria-label="Game platforms">
    <button class="chip" class:on={!view.platform} data-nav aria-pressed={!view.platform} onclick={() => view.platform = ''}>All platforms <span>{groupGames(inScope).length}</span></button>
    {#each shortcuts as p}<button class="chip" class:on={view.platform === p} data-nav aria-pressed={view.platform === p} onclick={() => view.platform = p}><PlatformIcon platform={p} size={22} /><b>{chipLabel(p)}</b> <span>{counts.get(p) ?? 0}</span></button>{/each}
    {#if platforms.length > 5 || (view.platform && !platforms.includes(view.platform))}
      <label class="platform-picker">Browse platforms<select class="ui-select" data-nav bind:value={view.platform}><option value="">All platforms · {platforms.length}</option>{#each platforms as p}<option value={p}>{chipLabel(p)} · {counts.get(p)}</option>{/each}{#if view.platform && !platforms.includes(view.platform)}<option value={view.platform}>{chipLabel(view.platform)} · 0</option>{/if}</select></label>
    {/if}
  </div>
  <div class="bar glass-panel" class:expanded={view.filtersOpen}>
    <label class="search">
      <Icon name="search" size={18} />
      <input bind:this={search} bind:value={view.query} onkeydown={onSearchKey} data-nav aria-label="Search games" placeholder={view.discovery ? 'Search catalogue…' : 'Search your library…'} spellcheck="false" />
      {#if view.query}<button class="clear" onclick={() => (view.query = '')} aria-label="Clear search"><Icon name="x" size={16} /></button>{/if}
    </label>
    <div class="chips" data-nav-row>
      <button class="chip" class:on={view.sourceFilter === 'port'} data-nav aria-pressed={view.sourceFilter === 'port'} onclick={() => { view.discovery = false; view.sourceFilter = view.sourceFilter === 'port' ? '' : 'port'; }}><Icon name="puzzle" size={14} />Native ports</button>
      <button class="chip" class:on={view.installedOnly} data-nav aria-pressed={view.installedOnly} onclick={() => (view.installedOnly = !view.installedOnly)}>Installed</button>
      <button class="chip" class:on={view.noFiles} data-nav aria-pressed={view.noFiles} onclick={() => (view.noFiles = !view.noFiles)} title="Wishlist and games whose files are not here">Without files{#if noFilesCount} <span>{noFilesCount}</span>{/if}</button>
      <button class="chip" class:on={view.favOnly} data-nav aria-pressed={view.favOnly} onclick={() => (view.favOnly = !view.favOnly)}><Icon name="star" size={14} filled={view.favOnly} /> Favourites</button>
      {#if machines.length && !view.discovery}<select class="ui-select" value={place} onchange={(e) => (view.place = e.currentTarget.value)} data-nav aria-label="Computer"><option value="">On: all computers</option><option value="here">On: this computer</option>{#each machines as computer}<option value={computer.id}>On: {computers.some((c) => c.same_as === computer.id) ? computer.name : computerLabel(computer.id, computers)}</option>{/each}</select>{/if}
      <button class="chip filter-toggle" class:on={secondaryActive > 0} data-nav aria-expanded={view.filtersOpen} aria-controls="more-filters" onclick={() => (view.filtersOpen = !view.filtersOpen)}>Filters{#if secondaryActive}<span class="badge">{secondaryActive}</span>{/if}</button>
      <select class="ui-select" bind:value={app.libraryLayout} data-nav aria-label="Library layout"><option value="platform">Layout: Platform shelves</option><option value="grid">Layout: Grid</option></select>
      <select class="ui-select" bind:value={view.sort} data-nav aria-label="Sort by">
        <option value="title">Sort: A → Z</option>
        <option value="added">Sort: Recently added</option>
        {#if canSort.recent}<option value="recent">Sort: Recently played</option>{/if}
        {#if canSort.playtime}<option value="playtime">Sort: Most played</option>{/if}
        {#if canSort.critic}<option value="critic">Sort: Critic score</option>{/if}
        {#if canSort.short}<option value="short">Sort: Shortest to beat</option>{/if}
        {#if canSort.source}<option value="source">Sort: Source rating · Vimm</option>{/if}
      </select>
    </div>
    {#if view.filtersOpen}
    <div class="filters" id="more-filters" data-nav-row>
      {#if !view.discovery}<label class="missing-metadata">Missing details<select class="ui-select" data-nav bind:value={view.missingMetadata}><option value="">Any coverage</option>{#each metadataFields as [id,label]}<option value={id}>{label}</option>{/each}</select></label>{/if}
      <select class="ui-select" bind:value={view.sourceFilter} data-nav aria-label="Source or launcher">
        <option value="">All sources</option>
        {#each allSources as s (s)}<option value={s}>{s === 'rom' ? 'Local games' : sourceLabel[s]}</option>{/each}
      </select>
      {#if regions.length}<select class="ui-select" bind:value={view.region} data-nav aria-label="Region"><option value="">All regions</option>{#each regions as value}<option value={value}>{value}</option>{/each}</select>{/if}
      {#if languages.length}<select class="ui-select" bind:value={view.language} data-nav aria-label="Language"><option value="">All languages</option>{#each languages as value}<option value={value}>{value}</option>{/each}</select>{/if}
      {#if revisions.length}<select class="ui-select" bind:value={view.revision} data-nav aria-label="ROM revision"><option value="">All ROM revisions</option>{#each revisions as value}<option value={value}>{value}</option>{/each}</select>{/if}
      {#if playerModes.length}<select class="ui-select" bind:value={view.playerMode} data-nav aria-label="Player mode"><option value="">Any player mode</option>{#each playerModes as mode}<option value={mode}>{playerModeLabel[mode]}</option>{/each}</select>{/if}
    </div>
    {/if}
  </div>

  {#if missingLabel}<p class="metadata-review-note" role="status">Missing: {missingLabel}. Review each game to choose a provider match and the fields to add.</p>{/if}
  <div class="results"><p class="count" aria-live="polite">{#if app.libraryStatus==='loading'}Loading games…{:else}{grouped.length} {grouped.length === 1 ? 'game' : 'games'}{shown.length !== grouped.length ? ` · ${shown.length} play options` : ''}{/if}</p>{#if filtering}<button class="reset" data-nav onclick={clearFilters}>Clear filters</button>{/if}</div>

  {#if !shown.length && (app.libraryStatus === 'loading' || app.libraryStatus === 'failed' || view.query || inScope.length)}
    <div class="empty-banner">
      {#if app.libraryStatus === 'loading'}
        <p>Loading library…</p>
      {:else if app.libraryStatus === 'failed'}
        <p>{app.loadError ?? 'Could not open the library.'}</p>
      {:else}
        <p>{view.query ? `No games match “${view.query}” and these filters.` : missingLabel ? `No matching games with missing ${missingLabel.toLowerCase()}.` : 'No games match these filters.'}</p><button class="btn glass small" data-nav onclick={clearFilters}>Clear filters</button>
      {/if}
    </div>
  {:else if !shown.length && !view.query && inScope.length === 0}
    <div class="empty-banner actions">
      <p>{view.discovery ? 'No catalogue entries imported yet. Import a saved catalogue below.' : 'Add a folder of game files to build your library.' + (app.linuxOnly ? '' : ' Supported emulators can be installed in Tools.')}</p>
      {#if !view.discovery}<button class="btn primary" data-nav onclick={() => { addMenu.open = true; addMenu.querySelector('summary')?.focus(); }}>Add a game folder</button>
      {#if !app.linuxOnly}<InstallMenu />{/if}{/if}
      {#if app.lastScan?.skipped_unsupported}
        <p>Skipped {app.lastScan.skipped_unsupported} companion or unsupported files. PS1 accepts ISO, CHD and CUE sets; PS2 accepts ISO.</p>
      {/if}
    </div>
  {/if}

  {#if app.lutrisError}<div class="empty-banner"><p>Lutris refresh failed. Previously imported entries may be out of date.</p><button class="btn glass small" data-nav onclick={() => app.go('tools')}>Check connection</button></div>{/if}
  {#if showShelves}
    <div class="platform-shelves">{#each shelves as [platform, games] (platform)}<Row title={platformLabel[platform]} {platform} {games} initialCount={12} onViewAll={() => view.platform = platform} />{/each}</div>
  {:else}
  <div class="grid">
    {#each grouped.slice(0, view.visibleCount) as group (group.game.id)}
      {@const platformTags = [...new Set(group.entries.map((e) => e.platform))]}
      <div class="grid-cell" animate:flip={{ duration: dur }} in:scale={{ start: 0.92, duration: dur }}>
        <Cover game={group.game} showTitle platformContext={!!view.platform} />
        {#if view.missingMetadata}<button class="btn glass small review-metadata" data-nav aria-label={`Review metadata for ${group.game.title}`} onclick={()=>reviewMetadata(group.game)}>Review metadata</button>{/if}
        {#if platformTags.length > 1}
          <div class="platform-tags" aria-label="Platforms">
            {#each platformTags as p}<span class="tag"><PlatformIcon platform={p} size={18} />{platformLabel[p]}</span>{/each}
          </div>
        {/if}
        {#if group.entries.length > 1}<span class="variants">{group.entries.length} play options</span>{/if}
      </div>
    {:else}
      {#if !view.query && inScope.length === 0 && !view.discovery && app.libraryStatus !== 'loading' && app.libraryStatus !== 'failed'}
        {#each Array(12) as _, i (i)}
          <GhostCover onclick={() => app.addGames()} />
        {/each}
      {/if}
    {/each}
  </div>
  {#if grouped.length > view.visibleCount}
    {#key view.visibleCount}<div class="load-more" use:nearEnd><button class="btn glass" data-nav onclick={() => (view.visibleCount += PAGE)}>Show more · {view.visibleCount} of {grouped.length}</button></div>{/key}
  {/if}
  {/if}
  {#if view.discovery}<CatalogueImport />{/if}
  {/if}
</div>

<style>
  .missing-metadata { display:grid;gap:6px;color:var(--text-soft);font-size:var(--font-caption); }
  .metadata-review-note { font-size:var(--font-small);color:var(--text-soft);line-height:1.6; }
  .review-metadata { align-self:start;justify-content:center; }
  :global(:root[data-mode='big']) .library { padding-top:12px; }
  :global(:root[data-mode='big']) .library-heading { margin:0 0 12px; }
  :global(:root[data-mode='big']) .library-heading p,
  :global(:root[data-mode='big']) .eyebrow,
  :global(:root[data-mode='big']) .heading-actions > button,
  :global(:root[data-mode='big']) .scope[aria-label='Library scope'],
  :global(:root[data-mode='big']) .archive-entry,
  :global(:root[data-mode='big']) .results,
  :global(:root[data-mode='big']) .archive-entry > span { display:none; }
  :global(:root[data-mode='big']) .archive-entry { margin-bottom:12px; }
  :global(:root[data-mode='big']) .categories { flex-wrap:nowrap; overflow-x:auto; padding-bottom:4px; margin-bottom:10px; }
  :global(:root[data-mode='big']) .categories > button { flex-shrink:0; }
  :global(:root[data-mode='big']) .bar { padding:8px; gap:8px; }
  :global(:root[data-mode='big']) .bar .chips { flex-wrap:nowrap; overflow-x:auto; max-width:100%; padding-bottom:4px; }
  :global(:root[data-mode='big']) .bar .chips > * { flex-shrink:0; }
  :global(:root[data-mode='big']) .bar:not(.expanded) .chips { display:contents; }
  :global(:root[data-mode='big']) .bar:not(.expanded) .chips > :not(.filter-toggle) { display:none; }
  :global(:root[data-mode='big']) .bar { margin-bottom:12px; }
  @media(max-height:800px) { :global(:root[data-mode='big']) .library { --cover-w:180px; } }
  .platform-shelves { margin-inline: calc(-1 * var(--gutter)); }
  .archive-entry { display:flex; flex-wrap:wrap; align-items:center; gap:12px; margin-bottom:20px; }
  .archive-entry span { font-size:13px; color:var(--text-dim); }
  .scope { display:flex; gap:8px; margin-bottom:20px; }
  .categories { display:flex; gap:8px; flex-wrap:wrap; margin-bottom:18px; }
  .categories .chip { display:inline-flex; align-items:center; gap:6px; }
  .categories b { font-weight:inherit; }
  .platform-picker { display:flex;align-items:center;gap:8px;font-size:12px;color:var(--text-dim); }
  .platform-picker select { min-height:40px;max-width:100%; }
  @media(max-width:600px) { .platform-picker { flex:1 1 100%;flex-wrap:wrap; } }
  .categories span, .badge { opacity:.65; font-variant-numeric:tabular-nums; }
  .badge { display:inline-grid; place-items:center; min-width:18px; height:18px; margin-left:6px; border-radius:9px; background:var(--accent); color:#fff; font-size:11px; opacity:1; padding:0 5px; }
  .add-menu { position:relative; }
  .add-menu summary { list-style:none; display:inline-flex; align-items:center; gap:6px; cursor:pointer; }
  .add-menu summary::-webkit-details-marker { display:none; }
  .add-list { position:absolute; right:0; top:calc(100% + 8px); z-index:30; display:grid; gap:2px; min-width:230px; max-width:calc(100vw - 32px); max-height:70vh; overflow:auto; padding:8px; border-radius:14px; background:var(--surface-strong); border:1px solid var(--line); box-shadow:0 18px 40px -12px rgb(0 0 0 / .8); }
  .add-list hr { border:0; border-top:1px solid var(--line); margin:6px 0; width:100%; }
  .add-game { display:grid; gap:10px; padding:16px; border-radius:16px; margin-bottom:18px; }
  .add-game p { margin:0; font-size:13px; color:var(--text-soft); line-height:1.5; }
  .add-fields { display:flex; flex-wrap:wrap; gap:12px; }
  .add-fields label { display:grid; gap:6px; font-size:12px; color:var(--text-soft); flex:1 1 200px; }
  .add-fields input { background:var(--field); border:1px solid var(--line); border-radius:8px; padding:10px; font:inherit; color:var(--text); }
  .add-actions { display:flex; gap:8px; }
  .add-hint { font-size:12px; color:var(--text-dim); padding:6px 10px 8px; }
  .add-item { text-align:left; border:0; background:none; color:var(--text); font:inherit; padding:10px; border-radius:8px; cursor:pointer; }
  .add-item:hover, .add-item:focus-visible { background:var(--field); outline:none; }
  .load-more { display:flex; justify-content:center; margin-top:28px; }
  .library-heading { display:flex; flex-wrap:wrap; justify-content:space-between; align-items:center; gap:18px; margin:4px 0 26px; }
  .library-heading h1 { font-size:var(--font-page-title);line-height:1.25; margin:5px 0 8px; letter-spacing:-.8px; }
  .library-heading p { margin:0; font-size:14px; color:var(--text-dim); }
  .heading-actions { display:flex; flex-wrap:wrap; gap:8px; }
  .results { display:flex; justify-content:space-between; align-items:center; margin-top:10px; }
  .reset { color:var(--text-soft); border:0; background:none; padding:10px; font:inherit; font-size:12px; cursor:pointer; }
  .library {
    padding: var(--page-spacing) var(--gutter) 40px;
  }
  .bar {
    position: sticky;
    top: var(--sticky-top, 16px);
    z-index: 5;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 18px;
  }
  .search {
    flex: 1 1 260px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 12px;
    height: 40px;
    border-radius: 12px;
    background: var(--field);
    color: var(--text-dim);
  }
  .bar .chips .chip { height: 40px; }
  .search:focus-within {
    box-shadow: 0 0 0 2px var(--accent);
  }
  input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    color: var(--text);
    font: inherit;
    font-size: 15px;
  }
  .clear {
    background: none;
    border: 0;
    color: inherit;
    cursor: pointer;
    display: grid;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: end;
    flex: 1 1 100%;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .grid-cell { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .platform-tags { display: flex; flex-wrap: wrap; gap: 6px; }
  .platform-tags .tag {
    font-size: 11px;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--field);
    color: var(--text-soft);
    border: 1px solid var(--line);
  }
  .variants { font-size: 12px; color: var(--text-dim); }
  .count {
    margin: 18px 2px 4px;
    color: var(--text-dim);
    font-size: 13px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, var(--cover-w)), var(--cover-w)));
    gap: 26px var(--card-gap);
    padding-top: 12px;
  }
  .grid :global(.wrap) {
    width: 100%;
  }
  .empty-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin: 8px 0 4px;
    color: var(--text-soft);
  }
  .empty-banner.actions {
    margin-top: 18px;
  }
  .empty-banner p {
    margin: 0;
  }
</style>
