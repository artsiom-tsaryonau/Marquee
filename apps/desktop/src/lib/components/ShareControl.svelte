<script lang="ts">
  import { app } from '../state.svelte';
  import { transferLine } from '../format';
  import Icon from './Icon.svelte';
  import TransferLink from './TransferLink.svelte';
  /** Sends a game or film to the owner's other devices. `start` shares it. */
  let { id, start }:{ id: string; start: () => Promise<void> } = $props();
  const share = $derived(app.transferFor(id));
</script>

{#if app.torrentsOn && app.torrentSettings.seeding}
<div class="share">
  {#if !share || !share.info_hash && share.state==='error'}
    <button class="btn glass" data-nav disabled={app.shareBusy[id]} onclick={start}><Icon name="share" />{app.shareBusy[id]?'Preparing share…':share?'Retry sharing':'Share'}</button>
  {:else}
    <p class="transfer-status" role="status">{transferLine(share)}</p>
    {#if share.link}<TransferLink link={share.link}/>{/if}
    {#if share.info_hash}
      {#if ['paused','error'].includes(share.state)}<button class="btn glass small" data-nav disabled={!!app.transferBusy[share.info_hash]} onclick={()=>app.pauseTransfer(share,false)}>{share.state==='error'?'Retry sharing':'Resume sharing'}</button>{/if}
      <button class="btn glass" data-nav disabled={!!app.transferBusy[share.info_hash]} onclick={() => app.stopTransfer(share)}><Icon name="x" /> Stop sharing</button>
      {#if app.transferActionErrors[share.info_hash]}<p class="transfer-status" role="alert">{app.transferActionErrors[share.info_hash]}</p>{/if}
    {/if}
  {/if}
  {#if app.shareErrors[id] || share?.state==='error'}<p class="transfer-status" role="alert">{app.shareErrors[id]||share?.error}</p>{/if}
</div>
{/if}

<style>
  .share { display: flex; flex-wrap: wrap; align-items: start; gap: 10px; min-width: 0; }
  p { margin: 0; align-self: center; overflow-wrap: anywhere; }
</style>
