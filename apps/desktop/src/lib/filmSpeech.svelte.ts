import type { FilmCue, FilmSpeech, LibraryApi } from './api/contracts';
import { asError } from './api/core';

type Api = Pick<LibraryApi, 'filmSpeech' | 'filmSpeechStart' | 'filmSpeechStop'>;

/** Subtitles written from a film's speech: follows them while they are being written. */
export class SpeechSubtitles {
  state = $state<Omit<FilmSpeech, 'cues'> | null>(null);
  cues = $state.raw<FilmCue[]>([]);
  error = $state('');
  private timer: ReturnType<typeof setTimeout> | undefined;
  private disposed = false;
  constructor(private api: Api, private film: string, private every = 1500) {}

  async load() {
    clearTimeout(this.timer);
    try {
      let next = await this.api.filmSpeech(this.film, this.cues.length);
      // The lines started over, so the ones here belong to an earlier writing.
      if (this.state && (next.sound !== this.state.sound || next.total < this.cues.length)) {
        this.cues = [];
        next = await this.api.filmSpeech(this.film, 0);
      }
      if (this.disposed) return;
      const { cues, ...state } = next;
      if (cues.length) this.cues = [...this.cues, ...cues];
      this.state = state;
      this.error = state.error;
      if (state.running) this.timer = setTimeout(() => void this.load(), this.every);
    } catch (error) { if (!this.disposed) this.error = asError(error).message; }
  }

  async start(sound: number | null) {
    this.error = ''; this.cues = [];
    try { await this.api.filmSpeechStart(this.film, sound); await this.load(); return true; }
    catch (error) { this.error = asError(error).message; return false; }
  }
  async stop() { try { await this.api.filmSpeechStop(); } catch (error) { this.error = asError(error).message; } await this.load(); }
  dispose() { this.disposed = true; clearTimeout(this.timer); }
}

/** Puts the lines on the player's own text track, timed for a film that starts at `offset`. */
export function showCues(track: TextTrack, cues: FilmCue[], offset: number, from = 0) {
  if (!from) for (const cue of [...(track.cues ?? [])]) track.removeCue(cue);
  for (const { start, end, text } of cues.slice(from)) {
    if (end > offset) track.addCue(new VTTCue(Math.max(0, start - offset), end - offset, text));
  }
}
