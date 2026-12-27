<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '../state.svelte';
  import type { DownloadReport, WindowsStatus } from '../api/contracts';
  import { asError } from '../api/core';
  import { pathParts } from '../format';
  import Icon from './Icon.svelte';

  let status = $state<WindowsStatus | null>(null);
  let report = $state<DownloadReport | null>(null);
  let busy = $state('');
  let error = $state('');
  let notice = $state('');
  let exe = $state('');
  let name = $state('');
  let proton = $state('');

  async function load() {
    status = await app.api.windowsStatus();
    if (!status.protons.includes(proton)) {
      // The newest GE-Proton is what new games use unless another is chosen.
      proton = status.protons.filter(p => p.startsWith('GE-Proton')).at(-1) ?? status.protons.at(-1) ?? '';
    }
  }
  async function run(what: string, job: () => Promise<void>) {
    if (busy) return;
    busy = what; error = ''; notice = '';
    try { await job(); await load(); }
    catch (e) { error = asError(e).message; }
    finally { busy = ''; }
  }
  async function check() {
    report = await app.api.windowsCheckDownloads();
    const found = report.windows.length + report.renpy.length;
    notice = found ? `Added ${found} ${found === 1 ? 'game' : 'games'}.` : 'No new games. A folder changed in the last minute waits for the next check.';
    if (found) await app.refreshImportedGames();
  }
  const watch = () => run('Looking for games…', async () => {
    const folder = await app.api.pickRoot(app.linuxOnly ? 'Choose the folder that holds your installed games' : 'Choose a folder you download games into');
    if (!folder) return;
    await app.api.windowsWatch(folder, true);
    await check();
  });
  const addFolder = () => run('Reading the folder…', async () => {
    const folder = await app.api.pickRoot('Choose the folder of one game or its installer');
    if (!folder) return;
    const added = await app.api.windowsAddFolder(folder);
    const names = added.names.join(', ');
    notice = added.known ? `${names} is in your library already.` : added.installed ? `Added ${names}.` : `Listed ${names} as not installed.`;
    await app.refreshImportedGames();
  });
  const choose = () => run('', async () => {
    const path = await app.api.pickExecutable();
    if (!path) return;
    exe = path;
    const parts = pathParts(path);
    const stem = parts.at(-1)?.replace(/\.exe$/i, '') ?? '';
    // "Game.exe" says nothing; the folder usually does.
    name = /^(game|start|launcher|nw|player)$/i.test(stem) ? parts.at(-2) ?? stem : stem;
  });
  const add = () => run('Adding the game…', async () => {
    await app.api.windowsAdd(exe, name.trim(), proton);
    notice = `Added ${name.trim()}.`;
    exe = ''; name = '';
    await app.refreshImportedGames();
  });
  onMount(() => void load().catch(e => (error = asError(e).message)));
</script>

<section class="glass-panel windows" aria-label="Windows and Ren'Py games">
  <h2>Windows and Ren'Py games</h2>
  {#if app.linuxOnly}<p>Choose a folder that holds your installed games, one folder per game. They are listed where they are; nothing is copied, installed or started until you press Play.</p>
  {:else}<p>Marquee runs Windows games with its own Proton. Games you unpack into a watched folder appear by themselves; Ren'Py games with a Linux script run natively. These games are not sandboxed.</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if busy}<p role="status">{busy}</p>{:else if notice}<p role="status">{notice}</p>{/if}
  <h3>{app.linuxOnly ? 'Game folders' : 'Watched download folders'}</h3>
  {#each status?.watched ?? [] as folder (folder)}
    <div class="row"><code>{folder}</code><button class="btn glass small" data-nav disabled={!!busy} onclick={() => run('', async () => { await app.api.windowsWatch(folder, false); })}>Stop watching</button></div>
  {:else}<p>No folder is watched yet.</p>{/each}
  <div class="actions">
    <button class="btn glass small" data-nav disabled={!!busy} onclick={watch}><Icon name="folder" size={15} />{app.linuxOnly ? 'Add a game folder' : 'Watch a folder'}</button>
    {#if app.linuxOnly}<button class="btn glass small" data-nav disabled={!!busy} title="An installer is listed as not installed; it is not started" onclick={addFolder}><Icon name="plus" size={15} />Add one game or installer</button>{/if}
    {#if status?.watched.length}<button class="btn glass small" data-nav disabled={!!busy} onclick={() => run('Looking for games…', check)}><Icon name="refresh" size={15} />Check now</button>{/if}
  </div>
  {#if report?.unclear.length}
    <h3>Needs your choice</h3>
    <p>Marquee does not guess which program starts these. Add the right one below.</p>
    <ul>{#each report.unclear as line (line)}<li>{line}</li>{/each}</ul>
  {/if}
  {#if !app.linuxOnly}<h3>Add one program</h3>
  <div class="actions"><button class="btn glass small" data-nav disabled={!!busy} onclick={choose}>Choose a Windows program</button></div>
  {#if exe}
    <form onsubmit={(event) => { event.preventDefault(); void add(); }}>
      <code>{exe}</code>
      <label>Name <input data-nav bind:value={name} required /></label>
      <label>Proton <select data-nav bind:value={proton}>{#each status?.protons ?? [] as build}<option value={build}>{build}</option>{/each}</select></label>
      <button class="btn primary small" data-nav disabled={!!busy || !name.trim() || !proton}>Add game</button>
    </form>
  {/if}{/if}
</section>

<style>
  .windows { display:grid; gap:10px; min-width:0; padding:20px; border-radius:12px; }
  h2 { margin:0; font-size:var(--font-section-title); }
  h3 { margin:8px 0 0; font-size:13px; }
  p, li { color:var(--text-dim); font-size:12px; line-height:1.6; margin:0; overflow-wrap:anywhere; }
  code { font-size:11px; color:var(--text-soft); overflow-wrap:anywhere; }
  .row { display:flex; justify-content:space-between; align-items:center; gap:12px; flex-wrap:wrap; }
  .actions { display:flex; flex-wrap:wrap; gap:8px; }
  form { display:grid; gap:10px; justify-items:start; }
  label { display:grid; gap:4px; font-size:12px; color:var(--text-soft); }
  .error { color:var(--danger); }
</style>
