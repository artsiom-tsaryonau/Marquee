import assert from 'node:assert/strict';
import test from 'node:test';
import { episodeName, popularNow, shelves, nextUp, unfinished, quality, runtime, trackName } from '../src/lib/films';
import { showCues, SpeechSubtitles } from '../src/lib/filmSpeech.svelte';

const film = (extra) => ({ id: extra.id ?? 'x', title: 'T', year: null, season: null, episode: null, duration: 6000, width: 1920, height: 1080, hdr: false, position: 0, watched: false, available: true, direct: true, can_enhance: true, ...extra });

test('series share one shelf in episode order; films keep their own', () => {
  const list = [film({ id: 'e2', title: 'Show', season: 1, episode: 2 }), film({ id: 'f', title: 'Show' }), film({ id: 'e1', title: 'show', season: 1, episode: 1, watched: true })];
  const result = shelves(list);
  assert.deepEqual(result.map(s => s.films.map(f => f.id)), [['e1', 'e2'], ['f']]);
  assert.equal(nextUp(result[0]).id, 'e2');
  assert.deepEqual(unfinished(list).map(f => f.id), ['e2']);
  assert.equal(shelves(list, 'nothing').length, 0);
});

test('an episode in progress comes before an earlier unwatched one', () => {
  const [shelf] = shelves([film({ id: 'a', season: 1, episode: 1 }), film({ id: 'b', season: 1, episode: 2, position: 90 })]);
  assert.equal(nextUp(shelf).id, 'b');
  assert.deepEqual(unfinished(shelf.films).map(f => f.id), ['b']);
});

test('Continue watching and the detail page use the same episode as TV and phone', () => {
  for (const [first, second, available, expected, resume] of [
    [60, 240, true, 'e2', ['e2']],
    [0, 20, true, 'e1', []],
    [0, 30, true, 'e1', []],
    [60, 240, false, 'e1', ['e1']],
  ]) {
    const episodes = [
      film({ id: 'e2', episode: 2, position: second, available }),
      film({ id: 'e1', episode: 1, position: first }),
    ];
    assert.equal(nextUp(shelves(episodes)[0]).id, expected);
    assert.deepEqual(unfinished(episodes).map(f => f.id), resume);
  }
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
  const track = (language, title = '') => trackName({ id: 1, language, title, picture: false }, 1);
  assert.equal(track('eng'), 'English');
  assert.equal(track('ger', 'Commentary'), 'German · Commentary');
  assert.equal(track('und'), 'Track 2');
  assert.equal(track('en.forced'), 'en.forced');
});

test('lines written from speech arrive once, and start over with a new writing', async () => {
  const line = (n) => ({ start: n, end: n + 1, text: `${n}` });
  let all = [line(0), line(1)], sound = 1, running = true;
  const asked = [];
  const api = {
    filmSpeech: async (_id, after) => { asked.push(after); return { available: true, running, busy: false, message: '', error: '', reached: 0, sound, total: all.length, cues: all.slice(after) }; },
    filmSpeechStart: async () => {}, filmSpeechStop: async () => { running = false; },
  };
  const speech = new SpeechSubtitles(api, 'film', 1e6);
  await speech.load();
  all = [...all, line(2)];
  await speech.load();
  assert.deepEqual(speech.cues.map(c => c.text), ['0', '1', '2']);
  assert.deepEqual(asked, [0, 2]);
  sound = 2; all = [line(5)];
  await speech.load();
  assert.deepEqual(speech.cues.map(c => c.text), ['5']);
  await speech.stop();
  assert.equal(speech.state.running, false);
  speech.dispose();
});

test('lines are timed from where the film starts', () => {
  globalThis.VTTCue = class { constructor(start, end, text) { Object.assign(this, { start, end, text }); } };
  const track = { cues: [], addCue(c) { this.cues.push(c); }, removeCue(c) { this.cues.splice(this.cues.indexOf(c), 1); } };
  const cues = [{ start: 1, end: 3, text: 'gone' }, { start: 9, end: 12, text: 'cut' }, { start: 20, end: 21, text: 'later' }];
  showCues(track, cues, 10);
  assert.deepEqual(track.cues.map(c => [c.start, c.end, c.text]), [[0, 2, 'cut'], [10, 11, 'later']]);
  showCues(track, [...cues, { start: 30, end: 31, text: 'new' }], 10, 3);
  assert.equal(track.cues.length, 3);
  showCues(track, cues, 0);
  assert.equal(track.cues.length, 3);
});
