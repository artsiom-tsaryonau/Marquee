<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '../state.svelte';
  import { addable, type AddItem } from '../addGames.svelte';
  import type { AddPlan } from '../api/contracts';
  import { modal } from '../modal';
  import { systemLabel } from '../labels';
  import Icon from './Icon.svelte';

  const flow = app.adds;
  let draft = $state('');
  let error = $state('');
  let listening = true;

  const routes: Record<AddPlan['route'], string> = {
    unpack: 'Unpack archive',
    copy_game: 'Copy game folder',
    copy_files: 'Copy game files',
    import_package: 'Import game package',
    install_ps3: 'Install into RPCS3',
    unpack_pkg: 'Unpack package',
    xbox360_arcade: 'Add Xbox 360 Arcade game',
    in_library: 'Already in your library',
    refused: 'Cannot be added',
    unknown: 'Not recognised as a game',
  };
  const states = { ready: '', adding: 'Adding…', added: 'Added', failed: 'Not added' };

  const size = (bytes: number) => !bytes ? '' : bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : bytes >= 1e6 ? `${Math.round(bytes / 1e6)} MB` : `${Math.max(1, Math.round(bytes / 1e3))} KB`;
  const nameOf = (path: string) => path.split('/').filter(Boolean).at(-1) ?? path;
  const details = (item: AddItem) => [routes[item.plan.route], item.plan.system ? systemLabel(item.plan.system) : '', item.plan.id ?? '', size(item.plan.bytes)].filter(Boolean).join(' · ');

  const needsText = (plan: AddPlan) => plan.setup.map((need) => `${need.name} (${need.automatic ? 'set up automatically after adding' : 'you add this yourself'})`).join(', ');

  async function choose(pick: () => Promise<string[]>) {
    error = '';
    try { await flow.check(await pick()); }
    catch (err) { error = (err as Error).message; }
  }
  const chooseFiles = () => choose(() => app.api.pickGameFiles());
  const chooseFolder = () => choose(async () => {
    const folder = await app.api.pickRoot('Add a game folder, or a folder of downloads');
    return folder ? [folder] : [];
  });
  function checkTyped() { const paths = draft.split('\n'); draft = ''; void flow.check(paths); }
  function browserDrop(event: DragEvent) {
    if (!event.dataTransfer?.types.includes('Files')) return;
    event.preventDefault();
    if (app.api.kind === 'web') {
      flow.open = true;
      error = 'A browser cannot tell Marquee where a dropped file is. Enter its full path on the computer running Marquee.';
    }
  }
  onMount(() => {
    let stop = () => {};
    void app.api.onFileDrop((paths) => { if (listening) void flow.check(paths); }).then((unlisten) => {
      if (!listening) unlisten(); else stop = unlisten;
    }).catch(() => { /* Choosing files still works without drag and drop. */ });
    return () => { listening = false; stop(); };
  });
  const close = () => (flow.open = false);
  // What can be added comes first; the order within each group (and of adding) stays.
  const listed = $derived([...flow.items].sort((a, b) => Number(!addable(a.plan) && a.status === 'ready') - Number(!addable(b.plan) && b.status === 'ready')));
</script>

<svelte:window ondragover={(event) => { if (event.dataTransfer?.types.includes('Files')) event.preventDefault(); }} ondrop={browserDrop} />

{#if flow.open}
  <div class="scrim" data-modal-dismiss role="presentation" onclick={close}></div>
  <div class="dialog glass-panel" role="dialog" aria-modal="true" aria-labelledby="add-title" use:modal={close}>
    <header>
      <div><h2 id="add-title">Add games</h2><p>Marquee first shows what each file or folder is. Nothing is changed until you add it.</p></div>
      <button class="btn glass small" data-nav aria-label="Close Add games" onclick={close}><Icon name="x" /></button>
    </header>
    <div class="body">
      {#if app.api.kind === 'desktop'}
        <div class="actions">
          <button class="btn primary small" data-nav disabled={flow.adding} onclick={chooseFiles}><Icon name="plus" size={16} /> Choose files</button>
          <button class="btn glass small" data-nav disabled={flow.adding} onclick={chooseFolder}><Icon name="folder" size={16} /> Choose a folder</button>
          <span class="hint">or drop them onto this window</span>
        </div>
      {/if}
      <details open={app.api.kind === 'web'}>
        <summary data-nav>{app.api.kind === 'web' ? 'Paths on the computer running Marquee' : 'Type paths instead'}</summary>
        <form onsubmit={(event) => { event.preventDefault(); checkTyped(); }}>
          <label>One file or folder per line<textarea data-nav rows="2" placeholder="/home/you/Downloads" bind:value={draft} disabled={flow.adding}></textarea></label>
          <div class="actions"><button class="btn glass small" data-nav disabled={flow.adding || !draft.trim()}>Check</button></div>
        </form>
      </details>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#each flow.problems as problem (problem.path)}<p class="error" role="alert">{problem.path}: {problem.error}</p>{/each}
      {#if flow.checking || flow.adding}<p role="status">{flow.progress || 'Working…'}{flow.adding ? ' You can close this window; the import carries on.' : ' Large archives can take a while.'}</p>{:else if flow.progress}<p role="status">{flow.progress}</p>{/if}
      {#if flow.scanError}<div class="actions"><p class="error" role="alert">The files were processed, but the library could not be refreshed: {flow.scanError}</p><button class="btn glass small" data-nav disabled={flow.adding} onclick={() => flow.rescan()}>Retry library scan</button></div>{/if}
      {#if flow.items.length}
        <ul aria-label="What was found">
          {#each listed as item (item.plan.path)}
            <li class:muted={!addable(item.plan)} class:failed={item.status === 'failed' || item.plan.route === 'refused'}>
              <label class="pick">
                <input type="checkbox" data-nav checked={item.selected} disabled={flow.adding || !addable(item.plan) || item.status === 'added'} onchange={(event) => flow.toggle(item.plan.path, event.currentTarget.checked)} />
                <span class="text">
                  <strong>{item.plan.title ?? nameOf(item.plan.path)}</strong>
                  <span>{details(item)}</span>
                  {#if item.plan.title}<span>{nameOf(item.plan.path)}</span>{/if}
                  {#if item.message}<span class="outcome">{item.status === 'failed' ? `${states.failed}: ` : ''}{item.message}</span>{:else if item.status !== 'ready'}<span class="outcome">{states[item.status]}</span>{:else if item.plan.note}<span>{item.plan.note}</span>{/if}
                  {#if item.plan.needs_confirmation && item.status === 'ready'}<span class="warn">Tick to allow the installer to run.</span>{/if}
                  {#if item.status === 'ready' && item.plan.setup.length}<span class="warn">Also needs: {needsText(item.plan)}</span>{/if}
                  {#if item.setupKey && app.setup.states[item.setupKey]}<span class="warn" role="status">{app.setup.states[item.setupKey].message}</span>{/if}
                </span>
              </label>
              <button class="btn glass small" data-nav disabled={flow.adding} aria-label={`Remove ${nameOf(item.plan.path)} from the list`} onclick={() => flow.remove(item.plan.path)}><Icon name="x" size={14} /></button>
            </li>
          {/each}
        </ul>
        {#if flow.chosen.some((item) => item.plan.route === 'unpack')}
          <label class="check"><input type="checkbox" data-nav bind:checked={flow.deleteSources} disabled={flow.adding} /> Delete each archive after it has unpacked and its files were checked. Originals are kept unless you tick this.</label>
        {/if}
        <div class="actions">
          <button class="btn primary" data-nav disabled={flow.adding || flow.checking || !flow.chosen.length} onclick={() => flow.addSelected()}>{flow.adding ? 'Adding…' : flow.chosen.length ? `Add ${flow.chosen.length} ${flow.chosen.length === 1 ? 'item' : 'items'}` : 'Nothing selected to add'}</button>
          <button class="btn glass small" data-nav disabled={flow.adding || flow.checking} onclick={() => flow.clear()}>Clear list</button>
        </div>
      {/if}
      <p class="hint">BIOS and firmware are imported in Tools. Windows games are added from the Windows games panel.</p>
    </div>
  </div>
{/if}

<style>
  .scrim { position:fixed; inset:0; z-index:40; background:rgb(0 0 0 / .65); backdrop-filter:var(--overlay-filter); }
  .dialog { position:fixed; top:5vh; left:50%; transform:translateX(-50%); width:min(820px,calc(100% - 32px)); max-height:90vh; overflow:auto; z-index:41; border-radius:20px; background:var(--surface-strong); }
  header { display:flex; gap:20px; align-items:start; padding:24px; border-bottom:1px solid var(--line); } header .btn { margin-left:auto; }
  h2 { margin:0 0 10px; font-size:26px; }
  p { margin:0; color:var(--text-soft); font-size:13px; line-height:1.6; overflow-wrap:anywhere; } .body { display:grid; gap:16px; padding:24px; }
  form, form label { display:grid; gap:10px; font-size:14px; } form { padding-top:6px; }
  textarea { font:inherit; resize:vertical; background:var(--field); border:1px solid var(--line); color:var(--text); border-radius:10px; padding:12px; width:100%; }
  .actions { display:flex; flex-wrap:wrap; align-items:center; gap:8px; }
  ul { display:grid; gap:8px; list-style:none; margin:0; padding:0; }
  li { display:flex; align-items:start; gap:10px; padding:12px 14px; border:1px solid var(--line); border-radius:12px; }
  li.muted strong { color:var(--text-soft); } li.failed { border-color:var(--bad); }
  .pick { display:flex; gap:12px; align-items:start; flex:1; min-width:0; } .pick input { margin-top:3px; }
  .text { display:grid; gap:3px; min-width:0; overflow-wrap:anywhere; font-size:13px; line-height:1.5; color:var(--text-soft); }
  .text strong { color:var(--text); font-size:15px; } .text .outcome { color:var(--text); } .warn { color:var(--text); }
  .check { display:flex; gap:10px; align-items:start; font-size:13px; color:var(--text-soft); line-height:1.6; }
  .hint { font-size:12px; color:var(--text-soft); } .error { color:var(--bad); }
  details { font-size:13px; } summary { cursor:pointer; padding:6px 0; }
</style>
