import type { MusicPlayer } from './music.svelte';
import type { LibraryApi } from './api/contracts';

type Session = Pick<MediaSession, 'metadata' | 'playbackState' | 'setActionHandler' | 'setPositionState'>;
const ACTIONS = ['play', 'pause', 'stop', 'previoustrack', 'nexttrack', 'seekto', 'seekforward', 'seekbackward'] as const;

/** What the desktop shows for this song: its own name, and which version is playing. */
export function nowPlaying(music: Pick<MusicPlayer, 'current' | 'playedVersion'>): MediaMetadataInit | null {
  const song = music.current;
  if (!song) return null;
  const kind = music.playedVersion?.kind;
  return {
    title: kind && kind !== 'Original' ? `${song.title} (${kind})` : song.title,
    artist: song.artist, album: song.album,
    artwork: song.artwork ? [{ src: song.artwork }] : [],
  };
}

/** Media keys, headset buttons and the desktop's own controls work the music player.
 *  A film takes them over while it plays, and they return with the next song. */
export class MediaControls {
  private owns = false;
  constructor(private session: Session | undefined, private music: MusicPlayer, private api: LibraryApi) {}
  private set(action: (typeof ACTIONS)[number], handler: MediaSessionActionHandler | null) {
    // An engine refuses actions it does not know.
    try { this.session?.setActionHandler(action, handler); } catch { /* not offered here */ }
  }
  take() {
    if (this.owns || !this.session) return;
    this.owns = true;
    const { music, api } = this;
    this.set('play', () => { if (music.paused) void music.toggle(api); });
    this.set('pause', () => music.pause());
    this.set('stop', () => music.pause());
    this.set('previoustrack', () => void music.previous(api));
    this.set('nexttrack', () => { if (music.hasNext) void music.next(api); });
    this.set('seekto', (event) => { if (event.seekTime !== undefined) music.seek(event.seekTime); });
    this.set('seekforward', (event) => music.seek(music.position + (event.seekOffset ?? 10)));
    this.set('seekbackward', (event) => music.seek(music.position - (event.seekOffset ?? 10)));
    this.show();
  }
  release() {
    if (!this.owns || !this.session) return;
    this.owns = false;
    for (const action of ACTIONS) this.set(action, null);
    this.session.metadata = null;
    this.session.playbackState = 'none';
  }
  /** Call when the song, its version or its cover changes. */
  show() {
    if (!this.owns || !this.session) return;
    const song = nowPlaying(this.music);
    if (!song) { this.release(); return; }
    try { this.session.metadata = new MediaMetadata(song); }
    catch { this.session.metadata = new MediaMetadata({ ...song, artwork: [] }); }
  }
  /** Call when playback starts, stops or jumps. */
  progress() {
    if (!this.owns || !this.session) return;
    this.session.playbackState = this.music.paused && !this.music.loading ? 'paused' : 'playing';
    const { duration, position } = this.music;
    if (duration > 0) try { this.session.setPositionState({ duration, position: Math.min(position, duration), playbackRate: 1 }); } catch { /* optional */ }
  }
}

/** The same for a video that plays in a list: its name, and next and previous. Play and
 *  pause already reach a video that plays. */
export class VideoControls {
  private owns = false;
  constructor(private session: Session | undefined, private step: (by: 1 | -1) => void) {}
  /** Call when one of the list's videos starts. */
  take(title: string, album: string) {
    if (!this.session) return;
    this.owns = true;
    this.session.metadata = new MediaMetadata({ title, album });
    this.session.setActionHandler('previoustrack', () => this.step(-1));
    this.session.setActionHandler('nexttrack', () => this.step(1));
  }
  /** Something else plays now and has the keys. */
  lost() { this.owns = false; }
  release() {
    if (!this.owns || !this.session) return;
    this.owns = false;
    this.session.setActionHandler('previoustrack', null);
    this.session.setActionHandler('nexttrack', null);
    this.session.metadata = null;
  }
}
