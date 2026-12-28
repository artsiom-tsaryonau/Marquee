/** Asks for the next part of a long list before its end is reached. Give the element a
 *  new `{#key}` for every part, so that a short part is followed by the next one. */
export function nearEnd(node: HTMLElement, more: () => void) {
  if (typeof IntersectionObserver === 'undefined') return;
  const io = new IntersectionObserver((entries) => { if (entries.some((e) => e.isIntersecting)) more(); }, { rootMargin: '900px' });
  io.observe(node);
  return { destroy: () => io.disconnect() };
}
