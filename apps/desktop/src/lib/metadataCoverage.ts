import type { GameEntry } from './types';

/** Count known facts on personal entries; discoveries do not inflate coverage. */
export function metadataCoverage(games: GameEntry[]) {
  const personal = games.filter(game => game.source !== 'catalogue');
  const text = (value?: string) => !!value?.trim();
  return { total: personal.length, fields: [
    { label: 'Covers', count: personal.filter(g => text(g.coverUrl)).length },
    { label: 'Release year', count: personal.filter(g => g.year > 0).length },
    { label: 'Genre', count: personal.filter(g => text(g.genre)).length },
    { label: 'Developer', count: personal.filter(g => text(g.developer)).length },
    { label: 'Publisher', count: personal.filter(g => text(g.publisher)).length },
    { label: 'Players', count: personal.filter(g => (g.players ?? 0) > 0).length },
    { label: 'Description', count: personal.filter(g => text(g.description)).length },
  ] };
}
