<script lang="ts">
  import Icon from './Icon.svelte';
  let { value = $bindable(''), placeholder, label }: { value?: string; placeholder: string; label: string } = $props();
</script>

<label><Icon name="search" size={18}/><input data-nav type="search" bind:value placeholder={placeholder} aria-label={label}/></label>

<style>
  label { display: flex; align-items: center; gap: 10px; padding: 0 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--field); color: var(--text-soft); font-size: var(--font-small); }
  input { flex: 1; width: 100%; min-width: 0; padding: 11px 0; border: 0; background: transparent; color: var(--text); font: inherit; }
  input:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
</style>
