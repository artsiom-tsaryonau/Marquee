<script lang="ts">
  import Icon from './Icon.svelte';
  let { value = $bindable(''), placeholder, label }: { value?: string; placeholder: string; label: string } = $props();
  let input: HTMLInputElement | undefined = $state();
  function clearSearch() { value = ''; input?.focus(); }
</script>

<div class="search">
  <label><Icon name="search" size={18}/><input bind:this={input} data-nav type="search" bind:value placeholder={placeholder} aria-label={label}/></label>
  {#if value}<button type="button" data-nav aria-label={`Clear ${label.toLocaleLowerCase()}`} title="Clear search" onclick={clearSearch}><Icon name="x" size={18}/></button>{/if}
</div>

<style>
  .search { display: flex; align-items: center; gap: 8px; padding: 0 8px 0 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--field); color: var(--text-soft); font-size: var(--font-small); }
  label { display: flex; flex: 1; align-items: center; gap: 10px; min-width: 0; }
  button { display: grid; place-items: center; flex: none; width: 40px; min-height: 40px; padding: 0; border: 0; border-radius: 6px; background: transparent; color: var(--text-soft); cursor: pointer; }
  button:hover { background: var(--field-strong); color: var(--text); }
  input::-webkit-search-cancel-button { -webkit-appearance: none; }
  input { flex: 1; width: 100%; min-width: 0; padding: 11px 0; border: 0; background: transparent; color: var(--text); font: inherit; }
  input:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
</style>
