import type { GameEntry } from './types';

export const metadataFields = [
  ['cover', 'Covers'], ['year', 'Release year'], ['genre', 'Genre'],
  ['developer', 'Developer'], ['publisher', 'Publisher'], ['players', 'Players'],
  ['description', 'Description'],
] as const;
export type MetadataField = typeof metadataFields[number][0];
const knownText = (value?: string) => !!value?.trim() && !/^(unknown|n\/a|not set)$/i.test(value.trim());

export function metadataMissing(game: GameEntry, field: MetadataField): boolean {
  switch (field) {
    case 'cover': return !game.coverUrl?.trim();
    case 'year': return !(game.year > 0);
    case 'players': return !((game.players ?? game.metadata?.players ?? 0) > 0);
    default: return !knownText(game[field]);
  }
}

/** Coverage and review filtering deliberately use the same presence rules. */
export function metadataCoverage(games: GameEntry[]) {
  const personal = games.filter(game => game.source !== 'catalogue' && game.source !== 'computer');
  return { total: personal.length, fields: metadataFields.map(([id, label]) => ({
    id, label, count: personal.filter(game => !metadataMissing(game, id)).length,
  })) };
}
