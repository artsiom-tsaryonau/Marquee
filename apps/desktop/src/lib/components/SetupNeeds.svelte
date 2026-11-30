<script lang="ts">
  import { app } from '../state.svelte';
  import { setupKey } from '../setup.svelte';
  import type { GameSetup } from '../api/contracts';

  let { editionId }: { editionId: string } = $props();
  let setup = $state<GameSetup | null>(null);
  const key = $derived(setup ? setupKey(setup.system, setup.title_id) : '');
  const job = $derived(key ? app.setup.states[key] : undefined);
  const missing = $derived(setup?.needs.filter((need) => !need.ready) ?? []);
  const automatic = $derived(missing.some((need) => need.automatic));

  // Look again when the game changes and when its setup ends.
  $effect(() => {
    const id = editionId;
    void app.setupRevision;
    let current = true;
    app.api.editionSetup(id).then((found) => { if (current) setup = found; }).catch(() => { if (current) setup = null; });
    return () => { current = false; };
  });
</script>

{#if missing.length || job}
  <section class="setup glass-panel" aria-label="Game setup">
    {#if missing.length}
      <strong>{missing.some((need) => need.required) ? 'Needed before this game plays properly' : 'Optional for this game'}</strong>
      <ul>{#each missing as need (need.id)}<li><span>{need.name}{need.required ? '' : ' (optional)'}</span><small>{need.why}{need.automatic ? '' : ' You add this yourself.'}</small></li>{/each}</ul>
    {/if}
    {#if job}<p role="status" class:failed={job.state === 'failed'}>{job.message}</p>{/if}
    {#if setup && automatic}
      <button class="btn primary small" data-nav disabled={app.setup.busy(key)} onclick={() => app.setup.request(setup!.system, setup!.title_id)}>{app.setup.busy(key) ? 'Setting up…' : 'Set up now'}</button>
      <small>Building an emulator can take 10 minutes or more and downloads its source.</small>
    {/if}
  </section>
{/if}

<style>
  .setup { display:grid; gap:10px; padding:14px; border-radius:12px; font-size:13px; justify-items:start; }
  ul { display:grid; gap:8px; list-style:none; margin:0; padding:0; } li { display:grid; gap:2px; }
  small, p { color:var(--text-soft); line-height:1.5; margin:0; } .failed { color:var(--bad); overflow-wrap:anywhere; }
</style>
