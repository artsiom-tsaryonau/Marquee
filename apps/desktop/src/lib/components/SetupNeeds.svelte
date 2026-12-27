<script lang="ts">
  import { app } from '../state.svelte';
  import { setupKey, SetupLookup } from '../setup.svelte';

  let { editionId }: { editionId: string } = $props();
  const lookup = new SetupLookup();
  const setup = $derived(lookup.value);
  const key = $derived(setup ? setupKey(setup.system, setup.title_id) : '');
  const job = $derived(key ? app.setup.states[key] : undefined);
  const missing = $derived(setup?.needs.filter((need) => !need.ready) ?? []);
  const automatic = $derived(missing.some((need) => need.automatic));

  // Look again when the game changes and when its setup ends.
  $effect(() => {
    const id = editionId;
    void app.setupRevision;
    void lookup.load(app.api, id);
    return () => lookup.cancel();
  });
</script>

{#if lookup.loading || lookup.error || missing.length || job}
  <section class="setup glass-panel" aria-label="Game setup">
    {#if lookup.loading}<p role="status">Checking game setup…</p>{/if}
    {#if lookup.error}<p role="alert" class="failed">Could not check game setup: {lookup.error}</p><button class="btn glass small" data-nav disabled={lookup.loading} onclick={() => lookup.load(app.api, editionId)}>Retry setup check</button>{/if}
    {#if missing.length}
      <strong>{missing.some((need) => need.required) ? 'Needed before this game plays properly' : 'Optional for this game'}</strong>
      <ul>{#each missing as need (need.id)}<li><span>{need.name}{need.required ? '' : ' (optional)'}</span><small>{need.why}{need.automatic ? '' : ' You add this yourself.'}</small></li>{/each}</ul>
    {/if}
    {#if job}<p role="status" class:failed={job.state === 'failed'}>{job.message}</p>{/if}
    {#if app.linuxOnly}<small>Marquee sets up emulators on Linux only for now.</small>
    {:else if setup && automatic}
      <button class="btn primary small" data-nav disabled={lookup.loading || !!lookup.error || app.setup.busy(key)} onclick={() => app.setup.request(setup!.system, setup!.title_id)}>{app.setup.busy(key) ? 'Setting up…' : 'Set up now'}</button>
      <small>Building an emulator can take 10 minutes or more and downloads its source.</small>
    {/if}
  </section>
{/if}

<style>
  .setup { display:grid; gap:10px; padding:14px; border-radius:12px; font-size:13px; justify-items:start; }
  ul { display:grid; gap:8px; list-style:none; margin:0; padding:0; } li { display:grid; gap:2px; }
  small, p { color:var(--text-soft); line-height:1.5; margin:0; } .failed { color:var(--bad); overflow-wrap:anywhere; }
</style>
