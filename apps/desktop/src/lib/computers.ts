import type { ElsewhereAlbum, ElsewhereFilm, SharedComputer, SharedGame, SharedLibrary, SharedMedia } from './api/contracts';
import type { GameEntry } from './types';
import { artFromSeed } from './art';
import { coverSrc, platformOf } from './api/map';
import { cleanTitle } from './format';

const osNames: Record<string, string> = { windows: 'Windows', linux: 'Linux', macos: 'macOS' };
export const osLabel = (os: string): string => osNames[os] ?? '';

/** The computer itself, for one that starts either of two systems. */
export function machineOf(id: string, computers: SharedComputer[]): SharedComputer | undefined {
  const computer = computers.find((c) => c.id === id);
  return computers.find((c) => c.id === computer?.same_as) ?? computer;
}

/** Names the system only where it tells two apart. */
export function computerLabel(id: string, computers: SharedComputer[]): string {
  const computer = computers.find((c) => c.id === id);
  const machine = machineOf(id, computers);
  if (!computer || !machine) return 'Another computer';
  const alike = computers.some((c) => c.id !== id && (machineOf(c.id, computers)?.id === machine.id || c.name === machine.name));
  const os = osLabel(computer.os);
  return alike && os ? `${machine.name} · ${os}` : machine.name;
}

/** "Studio", "Studio · offline" or "2 computers". */
export function elsewhere(game: SharedGame, computers: SharedComputer[]): { label: string; online: boolean } {
  const ids = [...new Set(game.copies.map((copy) => copy.computer))];
  const online = ids.some((id) => computers.find((c) => c.id === id)?.online);
  return { label: ids.length === 1 ? computerLabel(ids[0], computers) : `${ids.length} computers`, online };
}

/** Where a game is, for the Library filter: `here` and the computers. */
export function placesOf(game: GameEntry, shared: SharedGame | undefined, computers: SharedComputer[]): Set<string> {
  const places = new Set(shared?.copies.map((copy) => machineOf(copy.computer, computers)?.id ?? copy.computer) ?? []);
  if (game.source !== 'computer') places.add('here');
  return places;
}

/** Entries for the games that only other computers have. */
export function gamesElsewhere(shared: SharedLibrary): GameEntry[] {
  return shared.games.filter((game) => !game.local.length).map((game): GameEntry => ({
    id: game.id,
    title: game.title,
    tagline: [game.serial, game.region].filter(Boolean).join(' · '),
    platform: platformOf(game.system),
    discCount: game.discs,
    source: 'computer',
    elsewhere: elsewhere(game, shared.computers),
    installed: false,
    genre: game.genre ?? '',
    year: game.year ?? 0,
    developer: game.developer ?? undefined,
    publisher: game.publisher ?? undefined,
    description: game.description ?? undefined,
    players: game.players ?? undefined,
    playtimeMin: 0,
    lastPlayed: null,
    addedAt: '',
    favorite: false,
    serial: game.serial ?? undefined,
    region: game.region ?? undefined,
    ratings: { critic: null, criticCount: 0, user: null, steamReviews: null },
    timeToBeat: null,
    achievements: null,
    art: artFromSeed(`${game.id}:${game.title}`),
    coverUrl: coverSrc(game.cover_path),
  }));
}

const words = (title: string) => new Set(cleanTitle(title).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean));

/** Likeliest first; titles only order the list, they never merge games. */
export function byLikeness<T extends { title: string }>(title: string, others: T[]): T[] {
  const own = words(title);
  const score = (other: T) => {
    const theirs = words(other.title);
    const common = [...theirs].filter((word) => own.has(word)).length;
    return common / Math.max(own.size, theirs.size, 1);
  };
  return others.map((other) => ({ other, score: score(other) }))
    .sort((a, b) => b.score - a.score || a.other.title.localeCompare(b.other.title)).map((x) => x.other);
}

export interface OtherTitle { key: string; title: string; detail: string; where: string }

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** Films, series and albums that this library does not have, one row for each title on each disk. */
export function mediaElsewhere(shared: SharedMedia, kind: 'films' | 'albums', query = ''): OtherTitle[] {
  const wanted = query.trim().toLocaleLowerCase();
  const rows = new Map<string, (ElsewhereFilm | ElsewhereAlbum)[]>();
  for (const entry of shared[kind]) {
    const names = 'artist' in entry ? `${entry.title} ${entry.artist}` : entry.title;
    if (entry.here || !names.toLocaleLowerCase().includes(wanted)) continue;
    const single = 'artist' in entry ? entry.artist : entry.episode === null ? entry.year : 'series';
    const key = JSON.stringify([entry.title.toLocaleLowerCase(), single, entry.computer, entry.place]);
    rows.set(key, [...(rows.get(key) ?? []), entry]);
  }
  return [...rows].map(([key, entries]) => {
    const [first] = entries;
    const computer = shared.computers.find((c) => c.id === first.computer);
    const detail = 'artist' in first
      ? [first.artist, count(first.songs, 'song', 'songs')]
      : first.episode === null ? [first.year, first.height && `${first.height}p`] : [count(entries.length, 'episode', 'episodes')];
    const where = [computerLabel(first.computer, shared.computers), first.place && `${first.place}${entries.every((e) => e.away) ? ', not connected' : ''}`, !computer?.online && 'Offline'];
    return { key, title: first.title, detail: detail.filter(Boolean).join(' · '), where: where.filter(Boolean).join(' · ') };
  }).sort((a, b) => a.title.localeCompare(b.title, undefined, { numeric: true }));
}
