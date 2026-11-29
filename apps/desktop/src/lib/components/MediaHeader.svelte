<script lang="ts">
  import type { Snippet } from 'svelte';
  let { eyebrow, title, description, children }: { eyebrow: string; title: string; description: string; children: Snippet } = $props();
</script>

<header>
  <div><span class="eyebrow">{eyebrow}</span><h2>{title}</h2><p>{description}</p></div>
  <div class="actions">{@render children()}</div>
</header>

<style>
  header { display: flex; align-items: center; justify-content: space-between; gap: 22px; flex-wrap: wrap; }
  .eyebrow { color: var(--text-dim); font-size: var(--font-caption); letter-spacing: .06em; }
  h2 { margin: 8px 0; font-size: var(--font-page-title); }
  p { margin: 8px 0; color: var(--text-soft); font-size: 1rem; line-height: 1.65; }
  .actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  :global(:root) .actions :global(.btn) { height: var(--music-control-size); box-sizing: border-box; }
  :global(:root) .actions :global(.btn.primary) { color: var(--music-ink); background: var(--music-accent); box-shadow: none; border-radius: 24px; }
</style>
