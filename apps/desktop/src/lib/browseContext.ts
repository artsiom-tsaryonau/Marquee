import type { ToolAvailability } from './toolBrowser';
import type { GameDetailTab } from './gameDetails';

export const settingsContext = { category: 'appearance', scrollY: 0 };
const gameDetails = new Map<string, { tab: GameDetailTab; metadataProvider:'details'|'artwork' }>();
export function gameDetailContext(key: string) {
  let state = gameDetails.get(key);
  if (!state) { state = { tab: 'overview', metadataProvider:'details' }; gameDetails.set(key, state); }
  return state;
}

export type MediaSection = 'soundtrack' | 'films' | 'images' | 'videos';
export interface GalleryContext {
  query: string; collectionId: string; assetQuery: string; filter: string;
  visibleCount: number; assetVisible: number; scrollY: number;
}
const gallery = (): GalleryContext => ({ query: '', collectionId: '', assetQuery: '', filter: 'all', visibleCount: 36, assetVisible: 48, scrollY: 0 });
const freshMedia = (library: boolean) => ({
  section: (library ? 'soundtrack' : 'images') as MediaSection,
  soundtrack: { query: '', selected: null as string | null, albums: 60, scrollY: 0 },
  videos: { query: '', album: '' },
  image: gallery(), video: gallery(), all: gallery(),
});
const media = new Map<string, ReturnType<typeof freshMedia>>();

/** Per-client navigation memory only: no credentials, playback or drafts. */
export function mediaContext(library: boolean, gameKey = '') {
  const key = JSON.stringify([library, library ? '' : gameKey]);
  let state = media.get(key);
  if (!state) { state = freshMedia(library); media.set(key, state); }
  return state;
}

export const toolsContext = {
  query: '', availability: 'all' as ToolAvailability, kind: '', platform: '',
  compact: false, filtersOpen: false, libraryOnly: false, scrollY: 0,
};

/** Restore after data renders, once only; late frames cannot scroll another page. */
export class BrowseScroll {
  private frame = 0;
  private restored = false;
  private active = false;
  private disposed = false;
  private remember = () => { if (this.active && !this.disposed) this.state.scrollY = window.scrollY; };
  private interact = () => {
    if (this.active || this.disposed) return;
    cancelAnimationFrame(this.frame);
    this.restored = true;
    this.active = true;
    this.remember();
  };
  constructor(private state: { scrollY: number }) {
    window.addEventListener('scroll', this.remember, { passive: true });
    for (const event of ['wheel', 'touchstart', 'pointerdown', 'keydown']) window.addEventListener(event, this.interact, { passive: true });
  }
  restore() {
    if (this.restored || this.disposed) return;
    this.restored = true;
    const position = this.state.scrollY;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (this.disposed || this.active) return;
      window.scrollTo(0, position);
      this.active = true;
    });
  }
  dispose() {
    this.disposed = true;
    cancelAnimationFrame(this.frame);
    window.removeEventListener('scroll', this.remember);
    for (const event of ['wheel', 'touchstart', 'pointerdown', 'keydown']) window.removeEventListener(event, this.interact);
  }
}
