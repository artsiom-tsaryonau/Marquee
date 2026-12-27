import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MediaUrls } from '../src/lib/mediaUrls.svelte';
import { browseCollections, collectionPreview, collectionSummary, collectionTitle } from '../src/lib/mediaBrowser';
import { mediaContext, toolsContext, settingsContext, gameDetailContext, BrowseScroll } from '../src/lib/browseContext';
import { commands } from '../src/lib/api/core';
import { GameArtwork, featuredImages } from '../src/lib/gameArtwork.svelte';
import { TorrentFileReview } from '../src/lib/torrentReview.svelte';

test('featured artwork prefers backgrounds, excludes spoilers and survives independent URL failures',async()=>{
  const asset=(id,title,over={})=>({id,title,kind:'image',available:true,spoiler:false,...over});
  const collection={assets:[asset('shot','Screenshot 1'),asset('bg','Background artwork'),asset('secret','Screenshot 2',{spoiler:true}),asset('cover','Box cover'),asset('gone','Screenshot 3',{available:false})]};
  assert.deepEqual(featuredImages([collection,collection]).map(item=>item.id),['bg','shot']);
  const art=new GameArtwork();
  await art.load({mediaCollections:async()=>[collection],mediaUrl:async id=>{if(id==='shot')throw new Error('Unavailable');return '/'+id;}},'game');
  assert.equal(art.items.length,1);assert.equal(art.items[0].kind,'hero');
  let finish;const pending=art.load({mediaCollections:()=>new Promise(resolve=>finish=resolve),mediaUrl:async id=>'/'+id},'old-game');
  art.dispose();finish([collection]);await pending;assert.deepEqual(art.items,[]);
});

test('torrent reviews clear the old path/token on replacement failure and ignore disposed pickers',async()=>{
  const review=new TorrentFileReview();
  await review.choose({pickTorrent:async()=>'/first.torrent',transferReview:async()=>({review_token:'first'})});
  assert.equal(review.path,'/first.torrent');
  await review.choose({pickTorrent:async()=>'/broken.torrent',transferReview:async()=>{throw new Error('Malformed metadata');}});
  assert.equal(review.review,null);assert.equal(review.path,'');assert.equal(review.error,'Malformed metadata');
  let finish;const pending=review.choose({pickTorrent:()=>new Promise(resolve=>finish=resolve),transferReview:async()=>({review_token:'late'})});
  review.dispose();finish('/late.torrent');await pending;assert.equal(review.review,null);
});

test('linked video commands are shared and external videos stay in video browsing',async()=>{
  const calls=[];const api=commands(async(cmd,args)=>{calls.push([cmd,args]);});
  await api.mediaLinkVideo('collection','Trailer','https://youtu.be/abcdefghijk');await api.mediaOpenLink('video-id');
  assert.deepEqual(calls,[['media_link_video',{collection_id:'collection',title:'Trailer',url:'https://youtu.be/abcdefghijk'}],['media_open_link',{id:'video-id'}]]);
  const collection={id:'collection',title:'Trailers',game_keys:[],assets:[{id:'video-id',title:'Trailer',kind:'video',available:true,external_url:'https://www.youtube.com/watch?v=abcdefghijk'}]};
  assert.equal(browseCollections([collection],'video','trailer').length,1);
  assert.equal(browseCollections([collection],'image','trailer').length,0);
});

test('Settings category and game detail tabs retain context without sharing state between games',()=>{
  assert.equal(settingsContext.category,'appearance');
  settingsContext.category='emulation';
  assert.equal(settingsContext.category,'emulation');
  const game=gameDetailContext('game-a');game.tab='metadata';
  assert.equal(gameDetailContext('game-a').tab,'metadata');
  assert.equal(gameDetailContext('game-b').tab,'overview');
  settingsContext.category='appearance';
});

test('media browsing context survives remounts and separates tabs, games and Tools', () => {
  const game=mediaContext(false,'context-game-a');
  Object.assign(game.image,{query:'art',collectionId:'collection-a',visibleCount:72,assetVisible:96,scrollY:800});
  game.section='images'; game.soundtrack.selected='album-a';
  assert.equal(mediaContext(false,'context-game-a'),game);
  assert.equal(mediaContext(false,'context-game-a').image.visibleCount,72);
  assert.equal(mediaContext(false,'context-game-a').image.assetVisible,96);
  assert.equal(game.video.query,'');
  assert.equal(mediaContext(false,'context-game-b').image.collectionId,'');
  assert.equal(mediaContext(true).section,'soundtrack');
  assert.equal(mediaContext(true,'ignored-game'),mediaContext(true));
  assert.equal(toolsContext.query,'');
  assert.equal(game.soundtrack.selected,'album-a');
});

function scrollSession(run) {
  const names=['window','requestAnimationFrame','cancelAnimationFrame'];
  const previous=names.map(name=>Object.getOwnPropertyDescriptor(globalThis,name));
  const listeners=new Map(),frames=new Map(),calls=[];let next=0;
  try{
    globalThis.window={scrollY:0,addEventListener:(name,handler)=>listeners.set(name,handler),removeEventListener:name=>listeners.delete(name),scrollTo:(_x,y)=>{calls.push(y);window.scrollY=y;listeners.get('scroll')?.();}};
    globalThis.requestAnimationFrame=handler=>{frames.set(++next,handler);return next;};
    globalThis.cancelAnimationFrame=id=>frames.delete(id);
    run({listeners,frames,calls});
  }finally{names.forEach((name,i)=>previous[i]?Object.defineProperty(globalThis,name,previous[i]):delete globalThis[name]);}
}

test('scroll restores once after content loads and cleanup prevents late frames moving another page', () => {
  scrollSession(({listeners,frames,calls})=>{
    const saved={scrollY:800},scroll=new BrowseScroll(saved);
    scroll.restore();const frame=[...frames.values()][0];frames.clear();frame();
    assert.deepEqual(calls,[800]);
    window.scrollY=1200;listeners.get('scroll')();assert.equal(saved.scrollY,1200);
    scroll.restore();assert.equal(frames.size,0);
    scroll.dispose();assert.equal(listeners.size,0);
    const next=new BrowseScroll({scrollY:400});next.restore();const late=[...frames.values()][0];
    next.dispose();late();assert.deepEqual(calls,[800]);
  });
});

test('user interaction during a slow load cancels automatic scroll restoration', () => {
  scrollSession(({listeners,frames,calls})=>{
    const saved={scrollY:800},scroll=new BrowseScroll(saved);
    scroll.restore();const late=[...frames.values()][0];
    window.scrollY=50;listeners.get('wheel')();late();
    assert.equal(saved.scrollY,50);assert.equal(frames.size,0);assert.deepEqual(calls,[]);
    scroll.dispose();
  });
});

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
  assert.equal(collectionSummary(media, 'image'), '2 pictures · 1 unavailable');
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

test('tab navigation leaves browser shortcuts intact while plain keys keep wrapping and boundary selection', async () => {
  const { isTabNavigationKey, nextGameDetailTab } = await import('../src/lib/gameDetails.ts');
  const key = name => ({ key: name, altKey: false, ctrlKey: false, metaKey: false });
  assert.equal(isTabNavigationKey(key('Home')), true);
  assert.equal(nextGameDetailTab('media', 'Home'), 'overview');
  assert.equal(nextGameDetailTab('media', 'End'), 'metadata');
  assert.equal(nextGameDetailTab('metadata', 'ArrowRight'), 'overview');
  assert.equal(nextGameDetailTab('overview', 'ArrowLeft'), 'metadata');
  assert.equal(isTabNavigationKey({ ...key('Home'), ctrlKey: true }), false);
  assert.equal(isTabNavigationKey({ ...key('End'), metaKey: true }), false);
  assert.equal(isTabNavigationKey({ ...key('ArrowLeft'), altKey: true }), false);
  assert.equal(isTabNavigationKey(key('Tab')), false);
});

test('setup lookup keeps known requirements on failure, retries, and ignores stale or closed views', async () => {
  const { SetupLookup } = await import('../src/lib/setup.svelte');
  const lookup = new SetupLookup();
  const known = { system: 'ps5', title_id: 'PPSA02530', needs: [{ id: 'build', ready: false }] };
  await lookup.load({ editionSetup: async () => known }, 'game');
  await lookup.load({ editionSetup: async () => { throw new Error('Offline'); } }, 'game');
  assert.equal(lookup.value.title_id, known.title_id);assert.equal(lookup.error, 'Offline');assert.equal(lookup.loading, false);
  let finish;
  const old = lookup.load({ editionSetup: () => new Promise(resolve => finish = resolve) }, 'game');
  await lookup.load({ editionSetup: async () => ({ ...known, title_id: 'new' }) }, 'other');
  finish(known);await old;
  assert.equal(lookup.value.title_id, 'new');assert.equal(lookup.error, '');
  const closed = lookup.load({ editionSetup: () => new Promise(resolve => finish = resolve) }, 'other');
  lookup.cancel();finish(known);await closed;
  assert.equal(lookup.value.title_id, 'new');
});

test('initial setup failure remains distinct from confirmed ready and succeeds on retry', async () => {
  const { SetupLookup } = await import('../src/lib/setup.svelte');
  const lookup = new SetupLookup();
  await lookup.load({ editionSetup: async () => { throw new Error('Unavailable'); } }, 'game');
  assert.equal(lookup.value, null);assert.equal(lookup.error, 'Unavailable');
  await lookup.load({ editionSetup: async () => ({ system: 'ps4', title_id: 'game', needs: [] }) }, 'game');
  assert.equal(lookup.error, '');assert.deepEqual(lookup.value.needs, []);
});

test('storage retry clears a load error and partial failure preserves the previous complete overview', async () => {
  const { StorageOverview } = await import('../src/lib/storageOverview.svelte');
  const overview = new StorageOverview();
  const api = { storageSnapshot: async () => ({ marker: 'healthy', scanning: false }), saveSnapshots: async () => [{ id: 'save' }] };
  await overview.load({ ...api, storageSnapshot: async () => { throw new Error('Offline'); } });
  assert.equal(overview.snapshot, null);assert.match(overview.error, /Offline/);
  await overview.load(api);
  assert.equal(overview.error, '');assert.equal(overview.snapshot.marker, 'healthy');
  await overview.load({ storageSnapshot: async () => ({ marker: 'partial' }), saveSnapshots: async () => { throw new Error('Saves unavailable'); } });
  assert.equal(overview.snapshot.marker, 'healthy');assert.equal(overview.saves[0].id, 'save');assert.match(overview.error, /Saves unavailable/);
  await overview.load(api);assert.equal(overview.error, '');
});

test('closing Storage prevents a late reply from publishing', async () => {
  const { StorageOverview } = await import('../src/lib/storageOverview.svelte');
  const overview = new StorageOverview();let finish;
  const pending = overview.load({ storageSnapshot: () => new Promise(resolve => finish = resolve), saveSnapshots: async () => [] });
  overview.dispose();finish({ marker: 'late' });await pending;
  assert.equal(overview.snapshot, null);
});
