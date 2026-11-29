import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MediaUrls } from '../src/lib/mediaUrls.svelte';
import { browseCollections, collectionPreview, collectionSummary, collectionTitle } from '../src/lib/mediaBrowser';

const item = (id, kind = 'image', overrides = {}) => ({ id, kind, title: id, available: true, spoiler: false, ...overrides });
const collection = (id, assets, overrides = {}) => ({ id, title: `Downloaded images · ${id}`, assets, game_keys: [], ...overrides });

test('media browsing searches titles and scopes collections to the selected media type while retaining empty collections', () => {
  const image = collection('Sonic', [item('Green Hill screenshot')]);
  const video = collection('Zelda', [item('Launch trailer', 'video')]);
  const mixed = collection('Metroid', [item('Concept art'), item('Bonus feature', 'video')]);
  const empty = collection('My collection', [], { hidden_count: 2 });
  const all = [image, video, mixed, empty];
  assert.deepEqual(browseCollections(all, 'video', '').map(c => c.id), ['Zelda', 'Metroid', 'My collection']);
  assert.deepEqual(browseCollections(all, 'image', '').map(c => c.id), ['Sonic', 'Metroid', 'My collection']);
  assert.deepEqual(browseCollections(all, 'image', ' sonic HILL ').map(c => c.id), ['Sonic']);
  assert.deepEqual(browseCollections(all, 'image', 'Bonus'), []);
  assert.deepEqual(browseCollections(all, 'video', 'Bonus').map(c => c.id), ['Metroid']);
  assert.equal(all.length, 4); assert.equal(image.title, 'Downloaded images · Sonic');
});

test('collection cards prefer linked game covers and fall back only to available non-spoiler images', () => {
  const media = collection('Game', [item('Spoiler', 'image', { spoiler: true }), item('Missing', 'image', { available: false }), item('Safe'), item('Video', 'video')], { game_keys: ['edition'] });
  const games = [{ id: 'other', coverUrl: '/wrong.png' }, { id: 'edition', coverUrl: '/game.png' }];
  assert.equal(collectionPreview(media, games).image, undefined, 'a linked cover avoids fetching a gallery thumbnail');
  assert.equal(collectionPreview(media, games).cover, '/game.png');
  assert.equal(collectionPreview(media, []).image.id, 'Safe');
  assert.equal(collectionPreview({ ...media, assets: media.assets.slice(0, 2) }, []).image, undefined);
  assert.equal(collectionPreview({ ...media, game_keys: [] }, games).cover, undefined);
  assert.equal(collectionPreview(media, [{ id: 'variant', canonicalId: 'edition', coverUrl: '/canonical.png' }]).cover, '/canonical.png');
});

test('collection labels distinguish unavailable media and shorten generated names without altering stored titles', () => {
  const media = collection('Game', [item('One'), item('Missing', 'image', { available: false }), item('Trailer', 'video')]);
  assert.equal(collectionTitle(media), 'Game');
  assert.equal(collectionTitle({ title: 'Local game icon · Game' }), 'Game');
  assert.equal(collectionTitle({ title: 'Custom · Art book' }), 'Custom · Art book');
  assert.equal(collectionSummary(media, 'image'), '2 images · 1 unavailable');
  assert.equal(collectionSummary(media, 'video'), '1 video');
  assert.equal(collectionSummary(collection('Empty', []), 'video'), '0 videos');
});

const asset = (id, available = true) => ({ id, available });

test('healthy media resolves independently; retry requests only the failed item', async () => {
  const requests = [];
  let rejectSlow;
  const media = new MediaUrls(id => {
    requests.push(id);
    return id === 'slow' && requests.filter(value => value === id).length === 1
      ? new Promise((resolve, reject) => { rejectSlow = reject; }) : Promise.resolve(`/media/${id}`);
  });
  const first = media.load([asset('healthy'), asset('slow'), asset('missing', false)]);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(media.urls.healthy, '/media/healthy', 'a pending or failing peer cannot hold back healthy previews');
  const concurrent = media.load([asset('healthy'), asset('slow')]);
  rejectSlow({ code: 'TEST', message: 'One item failed' });
  await Promise.all([first, concurrent]);
  assert.equal(media.errors.slow, 'One item failed');
  assert.equal(media.urls.healthy, '/media/healthy');
  assert.deepEqual(requests, ['healthy', 'slow'], 'unavailable and duplicate items are not requested');
  await media.load([asset('slow')]);
  assert.equal(requests.length, 2, 'reactive updates must not cause a retry loop');
  await media.retry('slow');
  assert.equal(media.urls.slow, '/media/slow');
  assert.equal(media.errors.slow, undefined);
  assert.deepEqual(requests, ['healthy', 'slow', 'slow']);
  media.dispose();
});

test('decode failures can retry and late replies do not update a closed gallery', async () => {
  let complete;
  const media = new MediaUrls(id => id === 'late'
    ? new Promise(resolve => { complete = resolve; }) : Promise.resolve('/media/image'));
  await media.load([asset('image')]);
  media.fail('image');
  assert.equal(media.urls.image, undefined);
  assert.match(media.errors.image, /could not load/);
  await media.retry('image');
  assert.equal(media.urls.image, '/media/image');
  const loading = media.load([asset('late')]);
  await Promise.resolve();
  media.dispose();
  complete('/media/late');
  await loading;
  assert.equal(media.urls.late, undefined);
});
