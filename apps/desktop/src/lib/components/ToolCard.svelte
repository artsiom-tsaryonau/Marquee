<script lang="ts">
  import type { Snippet } from 'svelte';
  import { artFromSeed } from '../art';
  import Artwork from './Artwork.svelte';
  import Icon, { type IconName } from './Icon.svelte';
  import { toolBadgePalette } from '../toolBrowser';

  let {
    seed,
    kind,
    title,
    subtitle = '',
    detail = '',
    mono = '',
    badge,
    icon = undefined,
    iconTone = 'color',
    glyph = 'controller',
    ready = true,
    busy = '',
    onopen = undefined,
    actions,
  }: {
    seed: string;
    kind: string;
    title: string;
    subtitle?: string;
    detail?: string;
    mono?: string;
    badge: { text: string; tone?: 'ok' | 'warn' | '' };
    icon?: string | undefined;
    /** `light` inverts dark silhouettes (Steam, store wordmarks) on dark card art. */
    iconTone?: 'color' | 'light';
    glyph?: IconName;
    ready?: boolean;
    busy?: string;
    onopen?: (() => void) | undefined;
    actions: Snippet;
  } = $props();
  const palette = $derived(toolBadgePalette[badge.tone || 'neutral']);
</script>

<article class="card glass-panel" class:dim={!ready} style="--badge-ink:{palette.ink};--badge-bg:{palette.background}">
  {#if onopen}
    <button class="tile" data-nav onclick={onopen} aria-label={`${title}: details`}>
    <Artwork art={artFromSeed(seed)} />
    <span class="shade"></span>
    {#if icon}<img class="pic" class:light={iconTone === 'light'} src={icon} alt="" loading="lazy" />{:else}<span class="pic fallback"><Icon name={glyph} size={30} /></span>{/if}
    <span class="kind">{kind}</span>
    <span class="badge" class:ok={badge.tone === 'ok'} class:warn={badge.tone === 'warn'}>{badge.text}</span>
    </button>
  {:else}
    <div class="tile">
    <Artwork art={artFromSeed(seed)} />
    <span class="shade"></span>
    {#if icon}<img class="pic" class:light={iconTone === 'light'} src={icon} alt="" loading="lazy" />{:else}<span class="pic fallback"><Icon name={glyph} size={30} /></span>{/if}
    <span class="kind">{kind}</span>
    <span class="badge" class:ok={badge.tone === 'ok'} class:warn={badge.tone === 'warn'}>{badge.text}</span>
    </div>
  {/if}
  <div class="info">
    <h3>{title}</h3>
    {#if subtitle}<p class="sub">{subtitle}</p>{/if}
    {#if detail}<p class="detail">{detail}</p>{/if}
    {#if mono}<p class="mono" title={mono}>{mono}</p>{/if}
    {#if busy}<p class="busy" role="status">{busy}</p>{/if}
    <div class="actions">{@render actions()}</div>
  </div>
</article>

<style>
  .card { padding: 0; border-radius: 18px; display: flex; flex-direction: column; min-width: 0; overflow: hidden; transition: border-color .2s; }
  .card:hover { border-color: var(--accent); }
  :global(:root[data-effects='full']) .card.dim .tile { filter: saturate(.55); }
  .tile { position: relative; display: block; width: 100%; height: 104px; padding: 0; border: 0; overflow: hidden; background: none; color: inherit; font: inherit; }
  button.tile { cursor: pointer; }
  .tile :global(svg) { position: absolute; inset: 0; width: 100%; height: 100%; }
  .shade { position: absolute; inset: 0; background: linear-gradient(to top, rgb(8 8 14 / .7), transparent 65%); }
  .pic { position: absolute; left: 50%; top: 50%; width: 56px; height: 56px; transform: translate(-50%, -52%); object-fit: contain; transition: transform .25s; }
  :global(:root[data-effects='full']) .pic { filter: drop-shadow(0 8px 16px rgb(0 0 0 / .5)); }
  .pic.light { filter: brightness(0) invert(1) drop-shadow(0 6px 14px rgb(0 0 0 / .45)); }
  :global(:root[data-effects='full']) .pic.light { filter: brightness(0) invert(1) drop-shadow(0 8px 16px rgb(0 0 0 / .5)); }
  button.tile:hover .pic { transform: translate(-50%, -52%) scale(1.08); }
  .pic.fallback { display: grid; place-items: center; border-radius: 20px; background: rgb(0 0 0 / .3); color: #fff; }
  .kind, .badge { position: absolute; bottom: 8px; padding: 4px 8px; border-radius: 6px; font-size: 12px; line-height: 1.3; color: var(--badge-ink); background: var(--badge-bg); }
  .kind { left: 10px; top: 8px; bottom: auto; color: #eef3ff; background: #172137; font-size: 11px; }
  .badge { left: 12px; }
  .info { padding: 16px 18px 18px; display: flex; flex-direction: column; flex: 1; min-width: 0; }
  h3 { margin: 0 0 4px; font-size: 1rem; }
  p { margin: 4px 0; font-size: 13px; line-height: 1.5; color: var(--text-soft); }
  .detail { font-size: 12px; color: var(--text-dim); }
  .mono { font: 11px ui-monospace, monospace; color: var(--text-dim); overflow-wrap: anywhere; }
  .busy { font-size: 12px; color: var(--accent); }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-top: auto; padding-top: 14px; }
  .actions :global(.text-button) { border: 0; background: none; color: var(--text-dim); padding: 8px; cursor: pointer; font: inherit; font-size: 12px; }
  .actions :global(.pin) { margin-left: auto; border: 0; background: none; color: var(--text-dim); padding: 6px; cursor: pointer; }
  .actions :global(.pin.pinned) { color: var(--warn); }
  button.tile:focus-visible { outline: 3px solid var(--accent); outline-offset: -3px; }
  .actions :global(.pin), .actions :global(.text-button) { min-width: 36px; min-height: 36px; }
</style>
