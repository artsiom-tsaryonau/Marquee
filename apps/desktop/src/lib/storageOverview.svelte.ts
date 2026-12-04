import type { LibraryApi, SaveSnapshot, StorageSnapshot } from './api/contracts';
import { asError } from './api/core';

/** Keep the last complete overview when either read fails; recovery clears only load errors. */
export class StorageOverview {
  snapshot = $state<StorageSnapshot | null>(null);
  saves = $state<SaveSnapshot[]>([]);
  loading = $state(false);
  error = $state('');
  private revision = 0;
  private disposed = false;

  async load(api: Pick<LibraryApi, 'storageSnapshot' | 'saveSnapshots'>) {
    if (this.disposed || this.loading) return;
    const revision = ++this.revision;
    this.loading = true;
    try {
      const [snapshot, saves] = await Promise.all([api.storageSnapshot(), api.saveSnapshots()]);
      if (this.disposed || revision !== this.revision) return;
      this.snapshot = snapshot;
      this.saves = saves;
      this.error = '';
    } catch (error) {
      if (!this.disposed && revision === this.revision) this.error = asError(error).message;
    } finally {
      if (revision === this.revision) this.loading = false;
    }
  }
  dispose() { this.disposed = true; this.revision++; }
}
