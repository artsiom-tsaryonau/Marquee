import type { AppError, CoreEvent, LibraryApi } from './contracts';
import { asError, commands, type Call } from './core';

const TOKEN_KEY = 'marquee.token';

/**
 * The browser surface of a running Marquee. Open the address the desktop app (or
 * `marquee run web`) prints once: it ends in `#token=…`. The token is kept for next
 * time and removed from the address bar.
 */
export function webToken(): string | null {
  if (typeof window === 'undefined') return null;
  const fromHash = new URLSearchParams(window.location.hash.replace(/^#/, '')).get('token');
  try {
    if (fromHash) {
      localStorage.setItem(TOKEN_KEY, fromHash);
      history.replaceState(null, '', window.location.pathname + window.location.search);
      return fromHash;
    }
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return fromHash;
  }
}

export function forgetWebToken() {
  try {
    localStorage.removeItem(TOKEN_KEY);
  } catch {
    /* nothing to forget */
  }
}

const token = () => webToken() ?? '';

let artKeyValue: string | null = null;
const artKeyListeners = new Set<() => void>();

/** Cover capability for the browser. Null until `loadArtKey` finishes. Never the API token. */
export function artKey(): string | null {
  return artKeyValue;
}

export function watchArtKey(listener: () => void): () => void {
  artKeyListeners.add(listener);
  return () => artKeyListeners.delete(listener);
}

export function loadArtKey(): Promise<string | null> {
  if (!webToken()) return Promise.resolve(null);
  if (artKeyValue) return Promise.resolve(artKeyValue);
  return request<string>('/api/art_key', { method: 'POST', body: '{}' })
    .then((key) => {
      artKeyValue = typeof key === 'string' && !key.includes(token()) ? key : null;
      for (const listener of artKeyListeners) listener();
      return artKeyValue;
    })
    .catch(() => null);
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const credential = token();
  if (!credential) {
    throw { code: 'UNAUTHORIZED', message: 'Open the full Marquee browser address ending in #token=….' } satisfies AppError;
  }
  let res: Response;
  try {
    res = await fetch(path, {
      ...init,
      headers: { Authorization: `Bearer ${credential}`, 'Content-Type': 'application/json' },
    });
  } catch {
    throw {
      code: 'UNREACHABLE',
      message: 'Marquee is not running. Start the desktop app (or `marquee run web`).',
    } satisfies AppError;
  }
  const body = (await res.json().catch(() => null)) as unknown;
  if (!res.ok) {
    if (res.status === 401) {
      forgetWebToken();
      throw {
        code: 'UNAUTHORIZED',
        message: 'Open the full address Marquee printed in its terminal, the one ending in #token=…',
      } satisfies AppError;
    }
    throw asError(body ?? { code: 'NETWORK', message: `HTTP ${res.status}` });
  }
  return body as T;
}

const call: Call = <T>(cmd: string, args?: Record<string, unknown>) =>
  request<T>(`/api/${cmd}`, { method: 'POST', body: JSON.stringify(args ?? {}) });

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export const httpApi: LibraryApi = {
  kind: 'web',
  ...commands(call),
  mediaUrl:(id)=>call('media_url',{id}),
  filmUrl:(id)=>call('film_url',{id}),
  async pickMedia(kind) {return window.prompt(`Absolute ${kind==='image'?'PNG, JPEG or WebP':kind==='video'?'MP4 or WebM':'PNG, JPEG, WebP, MP4 or WebM'} paths on the Marquee host, one per line. Selected files are copied.`)?.split('\n').map(p=>p.trim()).filter(Boolean)??[];},
  async pickMediaDisc() {return window.prompt('Absolute ISO image path on the Marquee host')?.trim()||null;},
  musicUrl: (trackId) => call('music_url', { track_id: trackId }),
  async pickMusicCover() {
    return window.prompt('Absolute JPEG or PNG picture path on the Marquee computer (not a browser upload)')?.trim() || null;
  },
  async pickMusic() {
    const paths = window.prompt('Audio paths on the computer running Marquee, one absolute path per line (MP3, FLAC, OGG or WAV). This copies files; it is not a browser upload.');
    return paths?.split('\n').map(p => p.trim()).filter(Boolean) ?? [];
  },
  async pickPs3Firmware() {
    return window.prompt('Absolute PS3UPDAT.PUP path on the Marquee computer (not a browser upload)')?.trim() || null;
  },
  async pickPortRom() {
    return window.prompt('Absolute Nintendo 64 ROM path on the Marquee computer (not a browser upload)')?.trim() || null;
  },
  async pickConsoleContent() {
    return window.prompt('Absolute PS4 PKG, Xbox 360 ISO or console RAR path on the Marquee computer (not a browser upload)')?.trim() || null;
  },
  async pickPs3Content() {
    return window.prompt('Absolute PS3 content path on the Marquee computer (not a browser upload)')?.trim() || null;
  },
  async pickArchives() {
    const path = window.prompt('Absolute ZIP/7z/RAR archive path on the computer running Marquee (not a browser upload)');
    return path?.trim() ? [path.trim()] : [];
  },
  async pickPackage() {
    return window.prompt('Absolute .marquee package path on the computer running Marquee (not a browser upload)')?.trim() || null;
  },
  async pickTorrent() {
    return window.prompt('Absolute .torrent path on the Marquee computer (not a browser upload)')?.trim() || null;
  },
  // A browser cannot name files on the Marquee computer: paths are typed instead.
  pickGameFiles: async () => [],
  onFileDrop: async () => () => {},
  async pickRoot(title) {
    // A browser cannot open a native folder dialog; the path is on the machine running Marquee.
    const path = window.prompt(title ? `${title}: absolute folder path on the Marquee host (not a browser upload)` : 'Folder on the Marquee machine that holds your game files');
    return path && path.trim() ? path.trim() : null;
  },
  async pickExecutable() {
    return window.prompt('Absolute executable path on the Marquee machine');
  },
  webUrl: async () => null,
  openWeb: async () => { throw new Error('This library is already open in your browser.'); },
  subscribe(handler) {
    let stopped = false;
    void (async () => {
      let after: number | null = null;
      let lost = false;
      while (!stopped) {
        try {
          const query: string = after === null ? '' : `?after=${after}`;
          const res: { seq: number; events: CoreEvent[] } = await request(`/api/events${query}`);
          if (stopped) break;
          after = res.seq;
          for (const event of res.events) handler(event);
          if (lost) {
            // The backend may be another process now (the desktop app took over):
            // reload what could have changed while nothing was listening.
            lost = false;
            handler({ type: 'preferences_changed' });
            handler({ type: 'library_changed' });
          }
        } catch {
          // A new backend counts its events from the start again.
          after = null;
          lost = true;
          await sleep(2000);
        }
      }
    })();
    return () => {
      stopped = true;
    };
  },
  async whenReady() {
    if (!webToken()) throw { code: 'UNAUTHORIZED', message: 'Open the full Marquee browser address ending in #token=….' } satisfies AppError;
  },
};
