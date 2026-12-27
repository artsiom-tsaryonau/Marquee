import assert from 'node:assert/strict';
import { test } from 'node:test';

const { byLikeness, computerLabel, elsewhere, gamesElsewhere, placesOf } = await import('../src/lib/computers');
const { canPlay, gameStatus } = await import('../src/lib/presentation');

const pc = (id, name, os, more = {}) => ({ id, name, os, online: true, seen_at: 1, same_as: null, ended: false, games: 1, ...more });
const copy = (computer, game = 'g') => ({ computer, game, title: 'Game', bytes: 1, linked: false });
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
  assert.deepEqual(gameStatus(games[0]), { label: 'On studio · offline', tone: 'dim' });
});

test('likely matches come first', () => {
  const titles = ['Tetris', 'Zelda II', 'The Legend of Zelda (USA)'].map((title) => ({ title }));
  assert.equal(byLikeness('Legend of Zelda, The', titles)[0].title, 'The Legend of Zelda (USA)');
});
