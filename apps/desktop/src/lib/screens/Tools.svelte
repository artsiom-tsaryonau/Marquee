<script lang="ts">
  import AppListImport from '../components/AppListImport.svelte';
  import type { PortEntry } from '../types';
  import { portAction, portStatusLabel } from '../presentation';
  import { modal } from '../modal';
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { app } from '../state.svelte';
  import type { BiosFile, EmulatorInfo, LauncherConfig, LauncherInfo, Runner } from '../api/contracts';
  import { launcherDraft, launcherMatches, launcherTemplates } from '../launchers';
  import { launcherBrandIcon, sourceBrandIcon } from '../brandIcons';
  import { coverSrc } from '../api/map';
  import { platformLabel, systemLabel } from '../labels';
  import EmulatorDialog from '../components/EmulatorDialog.svelte';
  import LutrisSource from '../components/LutrisSource.svelte';
  import PurpleLauncher from '../components/PurpleLauncher.svelte';
  import ToolCard from '../components/ToolCard.svelte';
  import Icon from '../components/Icon.svelte';
  import { toolsContext, BrowseScroll } from '../browseContext';
  import SearchField from '../components/MediaSearch.svelte';
  import ToolMenu from '../components/MusicMenu.svelte';
  import { toolMatchesFilters, toolNeedsAttention, toolPlatformCounts, libraryToolPlatforms, toolInLibrary, type ToolAvailability } from '../toolBrowser';

  // Everything that opens, runs or hosts games is one kind of thing here; what separates
  // them is the platform they serve, exactly like the Library.
  type Item =
    | { t: 'emulator'; key: string; name: string; platforms: string[]; ready: boolean; e: EmulatorInfo }
    | { t: 'port'; key: string; name: string; platforms: string[]; ready: boolean; p: PortEntry }
    | { t: 'runner'; key: string; name: string; platforms: string[]; ready: boolean; r: Runner }
    | { t: 'launcher'; key: string; name: string; platforms: string[]; ready: boolean; l: LauncherInfo }
    | { t: 'source'; key: string; name: string; platforms: string[]; ready: boolean; src: 'purple' | 'lutris' }
    | { t: 'bios'; key: string; name: string; platforms: string[]; ready: boolean; system: string; files: BiosFile[] }
    | { t: 'bios-empty'; key: string; name: string; platforms: string[]; ready: boolean };

    const labelOf = (id: string) => (id === 'pc' ? 'PC' : ((platformLabel as Record<string, string>)[id] ?? systemLabel(id)));
  const runnerSystem = (r: Runner) => (r.kind === 'duckstation' ? 'ps1' : 'ps2');

  const saved=toolsContext;
  let scroll:BrowseScroll|undefined;
  let query = $state(untrack(()=>saved.query));
  let searchBox = $state<HTMLDivElement>();
  let availability = $state<ToolAvailability>(untrack(()=>saved.availability));
  let filtersOpen = $state(untrack(()=>saved.filtersOpen));
  let appListsOpen = $state(false);
  let refreshing = $state(false);
  let kind = $state(untrack(()=>saved.kind));
  let compact = $state(untrack(()=>saved.compact));
  let platform = $state(untrack(()=>saved.platform));
  let libraryOnly = $state(untrack(()=>saved.libraryOnly));
  let sourceDialog = $state<'purple' | 'lutris' | null>(null);
  let draft = $state<LauncherConfig | null>(null);
  let error = $state<string | null>(null);
  let saving = $state(false);
  let nameInput = $state<HTMLInputElement>();
  /** `bios:<system>` while an irreversible removal waits for a second click. */
  let biosConfirm = $state<string | null>(null);

  const linuxOnly = $derived(app.build?.os === 'windows');
  const lutrisOn = $derived(!!app.lutrisSource?.config.enabled);
  const biosBySystem = $derived(
    [...new Set(app.bios.map((b) => b.system))].map((system) => ({
      system,
      files: app.bios.filter((b) => b.system === system),
    })),
  );
  const all = $derived.by<Item[]>(() => {
    const biosItems: Item[] = biosBySystem.map(({ system, files }) => ({
      t: 'bios',
      key: `bios:${system}`,
      name: `${systemLabel(system)} BIOS`,
      platforms: [system],
      ready: files.length > 0,
      system,
      files,
    }));
    if (!app.bios.length) {
      biosItems.push({
        t: 'bios-empty',
        key: 'bios:empty',
        name: 'BIOS firmware',
        platforms: ['ps1', 'ps2'],
        ready: false,
      });
    }
    return [
      ...app.emulators.map((e): Item => ({ t: 'emulator', key: `emu:${e.id}`, name: e.name, platforms: e.systems, ready: e.status !== 'not_installed', e })),
      ...app.runners.filter((r) => r.source !== 'marquee').map((r): Item => ({ t: 'runner', key: `run:${r.id}`, name: r.display_name, platforms: [runnerSystem(r)], ready: r.available, r })),
      ...app.launchers.map((l): Item => ({ t: 'launcher', key: `app:${l.id}`, name: l.name, platforms: ['pc'], ready: l.available, l })),
      ...app.ports.map((p): Item => ({ t:'port', key:`port:${p.id}`, name:p.name, platforms:[p.platform], ready:p.status !== 'not-installed', p })),
      ...biosItems,
      { t: 'source', key: 'src:purple', name: 'Purple for Aion 2', platforms: ['pc'], ready: false, src: 'purple' },
      ...(app.showLegacyIntegrations || lutrisOn ? [{ t: 'source', key: 'src:lutris', name: 'Lutris library · legacy', platforms: ['pc'], ready: lutrisOn, src: 'lutris' } as Item] : []),
    ];
  });
  const matchesText = (i: Item) => {
    const q = query.trim().toLowerCase();
    if (!q) return true;
    if (i.t === 'port') return `${i.name} ${i.p.game} ${i.p.family} ${i.platforms.map(labelOf).join(' ')}`.toLowerCase().includes(q);
    if (i.t === 'launcher') {
      return `${i.name} ${i.l.executable} ${i.platforms.map(labelOf).join(' ')}`.toLowerCase().includes(q);
    }
    if (i.t === 'bios') {
      const files = i.files.map((f) => `${f.region} ${f.file} ${f.version}`).join(' ');
      return `${i.name} ${systemLabel(i.system)} ${files} firmware`.toLowerCase().includes(q);
    }
    if (i.t === 'bios-empty') {
      const hay = `${i.name} bios firmware import inbox folder ${i.platforms.map(labelOf).join(' ')}`.toLowerCase();
      return hay.includes(q);
    }
    return `${i.name} ${i.platforms.map(labelOf).join(' ')}`.toLowerCase().includes(q);
  };
  const myPlatforms = $derived(libraryToolPlatforms(app.games, app.roots));
  const scoped = $derived(libraryOnly ? all.filter(item=>toolInLibrary(item,myPlatforms)) : all);
  const items = $derived(
    scoped
      .filter((i) => matchesText(i) && toolMatchesFilters(i, { platform, kind, availability }))
      .sort((a, b) => Number(b.ready) - Number(a.ready) || a.name.localeCompare(b.name)),
  );
  const platforms = $derived(toolPlatformCounts(scoped).sort(([a],[b])=>labelOf(a).localeCompare(labelOf(b))));
  const ready = $derived(items.filter((i) => i.ready).length);
  const attention = $derived(scoped.filter(toolNeedsAttention).length);
  const filterCount = $derived(Number(!!platform)+Number(!!kind)+Number(availability!=='all')+Number(libraryOnly));
  const filtering = $derived(!!query.trim()||filterCount>0);
  const kindLabels:Record<string,string>={emulator:'Emulators',launcher:'Launchers',port:'Native ports',source:'Library connections',bios:'Firmware',runner:'External emulators'};
  async function clearFilters(){query='';platform='';kind='';availability='all';libraryOnly=false;await tick();searchBox?.querySelector('input')?.focus();}
  async function refreshTools(){if(refreshing)return;refreshing=true;try{await Promise.all([app.loadLaunchers(),app.loadEmulators(),app.loadBios(),app.loadPorts()]);}finally{refreshing=false;await tick();scroll?.restore();}}
  onMount(() => { scroll=new BrowseScroll(saved);void refreshTools(); });
  onDestroy(()=>{Object.assign(saved,{query,availability,filtersOpen,kind,compact,platform,libraryOnly});scroll?.dispose();});

  async function dropBios(system: string) {
    if (biosConfirm !== `bios:${system}`) {
      biosConfirm = `bios:${system}`;
      return;
    }
    biosConfirm = null;
    await app.removeBios(system);
  }
  $effect(() => {
    if (!draft && !sourceDialog) return;
    app.closeLauncherEditor = () => { if (sourceDialog) sourceDialog = null; else if (!saving) draft = null; };
    return () => { app.closeLauncherEditor = null; };
  });

  async function edit(info?: LauncherConfig) {
    error = null; draft = launcherDraft(info);
    await tick(); nameInput?.focus(); nameInput?.scrollIntoView({ block: 'center' });
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault(); if (!draft || saving) return;
    saving = true; error = null;
    try { await app.saveLauncher({ ...draft, working_directory: draft.working_directory?.trim() || null }); draft = null; }
    catch (err) { error = err instanceof Error ? err.message : 'Could not save launcher'; }
    finally { saving = false; }
  }
  async function browse() {
    const id = draft?.id;
    try { const path = await app.api.pickExecutable(); if (path && draft && draft.id === id) draft.executable = path; }
    catch { error = 'Could not open the file picker. Enter the executable path instead.'; }
  }
  async function pin(info: LauncherInfo) {
    const { id, name, executable, args, working_directory, pinned } = info;
    try { await app.saveLauncher({ id, name, executable, args, working_directory, pinned: !pinned }); }
    catch (err) { app.notify(err instanceof Error ? err.message : 'Could not pin launcher'); }
  }
</script>

<div class="tools" class:compact>
  <header class="tool-hero">
    <div class="hero-copy"><h1>Tools</h1><p>Manage the emulators, native engines and firmware behind your games.</p></div>
    {#if app.neededEmulators.length}
      <button class="btn glass" data-nav onclick={() => app.installNeededEmulators()} title={app.neededEmulators.map((e) => e.name).join(', ')}><Icon name="download" /> Install what my library needs ({app.neededEmulators.length})</button>
    {/if}
    <ToolMenu label="Manage tools" text="Manage tools">
      <button data-nav onclick={()=>edit()}><Icon name="plus" size={16}/>Add custom launcher</button>
      <button data-nav disabled={app.biosBusy} onclick={()=>app.importBios()}><Icon name="folder" size={16}/>{app.biosBusy?'Importing…':'Import BIOS / firmware'}</button>
      <button data-nav aria-expanded={appListsOpen} onclick={()=>appListsOpen=!appListsOpen}><Icon name="grid" size={16}/>App list discovery</button>
      <button data-nav disabled={refreshing} onclick={refreshTools}><Icon name="refresh" size={16}/>{refreshing?'Refreshing…':'Refresh tools'}</button>
    </ToolMenu>
  </header>

  {#if draft}
    <div class="modal-wrap" use:modal={() => { if (!saving) draft = null; }} role="dialog" aria-modal="true" aria-label="Launcher configuration" tabindex="-1" onkeydown={(e) => { if (e.key === "Escape" && !saving) draft = null; }} onclick={(e) => { if (e.target === e.currentTarget && !saving) draft = null; }}>
    <form class="editor glass-panel" onsubmit={submit} aria-label="Launcher configuration" aria-busy={saving}>
      <div class="section-heading"><div><span class="eyebrow">Configuration</span><h2>{app.launchers.some((l) => l.id === draft?.id) ? 'Edit launcher' : 'Add a launcher'}</h2></div><button class="btn glass small" type="button" data-nav disabled={saving} onclick={() => { draft = null; }} aria-label="Close launcher editor"><Icon name="x" /></button></div>
      <p>Open an existing application, AppImage, or native game. Saving does not start it.</p>
      <div class="templates" data-nav-row><span>Start with</span>{#each launcherTemplates as template}<button class="chip" type="button" data-nav disabled={saving} onclick={() => { if (draft) draft = { ...draft, ...template, args: [...template.args] }; }}>{template.name}</button>{/each}</div>
      <div class="fields">
        <label>Name<input bind:this={nameInput} bind:value={draft.name} data-nav required maxlength={100} placeholder="My launcher" disabled={saving} /></label>
        <label class="wide">Executable<div class="path-field"><input bind:value={draft.executable} data-nav required placeholder="Command name or /absolute/path/to/AppImage" disabled={saving} /><button class="btn glass small" type="button" data-nav onclick={browse} disabled={saving}>Browse</button></div></label>
        <label class="wide">Working directory <span class="optional">optional</span><input value={draft.working_directory ?? ''} oninput={(e) => { if (draft) draft.working_directory = e.currentTarget.value; }} data-nav placeholder="Application folder, if required" disabled={saving} /></label>
      </div>
      <fieldset disabled={saving}><legend>Arguments <span class="optional">optional · one value per field</span></legend>
        {#each draft.args as arg, i (i)}<div class="argument"><input value={arg} oninput={(e) => { if (draft) draft.args[i] = e.currentTarget.value; }} data-nav aria-label={`Argument ${i + 1}`} /><button class="btn glass small" type="button" data-nav onclick={() => { if (draft) draft.args = draft.args.filter((_, n) => n !== i); }} aria-label={`Remove argument ${i + 1}`}><Icon name="x" size={16} /></button></div>{/each}
        <button class="btn glass small" type="button" data-nav disabled={draft.args.length >= 64} onclick={() => { if (draft) draft.args = [...draft.args, '']; }}><Icon name="plus" size={16} /> Add argument</button>
      </fieldset>
      <label class="pin-choice"><input type="checkbox" bind:checked={draft.pinned} data-nav disabled={saving} /> Pin near the top</label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <footer><span>For Flatpak, choose the flatpak executable and add its run arguments. Windows apps need a configured compatibility launcher.</span><button class="btn glass" type="button" data-nav disabled={saving} onclick={() => { draft = null; }}>Cancel</button><button class="btn primary" type="submit" data-nav disabled={saving}>{saving ? 'Saving…' : 'Save launcher'}</button></footer>
    </form>
    </div>
  {/if}

  {#if appListsOpen}<AppListImport initiallyExpanded />{/if}

  <div class="tool-controls">
    <div class="toolbar">
      <div class="tool-search" bind:this={searchBox}><SearchField bind:value={query} placeholder="Search emulators, ports, launchers or firmware" label="Search tools"/></div>
      <button class="chip" class:on={libraryOnly} data-nav aria-pressed={libraryOnly} aria-describedby={libraryOnly?'tool-library-scope':undefined} onclick={()=>libraryOnly=!libraryOnly}>My platforms</button>
      <button class="chip" class:on={availability==='attention'} data-nav aria-pressed={availability==='attention'} onclick={()=>availability=availability==='attention'?'all':'attention'}>Needs attention <span>{attention}</span></button>
      <button class="chip" class:on={filtersOpen||filterCount>0} data-nav aria-expanded={filtersOpen} aria-controls="tool-filters" onclick={()=>filtersOpen=!filtersOpen}><Icon name="settings" size={16}/>Filters{#if filterCount}<span>{filterCount}</span>{/if}</button>
      <button class="chip" class:on={compact} data-nav aria-pressed={compact} onclick={()=>compact=!compact}><Icon name="grid" size={16}/>Wide cards</button>
    </div>
    {#if filtersOpen}
      <div class="filter-panel glass-panel" id="tool-filters">
        <label>Platform<select class="ui-select" data-nav bind:value={platform}><option value="">All platforms</option>{#each platforms as [id,count]}<option value={id}>{labelOf(id)} · {count}</option>{/each}{#if platform&&!platforms.some(([id])=>id===platform)}<option value={platform}>{labelOf(platform)} · 0</option>{/if}</select></label>
        <label>Tool type<select class="ui-select" data-nav bind:value={kind}><option value="">All types</option>{#each Object.entries(kindLabels) as [id,label]}<option value={id}>{label}</option>{/each}</select></label>
        <label>Status<select class="ui-select" data-nav bind:value={availability}><option value="all">All statuses</option><option value="available">Available</option><option value="attention">Needs attention</option></select></label>
        <label class="legacy-choice"><input type="checkbox" data-nav bind:checked={app.showLegacyIntegrations}/>Show optional legacy integrations</label>
      </div>
    {/if}
    <div class="results"><p aria-live="polite">{items.length} of {scoped.length} tools and resources{libraryOnly?' for my platforms':''} · {ready} available{refreshing?' · Refreshing…':''}</p>{#if filtering}<button class="text-button" data-nav onclick={clearFilters}>Clear filters</button>{/if}</div>
    {#if libraryOnly}<p class="active-filters" id="tool-library-scope">Platforms from your library games and configured folders.{myPlatforms.size?' This filters by platform; individual games may need a different tool.':' Add games or a game folder, or turn off My platforms to browse all tools.'}</p>{/if}
    {#if filterCount}<p class="active-filters">{[libraryOnly?'My platforms':'',platform?labelOf(platform):'',kind?kindLabels[kind]:'',availability==='available'?'Available':availability==='attention'?'Needs attention':''].filter(Boolean).join(' · ')}</p>{/if}
  </div>

  {#if app.launcherError}<div class="empty glass-panel" role="alert"><p>{app.launcherError}</p><button class="btn glass" data-nav onclick={() => app.loadLaunchers()}>Try again</button></div>{/if}
  {#if linuxOnly}<div class="empty glass-panel" role="note"><p>Emulators and native ports need Linux for now. On Windows, Marquee keeps your library and plays films, music and pictures.</p></div>{/if}
  <div class="tool-grid">
    {#each items as item (item.key)}
      {#if item.t === 'emulator'}
        {@const e = item.e}
        {@const busy = app.emulatorBusy[e.id]}
        <ToolCard seed={`emulator:${e.id}`} kind="Emulator" title={e.name} subtitle={e.systems.map(labelOf).join(' · ')}
          detail={e.firmware?.some((f) => f.required && !f.present) ? 'Required firmware is missing' : e.integrated ? 'Library launch supported' : 'Opens separately · no library launch adapter'}
          badge={{ text: e.setup_build && !e.setup_build.ready ? 'Build required' : e.firmware?.some(f=>f.required&&!f.present)&&e.status!=='not_installed'?'Firmware needed':e.status === 'not_installed' ? 'Not installed' : e.status === 'update' ? 'Update available' : 'Installed', tone: e.firmware?.some(f=>f.required&&!f.present)&&e.status!=='not_installed'?'warn':e.status === 'ready' ? 'ok' : e.status === 'update' ? 'warn' : '' }}
          icon={app.artReady >= 0 ? coverSrc(e.icon) : undefined} ready={item.ready} {busy} onopen={() => (app.emulatorDialogId = e.id)}>
          {#snippet actions()}
            {#if e.status === 'not_installed'}
              <button class="btn primary small" data-nav disabled={!!busy || linuxOnly} onclick={() => app.installEmulator(e)}><Icon name="download" size={15} />{busy ? (e.setup_build ? 'Setting up…' : 'Installing…') : e.setup_build ? 'Set up' : e.source_build ? 'Build from source' : 'Install'}</button>
            {:else}
              <button class="btn primary small" data-nav disabled={!!busy} onclick={() => app.openEmulator(e)}><Icon name="play" size={15} />Open</button>
            {/if}
            {#if e.status==='update'}<button class="btn glass small" data-nav disabled={!!busy} onclick={()=>app.installEmulator(e)}>Update</button>{/if}
            <button class="btn glass small" data-nav disabled={!!busy} onclick={() => (app.emulatorDialogId = e.id)}><Icon name="settings" size={15} />Configure</button>
          {/snippet}
        </ToolCard>
      {:else if item.t === 'port'}
        {@const p = item.p}
        <ToolCard seed={`port:${p.id}`} kind="Native port" title={p.name} subtitle={`${p.game} · ${labelOf(p.platform)}`}
          detail="Engine and game files are separate. Configure to review setup requirements."
          badge={{ text:portStatusLabel(p), tone:p.status === 'ready' ? 'ok' : p.status === 'not-installed' ? '' : 'warn' }}
          glyph="puzzle" ready={item.ready} busy={app.portBusy[p.id]} onopen={() => (app.portDialogId = p.id)}>
          {#snippet actions()}
            {#if app.portErrors[p.id]}<p class="error" role="alert">{app.portErrors[p.id]}</p>{/if}
            <button class="btn primary small" data-nav disabled={p.id in app.portBusy || linuxOnly} onclick={() => app.runPortAction(p)}>{p.id in app.portBusy ? 'Working…' : portAction(p).label}</button>
            <button class="btn glass small" data-nav onclick={() => (app.portDialogId = p.id)}><Icon name="settings" size={15} />Configure</button>
          {/snippet}
        </ToolCard>
      {:else if item.t === 'runner'}
        {@const r = item.r}
        {@const isDefault = app.runnerFor(runnerSystem(r))?.id === r.id}
        <ToolCard seed={`runner:${r.id}`} kind="Emulator" title={r.display_name} subtitle={labelOf(runnerSystem(r))} detail={r.bios_state.replaceAll('_', ' ')} mono={r.command.join(' ')}
          badge={{ text: isDefault ? 'Default' : r.available ? 'Detected' : 'Unavailable', tone: r.available ? 'ok' : '' }} ready={r.available}>
          {#snippet actions()}
            <button class="btn primary small" data-nav disabled={!r.available || isDefault} onclick={() => app.chooseRunner(r.id)}>Use as default</button>
          {/snippet}
        </ToolCard>
      {:else if item.t === 'launcher'}
        {@const l = item.l}
        {@const mark = launcherBrandIcon(l)}
        <ToolCard seed={`launcher:${l.id}`} kind="Launcher" title={l.name} subtitle={l.status} mono={l.executable} detail={l.args.length ? `${l.args.length} argument${l.args.length === 1 ? '' : 's'} configured` : ''}
          badge={{ text: l.available ? 'Available' : 'Needs setup', tone: l.available ? 'ok' : '' }} icon={mark?.src} iconTone={mark?.tone ?? 'color'} glyph="monitor" ready={l.available}>
          {#snippet actions()}
            <button class="btn primary small" data-nav disabled={!l.available || app.openingLaunchers.includes(l.id)} onclick={() => app.openLauncher(l.id)}><Icon name="play" size={15} />{app.openingLaunchers.includes(l.id) ? 'Opening…' : 'Open'}</button>
            <button class="btn glass small" data-nav onclick={() => edit(l)}>Configure</button>
            {#if l.configured}<button class="text-button" data-nav onclick={() => app.removeLauncher(l.id)}>{l.id.startsWith('detected.') ? 'Reset' : 'Remove'}</button>{/if}
            <button class="pin" class:pinned={l.pinned} data-nav aria-label={`${l.pinned ? 'Unpin' : 'Pin'} ${l.name}`} aria-pressed={l.pinned} onclick={() => pin(l)}><Icon name="star" size={18} filled={l.pinned} /></button>
          {/snippet}
        </ToolCard>
      {:else if item.t === 'bios'}
        {@const regions = [...new Set(item.files.map((f) => f.region))]}
        <ToolCard
          seed={`bios:${item.system}`}
          kind="BIOS"
          title={item.name}
          subtitle={regions.join(' · ')}
          detail={`${item.files.length} firmware files · ${regions.length} regions`}
          glyph="folder"
          badge={{ text: `${item.files.length} file${item.files.length === 1 ? '' : 's'}`, tone: 'ok' }}
          ready={true}
        >
          {#snippet actions()}
            <details class="firmware-files"><summary data-nav>View firmware files</summary><ul>{#each item.files as file}<li>{file.region} · {file.file}</li>{/each}</ul></details>
            <button class="btn glass small" data-nav disabled={app.biosBusy} onclick={() => app.importBios()}><Icon name="folder" size={15} />Import more</button>
            <button
              class="text-button"
              data-nav
              disabled={app.biosBusy}
              onclick={() => dropBios(item.system)}
              onblur={() => (biosConfirm = null)}
            >
              {biosConfirm === `bios:${item.system}` ? 'Click again to delete these files' : `Remove ${item.system.toUpperCase()} BIOS…`}
            </button>
          {/snippet}
        </ToolCard>
      {:else if item.t === 'bios-empty'}
        <ToolCard
          seed="bios:empty"
          kind="BIOS"
          title={item.name}
          subtitle="PS1 · PS2"
          detail="Import a folder or archive. Marquee copies recognised firmware and ignores the rest."
          glyph="folder"
          badge={{ text: 'Not imported', tone: '' }}
          ready={false}
        >
          {#snippet actions()}
            <button class="btn primary small" data-nav disabled={app.biosBusy} onclick={() => app.importBios()}><Icon name="folder" size={15} />{app.biosBusy ? 'Working…' : 'Import folder'}</button>
          {/snippet}
        </ToolCard>
      {:else}
        {@const purple = item.src === 'purple'}
        {@const mark = sourceBrandIcon(item.src)}
        <ToolCard seed={`source:${item.src}`} kind="Source" title={item.name}
          subtitle={purple ? 'Managed Windows launcher' : 'Optional legacy integration'}
          detail={purple ? 'Sets up the compatibility runtime and a separate Purple install.' : 'Optional read-only import. Existing Lutris settings stay in Lutris.'}
          badge={{ text: purple ? 'Windows' : lutrisOn ? 'Connected' : 'Not connected', tone: !purple && lutrisOn ? 'ok' : '' }}
          icon={mark.src} iconTone={mark.tone} ready={item.ready || purple}>
          {#snippet actions()}
            <button class="btn glass small" data-nav onclick={() => (sourceDialog = item.src)}>{purple ? 'Set up / open' : 'Configure'}</button>
          {/snippet}
        </ToolCard>
      {/if}
    {:else}
      <div class="empty glass-panel"><Icon name="controller" size={28} /><h3>{app.launchersLoading ? 'Finding your tools…' : 'Nothing matches'}</h3><p>{filtering?'Try another search or clear the current filters.':'Refresh tools to detect installed software, or add a custom launcher.'}</p>{#if filtering}<button class="btn glass" data-nav onclick={clearFilters}>Clear filters</button>{:else}<button class="btn glass" data-nav disabled={refreshing} onclick={refreshTools}>Refresh tools</button><button class="btn glass" data-nav onclick={()=>edit()}>Add launcher</button>{/if}</div>
    {/each}
  </div>

  <EmulatorDialog />

  {#if sourceDialog}
    <div class="modal-wrap" use:modal={() => (sourceDialog = null)} role="dialog" aria-modal="true" aria-label="Source setup" tabindex="-1" onkeydown={(e) => { if (e.key === 'Escape') sourceDialog = null; }} onclick={(e) => { if (e.target === e.currentTarget) sourceDialog = null; }}>
      <div class="editor source-dialog">
        <button class="btn glass small close" data-nav onclick={() => (sourceDialog = null)} aria-label="Close"><Icon name="x" /></button>
        {#if sourceDialog === 'purple'}<PurpleLauncher />{:else}<LutrisSource />{/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .firmware-files { width:100%; font-size:13px; color:var(--text-soft); }
  .firmware-files summary { cursor:pointer; padding:8px 0; }
  .firmware-files ul { padding-left:18px; overflow-wrap:anywhere; }
  .compact .tool-grid { grid-template-columns:repeat(auto-fill,minmax(min(100%,420px),1fr)); }
  .compact :global(.tile) { height:80px; }
  .compact :global(.pic) { width:48px; height:48px; }
  .tools { --music-text:var(--accent); padding:var(--page-spacing) var(--gutter) 64px; display:grid; gap:22px; max-width:1600px; margin:auto; }
  .tool-hero { display:flex; flex-wrap:wrap; align-items:center; gap:22px; }
  .hero-copy { flex:1; min-width:240px; } h1 { margin:5px 0 8px; font-size:var(--font-page-title); letter-spacing:-.02em; } h2 { margin:0; font-size:21px; letter-spacing:-.4px; } h3 { margin:0 0 8px; font-size:17px; }
  p { color:var(--text-soft); margin:5px 0; line-height:1.6; }
  .source-dialog { position:relative; } .source-dialog .close { position:absolute; top:14px; right:14px; z-index:1; }
  .tool-controls { display:grid; gap:12px; }
  .toolbar { display:flex; flex-wrap:wrap; gap:10px; align-items:center; }
  .tool-search { flex:1 1 300px; min-width:0; }
  .toolbar .chip { display:flex; align-items:center; justify-content:center; gap:7px; min-height:40px; }
  .toolbar .chip span { font-variant-numeric:tabular-nums; }
  .filter-panel { display:flex; align-items:end; flex-wrap:wrap; gap:16px; padding:18px; border-radius:12px; }
  .filter-panel label { display:grid; gap:8px; min-width:180px; flex:1; font-size:var(--font-small); }
  .filter-panel select { width:100%; }
  .filter-panel .legacy-choice { display:flex; align-items:center; min-height:40px; flex:1 1 100%; }
  .results { display:flex; align-items:center; justify-content:space-between; gap:12px; }
  .results p,.active-filters { margin:0; font-size:var(--font-caption); color:var(--text-dim); }
  .results .text-button { min-height:36px; color:var(--text-soft); }
  :global(:root) .tools :global(.btn.primary) { color:var(--game-play-ink); background:var(--game-play); box-shadow:none; }
  input { min-width:0; width:100%; border:1px solid var(--line); background:var(--field); color:var(--text); border-radius:10px; padding:12px; font:inherit; box-sizing:border-box; } input:focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
  .section-heading { display:flex; align-items:center; justify-content:space-between; gap:16px; margin-bottom:18px; } .tool-grid { display:grid; grid-template-columns:repeat(auto-fill,minmax(min(100%,275px),1fr)); gap:16px; }
  
  
  .pin, .text-button { border:0; background:none; color:var(--text-dim); padding:8px; cursor:pointer; } .pin.pinned { color:var(--warn); } .text-button { font:inherit; font-size:12px; }
  .empty { grid-column:1/-1; text-align:center; padding:36px; border-radius:18px; color:var(--text-dim); display:grid; gap:12px; justify-items:center; } .empty h3, .empty p { margin:0; }
  .modal-wrap { position:fixed; inset:0; z-index:40; display:grid; place-items:start center; overflow:auto; padding:6vh 24px; background:rgb(0 0 0 / .6); backdrop-filter:var(--overlay-filter); } .modal-wrap .editor { width:min(820px,100%); } .editor { border-radius:20px; padding:26px; display:grid; gap:18px; } .editor .section-heading { margin:0; } .fields { display:grid; grid-template-columns:1fr 1fr; gap:18px; } .fields label { display:grid; gap:9px; font-size:13px; } .fields .wide { grid-column:1/-1; } .path-field { display:flex; gap:8px; } .path-field input { flex:1; } .optional { color:var(--text-dim); font-weight:normal; font-size:12px; } .templates { display:flex; align-items:center; flex-wrap:wrap; gap:8px; font-size:12px; color:var(--text-dim); }
  fieldset { border:1px solid var(--line); padding:16px; border-radius:12px; display:grid; gap:10px; } legend { padding:0 8px; font-size:13px; } .argument { display:flex; gap:8px; } .pin-choice { display:flex; gap:10px; align-items:center; font-size:13px; } input[type=checkbox] { width:18px; height:18px; accent-color:var(--accent); }
  footer { display:flex; align-items:center; flex-wrap:wrap; gap:10px; padding-top:16px; border-top:1px solid var(--line); } footer span { flex:1; min-width:220px; font-size:12px; color:var(--text-dim); line-height:1.6; } .error { color:var(--bad); } 
  @media(max-width:800px) { .tools { --music-text:var(--accent); padding:22px var(--gutter); } .fields { grid-template-columns:1fr; } }
</style>
