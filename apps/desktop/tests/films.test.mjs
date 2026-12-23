import assert from 'node:assert/strict';
import test from 'node:test';
import { episodeName, popularNow, shelves, nextUp, unfinished, quality, runtime, trackName } from '../src/lib/films';

const film = (extra) => ({ id: extra.id ?? 'x', title: 'T', year: null, season: null, episode: null, duration: 6000, width: 1920, height: 1080, hdr: false, position: 0, watched: false, available: true, direct: true, can_enhance: true, ...extra });

test('series share one shelf in episode order; films keep their own', () => {
  const list = [film({ id: 'e2', title: 'Show', season: 1, episode: 2 }), film({ id: 'f', title: 'Show' }), film({ id: 'e1', title: 'show', season: 1, episode: 1, watched: true })];
  const result = shelves(list);
  assert.deepEqual(result.map(s => s.films.map(f => f.id)), [['e1', 'e2'], ['f']]);
  assert.equal(nextUp(result[0]).id, 'e2');
  assert.equal(shelves(list, 'nothing').length, 0);
});

test('an episode in progress comes before an earlier unwatched one', () => {
  const [shelf] = shelves([film({ id: 'a', season: 1, episode: 1 }), film({ id: 'b', season: 1, episode: 2, position: 90 })]);
  assert.equal(nextUp(shelf).id, 'b');
  assert.deepEqual(unfinished(shelf.films).map(f => f.id), ['b']);
});

test('labels', () => {
  assert.equal(quality(film({ width: 3840, height: 1600, hdr: true })), '4K · HDR');
  assert.equal(quality(film({ width: 1920, height: 800 })), '1080p');
  assert.equal(runtime(6000), '1 h 40 min');
  assert.equal(runtime(0), '');
});

test('a popular title points at the copy in the library', () => {
  const all = shelves([film({ id: 'a', info_key: 'movie:a' }), film({ id: 'b', title: 'Show', season: 1, episode: 2, info_key: 'series:show' })]);
  const info = { 'series:show': { imdb: 'tt1', episodes: { '1x02': 'Second' } } };
  const list = popularNow([{ imdb: 'tt1' }, { imdb: 'tt2' }], info, all);
  assert.deepEqual(list.map(t => t.shelf?.key), ['series:show', undefined]);
  assert.equal(episodeName(all[1].films[0], info['series:show']), 'Second');
  assert.equal(episodeName(all[1].films[0]), '');
});

test('tracks are named by language and title', () => {
  const track = (language, title = '') => trackName({ id: 1, language, title }, 1);
  assert.equal(track('eng'), 'English');
  assert.equal(track('ger', 'Commentary'), 'German · Commentary');
  assert.equal(track('und'), 'Track 2');
  assert.equal(track('en.forced'), 'en.forced');
});
