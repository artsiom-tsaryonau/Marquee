<script lang="ts">
  import { tick } from 'svelte';
  import { app } from '../state.svelte';
  let { link }:{link:string}=$props();
  let expanded=$state(false);let failed=$state(false);let copying=$state(false);
  let field=$state<HTMLTextAreaElement>();
  async function copy(){if(copying)return;copying=true;try{failed=!await app.copyTransferLink({link});if(failed){expanded=true;await tick();field?.focus();field?.select();}}finally{copying=false;}}
</script>
<div class="share-link">
  <button class="btn glass small" data-nav disabled={copying} onclick={copy}>{copying?'Copying…':'Copy link'}</button>
  <details bind:open={expanded}><summary data-nav>Share link</summary><label>Copy to the receiving Marquee device<textarea bind:this={field} data-nav readonly value={link} rows="3" onfocus={event=>event.currentTarget.select()}></textarea></label>{#if failed}<p role="status">Clipboard access is unavailable. Copy the selected link manually.</p>{/if}</details>
</div>
<style>
  .share-link {display:flex;flex-wrap:wrap;align-items:start;gap:10px;min-width:0;max-width:100%;}
  details {min-width:0;flex:1 1 160px;font-size:var(--font-small);}
  summary {padding:10px 0;cursor:pointer;}label{display:grid;gap:8px;}
  textarea{box-sizing:border-box;width:100%;max-width:100%;min-width:0;resize:vertical;border:1px solid var(--line);background:var(--field);color:var(--text);border-radius:8px;padding:10px;font:inherit;overflow-wrap:anywhere;}
  p{font-size:var(--font-caption);color:var(--text-soft);line-height:1.5;}
</style>
