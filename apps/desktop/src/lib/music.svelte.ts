import type { LibraryApi, MusicAlbum, MusicTrack } from './api/contracts';
import { asError } from './api/core';
import type { Version } from './musicVersions';

type AudioOutput = Pick<HTMLAudioElement, 'src' | 'currentTime' | 'duration' | 'volume' | 'muted' | 'loop' | 'pause' | 'load' | 'play'>;
export type Repeat = 'off' | 'all' | 'one';
/** `key` tells two places of the same song in the queue apart. */
type QueueTrack = MusicTrack & { key: number; albumId: string; album: string; artist: string; artwork?: string | null; artworkSource?: string | null; /** The version picked for this place in the queue. */ as?: string };

/** Hide an import's redundant ordinal only when it matches this track's position. */
export function trackTitle(title: string, position: number): string {
  const match = title.match(/^(\d{1,3})[ ._-]+(.+)$/);
  return match && Number(match[1]) === position ? match[2] : title;
}
export function musicTime(seconds: number): string {
  const value = Number.isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0;
  return `${Math.floor(value / 60)}:${String(value % 60).padStart(2, '0')}`;
}

/** Playback belongs to the launcher, not to the mounted game details page. */
export class MusicPlayer {
  queue = $state<QueueTrack[]>([]);
  index = $state(0);
  error = $state('');
  loading = $state(false);
  paused = $state(true);
  pauseOnGame = $state(true);
  keepOnClose = $state(true);
  note = $state('');
  position = $state(0);
  duration = $state(0);
  volume = $state(0.65);
  muted = $state(false);
  queueOpen = $state(false);
  repeat = $state<Repeat>('off');
  shuffle = $state(false);
  /** All versions of each song, by the id of any of them. */
  versions = $state.raw<Map<string, Version[]>>(new Map());
  /** The kind of version to play where a song has one, such as an instrumental. */
  version = $state('');
  /** The queue as it is without shuffle, by key. */
  private order: number[] = [];
  private keys = 0;
  private output: AudioOutput | null = null;
  private generation = 0;
  private loadedTrackId: string | null = null;
  private lastAudibleVolume = 0.65;
  private resumeAt = 0;
  get current() { return this.queue[this.index]; }
  get hasNext() { return this.index < this.queue.length - 1 || (this.repeat !== 'off' && this.queue.length > 0); }
  attach(output: AudioOutput) { this.output = output; output.loop = this.repeat === 'one'; output.volume = this.volume; output.muted = this.muted; if (this.volume > 0) this.lastAudibleVolume = this.volume; }
  detach() { this.pause(); this.output = null; this.loadedTrackId = null; }
  async play(api: LibraryApi, album: MusicAlbum, trackId: string, version?: Version) {
    const tracks = album.tracks.filter(t => t.available);
    const index = tracks.findIndex(t => t.id === trackId);
    if (index < 0) { this.error = 'Track unavailable. Add its audio files again.'; return; }
    this.queue = tracks.map(t => ({ ...t, key: ++this.keys, title: trackTitle(t.title, album.tracks.findIndex(original => original.id === t.id) + 1), albumId: album.id, album: album.title, artist: album.artist, artwork: album.cover_data_url, artworkSource: album.cover_source }));
    this.order = this.queue.map(t => t.key);
    this.index = index;
    if (version) this.queue[index].as = version.id;
    if (this.shuffle) this.mix();
    await this.load(api);
  }
  /** The current song first, then all others in a random order. */
  private mix() {
    const [current] = this.queue.splice(this.index, 1);
    if (!current) return;
    const rest = [...this.queue];
    for (let i = rest.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [rest[i], rest[j]] = [rest[j], rest[i]];
    }
    this.queue = [current, ...rest];
    this.index = 0;
  }
  setShuffle(on: boolean) {
    if (on === this.shuffle) return;
    this.shuffle = on;
    if (on) { this.order = this.queue.map(t => t.key); this.mix(); return; }
    const current = this.current?.key;
    const place = new Map(this.order.map((key, at) => [key, at]));
    this.queue = [...this.queue].sort((a, b) => (place.get(a.key) ?? 0) - (place.get(b.key) ?? 0));
    this.index = Math.max(0, this.queue.findIndex(t => t.key === current));
  }
  /** One song repeats inside the audio element, without a gap for loading. */
  setRepeat(repeat: Repeat) {
    this.repeat = repeat;
    if (this.output) this.output.loop = repeat === 'one';
  }
  get currentVersions(): Version[] { return this.current ? this.versions.get(this.current.id) ?? [] : []; }
  /** What plays for this song: what was picked, the preferred version, or itself. */
  private playedId(track: QueueTrack): string {
    const all = this.versions.get(track.id);
    if (!all) return track.id;
    if (track.as && all.some(v => v.id === track.as)) return track.as;
    // A version put into an album on purpose is played as it is.
    if (!this.version || all.find(v => v.id === track.id)?.kind !== 'Original') return track.id;
    const kind = this.version.split(' · ')[0];
    return (all.find(v => v.label === this.version) ?? all.find(v => v.kind === kind))?.id ?? track.id;
  }
  get playedVersion(): Version | undefined { const id = this.current && this.playedId(this.current); return this.currentVersions.find(v => v.id === id); }
  /** Changes the version at the same place in the song, and for the songs after it. */
  async setVersion(api: LibraryApi, version: Version) {
    this.version = version.kind === 'Original' ? '' : version.label;
    this.queue.forEach(track => { track.as = undefined; });
    await this.switchTo(api, version);
  }
  /** Plays one version from an album's list; other songs are not affected. */
  async selectVersion(api: LibraryApi, album: MusicAlbum, trackId: string, version: Version) {
    if (this.current?.id !== trackId || this.current.albumId !== album.id) { await this.play(api, album, trackId, version); return; }
    if (this.playedVersion?.id === version.id) { await this.toggle(api); return; }
    await this.switchTo(api, version);
    if (this.paused && !this.loading) await this.toggle(api);
  }
  private async switchTo(api: LibraryApi, version: Version) {
    if (!this.current) return;
    this.queue[this.index].as = version.id;
    if (this.loadedTrackId === version.id) return;
    if (this.paused && !this.loading) { this.resumeAt = this.position; return; }
    await this.load(api, this.position);
  }
  cycleRepeat() { this.setRepeat(this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off'); }
  async next(api: LibraryApi, direction = 1) {
    let next = this.index + direction;
    if (next >= this.queue.length && this.hasNext) {
      // Another round, in another order; its first song is not the one just heard.
      if (this.shuffle && this.queue.length > 1) {
        this.index = Math.floor(Math.random() * (this.queue.length - 1));
        this.mix();
      }
      next = 0;
    }
    if (next < 0 || next >= this.queue.length) { this.pause(); return; }
    this.index = next; await this.load(api);
  }
  enqueue(album: MusicAlbum, trackId: string, next = false) {
    const track = album.tracks.find(t => t.id === trackId && t.available);
    if (!track) return;
    if (!this.queue.length) { this.index = 0; this.order = []; }
    const entry = { ...track, key: ++this.keys, title: trackTitle(track.title, album.tracks.indexOf(track) + 1), albumId: album.id, album: album.title, artist: album.artist, artwork: album.cover_data_url, artworkSource: album.cover_source };
    const position = next && this.queue.length ? this.index + 1 : this.queue.length;
    const after = this.current?.key;
    this.queue.splice(position, 0, entry);
    this.order.splice(next && after !== undefined ? this.order.indexOf(after) + 1 : this.order.length, 0, entry.key);
    this.note = next ? 'Added to play next.' : 'Added to queue.';
  }
  async selectQueued(api: LibraryApi, index: number) {
    if (!Number.isInteger(index) || index < 0 || index >= this.queue.length) return;
    if (index === this.index) await this.toggle(api);
    else { this.index = index; await this.load(api); }
  }
  moveQueued(index: number, direction: -1 | 1) {
    const target = index + direction;
    if (!Number.isInteger(index) || index <= this.index || target <= this.index || target >= this.queue.length) return;
    const [track] = this.queue.splice(index, 1); this.queue.splice(target, 0, track);
  }
  removeQueued(index: number) {
    if (Number.isInteger(index) && index > this.index && index < this.queue.length) this.queue.splice(index, 1);
  }
  async select(api: LibraryApi, album: MusicAlbum, trackId: string) {
    if (this.current?.id === trackId && this.current.albumId === album.id) await this.toggle(api);
    else await this.play(api, album, trackId);
  }
  async toggle(api: LibraryApi) {
    if (this.loading || !this.paused) { this.pause(); return; }
    if (!this.output || !this.current) return;
    if (this.error || !this.output.src || this.loadedTrackId !== this.playedId(this.current)) { await this.load(api, this.resumeAt); return; }
    const ticket = ++this.generation;
    this.note = ''; this.error = '';
    try {
      if (this.duration > 0 && this.output.currentTime >= this.duration) this.seek(0);
      await this.output.play();
      if (ticket === this.generation) this.paused = false;
    } catch (err) { if (ticket === this.generation) this.error = `Playback could not resume. ${asError(err).message}`; }
  }
  async previous(api: LibraryApi) {
    if (this.position > 3 || this.index === 0) this.seek(0);
    else await this.next(api, -1);
  }
  syncTime() {
    if (!this.output) return;
    this.duration = Number.isFinite(this.output.duration) ? Math.max(0, this.output.duration) : 0;
    this.position = Number.isFinite(this.output.currentTime) ? Math.max(0, this.output.currentTime) : 0;
  }
  seek(seconds: number) {
    if (!this.output || !Number.isFinite(seconds) || this.duration <= 0) return;
    this.resumeAt = 0;
    this.output.currentTime = Math.max(0, Math.min(seconds, this.duration));
    this.position = this.output.currentTime;
  }
  setVolume(value: number) {
    if (!Number.isFinite(value)) return;
    this.volume = Math.min(1, Math.max(0, value));
    if (this.volume > 0) { this.muted = false; this.lastAudibleVolume = this.volume; }
    if (this.output) { this.output.volume = this.volume; this.output.muted = this.muted; }
  }
  toggleMute() {
    if (this.muted || this.volume === 0) { this.muted = false; if (this.volume === 0) this.volume = this.lastAudibleVolume; }
    else this.muted = true;
    if (this.output) { this.output.muted = this.muted; this.output.volume = this.volume; }
  }
  private async load(api: LibraryApi, at = 0) {
    const ticket = ++this.generation;
    const output = this.output;
    if (!output || !this.current) return;
    const trackId = this.playedId(this.current);
    this.resumeAt = 0;
    output.pause(); this.paused = true; this.position = at; this.duration = 0; this.loading = true; this.error = ''; this.note = '';
    try {
      const url = await api.musicUrl(trackId);
      if (ticket !== this.generation) return;
      output.src = url; this.loadedTrackId = trackId; output.load();
      // Before the length is known this is where playback will start.
      if (at > 0) output.currentTime = at;
      await output.play();
      if (ticket === this.generation) this.paused = false;
    } catch (err) {
      if (ticket === this.generation) { this.paused = true; this.error = `Playback could not start. ${asError(err).message}`; }
    } finally { if (ticket === this.generation) this.loading = false; }
  }
  pause() { this.generation++; this.output?.pause(); this.paused = true; this.loading = false; }
  pauseForGame() {
    if (!this.pauseOnGame) return;
    this.pause();
    if (this.current) this.note = 'Paused for gameplay. Resume when you want to listen.';
  }
  removed(trackId: string) {
    if (this.current?.id === trackId) { this.pause(); this.queue = []; return; }
    const current = this.current?.id;
    this.queue = this.queue.filter(t => t.id !== trackId);
    this.index = Math.max(0, this.queue.findIndex(t => t.id === current));
  }
}

export const music = new MusicPlayer();
