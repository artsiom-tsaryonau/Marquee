import type { MediaAsset, MediaCollection } from './api/contracts';
import type { GameEntry } from './types';
import { canonicalId } from './unified';

export type MediaView = 'all' | 'image' | 'video';
export const mediaInView = (assets: MediaAsset[], view: MediaView) => assets.filter(asset => view === 'all' || asset.kind === view);

/** Presentation only: keep stored collection names and their provenance intact. */
export function collectionTitle(collection: Pick<MediaCollection, 'title'>) {
  return collection.title.replace(/^(?:Downloaded images|Local game icon)\s*·\s*/i, '') || collection.title;
}

export function browseCollections(collections: MediaCollection[], view: MediaView, query: string) {
  const words = query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  return collections.filter(collection => {
    const assets = mediaInView(collection.assets, view);
    // Keep new/emptied collections accessible for adding or restoring files.
    if (collection.assets.length && !assets.length) return false;
    const text = [collectionTitle(collection), ...assets.map(asset => asset.title)].join(' ').toLocaleLowerCase();
    return words.every(word => text.includes(word));
  });
}

export function collectionPreview(collection: MediaCollection, games: GameEntry[]) {
  const game = games.find(game => game.coverUrl && (collection.game_keys.includes(game.id) || collection.game_keys.includes(canonicalId(game))));
  // Match Soundtrack: identify collections by their game's cover. Only resolve
  // a gallery preview when no linked cover exists, avoiding unnecessary calls.
  const image = game ? undefined : collection.assets.find(asset => asset.kind === 'image' && asset.available && !asset.spoiler);
  return { image, cover: game?.coverUrl };
}

export function collectionSummary(collection: MediaCollection, view: MediaView) {
  const assets = mediaInView(collection.assets, view);
  const count = assets.length;
  const missing = assets.filter(asset => !asset.available).length;
  const noun = view === 'image' ? count === 1 ? 'picture' : 'pictures' : view === 'video' ? count === 1 ? 'video' : 'videos' : count === 1 ? 'file' : 'files';
  return `${count} ${noun}${missing ? ` · ${missing} unavailable` : ''}`;
}
