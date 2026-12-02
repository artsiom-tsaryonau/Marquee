import type { LibraryApi, MusicAlbum } from './api/contracts';
import { asError } from './api/core';

/** Publish complete lists only; older requests and closed views cannot replace them. */
export class MusicLibrary {
  albums = $state<MusicAlbum[]>([]);
  all = $state<MusicAlbum[]>([]);
  loaded = $state(false);
  error = $state('');
  private revision = 0;
  private disposed = false;

  async load(api: Pick<LibraryApi, 'musicAlbums'>, gameKey?: string): Promise<boolean> {
    if (this.disposed) return false;
    const revision = ++this.revision;
    try {
      const [albums, all] = gameKey === undefined
        ? await api.musicAlbums().then(list => [list, list])
        : await Promise.all([api.musicAlbums(gameKey), api.musicAlbums()]);
      if (this.disposed || revision !== this.revision) return false;
      this.albums = albums;
      this.all = all;
      this.loaded = true;
      this.error = '';
      return true;
    } catch (error) {
      if (!this.disposed && revision === this.revision) this.error = asError(error).message;
      return false;
    }
  }

  dispose() { this.disposed = true; this.revision++; }
}
