/** Keep the entire popup inside the viewport, including when opened near an edge. */
export function popupPosition(rect: { left: number; top: number; bottom: number; width: number }, viewport: { width: number; height: number }, contentHeight: number) {
  const below = Math.max(0, viewport.height - rect.bottom - 18);
  const above = Math.max(0, rect.top - 18);
  const height = Math.min(320, contentHeight, Math.max(below, above));
  const width = Math.max(0, Math.min(Math.max(rect.width, 220), viewport.width - 24));
  return { left: Math.max(12, Math.min(rect.left, viewport.width - width - 12)),
    top: below >= Math.min(320, contentHeight, above) ? rect.bottom + 6 : Math.max(6, rect.top - height - 6), width, height };
}

export function nextOption(disabled: boolean[], current: number, key: string) {
  const available = disabled.flatMap((value, index) => value ? [] : [index]);
  if (!available.length) return -1;
  if (key === 'Home') return available[0];
  if (key === 'End') return available[available.length - 1];
  const position = available.indexOf(current);
  if (position < 0) return key === 'ArrowUp' ? available[available.length - 1] : available[0];
  return available[(position + (key === 'ArrowUp' ? -1 : 1) + available.length) % available.length];
}

/** Scroll only the menu, never the page or a transformed dialog ancestor. */
export function optionScrollTop(top:number,height:number,scroll:number,viewport:number){
  if(top<scroll+6)return Math.max(0,top-6);
  if(top+height>scroll+viewport-6)return Math.max(0,top+height-viewport+6);
  return scroll;
}
