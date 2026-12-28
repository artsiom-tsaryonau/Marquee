import type { Repeat } from './music.svelte';

/** What plays after a video: the rest of its album, in order or mixed. */
export class VideoQueue {
  ids = $state<string[]>([]);
  index = $state(0);
  repeat = $state<Repeat>('off');
  shuffle = $state(false);
  private order: string[] = [];
  get current(): string | undefined { return this.ids[this.index]; }
  get hasNext() { return this.index < this.ids.length - 1 || (this.repeat !== 'off' && this.ids.length > 1); }
  get hasPrevious() { return this.index > 0; }
  start(ids: string[], id: string) {
    this.order = [...ids];
    this.ids = [...ids];
    this.index = Math.max(0, ids.indexOf(id));
    if (this.shuffle) this.mix();
  }
  /** The current video first, then all others in a random order. */
  private mix() {
    const current = this.current;
    const rest = this.ids.filter((_, at) => at !== this.index);
    for (let i = rest.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [rest[i], rest[j]] = [rest[j], rest[i]];
    }
    this.ids = current === undefined ? rest : [current, ...rest];
    this.index = 0;
  }
  setShuffle(on: boolean) {
    if (on === this.shuffle) return;
    this.shuffle = on;
    if (on) { this.mix(); return; }
    const current = this.current;
    this.ids = [...this.order];
    this.index = Math.max(0, current === undefined ? 0 : this.ids.indexOf(current));
  }
  cycleRepeat() { this.repeat = this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off'; }
  /** Goes to the next or previous video. False when there is none. */
  step(by: 1 | -1): boolean {
    if (by === 1 ? !this.hasNext : !this.hasPrevious) return false;
    if (by === 1 && this.index === this.ids.length - 1) {
      // Another round, in another order; its first video is not the one just seen.
      if (this.shuffle) { this.index = Math.floor(Math.random() * (this.ids.length - 1)); this.mix(); }
      this.index = 0;
    } else this.index += by;
    return true;
  }
}
