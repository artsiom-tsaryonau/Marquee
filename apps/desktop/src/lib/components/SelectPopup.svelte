<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { popupPosition, nextOption, optionScrollTop } from '../selectPopup';

  // Keep each original select (and its Svelte bindings, labels and form value).
  // Render its popup in HTML so GTK and browser native menus cannot diverge.
  let select = $state<HTMLSelectElement>();
  let popup = $state<HTMLDivElement>();
  let options = $state<{ index: number; label: string; disabled: boolean; group: string }[]>([]);
  let active = $state(-1);
  let position = $state({ left: 0, top: 0, width: 0, height: 300 });
  let search = '';
  let searchedAt = 0;

  function close(focus = false) {
    const previous = select;
    previous?.removeAttribute('aria-expanded');
    previous?.removeAttribute('aria-controls');
    select = undefined;
    if (focus) previous?.focus();
  }
  function place() {
    if (!select) return;
    const r = select.getBoundingClientRect();
    const groups = options.filter((option, i) => option.group && option.group !== options[i - 1]?.group).length;
    position = popupPosition(r, { width: window.innerWidth, height: window.innerHeight }, popup ? popup.scrollHeight+2 : options.length * 44 + groups * 34 + 14);
  }
  function focusOption(index:number){const option=popup?.querySelector<HTMLButtonElement>(`[data-index="${index}"]`);if(option&&popup){option.focus({preventScroll:true});popup.scrollTop=optionScrollTop(option.offsetTop,option.offsetHeight,popup.scrollTop,popup.clientHeight);}else popup?.focus({preventScroll:true});}
  async function show(target: HTMLSelectElement) {
    if (select === target) { close(true); return; }
    close();
    select = target;
    search = ''; searchedAt = 0;
    options = [...target.options].map((option, index) => ({ index, label: option.label,
      disabled: option.disabled || (option.parentElement instanceof HTMLOptGroupElement && option.parentElement.disabled),
      group: option.parentElement instanceof HTMLOptGroupElement ? option.parentElement.label : '' }));
    active = options.findIndex(option => option.index === target.selectedIndex && !option.disabled);
    if (active < 0) active = options.findIndex(option => !option.disabled);
    target.setAttribute('aria-expanded', 'true');
    target.setAttribute('aria-controls', 'marquee-select-options');
    place();
    await tick();
    place();await tick();focusOption(active);
  }
  function attach(node: HTMLDivElement) {
    const dialog = select?.closest('[role="dialog"]');
    (dialog??document.body).appendChild(node);
    // The top layer escapes dialog transforms, clipping and compositor layers,
    // while remaining a descendant of the dialog for its keyboard focus trap.
    const topLayer=typeof node.showPopover==='function';
    if(topLayer){node.setAttribute('popover','manual');node.showPopover();}
    const observer=new ResizeObserver(()=>place());observer.observe(node);
    return {destroy(){observer.disconnect();if(topLayer&&node.matches(':popover-open'))node.hidePopover();}};
  }
  function choose(index: number) {
    if (!select || select.disabled || options[index]?.disabled) return;
    const target = select;
    target.selectedIndex = options[index].index;
    target.dispatchEvent(new Event('input', { bubbles: true }));
    target.dispatchEvent(new Event('change', { bubbles: true }));
    close(true);
  }
  function key(event: KeyboardEvent) {
    if (event.key === 'Tab') { close(true); return; }
    const navigation = ['ArrowDown', 'ArrowUp', 'Home', 'End'];
    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); close(true); }
    else if (navigation.includes(event.key) || (event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.metaKey && !event.altKey)) {
      event.preventDefault(); event.stopPropagation();
      const available = options.map((o, i) => o.disabled ? -1 : i).filter(i => i >= 0);
      if (!available.length) return;
      if (navigation.includes(event.key)) active = nextOption(options.map(o => o.disabled), active, event.key);
      else {
        search = Date.now() - searchedAt > 700 ? event.key : search + event.key;
        searchedAt = Date.now();
        const found = available.find(i => options[i].label.toLocaleLowerCase().startsWith(search.toLocaleLowerCase()));
        if (found !== undefined) active = found;
      }
      focusOption(active);
    }
  }
  onMount(() => {
    const click = (event: MouseEvent) => {
      if (!(event.target instanceof HTMLSelectElement)) return;
      const target = event.target;
      if (target.disabled || target.multiple || target.size > 1) return;
      event.preventDefault();
      void show(target);
    };
    // Cancel the native popup before GTK receives the pointer press.
    const down = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof HTMLSelectElement && !target.disabled && !target.multiple && target.size <= 1) {
        event.preventDefault(); target.focus();
      } else if (select && target instanceof Node && !popup?.contains(target)) close();
    };
    const keyboard = (event: KeyboardEvent) => {
      if (select && event.target instanceof Node && popup?.contains(event.target)) { key(event); return; }
      if (event.target instanceof HTMLSelectElement && [' ', 'Enter', 'ArrowDown', 'ArrowUp'].includes(event.key)
        && !event.target.disabled && !event.target.multiple && event.target.size <= 1) {
        event.preventDefault(); event.stopPropagation(); void show(event.target);
      }
    };
    const blur = (event: FocusEvent) => {
      if (select && event.target !== select && event.target instanceof Node && !popup?.contains(event.target)) close();
    };
    const scroll = (event: Event) => { if (!(event.target instanceof Node) || !popup?.contains(event.target)) close(); };
    const observer = new MutationObserver(records => {
      if (select && (!select.isConnected || select.disabled || records.some(record =>
        record.type === 'childList' && (record.target === select || select?.contains(record.target))))) close();
    });
    observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['disabled'] });
    document.addEventListener('pointerdown', down, true);
    document.addEventListener('click', click, true);
    document.addEventListener('keydown', keyboard, true);
    document.addEventListener('focusin', blur);
    document.addEventListener('scroll', scroll, true);
    window.addEventListener('resize', place);
    return () => {
      close(); observer.disconnect();
      document.removeEventListener('pointerdown', down, true);
      document.removeEventListener('click', click, true);
      document.removeEventListener('keydown', keyboard, true);
      document.removeEventListener('focusin', blur);
      document.removeEventListener('scroll', scroll, true);
      window.removeEventListener('resize', place);
    };
  });
</script>

{#if select}
  <div class="select-popup" id="marquee-select-options" role="listbox" tabindex="-1"
    aria-label={select.getAttribute('aria-label') || select.labels?.[0]?.textContent || 'Options'}
    bind:this={popup} use:attach
    style="left:{position.left}px;top:{position.top}px;width:{position.width}px;max-height:{position.height}px">
    {#each options as option, index}
      {#if option.group && options[index - 1]?.group !== option.group}<div class="group" role="presentation">{option.group}</div>{/if}
      <button type="button" role="option" aria-selected={select.selectedIndex === option.index} disabled={option.disabled}
        data-nav data-index={index} tabindex={index === active ? 0 : -1} onfocus={() => active = index} onclick={() => choose(index)}>{option.label || '—'}{#if select.selectedIndex === option.index}<span aria-hidden="true">✓</span>{/if}</button>
    {/each}
  </div>
{/if}

<style>
  .select-popup { position: fixed;inset:auto;margin:0;box-sizing:border-box; z-index: 10000; overflow: auto; padding: 6px; border: 1px solid var(--line); border-radius: 10px; background: var(--select-bg); color: var(--text); box-shadow: 0 12px 32px #0006;backdrop-filter:none; }
  .select-popup::backdrop{background:transparent;pointer-events:none;}
  button { display: flex; align-items: center; justify-content: space-between; gap: 16px; width: 100%; min-height: 40px; padding: 10px 12px; border: 0; border-radius: 5px; color: inherit; background: transparent; font: inherit; text-align: left; overflow-wrap: anywhere; cursor: pointer; }
  button:hover, button:focus-visible, button[aria-selected='true'] { background: var(--select-bg-hover); }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  button:disabled { opacity: .5; cursor: default; }
  :global([data-mode='big']) button { min-height: 48px; font-size: 17px; }
  .group { padding: 8px 12px; font-size: var(--font-caption); color: var(--text-dim); }
</style>
