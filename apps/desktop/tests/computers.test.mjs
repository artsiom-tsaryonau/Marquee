import assert from 'node:assert/strict';
import { test } from 'node:test';

const { byLikeness, computerLabel, elsewhere, gamesElsewhere, mediaElsewhere, placesOf } = await import('../src/lib/computers');
const { canPlay, gameStatus } = await import('../src/lib/presentation');

const pc = (id, name, os, more = {}) => ({ id, name, os, online: true, seen_at: 1, same_as: null, ended: false, games: 1, ...more });
const copy = (computer, game = 'g') => ({ computer, game, title: 'Game', bytes: 1, linked: false, drive: null, away: false, installer: false });
const shared = (id, copies, local = []) => ({ id, local, copies, cover_path: null, system: 'gb', title: 'Game', serial: null, region: null, bytes: 1, discs: 0, year: null, genre: null, developer: null, publisher: null, players: null, description: null });

test('a computer with two systems is named once, with the system of each copy', () => {
  const computers = [pc('l', 'studio', 'linux'), pc('w', 'DESKTOP-1', 'windows', { same_as: 'l', online: false }), pc('m', 'laptop', 'macos')];
  assert.equal(computerLabel('l', computers), 'studio · Linux');
  assert.equal(computerLabel('w', computers), 'studio · Windows');
  assert.equal(computerLabel('m', computers), 'laptop');
  assert.equal(computerLabel('gone', computers), 'Another computer');
  assert.deepEqual(elsewhere(shared('x', [copy('w')]), computers), { label: 'studio · Windows', online: false });
  assert.deepEqual(elsewhere(shared('x', [copy('w'), copy('m')]), computers), { label: '2 computers', online: true });
  assert.deepEqual([...placesOf({ source: 'rom' }, shared('x', [copy('w')]), computers)], ['l', 'here']);
  assert.deepEqual([...placesOf({ source: 'computer' }, shared('x', [copy('m')]), computers)], ['m']);
});

test('only games without a copy here become entries, and they cannot be played here', () => {
  const computers = [pc('b', 'studio', 'linux', { online: false })];
  const games = gamesElsewhere({ name: 'here', os: 'windows', computers, linked: [], games: [shared('computer:b:1', [copy('b', '1')]), shared('computer:b:2', [copy('b', '2')], ['mine'])] });
  assert.deepEqual(games.map((game) => game.id), ['computer:b:1']);
  assert.equal(canPlay(games[0]), false);
  assert.deepEqual(gameStatus(games[0]), { label: 'Offline · studio', tone: 'dim' });
});

test('likely matches come first', () => {
  const titles = ['Tetris', 'Zelda II', 'The Legend of Zelda (USA)'].map((title) => ({ title }));
  assert.equal(byLikeness('Legend of Zelda, The', titles)[0].title, 'The Legend of Zelda (USA)');
});

test('films and albums that only other computers have are listed with their disk', () => {
  const computers = [pc('b', 'studio', 'linux', { online: false })];
  const film = (title, more = {}) => ({ computer: 'b', here: false, place: 'Films (1 TB)', away: false, title, seconds: 60, year: null, season: null, episode: null, height: 480, bytes: 1, ...more });
  const films = [film('Show', { season: 1, episode: 1 }), film('Show', { season: 1, episode: 2 }), film('Mine', { here: true }), film('Film', { year: 2001, away: true })];
  const albums = [{ computer: 'b', here: false, place: null, away: false, title: 'Songs', seconds: 60, artist: 'Band', songs: 1 }];
  const media = { computers, films, albums };
  assert.deepEqual(mediaElsewhere(media, 'films').map((row) => [row.title, row.detail, row.where]), [
    ['Film', '2001 · 480p', 'studio · Films (1 TB), not connected · Offline'],
    ['Show', '2 episodes', 'studio · Films (1 TB) · Offline'],
  ]);
  assert.equal(mediaElsewhere(media, 'films', 'sho').length, 1);
  assert.deepEqual(mediaElsewhere(media, 'albums', 'band').map((row) => [row.title, row.detail]), [['Songs', 'Band · 1 song']]);
});
