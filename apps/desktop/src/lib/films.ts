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
    const key = series ? film.info_key || `series:${film.title.toLocaleLowerCase()}` : film.id;
    const shelf = found.get(key);
    if (shelf) shelf.films.push(film);
    else found.set(key, { key, title: film.title, year: film.year, films: [film], series });
  }
  for (const shelf of found.values()) {
    shelf.films.sort((a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0));
  }
  return [...found.values()];
}

function inProgress(shelf: Shelf) {
  for (let i = shelf.films.length - 1; i >= 0; i--) {
    const film = shelf.films[i];
    if (film.available && !film.watched && film.position > 30) return film;
  }
}

/** As on TV and phone, prefer the last started episode in episode order. */
export const nextUp = (shelf: Shelf) =>
  inProgress(shelf)
  ?? shelf.films.find(f => f.available && !f.watched)
  ?? shelf.films.find(f => f.available);

/** One Continue watching card per title, matching the episode on its detail page. */
export const unfinished = (films: Film[]) => shelves(films).flatMap(shelf => {
  const film = nextUp(shelf);
  if (!film || film.watched) return [];
  const betweenEpisodes = shelf.series && shelf.films.some(f => f.available && f.watched);
  return film.position > 30 || betweenEpisodes ? [film] : [];
});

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
