import type { MusicAlbum, MusicTrack } from './api/contracts';

/** One recording of a song: the original, or what was made from it. */
export type Version = { id: string; kind: string; label: string; /** Split from the original by a program, not a release. */ unofficial: boolean };
type Entry = Version & { names: string[]; artist: string; length: number; available: boolean };

const KINDS: [RegExp, string][] = [
  [/^(instrumental|karaoke|no[ _-]?vocals?)\b/i, 'Instrumental'],
  [/^(vocals?|a ?cappella|acapella)\b/i, 'Vocals only'],
  [/^bass\b/i, 'Bass only'], [/^drums\b/i, 'Drums only'], [/^other\b/i, 'Other instruments'],
];
/** What separation programs add for their model; the rest of the name tells it apart. */
const MODEL = /^model_|_(v?\d+|ep_\d+|sdr_\d+|ft)(?=_|$)/gi;

/** `Song_(Instrumental)_model` or `Song (Instrumental, evened)`: the song and its version. */
export function readVersion(text: string): Omit<Version, 'id'> & { name: string } {
  // A bare `(Other)` or `(Bass)` can be part of a title; programs write `_(Bass)_`.
  for (const match of text.matchAll(/(^|[ _])[([]([^()[\]]+)[)\]](_[^()[\]]+)?/g)) {
    const kind = KINDS.find(([pattern]) => pattern.test(match[2]));
    const stem = match[1] === '_';
    if (!kind || !match.index || (!stem && !['Instrumental', 'Vocals only'].includes(kind[1]))) continue;
    const said = match[2].replace(kind[0], '').replace(/^[\s,:-]+/, '').trim();
    const model = stem ? (match[3] ?? '').slice(1).replace(MODEL, '').replaceAll('_', ' ').trim() : '';
    const detail = [said, model].filter(Boolean).join(', ');
    return { name: text.slice(0, match.index).trim(), kind: kind[1], label: detail ? `${kind[1]} · ${detail}` : kind[1], unofficial: stem };
  }
  return { name: text, kind: 'Original', label: 'Original', unofficial: false };
}

const plain = (text: string) => text.toLocaleLowerCase().normalize('NFKD').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** The names a song may go by: its title and file name, also without number and artist. */
function describe(track: MusicTrack, album: MusicAlbum): Entry {
  const read = [track.file, track.title].filter((text): text is string => !!text).map(readVersion);
  const version = read.find(r => r.kind !== 'Original') ?? read[0] ?? readVersion('');
  let artist = plain(album.artist);
  const names = new Set<string>();
  for (const { name } of read) {
    const bare = name.replace(/^\d{1,3}[ ._-]+(?=\S)/, '');
    names.add(plain(name)); names.add(plain(bare));
    const parts = bare.split(' - ');
    if (parts.length > 1) { names.add(plain(parts.slice(1).join(' - '))); artist = plain(parts[0]); }
  }
  names.delete('');
  return { id: track.id, kind: version.kind, label: version.label, unofficial: version.unofficial, names: [...names], artist, length: track.duration_seconds ?? 0, available: track.available };
}

/** Same name, no other artist, and the same length: a live recording is another song. */
function same(a: Entry, b: Entry): boolean {
  return a.names.some(name => b.names.includes(name))
    && (!a.artist || !b.artist || a.artist === b.artist || a.artist === 'various artists' || b.artist === 'various artists')
    && (!a.length || !b.length || Math.abs(a.length - b.length) <= 2);
}

/** For every song that has them, all its versions, the original first. */
export function findVersions(albums: MusicAlbum[]): Map<string, Version[]> {
  const entries = albums.flatMap(album => album.tracks.map(track => describe(track, album)));
  const originals = new Map<string, Entry[]>();
  for (const entry of entries) if (entry.kind === 'Original') for (const name of entry.names) {
    const list = originals.get(name); if (list) list.push(entry); else originals.set(name, [entry]);
  }
  // The same file can be in several albums, so a song is all originals that match.
  const songs = new Map<Entry, Set<Entry>>();
  for (const made of entries) if (made.kind !== 'Original') {
    for (const original of new Set(made.names.flatMap(name => originals.get(name) ?? []))) if (same(made, original)) {
      const others = songs.get(original); if (others) others.add(made); else songs.set(original, new Set([made]));
    }
  }
  const found = new Map<string, Version[]>();
  for (const [original, others] of songs) {
    const rest = [...others].filter(other => other.available).sort((a, b) => a.label.localeCompare(b.label));
    const list = [original, ...rest.filter((other, i) => rest.findIndex(o => o.label === other.label) === i)]
      .map(({ id, kind, label, unofficial }) => ({ id, kind, label, unofficial }));
    if (list.length > 1) found.set(original.id, list);
    for (const other of others) if (!found.has(other.id)) {
      // Seen from a version, that version is itself and not a copy of it elsewhere.
      found.set(other.id, list.map(v => v.label === other.label ? { ...v, id: other.id } : v));
    }
  }
  return found;
}

/** Folder albums without the versions that belong to a song listed elsewhere. */
export function foldVersions(albums: MusicAlbum[], versions: Map<string, Version[]>): MusicAlbum[] {
  return albums.flatMap(album => {
    if (!album.in_folder) return [album];
    const tracks = album.tracks.filter(track => {
      const own = versions.get(track.id)?.find(v => v.id === track.id);
      return !own || own.kind === 'Original';
    });
    if (tracks.length === album.tracks.length) return [album];
    return tracks.length ? [{ ...album, tracks }] : [];
  });
}

/** The kinds of versions there are, such as instrumentals. */
export function versionKinds(versions: Map<string, Version[]>): string[] {
  const there = new Set([...versions.values()].flat().map(v => v.kind));
  return KINDS.map(([, kind]) => kind).filter(kind => there.has(kind));
}

/** The albums as they would be with only this kind of version: titles, artist, cover and
 *  order of the original album, and the sound of the version. */
export function versionAlbums(albums: MusicAlbum[], versions: Map<string, Version[]>, kind: string): MusicAlbum[] {
  return albums.flatMap(album => {
    const tracks = album.tracks.flatMap(track => {
      const all = versions.get(track.id);
      if (all?.[0].id !== track.id) return [];
      const version = all.find(v => v.kind === kind);
      return version ? [{ ...track, id: version.id, available: true }] : [];
    });
    return tracks.length ? [{ ...album, id: `${album.id}#${kind}`, tracks }] : [];
  });
}
