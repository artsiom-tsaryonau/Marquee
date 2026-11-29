<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '../state.svelte';
  import type { PackageAction, PackageExported, PackageImportReport, PackageJobStatus } from '../api/contracts';
  import { asError } from '../api/core';
  import { bytes } from '../format';
  import Icon from './Icon.svelte';

  /** With an edition, export that game; without one, import a package. */
  let { editionId = null }: { editionId?: string | null } = $props();
  let job = $state<PackageJobStatus | null>(null);
  let starting = $state(false);
  let error = $state('');
  let chosen = $state('');
  let destination = $state('');
  let disposed = false;
  let polling = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  // One job runs at a time; show only the one this panel is about.
  const mine = $derived(job && (editionId ? job.action === 'export' && job.subject === editionId : job.action === 'inspect' || job.action === 'import') ? job : null);
  const exported = $derived(mine?.action === 'export' ? (mine.result as PackageExported | null) : null);
  const report = $derived(mine && mine.action !== 'export' ? (mine.result as PackageImportReport | null) : null);
  const busy = $derived(starting || !!job?.running);

  async function refresh() {
    if (disposed || polling) return;
    polling = true; clearTimeout(timer);
    try {
      const next = await app.api.packageJobStatus();
      if (disposed) return;
      const imported = job?.running && !next.running && next.action === 'import' && !next.error;
      job = next;
      if (!editionId && !chosen && next.action !== 'export' && next.subject) chosen = next.subject;
      if (imported) void app.refreshImportedGames();
      if (next.running) timer = setTimeout(() => void refresh(), 800);
    } catch (e) { if (!disposed) error = asError(e).message; }
    finally { polling = false; }
  }
  async function start(action: PackageAction, source: string, target?: string) {
    if (busy) return;
    starting = true; error = '';
    try { await app.api.packageJobStart(action, source, target); await refresh(); }
    catch (e) { if (!disposed) error = asError(e).message; }
    finally { if (!disposed) starting = false; }
  }
  async function choose(run: () => Promise<void>) {
    error = '';
    try { await run(); } catch (e) { error = asError(e).message; }
  }
  const exportGame = () => choose(async () => {
    const folder = await app.api.pickRoot('Choose a folder for the game package');
    if (folder && editionId) await start('export', editionId, folder);
  });
  const pickFile = () => choose(async () => {
    const path = await app.api.pickPackage();
    if (!path) return;
    chosen = path; destination = '';
    await start('inspect', path);
  });
  const pickDestination = () => choose(async () => {
    const folder = await app.api.pickRoot('Choose the library folder for this game');
    if (!folder) return;
    destination = folder;
    await start('inspect', chosen, folder);
  });
  onMount(() => { void refresh(); return () => { disposed = true; clearTimeout(timer); }; });
</script>

<section class="packages" class:glass-panel={!editionId} aria-label={editionId ? 'Export game package' : 'Import game package'}>
  {#if !editionId}
    <h3>Game packages</h3>
    <p>A <code>.marquee</code> file holds one prepared game and its updates. Saves, BIOS, keys and licences are not included. Import only packages you made or trust.</p>
    <div class="actions"><button class="btn glass small" data-nav disabled={busy} onclick={pickFile}><Icon name="folder" size={15} />Choose a package</button></div>
  {:else}
    <button class="btn glass small" data-nav disabled={busy} onclick={exportGame}><Icon name="share" size={16} />Export package</button>
  {/if}
  {#if mine?.running}<p role="status">{mine.action === 'export' ? 'Writing and hashing the package…' : mine.action === 'import' ? 'Unpacking and verifying the game…' : 'Reading the package…'} Keep Marquee open.</p>{/if}
  {#if error || mine?.error}<p class="error" role="alert">{error || mine?.error?.message}</p>{/if}
  {#if exported}<p role="status">Saved {bytes(exported.bytes)} to <code>{exported.package}</code></p>{/if}
  {#if !editionId && chosen}
    <p><code>{chosen}</code></p>
    {#if report}
      <p><strong>{report.title}</strong> · {report.platform} · {report.files} {report.files === 1 ? 'file' : 'files'} · {bytes(report.bytes)}</p>
      <ul>{#each report.creates as path (path)}<li><code>{path}</code></li>{/each}</ul>
      {#each report.warnings as warning (warning)}<p class="warning">{warning}</p>{/each}
      {#if report.imported}<p role="status">Imported. Every file matched its checksum.</p>{/if}
    {/if}
    {#if !report?.imported}
      <div class="actions">
        <button class="btn glass small" data-nav disabled={busy} onclick={pickDestination}>Choose destination folder</button>
        {#if report}<button class="btn primary small" data-nav disabled={busy} onclick={() => start('import', chosen, destination || undefined)}>Import game</button>{/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  .packages { display:grid; gap:10px; min-width:0; justify-items:start; }
  section.glass-panel { padding:20px; border-radius:12px; }
  h3 { margin:0; font-size:14px; }
  p, li { color:var(--text-dim); font-size:12px; line-height:1.6; margin:0; }
  ul { margin:0; padding-left:18px; }
  code { font-size:11px; color:var(--text-soft); overflow-wrap:anywhere; }
  .actions { display:flex; flex-wrap:wrap; gap:8px; }
  .warning { color:var(--warn); }
  .error { color:var(--danger); }
</style>
