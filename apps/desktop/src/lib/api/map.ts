import { convertFileSrc } from '@tauri-apps/api/core';
import { enrichIdentity } from '../unified';
import { projectCatalogue } from '../metadata';
import { artFromSeed } from '../art';
import type { GameEntry } from '../types';
import type { Edition, LibraryRoot, LibrarySnapshot, Runner } from './contracts';
import { isDesktopRuntime } from './desktop';
import { catalogDefaultEmulator } from '../runnerChoices';
import { artKey } from './http';
import { fileName } from '../format';

/** Cartridge/disc systems run by a catalogue emulator (mirrors `catalog/systems/*.json`). */
const SYSTEM_EMULATOR: Record<string, string> = {
  vita: 'vita3k', windows: 'windows', renpy: 'renpy',
  xbox360: 'xenia', ps3: 'rpcs3', genesis: 'blastem', ds: 'melonds', neogeo: 'fbneo', dreamcast: 'flycast', nes: 'mesen', snes: 'mesen', gb: 'mesen', gbc: 'mesen', pce: 'mesen', n64: 'rmg', saturn: 'ymir', '3ds': 'azahar', wiiu: 'cemu', xbox: 'xemu', psp: 'ppsspp', gamecube: 'dolphin', switch: 'eden', ps4: 'shadps4', ps5: 'kytyps5',
};
/** Backend system id -> UI platform id. */
const PLATFORM: Record<string, GameEntry['platform']> = {
  vita: 'vita', windows: 'windows', renpy: 'renpy',
  ps1: 'ps1', ps2: 'ps2', ps3:'ps3', xbox360:'xbox360', genesis: 'genesis', ds: 'ds', neogeo: 'neogeo', dreamcast: 'dreamcast', nes: 'nes', snes: 'snes', gb: 'gb', gbc: 'gbc', pce: 'tg16', n64: 'n64', saturn: 'saturn', '3ds': '3ds', wiiu: 'wiiu', xbox: 'xbox', psp: 'psp', gamecube: 'gamecube', switch: 'switch', ps4: 'ps4', ps5: 'ps5',
};

export const platformOf = (system: string): GameEntry['platform'] => PLATFORM[system] ?? 'unknown';

export function runnerSupports(runner: Runner, system: string): boolean {
  system = system === 'tg16' ? 'pce' : system;
  if (runner.systems) return runner.systems.includes(system);
  // Older fixtures/snapshots carry no capability list.
  if (SYSTEM_EMULATOR[system]) return runner.id === `runner.${SYSTEM_EMULATOR[system]}.marquee`;
  return ['ps1', 'ps2'].includes(system) && (runner.kind === (system === 'ps1' ? 'duckstation' : 'pcsx2') || runner.kind === 'fake');
}

function pickRunner(snap: Pick<LibrarySnapshot, 'runners' | 'settings' | 'systems'>, system = 'ps2', override?: string | null, serial?: string | null): Runner | null {
  system = system === 'tg16' ? 'pce' : system;
  // The same order as the core: the owner's choice for this game, then a runner
  // made for this exact title, then the system-wide choice.
  const titled = serial ? snap.runners.find(r => r.available && r.titles?.includes(serial) && runnerSupports(r, system))?.id : undefined;
  const selected = override ?? titled ?? snap.settings.selected_runner_ids?.[system];
  if (selected) return snap.runners.find(r => r.id === selected && runnerSupports(r, system)) ?? null;
  const legacy = snap.runners.find(r => r.id === snap.settings.selected_runner_id && r.available && runnerSupports(r, system));
  if (legacy) return legacy;
  const compatible = snap.runners.filter(r => runnerSupports(r, system) && r.available);
  const emulator = catalogDefaultEmulator(snap.systems, system, SYSTEM_EMULATOR);
  return compatible.find(r => emulator ? r.id === `runner.${emulator}.marquee` : r.source === 'marquee') ?? compatible.find(r => !r.titles?.length) ?? null;
}

export function editionToGame(edition: Edition, snap: LibrarySnapshot): GameEntry {
  const runner = pickRunner(snap, edition.system, edition.runner_override, edition.serial);
  const platform = PLATFORM[edition.system] ?? 'unknown';
  const media = snap.media.find((m) => m.id === edition.media_id);
  const rootOffline = snap.roots.some((r: LibraryRoot) => r.system === edition.system && r.status === 'offline' && !!media && (media.path === r.path || media.path.startsWith(`${r.path}/`))) && !media?.available;
  let setupState: GameEntry['setupState'] = 'runner_missing';
  if (runner?.available) setupState = runner.bios_state;
  else if (runner) setupState = 'runner_missing';
  return {
    id: edition.id,
    runnerOverride: edition.runner_override ?? undefined,
    versions: edition.versions ?? undefined,
    title: edition.title,
    tagline: [edition.serial, edition.region, (edition.disc_count ?? 0) > 1 ? `${edition.disc_count} discs` : null]
      .filter(Boolean).join(' · '),
    platform,
    discCount: edition.disc_count,
    source: 'rom',
    launchMethod: edition.system === 'renpy' ? 'native' : edition.system === 'windows' ? 'compatibility' : 'emulation',
    installed: !edition.missing && !edition.installer,
    genre: edition.info?.genre ?? '',
    year: edition.info?.year ?? 0,
    developer: edition.info?.developer ?? undefined,
    publisher: edition.info?.publisher ?? undefined,
    description: edition.info?.description ?? undefined,
    descriptionSource: edition.info?.description ? edition.info.source : undefined,
    players: edition.info?.players ?? undefined,
    playtimeMin: edition.playtime_seconds / 60,
    lastPlayed: edition.last_played_at,
    addedAt: edition.imported_at,
    favorite: edition.favorite,
    serial: edition.serial ?? undefined,
    region: edition.region ?? undefined,
    mediaMissing: edition.missing,
    wanted: edition.wanted ?? undefined,
    installer: edition.installer ?? undefined,
    rootOffline,
    setupState,
    runnerId: runner?.id,
    runnerName: runner?.display_name,
    mediaIssue: media?.skip_reason ?? undefined,
    catalogueMatchSupported: !!media?.available && (media.kind === 'ps1_iso' || media.kind === 'ps2_iso'),
    ratings: { critic: null, criticCount: 0, user: null, steamReviews: null },
    timeToBeat: null,
    achievements: null,
    art: artFromSeed(`${edition.id}:${edition.title}`),
    coverUrl: coverSrc(edition.cover_path),
    coverSmallUrl: coverSrc(edition.cover_small),
  };
}

export function coverSrc(path: string | null | undefined): string | undefined {
  if (!path) return undefined;
  if (isDesktopRuntime()) {
    try {
      return convertFileSrc(path);
    } catch {
      return undefined;
    }
  }
  // Browser: covers use a directory capability, never the API token.
  const key = artKey();
  const name = fileName(path);
  return key && name ? `/art/${encodeURIComponent(name)}?key=${encodeURIComponent(key)}` : undefined;
}

export function gamesFromSnapshot(snap: LibrarySnapshot): GameEntry[] {
  // Later discs belong to the first disc's entry; DuckStation changes between them.
  const games = snap.editions.filter((edition) => !edition.disc_of);
  return projectCatalogue(games.map((edition) => enrichIdentity(editionToGame(edition, snap))), snap);
}

export { pickRunner };
