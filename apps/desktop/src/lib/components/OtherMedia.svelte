<script lang="ts">
  import { app } from '../state.svelte';
  import { mediaElsewhere } from '../computers';
  import type { SharedMedia } from '../api/contracts';
  let { kind, query = '' }: { kind: 'films' | 'albums'; query?: string } = $props();

  let shared = $state.raw<SharedMedia | null>(null);
  let visible = $state(50);
  // Again when a computer came, went or has something new.
  $effect(() => { void app.computersRevision; void app.api.computersMedia().then((next) => { shared = next; }).catch(() => {}); });
  const rows = $derived(shared ? mediaElsewhere(shared, kind, query) : []);
</script>

{#if rows.length}
  <section class="other" aria-labelledby={`other-${kind}`}>
    <h3 id={`other-${kind}`}>On your other computers</h3>
    <ul>
      {#each rows.slice(0, visible) as row (row.key)}<li><strong>{row.title}</strong><span>{row.detail}</span><span>{row.where}</span></li>{/each}
    </ul>
    {#if rows.length > visible}<button class="btn glass small" data-nav onclick={() => visible += 50}>Show more · {visible} of {rows.length}</button>{/if}
  </section>
{/if}

<style>
  .other { display: grid; gap: 10px; min-width: 0; margin-top: 16px; }
  h3 { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  li { display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 2fr); gap: 4px 16px; padding: 10px 14px; border: 1px solid var(--line); border-radius: 8px; font-size: var(--font-small); overflow-wrap: anywhere; }
  span { color: var(--text-soft); }
  button { justify-self: center; }
  @media (max-width: 640px) { li { grid-template-columns: minmax(0, 1fr); } }
</style>
