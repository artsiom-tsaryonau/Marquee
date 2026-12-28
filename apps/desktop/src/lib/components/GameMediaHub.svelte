<script lang="ts">
  import { untrack, onDestroy } from 'svelte';
  import { isTabNavigationKey } from '../gameDetails';
  import { mediaContext, type MediaSection } from '../browseContext';
  import Soundtrack from './Soundtrack.svelte';
  import MediaLibrary from './MediaLibrary.svelte';
  import Films from './Films.svelte';
  import Videos from './Videos.svelte';
  let {gameKey='',gameTitle='',editionId='',library=false,initialSection}:{gameKey?:string;gameTitle?:string;editionId?:string;library?:boolean;initialSection?:MediaSection}=$props();
  const saved=untrack(()=>mediaContext(library,gameKey));
  const sections=untrack(():MediaSection[]=>library?['soundtrack','films','images','videos']:['soundtrack','images','videos']);
  let section=$state<MediaSection>(untrack(()=>initialSection??saved.section));
  /** One of the owner's own videos or albums is open. */
  let watching=$state(false);
  onDestroy(()=>{saved.section=section;});
  function navigate(event:KeyboardEvent){if(!isTabNavigationKey(event))return;event.preventDefault();const i=sections.indexOf(section);section=event.key==='Home'?sections[0]:event.key==='End'?sections[sections.length-1]:sections[(i+(event.key==='ArrowRight'?1:sections.length-1))%sections.length];(event.currentTarget as HTMLElement).querySelector<HTMLButtonElement>(`[data-section="${section}"]`)?.focus();}
</script>
<div class="media-sections" role="tablist" tabindex="-1" aria-label="Media sections" onkeydown={navigate}>{#each sections as item}<button data-nav data-section={item} id={`media-${item}-tab`} role="tab" aria-selected={section===item} aria-controls="media-section-panel" tabindex={section===item?0:-1} onclick={()=>section=item}>{item==='soundtrack'?(library?'Music':'Soundtrack'):item==='films'?'Films':item==='images'?'Pictures':'Videos'}</button>{/each}</div>
<div id="media-section-panel" role="tabpanel" aria-labelledby={`media-${section}-tab`} tabindex="0">
  {#if section==='soundtrack'}<Soundtrack {gameKey} {gameTitle} {library}/>{:else if section==='films'}<Films/>{:else}{#if library&&section==='videos'}<Videos bind:watching/>{/if}{#if !(library&&section==='videos'&&watching)}{#key section}<MediaLibrary {gameKey} {gameTitle} {editionId} {library} view={section==='images'?'image':'video'}/>{/key}{/if}{/if}
</div>
<style>.media-sections{display:flex;gap:8px;padding:var(--page-spacing) var(--gutter) 0;max-width:var(--media-width);margin:auto}.media-sections button{font:inherit;font-size:var(--font-small);line-height:1.25;min-height:40px;padding:9px 16px;border:1px solid var(--line);border-radius:7px;color:var(--text-soft);background:transparent;cursor:pointer}.media-sections button[aria-selected=true]{background:var(--field-strong);color:var(--text);border-color:var(--accent)}button:focus-visible{outline:2px solid var(--accent);outline-offset:3px}</style>
