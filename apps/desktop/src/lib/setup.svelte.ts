/** Setting up what games need (their emulator, or a build of Marquee's own).
 * The backend runs one setup at a time; this queues them and follows each. */
import type { LibraryApi } from './api/contracts';

export interface SetupState { state: 'queued' | 'running' | 'done' | 'failed'; message: string }

export const setupKey = (system: string, titleId: string) => `${system}:${titleId}`;

export interface SetupHost {
  api(): LibraryApi;
  /** Show newly installed emulators. */
  refresh(): Promise<void>;
  notify(message: string): void;
  /** Between status checks. */
  wait?(): Promise<void>;
}

const messageOf = (err: unknown) => (err as { message?: string })?.message ?? 'Setup failed.';

export class SetupRunner {
  states = $state<Record<string, SetupState>>({});
  private queue: Promise<void> = Promise.resolve();
  constructor(private host: SetupHost) {}

  busy(key: string) {
    const state = this.states[key]?.state;
    return state === 'queued' || state === 'running';
  }

  /** Queue a title's setup. Asking again while it waits or runs does nothing. */
  request(system: string, titleId: string): Promise<void> {
    const key = setupKey(system, titleId);
    if (this.busy(key)) return this.queue;
    this.states[key] = { state: 'queued', message: 'Setup is waiting to start.' };
    this.queue = this.queue.then(() => this.run(key, system, titleId));
    return this.queue;
  }

  private async run(key: string, system: string, titleId: string) {
    const wait = this.host.wait ?? (() => new Promise<void>((done) => setTimeout(done, 2000)));
    this.states[key] = { state: 'running', message: 'Starting setup…' };
    try {
      await this.host.api().startSetup(system, titleId);
      for (;;) {
        const status = await this.host.api().setupStatus();
        // The job is another one only if it was started somewhere else since.
        if (status.subject !== key) throw new Error('Another setup replaced this one. Try again.');
        if (!status.running) {
          if (status.error) throw new Error(status.error.message);
          const message = status.finished.length ? `Set up: ${status.finished.join(', ')}.` : 'Everything Marquee can set up is ready.';
          this.states[key] = { state: 'done', message };
          this.host.notify(message);
          await this.host.refresh().catch(() => { /* The setup itself worked. */ });
          return;
        }
        this.states[key] = { state: 'running', message: status.step ?? 'Setting up…' };
        await wait();
      }
    } catch (err) {
      this.states[key] = { state: 'failed', message: messageOf(err) };
      this.host.notify(messageOf(err));
    }
  }
}

/** A failed lookup is not evidence that a game has no requirements. */
export class SetupLookup {
  value = $state<import('./api/contracts').GameSetup | null>(null);
  error = $state('');
  loading = $state(false);
  private revision = 0;
  private edition = '';

  async load(api: Pick<LibraryApi, 'editionSetup'>, edition: string) {
    const revision = ++this.revision;
    if (edition !== this.edition) this.value = null;
    this.edition = edition;
    this.loading = true;
    this.error = '';
    try {
      const value = await api.editionSetup(edition);
      if (revision === this.revision) this.value = value;
    } catch (error) {
      if (revision === this.revision) this.error = messageOf(error);
    } finally {
      if (revision === this.revision) this.loading = false;
    }
  }
  cancel() { this.revision++; this.loading = false; }
}
