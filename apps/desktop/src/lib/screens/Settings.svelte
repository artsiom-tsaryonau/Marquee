<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { settingsContext, BrowseScroll } from '../browseContext';
  import { metadataCoverage, type MetadataField } from '../metadataCoverage';
  import { libraryView } from '../libraryView.svelte';
  const coverage = $derived(metadataCoverage(app.games));
  import { app } from '../state.svelte';
  import type { KeyInfo } from '../api/contracts';
  import Icon from '../components/Icon.svelte';
  import InstallMenu from '../components/InstallMenu.svelte';
  import { musicAccents } from '../musicAppearance';
  import StoragePanel from '../components/StoragePanel.svelte';
  import WindowsGames from '../components/WindowsGames.svelte';
  import OtherDevices from '../components/OtherDevices.svelte';
  import OtherComputers from '../components/OtherComputers.svelte';

  const categories = [['appearance', 'Appearance'], ['games', 'Games and controls'], ['library', 'Library and import'], ['emulation', 'Emulators and firmware'], ['maintenance', 'Library maintenance'], ['storage', 'Storage'], ['providers', 'Artwork and API keys'], ['devices', 'Local sharing']] as const;
  let category = $state<string>(settingsContext.category);
  let scroll: BrowseScroll | undefined;
  let drafts = $state<Record<string, string>>({});
  async function reviewMissing(field: MetadataField) {
    Object.assign(libraryView('all'), { discovery:false, query:'', platform:'', sourceFilter:'', region:'', language:'', revision:'', playerMode:'', installedOnly:false, noFiles:false, favOnly:false, place:'', missingMetadata:field, filtersOpen:true, scrollY:0 });
    app.go('library');
    await tick();window.scrollTo(0,0);
    document.querySelector<HTMLInputElement>('input[aria-label="Search games"]')?.focus({preventScroll:true});
  }
  onMount(() => { scroll = new BrowseScroll(settingsContext); void app.loadKeys().finally(async () => { await tick(); scroll?.restore(); }); });
  onDestroy(() => { settingsContext.category = category; scroll?.dispose(); });

  const sourceLabel = (k: KeyInfo) =>
    ({
      app: `Saved in Marquee · ${k.preview}`,
      env: `From the environment · ${k.preview} · save here to use a different key`,
      dot_env: `From a .env file · ${k.preview} · save here to use a different key`,
      none: 'Not set',
    })[k.source];

  async function save(k: KeyInfo) {
    const value = drafts[k.id]?.trim();
    if (!value) return;
    await app.saveKey(k.id, value);
    drafts[k.id] = '';
  }
</script>

<div class="settings">
  <h1>Settings</h1>
  <div class="settings-layout">
    <nav class="settings-nav" aria-label="Settings categories">
      {#each categories as [id, label]}<button data-nav class:on={category === id} aria-pressed={category === id} onclick={() => {category = id;window.scrollTo(0,0);}}>{label}</button>{/each}
    </nav>
    <div class="settings-content">
  {#if category === 'storage'}<StoragePanel />{/if}
  {#if category === 'devices'}<OtherComputers /><OtherDevices />{/if}
  {#if category === 'library'}<section class="glass-panel"><h2>Game folders and imports</h2><p class="hint">Choose where Marquee looks for game files. Emulator defaults and firmware are under Emulators and firmware; scans and artwork refresh are under Library maintenance.</p></section><WindowsGames />{/if}
  {#if category === 'emulation'}<section class="glass-panel"><h2>Emulators and firmware</h2><p class="hint">{#if app.linuxOnly}Marquee sets up emulators on Linux only for now.{:else}Set platform defaults here. Individual games can override them. Install, update and configure emulators or import firmware in Tools.{/if}</p><button class="btn glass small" data-nav style:justify-self="start" onclick={()=>app.go('tools')}>Manage software and firmware in Tools</button></section>{/if}

  {#each app.systems.filter(system => system.supported_extensions.length && system.id !== 'windows') as entry}
    {@const system = { id:entry.id, name:entry.display_name, emulator:entry.emulator ?? 'Emulator', kind:entry.id === 'ps1' ? 'duckstation' : entry.id === 'ps2' ? 'pcsx2' : 'emulator' }}
    {@const runner = app.runnerFor(system.id)}
    {@const choices = app.runnersFor(system.id)}
    <section class="glass-panel" hidden={category !== 'library'}>
      <h2>{system.name}</h2>
      <div class="item"><div><strong>Game folders</strong>
        {#each app.roots.filter((r) => r.system === system.id) as root}<span>{root.path} · {root.status}</span>{:else}<span>No folder selected</span>{/each}
        <span>{app.games.filter((g) => g.source === 'rom' && g.platform === system.id).length} games found · {entry.supported_extensions.join(', ')}</span>
      </div><button class="btn glass small" data-nav onclick={() => app.addSystemFolder(system.id)}><Icon name="folder" size={16} /> Add folder</button></div>
    </section>
    {#if !['gb','gbc'].includes(system.id)}
    <section class="glass-panel" hidden={category !== 'emulation'}>
      <h2>{system.name}</h2>
      <div class="item"><div><strong>{runner?.display_name ?? system.emulator}</strong><span>{runner ? `${runner.display_name} · ${runner.bios_state === 'launch_tested' ? 'previously started' : runner.bios_state === 'unverified' ? 'firmware not yet checked' : runner.bios_state === 'missing' ? 'firmware required' : runner.bios_state}` : 'No available emulator detected'}</span>
        {#if runner?.bios_hint}<span>{runner.bios_hint}</span>{/if}
        {#if system.id === 'ps2' && app.installingPcsx2}<span>{app.installProgress || 'Installing…'}</span>{/if}
        {#if !runner && system.id === 'ps1' && !app.linuxOnly}<span>Install DuckStation from Tools; Marquee downloads and configures it for you.</span>{/if}
      </div><div class="row-actions">
        {#if system.id === 'ps2' && !app.linuxOnly}<InstallMenu tone="primary" size="small" />{:else if !runner && !app.linuxOnly}<button class="btn glass small" data-nav onclick={() => app.go('tools')}>Set up in Tools</button>{/if}
      </div></div>
      {#if choices.length > 1}<div class="item"><div><strong>Default emulator</strong><span>Saved independently for {system.name}</span></div><select data-nav aria-label={`${system.name} default emulator`} value={app.runnerSettings.selected_runner_ids?.[system.id] ?? runner?.id ?? ''} onchange={(e) => app.chooseSystemRunner(system.id, e.currentTarget.value)}>{#each choices as choice}<option value={choice.id} disabled={!choice.available}>{choice.display_name}{choice.available ? '' : ' · unavailable'}</option>{/each}</select></div>{/if}
    </section>
    {/if}
  {/each}
  <section class="glass-panel" hidden={category !== 'emulation'}>
    <h2>Game Boy emulators</h2>
    <p class="hint">Mesen is the default. Choose an installed engine for each platform; individual games can override it. Saves and states stay separate for each emulator.</p>
    {#each [{id: 'gb', name: 'Game Boy'}, {id: 'gbc', name: 'Game Boy Color'}] as system}
      {@const runner = app.runnerFor(system.id)}
      {@const choices = app.runnersFor(system.id)}
      <div class="item"><div><strong>{system.name}</strong><span>{runner?.available ? runner.display_name : 'Selected emulator is unavailable'}</span></div>
        <select data-nav aria-label={`${system.name} default emulator`} value={app.runnerSettings.selected_runner_ids?.[system.id] ?? runner?.id ?? ''} onchange={e => app.chooseSystemRunner(system.id, e.currentTarget.value)}>
          {#if !choices.some(r => r.id === (app.runnerSettings.selected_runner_ids?.[system.id] ?? runner?.id))}<option value={app.runnerSettings.selected_runner_ids?.[system.id] ?? ''} disabled>Choose an installed emulator</option>{/if}
          {#each choices as choice}<option value={choice.id} disabled={!choice.available}>{choice.display_name}{choice.available ? '' : ' · unavailable'}</option>{/each}
        </select>
      </div>
    {/each}
    <div class="item"><div><strong>Mesen and mGBA</strong><span>Install or configure compatible engines in Tools. Changing engines does not convert existing saves.</span></div><button class="btn glass small" data-nav onclick={() => app.go('tools')}>Open Tools</button></div>
  </section>
  <section class="glass-panel" hidden={category !== 'maintenance'}>
    <h2>Library maintenance</h2>
    {#if coverage.total}<div class="metadata-coverage"><h3>Artwork and detail coverage</h3><p>Known details across {coverage.total} library entries. Review missing fields to find the affected games, compare provider matches and choose which details to add.</p><dl>{#each coverage.fields as field}<div><dt>{field.label}</dt><dd>{field.count} / {coverage.total}<span>&nbsp;· {coverage.total - field.count} missing</span></dd>{#if field.count<coverage.total}<button class="btn glass small" data-nav onclick={()=>reviewMissing(field.id)} aria-label={`Review games missing ${field.label.toLowerCase()}`}>Review missing</button>{/if}</div>{/each}</dl></div>{/if}
    <div class="item"><div><strong>Last import</strong><span>{app.lastScan ? `${app.lastScan.added} added · ${app.lastScan.skipped_unsupported} companion or unsupported files` : 'No scan results available in this session'}</span></div><button class="btn glass small" data-nav onclick={() => app.rescan()} disabled={app.scanning}>{app.scanning ? 'Scanning…' : 'Rescan folders'}</button></div>
    <div class="item"><div><strong>Emulator detection</strong><span>Refresh after installing or moving an emulator.</span></div><button class="btn glass small" data-nav onclick={() => app.refreshRunners()}>Refresh emulators</button></div>
    <div class="item"><div><strong>Pictures and game details</strong><span>Fill missing covers, screenshots, backgrounds and game details. Existing covers and facts are kept; downloaded pictures appear in each game’s Media tab.</span></div><button class="btn glass small" data-nav onclick={() => app.refreshArtwork()} disabled={app.fetchingArt || !app.games.length}>{app.fetchingArt ? 'Refreshing…' : 'Refresh pictures and details'}</button></div>
  </section>

  <section class="glass-panel" hidden={category !== 'providers'}>
    <h2>API keys</h2>
    <p class="hint">
      Optional provider keys enable artwork and supported library features. Secrets stay on this computer; only their last four characters are shown after saving. Installed games do not require an artwork key.
    </p>
    {#each app.keys as k (k.id)}
      <div class="item key">
        <div>
          <strong>{k.label} <span class="pill">{k.used_by}</span></strong>
          <span>{k.description}</span>
          <span>{k.help}</span>
          <span class="status" class:set={k.set}>{sourceLabel(k)}</span>
        </div>
        <form class="key-edit" onsubmit={(e) => { e.preventDefault(); void save(k); }}>
          <input
            data-nav
            type={k.secret ? 'password' : 'text'}
            autocomplete="off"
            spellcheck="false"
            placeholder={k.set ? 'Replace value…' : 'Paste value'}
            aria-label={k.label}
            bind:value={drafts[k.id]}
          />
          <button class="btn small primary" data-nav type="submit" disabled={!drafts[k.id]?.trim()}>Save</button>
          {#if k.source === 'app'}
            <button class="btn glass small" data-nav type="button" onclick={() => app.clearKey(k.id)}>Clear</button>
          {/if}
        </form>
      </div>
    {/each}
  </section>

  <section class="glass-panel" hidden={category !== 'games'}>
    <h2>Games</h2>
    <div class="item">
      <div>
        <strong>Open games in</strong>
        <span>Applies to every emulator Marquee starts, the next time you press Play.</span>
      </div>
      <select data-nav aria-label="How games open" value={app.runnerSettings.display_mode ?? 'window'} onchange={(e) => app.setDisplayMode(e.currentTarget.value as 'window' | 'fullscreen')}>
        <option value="window">A window</option>
        <option value="fullscreen">Fullscreen</option>
      </select>
    </div>
  </section>

  <section class="glass-panel" hidden={category !== 'devices'}>
    <h2>Local network sharing</h2>
    <div class="item">
      <div>
        <strong>Enable local transfers</strong>
        <span>Move games between your devices using BitTorrent on a private local network. Public peers, trackers, DHT and router port forwarding are disabled.</span>
      </div>
      <label class="pin-choice"><input type="checkbox" data-nav aria-label="Enable local transfers" disabled={app.torrentSettingsBusy} checked={app.torrentSettings.enabled} onchange={(e) => app.setTorrents({ enabled: e.currentTarget.checked })} /> {app.torrentSettings.enabled ? 'On' : 'Off'}</label>
    </div>
    {#if app.torrentSettings.enabled}
      <div class="item"><div><strong>Local transfers and downloads</strong><span>Receive from another device, review archives and manage progress in one place.</span></div><button class="btn glass small" data-nav onclick={() => (app.intakeOpen = true)}>Open downloads</button></div>
      <div class="item">
        <div>
          <strong>Allow uploads and seeding</strong>
          <span>Share with devices on your private network. Turn off to receive only. Keep downloaded originals if you want to share them onward.</span>
        </div>
        <label class="pin-choice"><input type="checkbox" data-nav aria-label="Allow uploads and seeding" disabled={app.torrentSettingsBusy} checked={app.torrentSettings.seeding} onchange={(e) => app.setTorrents({ seeding: e.currentTarget.checked })} /> {app.torrentSettings.seeding ? 'Allowed' : 'Receive only'}</label>
      </div>
      <div class="item">
        <div>
          <strong>Upload speed limit</strong>
          <span>Applies to everything this device shares.</span>
        </div>
        <select data-nav aria-label="Upload speed limit" disabled={app.torrentSettingsBusy} value={String(app.torrentSettings.upload_kbps)} onchange={(e) => app.setTorrents({ upload_kbps: Number(e.currentTarget.value) })}>
          <option value="0">No limit</option>
          <option value="1024">1 MB/s</option>
          <option value="5120">5 MB/s</option>
          <option value="20480">20 MB/s</option>
        </select>
      </div>
      <div class="item"><div><strong>Download speed limit</strong><span>Applies to all downloads.</span></div><select data-nav aria-label="Download speed limit" disabled={app.torrentSettingsBusy} value={String(app.torrentSettings.download_kbps)} onchange={(e) => app.setTorrents({ download_kbps:Number(e.currentTarget.value) })}><option value="0">No limit</option><option value="1024">1 MB/s</option><option value="5120">5 MB/s</option><option value="20480">20 MB/s</option></select></div>
    {/if}
  </section>

  {#if app.api.kind === 'desktop'}
  <section class="glass-panel" hidden={category !== 'devices'}>
    <h2>Web access</h2>
    <div class="item">
      <div>
        <strong>Open this library in a browser</strong>
        <span>Open the same games, data and launches in your default browser. Browser access starts when needed and connects automatically.</span>
      </div>
      <div class="row-actions">
        <button class="btn glass small" data-nav disabled={app.webOpening} onclick={() => app.openWeb()}>{app.webOpening ? 'Opening…' : 'Open in browser'}</button>
      </div>
    </div>
  </section>
  {/if}

  {#if app.build}
  <section class="glass-panel" hidden={category !== 'devices'}>
    <h2>Version</h2>
    <div class="item">
      <div>
        <strong>{app.build.commit}</strong>
        <span>Built from source last changed {new Date(app.build.source_time * 1000).toLocaleString()}. This is the program that owns the library, so a browser opened from it shows the same version.{app.build.outdated ? ' The source code has changed since: close Marquee and run '+(app.build.os==='windows'?'scripts\\run.cmd.':'scripts/run.sh desktop.') : ''}</span>
      </div>
    </div>
  </section>
  {/if}


  <section class="glass-panel" hidden={category !== 'appearance'}>
    <h2>Look and feel</h2>
    <div class="item">
      <div><strong>Mode</strong><span>Big Screen uses larger cards and controller navigation. Native controller support depends on your environment.</span></div>
      <div class="seg" data-nav-row>
        <button data-nav aria-pressed={app.mode === 'desktop'} class:on={app.mode === 'desktop'} onclick={() => (app.mode = 'desktop')}><Icon name="monitor" size={16} /> Desktop</button>
        <button data-nav aria-pressed={app.mode === 'big'} class:on={app.mode === 'big'} onclick={() => (app.mode = 'big')}><Icon name="tv" size={16} /> Big Screen</button>
      </div>
    </div>
    <div class="item"><div><strong>Expanded sidebar</strong><span>Show sidebar labels and resize the page. You can also use the sidebar toggle.</span></div><button class="switch" class:on={app.sidebarExpanded} data-nav role="switch" aria-checked={app.sidebarExpanded} aria-label="Expanded sidebar" onclick={() => (app.sidebarExpanded = !app.sidebarExpanded)}><i></i></button></div>
    <div class="item">
      <div><strong>Theme</strong><span>Dark is the default</span></div>
      <div class="seg" data-nav-row>
        <button data-nav aria-pressed={app.theme === 'dark'} class:on={app.theme === 'dark'} onclick={() => (app.theme = 'dark')}><Icon name="moon" size={16} /> Dark</button>
        <button data-nav aria-pressed={app.theme === 'light'} class:on={app.theme === 'light'} onclick={() => (app.theme = 'light')}><Icon name="sun" size={16} /> Light</button>
      </div>
    </div>
    <div class="item">
      <div><strong>Visual style</strong><span>Aircloud panels and compact controls, with brighter color for your games.</span></div>
      <div class="seg" data-nav-row><button data-nav aria-pressed={app.visualStyle === 'aircloud'} class:on={app.visualStyle === 'aircloud'} onclick={() => app.visualStyle = 'aircloud'}>Aircloud Color</button><button data-nav aria-pressed={app.visualStyle === 'classic'} class:on={app.visualStyle === 'classic'} onclick={() => app.visualStyle = 'classic'}>Classic</button></div>
    </div>
    <div class="item music-appearance">
      <div><strong>Music accent</strong><span>Music uses round play buttons and its own color, separate from game Play.</span></div>
      <div class="music-colors" role="group" aria-label="Music accent color">
        {#each musicAccents as accent}<button class="music-swatch" data-nav style={`--swatch:${accent.value}`} aria-label={`${accent.name} music accent`} aria-pressed={app.musicAccent === accent.value} title={accent.name} onclick={() => app.musicAccent = accent.value}>{#if app.musicAccent === accent.value}<Icon name="check" size={17} />{/if}</button>{/each}
        <label class="custom-music-color">Custom<input type="color" data-nav aria-label="Custom music accent color" bind:value={app.musicAccent} /></label>
      </div>
    </div>
    <div class="item">
      <div><strong>Visual effects</strong><span>Balanced reduces GPU work. Full enables backdrop blur, grain and pointer tilt.</span></div>
      <div class="seg" data-nav-row>
        <button data-nav aria-pressed={app.visualEffects === 'balanced'} class:on={app.visualEffects === 'balanced'} onclick={() => (app.visualEffects = 'balanced')}>Balanced</button>
        <button data-nav aria-pressed={app.visualEffects === 'full'} class:on={app.visualEffects === 'full'} onclick={() => (app.visualEffects = 'full')}>Full</button>
      </div>
    </div>
    <div class="item">
      <div><strong>Reduce motion</strong><span>Turns off tilt and cross-fades</span></div>
      <button class="switch" class:on={app.reduceMotion} data-nav role="switch" aria-checked={app.reduceMotion} aria-label="Reduce motion" onclick={() => (app.reduceMotion = !app.reduceMotion)}><i></i></button>
    </div>
    <div class="item">
      <div><strong>UI sounds</strong><span>Move, select and back</span></div>
      <button class="switch" class:on={app.sounds} data-nav role="switch" aria-checked={app.sounds} aria-label="UI sounds" onclick={() => (app.sounds = !app.sounds)}><i></i></button>
    </div>
  </section>

  <section class="glass-panel" hidden={category !== 'games'}>
    <h2>Controller</h2>
    <div class="item">
      <div><strong>Last input</strong><span>Arrow keys, Enter and Esc work like a D-pad, A and B</span></div>
      <code class="input"><Icon name="controller" size={18} /> {app.lastInput}</code>
    </div>
  </section>

    </div>
  </div>
</div>

<style>
  .music-colors { display: flex; gap: 10px; flex-wrap: wrap; align-items: center; }
  .music-swatch { width: 36px; height: 36px; border: 3px solid transparent; border-radius: 50%; background: var(--swatch); color: #08120f; cursor: pointer; display: grid; place-items: center; }
  .music-swatch[aria-pressed='true'] { outline: 2px solid var(--text); outline-offset: 2px; }
  .custom-music-color { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text-soft); }
  .custom-music-color input { width: 38px; height: 36px; padding: 3px; border: 1px solid var(--line); border-radius: 8px; background: var(--field); cursor: pointer; }
  .settings {
    padding: var(--page-spacing) var(--gutter);
    max-width: 1400px;
    width:100%;
    margin:auto;
    display: grid;
    gap: 18px;
  }
  .settings-layout { display:grid; grid-template-columns:220px minmax(0,860px); gap:32px; align-items:start; }
  .settings-nav { display:grid; gap:6px; position:sticky; top:var(--sticky-top, 24px);max-height:calc(100dvh - var(--sticky-top, 24px) - var(--player-height, 0px) - 16px);overflow-y:auto; }
  .settings-nav button { text-align:left; border:0; border-radius:10px; padding:14px 16px; background:none; color:var(--text-soft); font:inherit; cursor:pointer; }
  .settings-nav button.on { background:var(--field-strong); color:var(--text); font-weight:700; }
  .settings-content { display:grid; gap:18px; min-width:0; }
  section[hidden] { display:none; }
  @media(max-width:900px) { .settings-layout { grid-template-columns:1fr; gap:18px; } .settings-nav { display:flex; flex-wrap:wrap; position:static;max-height:none; } }
  @media(max-width:640px) { .settings-nav { display:grid; grid-template-columns:1fr 1fr; gap:4px; } .settings-nav button { padding:11px 10px; font-size:14px; line-height:1.3; min-height:44px; } }
  h1 {
    font-size: var(--font-page-title);
    margin: 0 0 4px;
  }
  section {
    border-radius: 18px;
    padding: 18px 20px;
    display: grid;
    gap: 4px;
    justify-items: stretch;
    min-width: 0;
  }
  h2 {
    margin: 0 0 8px;
    font-size: var(--font-section-title);
    color: var(--text);
  }
  .item {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  .item > select { max-width: 100%; min-width: 0; }
  @media(max-width:1100px) { .item { align-items: flex-start; flex-direction: column; } .item > select { width:100%; } }
  .item:last-of-type {
    border-bottom: 0;
  }
  .row-actions {
    flex-wrap: wrap;
    max-width: 100%;
    display: flex;
    gap: 8px;
    flex: none;
  }
  .item > div:first-child {
    min-width: 0;
    flex: 1;
    overflow-wrap: anywhere;
    display: grid;
    gap: 2px;
  }
  .item span {
    color: var(--text-dim);
    font-size: 13px;
  }
  .hint {
    margin: 0 0 6px;
    color: var(--text-dim);
    font-size: 13px;
    max-width: 62ch;
  }
  .key {
    flex-wrap: wrap;
    align-items: flex-start;
  }
  .key > div:first-child {
    flex: 1 1 320px;
    min-width: 0;
  }
  @media(max-width:1100px) { .key > div:first-child { flex: none; } .key { gap: 10px; } }
  .key .status {
    font-weight: 600;
  }
  .key .status.set {
    color: var(--ok);
  }
  .key-edit {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
  }
  .key-edit input {
    width: 230px;
    max-width: 100%;
    box-sizing: border-box;
    padding: 8px 12px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .key-edit input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .switch {
    flex: none;
    width: 46px;
    height: 26px;
    border-radius: 999px;
    border: 0;
    background: var(--field-strong);
    position: relative;
    cursor: pointer;
    transition: background 200ms;
  }
  .switch::after { content: ''; position: absolute; inset: -9px 0; }
  .switch i {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--text);
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.3);
    transition: transform 220ms var(--ease);
  }
  .switch.on {
    background: var(--accent-fill);
  }
  .switch.on i {
    background: var(--accent-ink);
    transform: translateX(20px);
  }
  .seg {
    display: flex;
    flex-wrap: wrap;
    background: var(--field);
    border-radius: 12px;
    padding: 3px;
  }
  .seg button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    color: var(--text-dim);
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    padding: 7px 12px;
    border-radius: 9px;
    cursor: pointer;
  }
  .seg button.on {
    background: var(--accent-fill);
    color: var(--accent-ink);
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.2);
  }
  .input {
    display: inline-flex;
    gap: 8px;
    align-items: center;
    font-size: 13px;
    background: var(--field);
    padding: 6px 10px;
    border-radius: 8px;
  }

.metadata-coverage { padding-block: 12px; }
.metadata-coverage p { color: var(--text-soft); font-size: var(--font-small); line-height: 1.6; }
.metadata-coverage dl { display: grid; grid-template-columns: repeat(auto-fit,minmax(min(160px,100%),1fr)); gap: 12px; }
.metadata-coverage button { margin-top:10px;max-width:100%; }
.metadata-coverage dl div { padding: 12px; background: var(--field); border-radius: 8px; }
.metadata-coverage dt { color: var(--text-soft); font-size: var(--font-small); }
.metadata-coverage dd { margin: 6px 0 0; font-weight: 650; }
.metadata-coverage dd span { font-weight: 400; font-size: var(--font-caption); color: var(--text-dim); }
</style>
