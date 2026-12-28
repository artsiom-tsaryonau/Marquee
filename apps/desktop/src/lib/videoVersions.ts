import type { OwnVideo } from './api/contracts';

/** One file of a video: the video itself, a smaller copy, or the same scenes in another look. */
export type Take = { id: string; label: string; look: string };
/** A video as it is listed. Its best file comes first in `takes`. */
export type Clip = { id: string; title: string; video: OwnVideo; takes: Take[] };

/** The picture's size by its shorter side, because phones record upright. */
function quality({ width, height, hdr }: OwnVideo) {
  const side = Math.min(width, height);
  const size = side >= 2000 ? '4K' : side >= 1300 ? '1440p' : side >= 1000 ? '1080p' : side >= 700 ? '720p' : side ? 'SD' : '';
  return [size, hdr ? 'HDR' : ''].filter(Boolean).join(' · ');
}

const COPIES: Record<string, string> = { small: 'Small', whatsapp: 'For WhatsApp', telegram: 'For Telegram', preview: 'Preview', compressed: 'Small', web: 'For the web' };
const LOOKS: Record<string, string> = { cartoon: 'Cartoon', toon: 'Cartoon', gacha: 'Gacha', anime: 'Anime', realistic: 'Realistic', photoreal: 'Realistic', clay: 'Clay', silent: 'Without sound', muted: 'Without sound', subtitled: 'With subtitles', subtitles: 'With subtitles' };
const SIZE = /^(\d{3,4}p|4k|2k|uhd|fhd)$/i;

/** `delos-battle-cartoon-small`: the video, its look, and what this copy is for. */
export function readFile(file: string) {
  const looks: string[] = [], copies: string[] = [];
  let versioned = false;
  const name = file.replace(/(^|[ _.-]+)([\p{L}\p{N}]+)(?=$|[ _.-])/gu, (whole, _gap, word: string, at: number) => {
    const key = word.toLowerCase();
    // The first word is always the name: "Small steps", "Anime night".
    if (at === 0) return whole;
    if (Object.hasOwn(LOOKS, key)) looks.push(LOOKS[key]);
    else if (Object.hasOwn(COPIES, key)) copies.push(COPIES[key]);
    else if (!SIZE.test(word)) return whole;
    versioned = true;
    return '';
  });
  return { name, look: looks.join(' · '), copy: copies.join(' · '), versioned };
}

/** A file's name as a title: "delos-all-moves-2026-12-26" is "Delos all moves 2026-12-26". */
export function readable(name: string): string {
  const text = (name.includes(' ') ? name : name.replace(/_+|-(?!\d)|(?<!\d)-/g, ' ')).replace(/\s+/g, ' ').trim();
  return text ? text[0].toLocaleUpperCase() + text.slice(1) : name;
}

const own = (video: OwnVideo) => video.title !== video.file;

/** Files in one folder with the same name but for the version, and the same length, are one
 *  video. Everything else stays by itself. */
export function clips(videos: OwnVideo[]): Clip[] {
  const named = new Map<string, { video: OwnVideo; look: string; copy: string }[]>();
  for (const video of videos) {
    const { name, look, copy } = readFile(video.file);
    const key = name.toLocaleLowerCase();
    const list = named.get(key);
    const entry = { video, look, copy };
    if (list) list.push(entry); else named.set(key, [entry]);
  }
  const found: Clip[] = [];
  for (const list of named.values()) {
    // The video itself first, then the largest picture, then the largest file.
    list.sort((a, b) => Number(!!a.look) - Number(!!b.look) || b.video.height - a.video.height || b.video.bytes - a.video.bytes);
    const groups: (typeof list)[] = [];
    for (const entry of list) {
      // A damaged file has no length and is not matched with others.
      const group = groups.find(([first]) => first.video.duration > 0 && Math.abs(first.video.duration - entry.video.duration) <= 0.5);
      if (group) group.push(entry); else groups.push([entry]);
    }
    for (const group of groups) {
      const [{ video }] = group;
      const labels = new Map<string, number>();
      const takes = group.map(({ video, look, copy }) => {
        const label = [look, quality(video), copy].filter(Boolean).join(' · ') || 'Original';
        const same = (labels.get(label) ?? 0) + 1;
        labels.set(label, same);
        return { id: video.id, look, label: same > 1 ? `${label} (${same})` : label };
      });
      const title = own(video) ? video.title : readable(group.length > 1 ? readFile(video.file).name : video.file);
      found.push({ id: video.id, title, video, takes });
    }
  }
  const place = new Map(videos.map((video, at) => [video.id, at]));
  return found.sort((a, b) => a.title.localeCompare(b.title, undefined, { numeric: true, sensitivity: 'base' }) || place.get(a.id)! - place.get(b.id)!);
}

/** One file by itself, as in an album it was put into on purpose. */
export function single(video: OwnVideo): Clip {
  return { id: video.id, title: own(video) ? video.title : readable(video.file), video, takes: [{ id: video.id, look: '', label: quality(video) || 'Original' }] };
}

/** The file to play when `label` was the last one chosen: that one, or else the same look. */
export function preferred(clip: Clip, label: string): Take {
  const look = readLook(label);
  return clip.takes.find(take => take.label === label) ?? (look ? clip.takes.find(take => take.look === look) : undefined) ?? clip.takes[0];
}
const readLook = (label: string) => Object.values(LOOKS).find(look => label.startsWith(look)) ?? '';
