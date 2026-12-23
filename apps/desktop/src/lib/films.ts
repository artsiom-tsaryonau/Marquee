import type { Film, FilmInfo, FilmTrack } from './api/contracts';

export interface Shelf { key: string; title: string; year: number | null; films: Film[]; series: boolean }

/** One shelf entry per film, and one per series with its episodes in order. */
export function shelves(films: Film[], query = ''): Shelf[] {
  const words = query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  const found = new Map<string, Shelf>();
  for (const film of films) {
    const text = `${film.title} ${film.year ?? ''}`.toLocaleLowerCase();
    if (!words.every(word => text.includes(word))) continue;
    const series = film.episode !== null;
    const key = series ? `series:${film.title.toLocaleLowerCase()}` : film.id;
    const shelf = found.get(key);
    if (shelf) shelf.films.push(film);
    else found.set(key, { key, title: film.title, year: film.year, films: [film], series });
  }
  for (const shelf of found.values()) {
    shelf.films.sort((a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0));
  }
  return [...found.values()];
}

/** Started and unfinished films. The library keeps no play dates, so by title. */
export const unfinished = (films: Film[]) => films.filter(film => film.available && !film.watched && film.position > 30);

/** The episode to play next: the one in progress, else the first unwatched. */
export const nextUp = (shelf: Shelf) =>
  shelf.films.find(f => f.available && !f.watched && f.position > 0)
  ?? shelf.films.find(f => f.available && !f.watched)
  ?? shelf.films.find(f => f.available);

export const episodeName = (film: Film, info?: FilmInfo) =>
  film.episode === null ? '' : info?.episodes[`${film.season}x${String(film.episode).padStart(2, '0')}`] ?? '';

/** Popular titles, each with the shelf that holds it when it is in the library. */
export function popularNow(popular: FilmInfo[], info: Record<string, FilmInfo>, all: Shelf[]) {
  const owned = new Map(all.flatMap(shelf => {
    const known = info[shelf.films[0].info_key];
    return known ? [[known.imdb, shelf] as const] : [];
  }));
  return popular.map(title => ({ title, shelf: owned.get(title.imdb) }));
}

/** Files often use the older three-letter codes, which browsers do not name. */
const OLD_CODES: Record<string, string> = { alb: 'sq', arm: 'hy', baq: 'eu', bur: 'my', chi: 'zh', cze: 'cs', dut: 'nl', fre: 'fr', geo: 'ka', ger: 'de', gre: 'el', ice: 'is', mac: 'mk', may: 'ms', per: 'fa', rum: 'ro', slo: 'sk', tib: 'bo', wel: 'cy' };

/** "English · Commentary", or a number when the file names nothing. */
export function trackName(track: FilmTrack, index: number) {
  const code = track.language.toLowerCase();
  let language = code === 'und' ? '' : track.language;
  try { if (language) language = new Intl.DisplayNames(['en'], { type: 'language' }).of(OLD_CODES[code] ?? code) ?? language; }
  catch { /* Not a language code, such as the "forced" of Film.forced.srt: show it as it is. */ }
  return [language, track.title].filter(Boolean).join(' · ') || `Track ${index + 1}`;
}

export const episodeLabel = (film: Film) => film.episode === null ? '' : `S${film.season} E${film.episode}`;

export function quality(film: Film) {
  // By width too: a 2.39:1 film in 4K is only about 1600 lines high.
  const size = film.height >= 2000 || film.width >= 3800 ? '4K'
    : film.height >= 1000 || film.width >= 1900 ? '1080p'
    : film.height >= 700 || film.width >= 1200 ? '720p' : film.height ? 'SD' : '';
  return [size, film.hdr ? 'HDR' : ''].filter(Boolean).join(' · ');
}

export function runtime(seconds: number) {
  const minutes = Math.round(seconds / 60);
  if (minutes < 1) return seconds > 0 ? 'Under a minute' : '';
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}
