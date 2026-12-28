import type { MusicAlbum, MusicTrack } from './api/contracts';
import { readVersion } from './musicVersions';

export type Song = MusicTrack & { place: number; album: string; artist: string; name: string; version: string };

/** Songs of all other albums that match, each with the album it is from. */
export function songsFor(target: MusicAlbum, albums: MusicAlbum[], query: string): Song[] {
  const words = query.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  return albums.filter(album => album.id !== target.id).flatMap(album =>
    album.tracks
      .map((track, index) => ({ ...track, place: index + 1, album: album.title, artist: album.artist, name: readVersion(track.title).name, version: readVersion(track.title).label }))
      .filter(song => {
        const text = `${song.title} ${song.artist} ${song.album}`.toLocaleLowerCase();
        return words.every(word => text.includes(word));
      }));
}

/** The ids with one of them moved a place earlier or later. */
export function moved(ids: string[], index: number, by: -1 | 1): string[] {
  const target = index + by;
  if (index < 0 || index >= ids.length || target < 0 || target >= ids.length) return ids;
  const next = [...ids];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}
