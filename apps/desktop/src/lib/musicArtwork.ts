import type { MusicAlbum } from './api/contracts';
import type { GameEntry } from './types';
import { coverSrc } from './api/map';
import { canonicalId } from './unified';

export function albumAvailability(album: Pick<MusicAlbum, 'tracks' | 'source_url'>): string {
  const total = album.tracks.length;
  const available = album.tracks.filter(track => track.available).length;
  if (!total) return album.source_url ? 'Source linked · No local audio' : 'No audio attached';
  if (!available) return 'Audio files unavailable';
  if (available < total) return `${available} of ${total} tracks available`;
  return `${total} ${total === 1 ? 'track' : 'tracks'} available`;
}

export function albumArtwork(album: MusicAlbum, games: GameEntry[]) {
  if (album.cover_data_url) return { url: album.cover_data_url, label: album.cover_source || 'Album artwork', fallback: false };
  const cover = coverSrc(album.cover);
  if (cover) return { url: cover, label: 'Album artwork', fallback: false };
  const game = games.find(g => g.coverUrl && album.game_keys?.includes(canonicalId(g)));
  return game?.coverUrl ? { url: game.coverUrl, label: `Game artwork · ${game.title}`, fallback: true } : null;
}
