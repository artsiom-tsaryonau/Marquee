<script lang="ts">
  import { app } from '../state.svelte';
  import { modal } from '../modal';
  import Icon from './Icon.svelte';
  import PreparationJobs from './PreparationJobs.svelte';
  import LocalTransfers from './LocalTransfers.svelte';
  let draft = $state('');
  let error = $state('');
  async function browse() {
    try { app.queueArchives(await app.api.pickArchives()); }
    catch (err) { error = (err as Error).message; }
  }
  function addPaths() { app.queueArchives(draft.split('\n')); draft = ''; }
</script>

{#if app.intakeOpen}
  <div class="scrim" data-modal-dismiss role="presentation" onclick={() => (app.intakeOpen = false)}></div>
  <div class="dialog glass-panel" role="dialog" aria-modal="true" aria-labelledby="archive-title" use:modal={() => (app.intakeOpen = false)}>
    <header><div><h2 id="archive-title">Downloads and game archives</h2><p>Manage local transfers and companion downloads, and prepare archives with a saved review. To add games straight away, use Add games.</p></div><button class="btn glass small" data-nav aria-label="Close archive import" onclick={() => (app.intakeOpen = false)}><Icon name="x" /></button></header>
    <div class="body">
      <LocalTransfers />
      {#if app.api.kind === 'desktop'}<p>Choose archives to prepare. Review the selection before importing.</p>{:else}<p>Enter paths on the computer running Marquee. Browser uploads and files on another computer are not supported.</p>{/if}
      <form onsubmit={(event) => { event.preventDefault(); addPaths(); }}>
        <label>Archive paths · one per line<textarea data-nav rows="3" placeholder="/home/you/Downloads/Game.zip" bind:value={draft}></textarea></label>
        <div class="actions"><button class="btn glass small" data-nav type="button" onclick={browse}><Icon name="folder" size={16} />{app.api.kind === 'desktop' ? 'Choose archives' : 'Enter a host path'}</button><button class="btn glass small" data-nav disabled={!draft.trim()}>Add paths</button></div>
      </form>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if app.intakePaths.length}
        <h3>Selected archives · {app.intakePaths.length}</h3>
        <ul class="selection">{#each app.intakePaths as path (path)}<li><span>{path}</span><button class="btn glass small" data-nav aria-label={`Remove ${path}`} onclick={() => (app.intakePaths = app.intakePaths.filter((p) => p !== path))}><Icon name="x" size={14} /></button></li>{/each}</ul>
      {/if}
      <PreparationJobs paths={app.intakePaths} />
    </div>
  </div>
{/if}

<style>
  .scrim { position:fixed; inset:0; z-index:40; background:rgb(0 0 0 / .65); backdrop-filter:var(--overlay-filter); }
  .dialog { position:fixed; top:5vh; left:50%; transform:translateX(-50%); width:min(800px,calc(100% - 32px)); max-height:90vh; overflow:auto; z-index:41; border-radius:20px; background:var(--surface-strong); }
  header { display:flex; gap:20px; align-items:start; padding:24px; border-bottom:1px solid var(--line); } header .btn { margin-left:auto; }
  h2 { margin:0 0 10px; font-size:26px; } h3 { margin:0; font-size:16px; overflow-wrap:anywhere; }
  p { margin:0; color:var(--text-soft); font-size:13px; line-height:1.6; } .body { display:grid; gap:16px; padding:24px; }
  form, label { display:grid; gap:10px; font-size:14px; } textarea { font:inherit; resize:vertical; background:var(--field); border:1px solid var(--line); color:var(--text); border-radius:10px; padding:12px; width:100%; }
  .actions { display:flex; flex-wrap:wrap; gap:8px; }
  .selection { display:grid; gap:8px; list-style:none; margin:0; padding:0; max-height:220px; overflow:auto; } .selection li { display:flex; align-items:center; gap:10px; } .selection span { flex:1; overflow-wrap:anywhere; font-size:13px; color:var(--text-soft); }
  .error { color:var(--bad); }
</style>
