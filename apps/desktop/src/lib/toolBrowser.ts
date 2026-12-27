import type { EmulatorInfo, Runner } from './api/contracts';
import type { PortEntry } from './types';

type Tool = {
  t: string; ready: boolean; platforms: string[];
  e?: Pick<EmulatorInfo, 'status' | 'firmware'>;
  p?: Pick<PortEntry, 'status'>;
  r?: Pick<Runner, 'bios_state'>;
};
export type ToolAvailability = 'all' | 'available' | 'attention';

/** Display/filter aliases only; never rewrite a launcher's actual system IDs. */
export function toolPlatform(platform: string) {
  return platform === 'pc-windows' ? 'windows' : platform === 'tg16' ? 'pce' : platform === 'wiiware' ? 'wii' : platform === 'xbox360-digital' ? 'xbox360' : platform;
}

/** Include saved games (even without files) and configured folders, not catalogue discovery. */
export function libraryToolPlatforms(games: { source: string; platform: string }[], roots: { system: string }[]) {
  const platforms = new Set([...games.filter(game => game.source !== 'catalogue' && game.source !== 'computer').map(game => game.platform), ...roots.map(root => root.system)]
    .filter(platform => platform && platform !== 'unknown').map(toolPlatform));
  // General PC launchers/connections serve PC games without claiming console support.
  if (['windows', 'pc-linux', 'renpy'].some(platform => platforms.has(platform))) platforms.add('pc');
  return platforms;
}

export function toolInLibrary(item: Pick<Tool, 'platforms'>, platforms: ReadonlySet<string>) {
  return item.platforms.some(platform => platforms.has(toolPlatform(platform)));
}

export function toolPlatformCounts(items: Pick<Tool, 'platforms'>[]) {
  const counts = new Map<string, number>();
  for (const item of items) for (const platform of new Set(item.platforms.map(toolPlatform))) {
    counts.set(platform, (counts.get(platform) ?? 0) + 1);
  }
  return [...counts.entries()];
}

export function toolNeedsAttention(item: Tool) {
  return !item.ready || (item.t === 'emulator' && (item.e?.status === 'update' || !!item.e?.firmware?.some(file => file.required && !file.present)))
    || (item.t === 'port' && item.p?.status !== 'ready')
    || (item.t === 'runner' && item.r?.bios_state === 'missing');
}

export function toolMatchesFilters(item: Tool, filters: { platform: string; kind: string; availability: ToolAvailability }) {
  return (!filters.platform || item.platforms.some(platform => toolPlatform(platform) === filters.platform))
    && (!filters.kind || item.t === filters.kind || (filters.kind === 'bios' && item.t === 'bios-empty'))
    && (filters.availability === 'all' || (filters.availability === 'available' ? item.ready : toolNeedsAttention(item)));
}

/** Opaque surfaces keep metadata readable independently of theme and artwork. */
export const toolBadgePalette = {
  neutral: { ink: '#eef3ff', background: '#172137' },
  ok: { ink: '#a7f3d0', background: '#0b2e25' },
  warn: { ink: '#fde68a', background: '#3b2d0c' },
};
