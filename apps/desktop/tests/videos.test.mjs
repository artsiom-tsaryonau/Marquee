import assert from 'node:assert/strict';
import test from 'node:test';
import { clips, preferred, readable, readFile, single } from '../src/lib/videoVersions';
import { VideoQueue } from '../src/lib/videoQueue.svelte';
import { above, hasWords, inside, outside } from '../src/lib/folders';
import { VideoControls } from '../src/lib/mediaControls';

const video = (file, duration, height, extra = {}) => ({ id: file, file, title: file, duration, width: Math.round(height * 16 / 9), height, bytes: height * 1000, hdr: false, position: 0, watched: false, available: true, direct: true, can_enhance: true, year: null, season: null, episode: null, ...extra });
const listed = list => list.map(clip => [clip.title, clip.takes.map(take => take.label)]);

test('smaller copies and other looks of a video are one video, the best file first', () => {
  assert.deepEqual(listed(clips([
    video('delos-battle-small', 46.07, 720), video('delos-battle-cartoon', 46, 1080),
    video('delos-battle-cartoon-small', 46.07, 720), video('delos-battle', 46, 1080),
    video('delos-all-moves-2026-12-26-whatsapp', 47.67, 720), video('delos-all-moves-2026-12-26', 47.67, 1440),
    video('delos_whatsapp_720p', 55.43, 720), video('delos_telegram_1080p', 55.42, 1080),
  ])), [
    ['Delos', ['1080p · For Telegram', '720p · For WhatsApp']],
    ['Delos all moves 2026-12-26', ['1440p', '720p · For WhatsApp']],
    ['Delos battle', ['1080p', '720p · Small', 'Cartoon · 1080p', 'Cartoon · 720p · Small']],
  ]);
});

test('videos that only look alike stay by themselves', () => {
  const titles = list => clips(list).map(clip => clip.title);
  // Another length, another number, another name, or a name that starts with such a word.
  assert.equal(clips([video('walk', 5, 720), video('walk-small', 9, 720)]).length, 2);
  assert.equal(clips([video('take 1', 5, 720), video('take 2', 5, 720)]).length, 2);
  assert.equal(clips([video('lionel-show-2026-12-26-1080p', 49.13, 1080), video('lionel-third-person-2026-12-26-1080p', 48.78, 1080)]).length, 2);
  assert.equal(clips([video('a', 0, 0), video('a-small', 0, 0)]).length, 2);
  assert.deepEqual(readFile('Small steps').versioned, false);
  assert.equal(single(video('phone', 5, 1920, { width: 1080 })).takes[0].label, '1080p');
  assert.deepEqual(titles([video('clip-small', 5, 720)]), ['Clip small']);
  assert.equal(readable('Recording from 2026-12-25 18-58-33.36'), 'Recording from 2026-12-25 18-58-33.36');
});

test('a name given by the owner wins, and the chosen version is kept for the next video', () => {
  const [clip] = clips([video('b-cartoon', 5, 1080), video('b', 5, 1080, { title: 'My battle' })]);
  assert.equal(clip.title, 'My battle');
  assert.equal(preferred(clip, 'Cartoon · 720p').id, 'b-cartoon');
  assert.equal(preferred(clip, '').id, 'b');
  assert.equal(preferred(single(clip.video), 'Cartoon').id, 'b');
});

test('the queue goes through an album, repeats it and mixes it', () => {
  const queue = new VideoQueue();
  queue.start(['a', 'b', 'c'], 'b');
  assert.equal(queue.step(1), true); assert.equal(queue.current, 'c');
  assert.equal(queue.step(1), false); assert.equal(queue.current, 'c');
  queue.cycleRepeat();
  assert.equal(queue.step(1), true); assert.equal(queue.current, 'a');
  assert.equal(queue.step(-1), false);
  queue.setShuffle(true);
  assert.equal(queue.current, 'a'); assert.deepEqual([...queue.ids].sort(), ['a', 'b', 'c']);
  queue.step(1); const now = queue.current;
  queue.setShuffle(false);
  assert.deepEqual(queue.ids, ['a', 'b', 'c']); assert.equal(queue.current, now);
  queue.setShuffle(true);
  for (let i = 0; i < 20; i++) { const before = queue.current; assert.equal(queue.step(1), true); assert.notEqual(queue.current, before); }
  queue.start(['only'], 'only'); assert.equal(queue.hasNext, false);
});

test('media keys go through the videos and are not taken back from the music', () => {
  globalThis.MediaMetadata ??= class { constructor(data) { Object.assign(this, data); } };
  const handlers = {}, session = { metadata: null, setActionHandler: (name, run) => { handlers[name] = run; } }, steps = [];
  const keys = new VideoControls(session, by => steps.push(by));
  keys.take('Battle', 'Clips'); handlers.nexttrack(); handlers.previoustrack();
  assert.deepEqual(steps, [1, -1]); assert.equal(session.metadata.title, 'Battle');
  keys.release(); assert.equal(handlers.nexttrack, null);
  keys.take('Battle', 'Clips'); keys.lost(); session.metadata = 'song'; keys.release();
  assert.equal(session.metadata, 'song');
});

test('a folder shows the folders inside it, and words find names with hyphens', () => {
  const albums = ['Music/stem-test', 'Music/stem-test/hum-test', 'Music/stem-test/hum-test/voice only', 'Music/stem-test/empty/soft', 'Music/stem-test 2', null].map(place => ({ place }));
  const places = list => list.map(album => album.place);
  assert.deepEqual(places(inside(albums, albums[0])), ['Music/stem-test/hum-test', 'Music/stem-test/empty/soft']);
  assert.deepEqual(inside(albums, albums[5]), []);
  assert.equal(outside(albums, albums[2]), albums[1]);
  assert.equal(outside(albums, albums[3]), albums[0]);
  assert.equal(outside(albums, albums[0]), undefined);
  assert.deepEqual(albums.map(above), ['', 'stem-test', 'stem-test / hum-test', 'stem-test / empty', '', '']);
  assert.ok(hasWords('hum-test', 'Hum test') && hasWords('hum-test', '') && !hasWords('stem-test', 'hum test'));
});
