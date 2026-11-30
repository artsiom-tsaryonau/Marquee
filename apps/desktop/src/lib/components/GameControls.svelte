<script lang="ts">
  import { app } from '../state.svelte';
  import { controlBindings,keyboardRows,keyLabel } from '../controls';
  import Icon from './Icon.svelte';
  let { summary }:{summary:string}=$props();
  const bindings=$derived(controlBindings(summary));
  const assigned=$derived(new Set(bindings.flatMap(binding=>binding.keys)));
  let active=$state<number|null>(null);let previewing=$state(false);
  const highlighted=$derived(new Set(active===null?[]:bindings[active]?.keys??[]));
  $effect(()=>{if(!previewing||app.motionReduced)return;const timer=setInterval(()=>{active=((active??-1)+1)%bindings.length;},1200);return()=>clearInterval(timer);});
  function highlight(index:number){previewing=false;active=index;}
</script>
<section class="controls" aria-label="Game controls">
  <header><h3>Controls</h3><button class="btn glass small" data-nav disabled={app.motionReduced} aria-pressed={previewing} onclick={()=>{previewing=!previewing;if(!previewing)active=null;}}><Icon name={previewing?'pause':'play'} size={15}/>{previewing?'Stop preview':'Preview mappings'}</button></header>
  <div class="keyboard glass-panel">
    <svg viewBox="0 0 690 270" role="img" aria-label="Keyboard diagram. Focus a control below to highlight its assigned keys.">
      {#each keyboardRows as row}{#each row as key}<g class:assigned={assigned.has(key.key)} class:active={highlighted.has(key.key)}><rect x={key.x} y={key.y} width={key.width} height="35" rx="5"/><text x={key.x+key.width/2} y={key.y+23} text-anchor="middle">{key.label}</text></g>{/each}{/each}
    </svg>
    {#if highlighted.has('Mouse')}<p class="mouse"><Icon name="monitor" size={20}/>Mouse input</p>{/if}
  </div>
  <p class="instruction">Hover or focus a control to highlight its keys. This preview does not send input to the game.</p>
  <div class="bindings">{#each bindings as binding,index}<button class="binding" class:on={active===index} class:unavailable={binding.unavailable} data-nav onpointerenter={()=>highlight(index)} onpointerleave={()=>{if(!previewing)active=null;}} onfocus={()=>highlight(index)} onblur={()=>{if(!previewing)active=null;}}>
    <span class="keys">{#each binding.keys as key}<kbd>{keyLabel(key)}</kbd>{/each}{#if binding.unavailable}<span>Unavailable</span>{/if}</span>
    <span class="action">{#if binding.symbol}<span class="symbol" aria-hidden="true">{binding.symbol}</span>{:else}<Icon name={/camera|stick|move|D-pad/i.test(binding.action)?'controller':'monitor'} size={16}/>{/if}{binding.action}</span>
  </button>{/each}</div>
  <p class="credit">Marquee’s default bindings. Changes made inside the emulator are not shown.</p>
</section>
<style>
  .controls{display:grid;gap:12px;margin-block:24px;}header{display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;}h3{margin:0;font-size:var(--font-section-title);}
  .keyboard{padding:12px;border-radius:12px;min-width:0;}svg{display:block;width:100%;height:auto;}rect{fill:var(--field);stroke:var(--line);stroke-width:1.5;}text{fill:var(--text-dim);font:14px ui-sans-serif,system-ui,sans-serif;pointer-events:none;}
  .assigned rect{fill:color-mix(in srgb,var(--accent) 10%,var(--bg));stroke:color-mix(in srgb,var(--accent) 55%,var(--line));}.assigned text{fill:var(--text);}.active rect{fill:color-mix(in srgb,var(--accent) 35%,var(--bg));stroke:var(--accent);stroke-width:2.5;animation:press 1.2s ease-in-out infinite;}.active text{font-weight:800;}
  @keyframes press{50%{transform:translateY(2px);}}:global([data-motion='reduce']) .active rect{animation:none;}
  .bindings{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(220px,100%),1fr));gap:8px;}.binding{display:flex;align-items:center;justify-content:space-between;gap:12px;text-align:left;border:1px solid var(--line);border-radius:9px;padding:10px 12px;background:var(--field);color:var(--text);font:inherit;font-size:var(--font-small);cursor:pointer;min-height:48px;}.binding.on{border-color:var(--accent);background:var(--field-strong);}.keys,.action{display:flex;align-items:center;gap:5px;flex-wrap:wrap;}kbd{border:1px solid var(--line);border-bottom-width:3px;border-radius:5px;background:var(--surface-strong);padding:3px 6px;font:inherit;font-size:var(--font-caption);min-width:22px;text-align:center;}.symbol{display:grid;place-items:center;width:25px;height:25px;border:1px solid var(--line);border-radius:50%;font-size:19px;}.unavailable{color:var(--text-dim);}.instruction,.credit,.mouse{margin:0;font-size:var(--font-caption);color:var(--text-dim);line-height:1.6;}.mouse{display:flex;align-items:center;gap:8px;color:var(--text);}
</style>
