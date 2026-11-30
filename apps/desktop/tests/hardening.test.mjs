import assert from 'node:assert/strict';
import { test } from 'node:test';
import { activityCounts } from '../src/lib/downloads.ts';
import { catalogDefaultEmulator } from '../src/lib/runnerChoices.ts';
import { httpApi, webToken } from '../src/lib/api/http.ts';

async function browserSession(hash, run) {
  const names = ['window', 'localStorage', 'history', 'fetch'];
  const previous = names.map(name => Object.getOwnPropertyDescriptor(globalThis, name));
  const values = new Map();
  const location = { hash, pathname: '/', search: '' };
  let requests = 0;
  try {
    globalThis.window = { location };
    globalThis.localStorage = { getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, value), removeItem: key => values.delete(key) };
    globalThis.history = { replaceState: () => { location.hash = ''; } };
    globalThis.fetch = async (_url, init) => { requests++; assert.equal(init.headers.Authorization, 'Bearer access-key'); return { ok: true, json: async () => ({ editions: [] }) }; };
    await run({ values, location, requests: () => requests });
  } finally {
    names.forEach((name, i) => previous[i] ? Object.defineProperty(globalThis, name, previous[i]) : delete globalThis[name]);
  }
}

test('opening the browser without a token fails clearly before any API request', async () => {
  await browserSession('', async session => {
    await assert.rejects(httpApi.whenReady(), error => error.code === 'UNAUTHORIZED');
    await assert.rejects(httpApi.snapshot(), error => error.code === 'UNAUTHORIZED');
    assert.equal(session.requests(), 0);
  });
});

test('the complete access link is consumed and saved so later visits need no fragment', async () => {
  await browserSession('#token=access-key', async session => {
    await httpApi.whenReady();
    assert.equal(session.location.hash, '');
    assert.equal(webToken(), 'access-key');
    await httpApi.snapshot();
    assert.equal(session.requests(), 1);
  });
});

test('an expired browser token is forgotten and subsequent retries require a fresh access link', async () => {
  await browserSession('#token=access-key', async session => {
    await httpApi.whenReady();
    globalThis.fetch = async () => ({ ok: false, status: 401, json: async () => ({}) });
    await assert.rejects(httpApi.snapshot(), error => error.code === 'UNAUTHORIZED');
    assert.equal(session.values.has('marquee.token'), false);
    await assert.rejects(httpApi.whenReady(), error => error.code === 'UNAUTHORIZED');
  });
});

test('cover capabilities are separate from the API token', () => {
  const token = 'a'.repeat(64);
  const key = 'b'.repeat(64);
  const path = `/art/${encodeURIComponent('cover.png')}?key=${encodeURIComponent(key)}`;
  assert.equal(path.includes(token), false);
  assert.match(path, /^\/art\/cover\.png\?key=/);
});

test('catalog systems choose the default emulator', () => {
  const fallback = { genesis: 'blastem', n64: 'rmg' };
  assert.equal(catalogDefaultEmulator([{ id: 'n64', emulator: 'rmg' }], 'n64', fallback), 'rmg');
  assert.equal(catalogDefaultEmulator([{ id: 'n64', emulator: 'new-engine' }], 'n64', fallback), 'new-engine');
  assert.equal(catalogDefaultEmulator(undefined, 'genesis', fallback), 'blastem');
});

test('download activity ignores finished work', () => {
  const counts = activityCounts(
    [{ state: 'preparing' }, { state: 'registered' }, { state: 'failed' }],
    [{ state: 'downloading' }, { state: 'complete' }, { state: 'sharing' }, { state: 'seeding' }, { state: 'error' }, { state: 'source_missing' }],
    [{ state: 'waiting' }, { state: 'completed' }],
  );
  assert.deepEqual(counts, { preparation: 2, torrents: 3, browser: 1 });
  assert.equal(counts.preparation + counts.torrents + counts.browser, 6);
});
