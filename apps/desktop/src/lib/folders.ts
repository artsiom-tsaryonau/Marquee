/** Albums that are folders know their `place`: the path from the library folder, such as
 *  `Music/stem-test/hum-test`. */
type Placed = { place?: string | null };

const holds = (outer: Placed, inner: Placed) => !!outer.place && !!inner.place?.startsWith(`${outer.place}/`);

/** The folders directly inside this one. A folder without anything to play is passed over. */
export function inside<T extends Placed>(albums: T[], album: T): T[] {
  const below = albums.filter(other => holds(album, other));
  return below.filter(one => !below.some(other => holds(other, one)));
}

/** The folder this one is in, if that is an album too. */
export function outside<T extends Placed>(albums: T[], album: T): T | undefined {
  return albums.filter(other => holds(other, album)).sort((a, b) => b.place!.length - a.place!.length)[0];
}

/** Where a folder is, without the library folder and its own name: `stem-test / hum-test`. */
export const above = ({ place }: Placed) => (place ?? '').split('/').slice(1, -1).join(' / ');

/** Whether all words are in the text: "hum test" finds "hum-test". */
export function hasWords(text: string, query: string): boolean {
  const low = text.toLocaleLowerCase();
  return query.toLocaleLowerCase().split(/\s+/).every(word => low.includes(word));
}
