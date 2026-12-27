<script lang="ts">
  import type { GameEntry } from '../types';
  import { onMount,onDestroy } from 'svelte';
  import { app } from '../state.svelte';
  import { canonicalId } from '../unified';
  import { GameArtwork } from '../gameArtwork.svelte';
  import { gameMedia } from '../gameMedia';
  import Artwork from './Artwork.svelte';
  import Icon from './Icon.svelte';
  let { game }: { game: GameEntry } = $props();
  const artwork=new GameArtwork();
  onMount(()=>{void artwork.load(app.api,canonicalId(game));});onDestroy(()=>artwork.dispose());
  const items = $derived([...gameMedia(game).filter(item=>item.kind!=='cover'),...artwork.items,...gameMedia(game).filter(item=>item.kind==='cover')].filter((item,index,all)=>all.findIndex(other=>other.url===item.url)===index));
  let selectedUrl = $state<string|null>(null);
  let failed = $state<string[]>([]);
  const selected = $derived(items.find(item=>item.url===selectedUrl&&!failed.includes(item.url)) ?? items.find(item=>!failed.includes(item.url)) ?? items[0]);
</script>

<section class="gallery" aria-label="Game media">
  <div class="stage" class:box-cover={selected?.kind === 'cover'}>
    {#if selected && !failed.includes(selected.url)}<a href={selected.url} target="_blank" rel="noreferrer" data-nav aria-label={`Open ${selected.caption}`}><img src={selected.url} alt={selected.caption} onerror={() => failed = [...failed, selected.url]} /></a>
    {:else}<Artwork art={game.art} grain={false} /><p>{selected ? 'Picture unavailable' : 'No pictures added yet'}</p>{/if}
  </div>
  {#if items.length > 1}<div class="thumbnails" aria-label="Choose game picture" data-nav-row>
    {#each items as item, i}<button data-nav class:active={selected?.url === item.url} aria-label={`Show ${item.caption}`} aria-pressed={selected?.url === item.url} disabled={failed.includes(item.url)} onclick={() => selectedUrl = item.url}><img src={item.url} alt="" loading="lazy" /><span>{item.kind === 'cover' ? 'Cover' : item.kind === 'hero' ? 'Artwork' : `Picture ${i + 1}`}</span></button>{/each}
  </div>{/if}
  <p class="caption">{selected?.kind === 'cover' ? 'Box cover' : selected?.caption || 'Artwork will appear here when available.'}{#if selected?.kind === 'screenshot' && game.mediaCredit}<span>{game.mediaCredit}</span>{/if}</p>
</section>

<style>
  .gallery { min-width: 0; }
  .stage { aspect-ratio: 16/9; position: relative; overflow: hidden; background: color-mix(in srgb,var(--bg) 85%,black); border: 1px solid var(--line); border-radius: 8px; }
  .stage a { display: block; width: 100%; height: 100%; } .stage img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .stage.box-cover {aspect-ratio:auto;background:transparent;border:0;overflow:visible;}
  .stage.box-cover a {height:auto;}
  .stage.box-cover img {width:auto;max-width:100%;height:clamp(280px,36vw,480px);max-height:60vh;margin:0 auto;border-radius:8px;object-fit:contain;padding:0;}
  .stage > :global(svg) { width: 100%; height: 100%; opacity: .35; } .stage > p { position: absolute; bottom: 16px; left: 20px; color: var(--text-soft); font-size: 13px; }
  .thumbnails { display: flex; gap: 8px; overflow-x: auto; padding: 10px 2px 4px; }
  .thumbnails button { flex: 0 0 112px; height: 80px; position: relative; border: 2px solid transparent; padding: 0 0 22px; background: var(--field); border-radius: 4px; overflow: hidden; cursor: pointer; }
  .thumbnails button.active { border-color: var(--text-soft); } .thumbnails img { width: 100%; height: 100%; object-fit: contain; } .thumbnails button:disabled { opacity: .3; }
  .thumbnails span { position: absolute; bottom: 0; left: 0; right: 0; padding: 3px 4px; background: #10121c; color: white; font-size: .75rem; line-height: 1.25; }
  .caption { font-size: var(--font-caption); color: var(--text-dim); margin: 10px 0 0; line-height: 1.5; } .caption span { display: block; }
</style>
