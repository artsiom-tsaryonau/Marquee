<script lang="ts">
  import { app } from '../state.svelte';
  const authorization = $derived(app.loadErrorCode === 'UNAUTHORIZED');
</script>

<main class="connection">
  <section class="glass-panel" aria-labelledby="connection-title">
    <span class="brand">MARQUEE</span>
    <h1 id="connection-title">{authorization ? 'Connect to your Marquee library' : 'Could not connect to Marquee'}</h1>
    {#if authorization}
      <p>This browser needs your library’s access link. Opening the address without its key does not connect to your games.</p>
    {:else}<p role="alert">{app.loadError ?? 'The library could not be loaded.'}</p>{/if}
    <ol>
      <li>Start desktop and browser access together with <code>./scripts/run.sh both</code>. Close an existing standalone-only window first.</li>
      <li>In Marquee, open <strong>Settings → Local sharing → Web access</strong> and choose <strong>Copy address</strong>.</li>
      <li>Paste the complete address ending in <code>#token=…</code> into this browser on the same computer.</li>
    </ol>
    <p class="hint">For browser access without a desktop window, run <code>./scripts/run.sh web</code> and open the full address printed in the terminal. Keep the access link private.</p>
    <button class="btn primary" data-nav onclick={() => app.boot()}>Try again</button>
  </section>
</main>

<style>
  .connection { display: grid; place-items: center; min-height: 100dvh; padding: 24px; }
  section { width: min(100%, 680px); padding: clamp(24px, 4vw, 48px); border-radius: 16px; background: var(--surface-strong); }
  .brand { font-weight: 800; letter-spacing: .16em; color: var(--accent); }
  h1 { margin: 18px 0; font-size: var(--font-page-title); }
  p, li { color: var(--text-soft); line-height: 1.7; overflow-wrap: anywhere; }
  ol { padding-left: 24px; } li { margin-block: 14px; }
  code { font-size: .9em; padding: 2px 5px; border-radius: 4px; background: var(--field); }
  .hint { font-size: var(--font-small); margin: 24px 0; }
</style>
