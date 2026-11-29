<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '../state.svelte';
  import type { GameProton } from '../api/contracts';
  import { asError } from '../api/core';

  let { editionId }: { editionId: string } = $props();
  let choice = $state<GameProton | null>(null);
  let error = $state('');
  let busy = $state(false);

  async function change(proton: string) {
    if (!choice || proton === choice.proton || busy) return;
    busy = true; error = '';
    try { choice = await app.api.windowsSetGameProton(editionId, proton); }
    catch (e) { error = asError(e).message; }
    finally { busy = false; }
  }
  onMount(() => void app.api.windowsGameProton(editionId).then(c => (choice = c)).catch(e => (error = asError(e).message)));
</script>

<details class="proton">
  <summary data-nav>Proton{choice ? ` · ${choice.proton}` : ''}</summary>
  <p>Marquee picks this by itself. If a game that has never run fails to start, it tries another build the next time you press Play. Change it here only to override that.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if choice}
    <select data-nav aria-label="Proton build" value={choice.proton} disabled={busy} onchange={e => change(e.currentTarget.value)}>
      {#each choice.builds as build (build)}<option value={build}>{build}</option>{/each}
    </select>
    {#if choice.shared_with}<p>This game shares its Windows folder with {choice.shared_with} other {choice.shared_with === 1 ? 'game' : 'games'}. Another Proton gets it a new folder, so saves kept in the old one do not move with it. Choosing the old build again does not switch back to the old folder.</p>{/if}
    <p><code>{choice.prefix}</code></p>
  {/if}
</details>

<style>
  .proton { display:grid; gap:8px; margin-top:14px; font-size:12px; color:var(--text-soft); }
  summary { cursor:pointer; padding:6px 0; }
  p { margin:6px 0; color:var(--text-dim); line-height:1.6; overflow-wrap:anywhere; }
  code { font-size:11px; }
  .error { color:var(--danger); }
</style>
