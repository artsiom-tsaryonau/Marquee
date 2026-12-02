export const gameDetailTabs = ['overview', 'media', 'metadata'] as const;
export type GameDetailTab = typeof gameDetailTabs[number];

export function nextGameDetailTab(current: GameDetailTab, key: string): GameDetailTab {
  if (key === 'Home') return gameDetailTabs[0];
  if (key === 'End') return gameDetailTabs[gameDetailTabs.length - 1];
  const offset = key === 'ArrowRight' ? 1 : key === 'ArrowLeft' ? -1 : 0;
  return gameDetailTabs[(gameDetailTabs.indexOf(current) + offset + gameDetailTabs.length) % gameDetailTabs.length];
}

/** Leave browser/OS shortcuts such as Ctrl+Home and Alt+Left untouched. */
export function isTabNavigationKey(event: Pick<KeyboardEvent, 'key' | 'altKey' | 'ctrlKey' | 'metaKey'>): boolean {
  return !event.altKey && !event.ctrlKey && !event.metaKey &&
    ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key);
}
