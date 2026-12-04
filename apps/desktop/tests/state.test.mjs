import assert from 'node:assert/strict';
import { after, beforeEach, mock, test } from 'node:test';

mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
const { app } = await import('../src/lib/state.svelte');
const { installOption, installables } = await import('../src/lib/install');
const { artFromSeed } = await import('../src/lib/art');
const fixtureGame = (id, over = {}) => ({
  id, title: id, tagline: '', platform: 'ps2', source: 'rom', installed: true, genre: '', year: 0, playtimeMin: 0,
  lastPlayed: null, addedAt: '', favorite: false, ratings: { critic: null, criticCount: 0, user: null, steamReviews: null },
  timeToBeat: null, achievements: null, art: artFromSeed(id), launchMethod: 'emulation', ...over,
});
const fixturePort = (id, over = {}) => ({ id, name: id, game: id, family: 'Native', platform: 'pc-linux', upstream: 'upstream', version: '1', status: 'ready', requirement: '', art: artFromSeed(id), ...over });
const initialGames = [fixtureGame('disc-a'), fixtureGame('disc-b'), fixtureGame('disc-c')];
const initialPorts = [fixturePort('opengoal')];

test('opening the browser is a native action with duplicate suppression and retryable errors', async () => {
  const api = app.api;
  let calls = 0, finish;
  try {
    app.webOpening = false;
    app.api = { ...api, openWeb: () => { calls++; return new Promise(resolve => finish = resolve); } };
    const pending = app.openWeb();
    assert.equal(app.webOpening, true);
    await app.openWeb(); assert.equal(calls, 1);
    finish(); await pending;
    assert.equal(app.webOpening, false);
    assert.match(app.toast, /Opening your library/);
    app.api = { ...api, openWeb: async () => { throw new Error('No browser opener found'); } };
    await app.openWeb();
    assert.equal(app.webOpening, false); assert.equal(app.toast, 'No browser opener found');
    app.api = { ...api, openWeb: async () => { calls++; } };
    await app.openWeb(); assert.equal(calls, 2);
  } finally { app.api = api; app.webOpening = false; }
});

beforeEach(() => {
  app.games = structuredClone(initialGames);
  app.ports = structuredClone(initialPorts);
  app.portDialogId = null;
  app.portErrors = {};
  app.portBusy = {};
  app.intakeOpen=false; app.intakePaths=[]; app.adds.open=false;
  app.history = [];
  app.route = 'home';
  app.gameId = null;
  app.heroId = app.games[0].id;
  app.runnerSelectionBusy = false;
  app.runnerSelectionUnconfirmed = false;
  app.launching = null;
  app.running = null;
  app.installToolId = null;
  app.installOptionId = null;
});
after(() => mock.timers.reset());

const { editionToGame, pickRunner, gamesFromSnapshot } = await import('../src/lib/api/map');
const { metadataMatches, versions } = await import('../src/lib/metadata');
function catalogueFixture() {
  return { id:'vimm:123',game_id:'123',system:'ps2',title:'Source title',regions:'Europe | USA',languages:'en fr',version:'1.0',rating:'10',url:'https://vimm.net/vault/123',has_detail:true,
    media:[{media_id:'456',filename:'game.iso',version:'1.0',regions:['Europe'],languages:['en','fr'],size:'1 MB',serial:'',crc32:'',md5:'',sha1:''}],
    players:1,year:null,ratings:{graphics:10,sound:10,gameplay:10,overall:10},rating_votes:2,verified_at:'2026-10-18',
    cover:{data_url:'data:image/png;base64,test',credit:'source',source_url:'https://github.com/libretro-thumbnails/'},exported_at:'export date',imported_at:'import date' };
}
test('catalogue discoveries cannot launch and have attributed metadata rather than invented critic scores', () => {
  const snap=discSnapshot(); snap.catalogue={records:[catalogueFixture()],systems:[],links:[]};
  const game=gamesFromSnapshot(snap).find(g=>g.source==='catalogue');
  assert.equal(game.installed,false); assert.equal(game.setupState,undefined); assert.equal(game.ratings.critic,null);
  assert.equal(game.metadata.rating_votes,2); assert.equal(game.players,1); assert.equal(game.year,0); assert.ok(game.coverUrl.startsWith('data:'));
  const api=app.api; let launches=0;
  try { app.api={...api,launch:()=>{launches++;}}; app.play(game); assert.equal(launches,0); assert.equal(app.launching,null); }
  finally {app.api=api;}
});
test('metadata links enrich only the chosen installation and preserve identity, title, history and launch setup', () => {
  const snap=discSnapshot(); snap.editions[1].playtime_seconds=120; snap.editions[1].favorite=true;
  snap.catalogue={records:[catalogueFixture()],systems:[],links:[{edition_id:'e2',record_id:'vimm:123',media_id:'456',method:'manual',valid:true}]};
  const games=gamesFromSnapshot(snap), local=games.find(g=>g.id==='e2');
  assert.equal(local.title,'Vice City'); assert.equal(local.source,'rom'); assert.equal(local.playtimeMin,2); assert.equal(local.favorite,true);
  assert.equal(local.runnerId,'pcsx2'); assert.equal(local.revision,'1.0'); assert.equal(local.region,'Europe');
  assert.equal(games.find(g=>g.id==='e1').metadata,undefined);
  snap.catalogue.links[0].valid=false;
  assert.equal(gamesFromSnapshot(snap).find(g=>g.id==='e2').metadata,undefined);
});
test('region language revision and player filters match one concrete entry with unknowns excluded', () => {
  const snap=discSnapshot(); snap.catalogue={records:[catalogueFixture()],systems:[],links:[]};
  const game=gamesFromSnapshot(snap).find(g=>g.source==='catalogue');
  assert.ok(metadataMatches(game,'Europe','fr','1.0','single'));
  assert.equal(metadataMatches(game,'Japan','fr','1.0','single'),false);
  assert.equal(metadataMatches(game,'Europe','de','1.0','single'),false);
  assert.equal(metadataMatches(game,'Europe','fr','2.0','single'),false);
  assert.equal(metadataMatches(game,'Europe','fr','1.0','multi'),false);
  assert.equal(metadataMatches(fixtureGame('unknown'),'Europe','','',''),false);
  assert.deepEqual(versions(game),['1.0']);
  game.metadata.media.push({media_id:'789',version:'2.0',regions:['USA'],languages:['en']});
  assert.equal(metadataMatches(game,'Europe','fr','2.0','single'),false);
  assert.ok(metadataMatches(game,'USA','en','2.0','single'));
});
test('linked variants without locale evidence keep local identity instead of catalogue-wide labels', () => {
  const snap=discSnapshot(); snap.editions[1].region='USA';
  const record=catalogueFixture(); record.media[0].regions=[]; record.media[0].languages=[];
  snap.catalogue={records:[record],systems:[],links:[{edition_id:'e2',record_id:record.id,media_id:'456',method:'manual',valid:true}]};
  const local=gamesFromSnapshot(snap).find(g=>g.id==='e2');
  assert.equal(local.region,'USA'); assert.equal(local.languages,undefined);
  assert.equal(metadataMatches(local,'Europe','','',''),false);
  const discovery=gamesFromSnapshot(snap).find(g=>g.source==='catalogue');
  assert.equal(discovery.region,'Europe | USA');
});
test('canonical pce catalogue identity displays on the TurboGrafx platform', () => {
  const snap=discSnapshot(); const record=catalogueFixture(); record.system='pce';
  snap.catalogue={records:[record],systems:[],links:[]};
  assert.equal(gamesFromSnapshot(snap).find(g=>g.source==='catalogue').platform,'tg16');
});
function discSnapshot() {
  return { roots: [], media: [{ id: 'm1', path: '/roms/ps1/game.cue', available: true, skip_reason: null }, { id: 'm2', path: '/roms/ps2/game.iso', available: true, skip_reason: null }], sessions: [],
    editions: [{ id: 'e1', system: 'ps1', title: 'Metal Gear Solid', media_id: 'm1', missing: false, cover_path: null, playtime_seconds: 0 }, { id: 'e2', system: 'ps2', title: 'Vice City', media_id: 'm2', missing: false, cover_path: null, playtime_seconds: 0 }],
    runners: [{ id: 'pcsx2', kind: 'pcsx2', display_name: 'PCSX2', available: true, bios_state: 'unverified' }], settings: { selected_runner_id: 'pcsx2' } };
}
test('mixed disc library keeps PS1 categories and setup separate from PS2', () => {
  const [ps1, ps2] = gamesFromSnapshot(discSnapshot());
  assert.equal(ps1.platform, 'ps1'); assert.equal(ps1.genre, ''); assert.equal(ps1.setupState, 'runner_missing'); assert.equal(ps1.runnerId, undefined);
  assert.equal(ps2.platform, 'ps2'); assert.equal(ps2.runnerId, 'pcsx2');
});
test('DS and Neo Geo entries use their own platforms and runner readiness', () => {
  const snap=discSnapshot();
  snap.editions[0].system='ds'; snap.editions[1].system='neogeo';
  snap.editions[1].missing=true; snap.media[1].skip_reason='Legacy split set needs parent ROMs';
  snap.runners=[{id:'runner.melonds.marquee',kind:'emulator',display_name:'melonDS',available:true,bios_state:'unverified'},
    {id:'runner.fbneo.marquee',kind:'emulator',display_name:'FinalBurn Neo',available:true,bios_state:'unverified'}];
  const [ds,neo]=gamesFromSnapshot(snap);
  assert.equal(ds.platform,'ds'); assert.equal(ds.runnerName,'melonDS'); assert.equal(ds.setupState,'unverified');
  assert.equal(neo.platform,'neogeo'); assert.equal(neo.runnerName,'FinalBurn Neo'); assert.equal(neo.installed,false);
  assert.equal(neo.mediaIssue,'Legacy split set needs parent ROMs');
});
test('runner defaults are platform scoped and unavailable explicit pins stay visible', () => {
  const snap = discSnapshot(); snap.runners.push({ id: 'duck', kind: 'duckstation', display_name: 'DuckStation', available: true, bios_state: 'unverified' });
  snap.settings.selected_runner_ids = { ps1: 'duck', ps2: 'pcsx2' }; snap.settings.selected_runner_id = 'duck';
  assert.equal(pickRunner(snap, 'ps2').id, 'pcsx2'); assert.equal(pickRunner(snap, 'ps1').id, 'duck');
  snap.runners.push({ id: 'dead', kind: 'pcsx2', available: false }); snap.settings.selected_runner_ids.ps2 = 'dead';
  assert.equal(pickRunner(snap, 'ps2').id, 'dead');
  assert.equal(pickRunner(snap, 'ps2').available, false);
});
test('missing companion diagnostics reach cards without unrelated offline folders', () => {
  const snap = discSnapshot(); snap.media[0].available = false; snap.media[0].skip_reason = 'Missing CUE track: audio.bin'; snap.editions[0].missing = true;
  snap.roots = [{ system: 'ps2', path: '/other', status: 'offline' }];
  const game = editionToGame(snap.editions[0], snap);
  assert.equal(game.installed, false); assert.equal(game.mediaIssue, 'Missing CUE track: audio.bin'); assert.equal(game.rootOffline, false);
});

test('unrelated tool events never change PCSX2 installation state', () => {
  app.installingPcsx2 = false;
  app.installProgress = 'PCSX2 progress';
  app.onEvent({ type: 'tool_install_started', tool_id: 'purple', channel: 'stable' });
  app.onEvent({ type: 'tool_install_progress', tool_id: 'purple', message: 'Setting up Purple' });
  app.onEvent({ type: 'tool_install_finished', tool_id: 'purple', runner_id: null });
  app.onEvent({ type: 'tool_install_failed', tool_id: 'purple', message: 'Purple failed' });
  assert.equal(app.installingPcsx2, false);
  assert.equal(app.installProgress, 'PCSX2 progress');
});

test('Purple uses the shared command transport', async () => {
  const { commands } = await import('../src/lib/api/core');
  const calls = [];
  const api = commands(async (cmd, args) => { calls.push([cmd, args]); return {}; });
  await api.purpleStatus(); await api.installPurple(); await api.cancelPurple(); await api.openPurple();
  assert.deepEqual(calls.map(([cmd]) => cmd), ['purple_status', 'install_purple', 'cancel_purple', 'open_purple']);
});

test('back restores each game and its artwork before returning to Library', () => {
  const [a, b] = app.games;
  app.go('library');
  app.open(a);
  app.open(b);
  app.back();
  assert.equal(app.route, 'game');
  assert.equal(app.gameId, a.id);
  assert.equal(app.heroId, a.id);
  app.back();
  assert.equal(app.route, 'library');
  assert.equal(app.gameId, null);
});

test('reopening the same game does not add a duplicate history entry', () => {
  app.open(app.games[0]);
  app.open(app.games[0]);
  app.back();
  assert.equal(app.route, 'home');
  assert.equal(app.history.length, 0);
});

test('back cancels launching without changing the underlying route', () => {
  app.go('library');
  app.launching = app.games[0];
  app.back();
  assert.equal(app.launching, null);
  assert.equal(app.running, null);
  assert.equal(app.route, 'library');
});

test('install dropdown options are executable actions', () => {
  const pcsx2 = installables.find((tool) => tool.id === 'pcsx2');
  assert.equal(pcsx2.options.length, 1);
  assert.equal(installOption('pcsx2', 'auto').run.channel, 'auto');
  assert.equal(installOption('pcsx2', 'flatpak'), undefined);
  assert.equal(installOption('pcsx2', 'appimage'), undefined);
  assert.equal(installOption('pcsx2', 'setup'), undefined);
});

test('back closes the install dialog before leaving the route', () => {
  app.go('settings');
  app.openInstall('pcsx2', 'auto');
  assert.equal(app.installToolId, 'pcsx2');
  assert.equal(app.installOptionId, 'auto');
  app.back();
  assert.equal(app.installToolId, null);
  assert.equal(app.route, 'settings');
});

const { groupGames, matchesVariant, enrichIdentity, nativePortGame, canonicalId } = await import('../src/lib/unified');
const jakFixture = () => enrichIdentity(fixtureGame('jak-ps2', { serial: 'SCUS-97124', title: 'Jak and Daxter: The Precursor Legacy' }));
test('explicit game identity groups PS2 and native options without merging equal titles', () => {
  const jak = jakFixture();
  const native = nativePortGame(initialPorts.find((p) => p.id === 'opengoal'));
  const other = { ...jak, id: 'another-disc', canonicalId: undefined, editionKey: undefined };
  const grouped = groupGames([jak, native, other]);
  assert.equal(grouped.length, 2);
  assert.equal(grouped[0].entries.length, 2);
  assert.equal(grouped[1].game.id, 'another-disc');
});
test('platform and method filters must match the same installation', () => {
  const ps2 = jakFixture();
  const native = nativePortGame(initialPorts.find((p) => p.id === 'opengoal'));
  assert.equal(matchesVariant(ps2, 'ps2', 'emulation'), true);
  assert.equal(matchesVariant(native, 'pc-linux', 'native'), true);
  assert.equal([ps2, native].some((g) => matchesVariant(g, 'ps2', 'native')), false);
});
test('Jak serial enrichment keeps installation identity, custom title, and playtime', () => {
  const game = { ...initialGames[0], id: 'real-disc', serial: 'SCUS-97124', title: 'My Jak copy', playtimeMin: 91 };
  const enriched = enrichIdentity(game);
  assert.equal(enriched.id, 'real-disc'); assert.equal(enriched.title, 'My Jak copy');
  assert.equal(enriched.playtimeMin, 91); assert.equal(canonicalId(enriched), 'jak-and-daxter-tpl');
  assert.equal(enriched.screenshots.length, 3);
});
test('an anniversary edition remains a separate edition inside the same game', () => {
  const original = jakFixture();
  // Synthetic model fixture, not an advertised Jak edition.
  const anniversary = { ...original, id: 'edition-fixture', editionKey: 'anniversary-fixture', editionLabel: 'Anniversary' };
  const [group] = groupGames([original, anniversary]);
  assert.equal(group.entries.length, 2);
  assert.notEqual(group.entries[0].editionKey, group.entries[1].editionKey);
});

test('library invalidation refreshes both disc entries and installed native ports', async () => {
  const oldApi = app.api;
  const snap = { roots: [], editions: [], media: [], runners: [], sessions: [], settings: { selected_runner_id: null } };
  let snapshots = 0; let portLists = 0;
  app.api = { ...oldApi, snapshot: async () => { snapshots++; return snap; }, listPorts: async () => {
    portLists++; return [{ id: 'shipwright', name: 'Ship of Harkinian', game: 'Ocarina of Time', family: 'Native', platform: 'n64', upstream: 'HarbourMasters/Shipwright', installed_version: 'test', latest_version: null, status: 'ready', requirement: 'Supply your data', folder: '/test' }];
  }};
  try {
    app.onEvent({ type: 'library_changed' });
    await Promise.resolve(); await Promise.resolve();
    assert.equal(snapshots, 1); assert.equal(portLists, 1);
    assert.equal(app.games.length, 1); assert.equal(app.games[0].id, 'port:shipwright');
    app.applySnapshot(snap);
    assert.equal(app.games[0].id, 'port:shipwright');
  } finally { app.api = oldApi }
});

test('remembered variant stays inside the filtered choices and changes no history', () => {
  app.variantPreferences = {};
  const ps2 = jakFixture();
  const native = nativePortGame(initialPorts[0]);
  const unrelated = fixtureGame('unrelated');
  app.games = [ps2, native, unrelated];
  app.open(ps2);
  const history = app.history.length;
  app.chooseVariant(native.id);
  assert.equal(app.current.id, native.id); assert.equal(app.heroId, native.id);
  assert.equal(app.history.length, history);
  assert.equal(groupGames([ps2, native], app.variantPreferences)[0].game.id, native.id);
  assert.equal(groupGames([ps2], app.variantPreferences)[0].game.id, ps2.id);
  app.chooseVariant(unrelated.id);
  assert.equal(app.current.id, native.id);
});

test('editing a launcher draft does not mutate saved arguments', async () => {
  const { launcherDraft } = await import('../src/lib/launchers');
  const original = { id: 'test', name: 'A', executable: '/bin/true', args: ['one'], working_directory: null, pinned: false };
  const draft = launcherDraft(original); draft.args[0] = 'changed'; draft.name = 'B';
  assert.deepEqual(original.args, ['one']); assert.equal(original.name, 'A');
});

test('saving a launcher never opens it and stale refresh cannot replace saved config', async () => {
  const api = app.api; let finish; let opens = 0;
  const saved = { id: 'custom.test', name: 'Test', executable: '/bin/true', args: [], working_directory: null, pinned: true, available: true, configured: true, status: 'Ready' };
  app.api = { ...api, listLaunchers: () => new Promise((resolve) => { finish = resolve; }), saveLauncher: async () => [saved], openLauncher: async () => { opens++; } };
  try {
    const loading = app.loadLaunchers();
    const { available, configured, status, ...config } = saved;
    await app.saveLauncher(config);
    finish([]); await loading;
    assert.equal(app.launchers[0].id, saved.id); assert.equal(opens, 0);
    await app.openLauncher(saved.id); assert.equal(opens, 1);
  } finally { app.api = api; }
});

test('launcher changes refresh through the shared event surface', async () => {
  const api = app.api; let calls = 0;
  app.api = { ...api, listLaunchers: async () => { calls++; return []; } };
  try { app.onEvent({ type: 'launchers_changed' }); await Promise.resolve(); assert.equal(calls, 1); }
  finally { app.api = api; }
});

test('back closes launcher editor before leaving Tools', () => {
  app.route = 'tools'; let closed = false;
  app.closeLauncherEditor = () => { closed = true; app.closeLauncherEditor = null; };
  app.back(); assert.equal(closed, true); assert.equal(app.route, 'tools');
});

const { lutrisToGame } = await import('../src/lib/lutris');
const lutrisFixture = { id: 'lutris:test:owned:egs', name: 'Cached game', service: 'egs', store_id: 'store-id', lutris_id: null, runner: null, platform: 'unknown', installed: false, available: false, playtime_minutes: 0 };
test('cached store library retains store identity and honest installation state', () => {
  const game = lutrisToGame(lutrisFixture);
  assert.equal(game.source, 'epic'); assert.equal(game.installed, false);
  assert.equal(game.platform, 'unknown'); assert.equal(game.lutris.service, 'egs');
  assert.equal(game.lutris.storeId, 'store-id'); assert.equal(game.playtimeMin, 0);
});
test('Lutris handoff does not use PS2 launcher or fabricate a running session', async () => {
  const api = app.api; let lutrisCalls = 0; let discCalls = 0;
  app.api = { ...api, openLutrisGame: async (id) => { assert.equal(id, lutrisFixture.id); lutrisCalls++; }, launch: async () => { discCalls++; } };
  try { app.play(lutrisToGame(lutrisFixture)); await Promise.resolve(); assert.equal(lutrisCalls, 1); assert.equal(discCalls, 0); assert.equal(app.running, null); assert.equal(app.launching, null); }
  finally { app.api = api; }
});
test('explicit legacy connection adds store games and disconnect preserves other libraries', async () => {
  const api = app.api;
  const config = { enabled: true, include_owned: true, database_path: null, launcher_id: 'detected.lutris' };
  const snapshot = { config, games: [lutrisFixture], detected_paths: ['/test/pga.db'], database_path: '/test/pga.db', cached_by_service: { egs: 1 }, configured_count: 0, installed_count: 0, warnings: [] };
  const before = app.games.map((g) => g.id);
  app.api = { ...api, lutrisLibrary: async () => snapshot, configureLutris: async (cfg) => ({ ...snapshot, config: cfg, games: [] }) };
  try {
    await app.loadLutris(); assert.equal(app.games.filter((g) => g.lutris).length, 1);
    assert.deepEqual(app.games.filter((g) => !g.lutris).map((g) => g.id), before);
    app.open(app.games.find((g) => g.lutris));
    await app.configureLutris({ ...config, enabled: false });
    assert.equal(app.games.some((g) => g.lutris), false); assert.equal(app.route, 'library');
    assert.deepEqual(app.games.map((g) => g.id), before);
  } finally { app.api = api; }
});

test('emulator install shows progress, clears it afterwards, and removal asks for saves explicitly', async () => {
  const api = app.api, emulators = app.emulators;
  const calls = [];
  const info = (status) => [{ id: 'duckstation', name: 'DuckStation', systems: ['ps1'], integrated: true, requirement: 'Needs a BIOS', status, installed_version: status === 'ready' ? 'latest-1' : null }];
  const snap = { roots: [], media: [], sessions: [], editions: [], runners: [], settings: {} };
  try {
    app.api = { ...api, snapshot: async () => snap,
      installEmulator: async (id) => { calls.push(['install', id]); assert.ok(id in app.emulatorBusy); app.onEvent({ type: 'tool_install_progress', tool_id: id, message: 'Downloading…' }); assert.equal(app.emulatorBusy[id], 'Downloading…'); return info('ready'); },
      uninstallEmulator: async (id, purge) => { calls.push(['uninstall', id, purge]); return info('not_installed'); } };
    const pending = app.installEmulator(info('not_installed')[0]);
    await pending;
    assert.equal(app.emulators[0].status, 'ready'); assert.deepEqual(app.emulatorBusy, {});
    await app.uninstallEmulator(app.emulators[0], false);
    await app.uninstallEmulator(info('ready')[0], true);
    assert.deepEqual(calls, [['install', 'duckstation'], ['uninstall', 'duckstation', false], ['uninstall', 'duckstation', true]]);
    assert.deepEqual(app.emulatorBusy, {});
  } finally { app.api = api; app.emulators = emulators; }
});

test('a failed emulator install reports the error and does not stay busy', async () => {
  const api = app.api;
  try {
    app.api = { ...api, installEmulator: async () => { throw { code: 'NETWORK', message: 'offline' }; } };
    await app.installEmulator({ id: 'flycast', name: 'Flycast', requirement: '' });
    assert.equal(app.toast, 'offline'); assert.deepEqual(app.emulatorBusy, {});
  } finally { app.api = api; }
});

test('source build starts a backend job without claiming an installed emulator or game session', async () => {
  const api = app.api, emulators = app.emulators;
  const calls = [];
  const emulator = { id: 'mgba', name: 'mGBA', source_build: true, status: 'not_installed' };
  try {
    app.emulators = [emulator];
    app.api = { ...api, buildEmulator: async (id) => { calls.push(id); }, installEmulator: async () => { throw new Error('wrong installation method'); } };
    await app.installEmulator(emulator);
    assert.deepEqual(calls, ['mgba']);
    assert.equal(app.emulators[0].status, 'not_installed');
    assert.equal(app.running, null);
    assert.deepEqual(app.emulatorBusy, {});
  } finally { app.api = api; app.emulators = emulators; }
});

test('source build status, cancellation and rollback use the shared transport', async () => {
  const { commands } = await import('../src/lib/api/core');
  const calls = [];
  const api = commands(async (cmd, args) => { calls.push([cmd, args]); return null; });
  await api.buildEmulator('mgba');
  await api.emulatorBuildStatus('mgba');
  await api.cancelEmulatorBuild('mgba');
  await api.rollbackEmulator('mgba');
  assert.deepEqual(calls.map(([cmd]) => cmd), ['build_emulator', 'emulator_build_status', 'cancel_emulator_build', 'rollback_emulator']);
  assert.ok(calls.every(([, args]) => args.id === 'mgba'));
});

test('a completed source build refreshes Tools even after its dialog closes', async () => {
  const api = app.api, emulators = app.emulators;
  try {
    app.emulators = [{ id: 'mgba', source_build: true, status: 'not_installed' }];
    app.emulatorDialogId = null;
    app.api = { ...api, listEmulators: async () => [{ id: 'mgba', source_build: true, status: 'ready' }] };
    app.onEvent({ type: 'tool_install_finished', tool_id: 'mgba', runner_id: null });
    await Promise.resolve();
    assert.equal(app.emulators[0].status, 'ready');
    assert.equal(app.running, null);
  } finally { app.api = api; app.emulators = emulators; }
});

test('reduced motion combines the application and operating-system preferences', () => {
  const reduce = app.reduceMotion, system = app.systemReduceMotion;
  try {
    app.reduceMotion = false; app.systemReduceMotion = false;
    assert.equal(app.motionReduced, false);
    app.systemReduceMotion = true;
    assert.equal(app.motionReduced, true);
    app.systemReduceMotion = false; app.reduceMotion = true;
    assert.equal(app.motionReduced, true);
  } finally { app.reduceMotion = reduce; app.systemReduceMotion = system; }
});

test('remounting the desktop shell replaces its subscription and cleanup releases it', async () => {
  const api = app.api;
  let subscriptions = 0, releases = 0;
  try {
    app.api = { ...api, whenReady: async () => {}, snapshot: async () => discSnapshot(), subscribe: () => { subscriptions++; return () => { releases++; }; } };
    await app.boot(); await app.boot();
    assert.equal(subscriptions, 2);
    assert.equal(releases, 1);
    app.disconnect(); app.disconnect();
    assert.equal(releases, 2);
  } finally { app.disconnect(); app.api = api; }
});

test('missing browser credentials show a connection failure without starting subscriptions or loading a library', async () => {
  const api = app.api;
  let subscriptions = 0, snapshots = 0;
  try {
    app.api = { ...api, kind: 'web', whenReady: async () => { throw { code: 'UNAUTHORIZED', message: 'Open the complete access link' }; },
      subscribe: () => { subscriptions++; return () => {}; }, snapshot: async () => { snapshots++; return discSnapshot(); } };
    await app.boot();
    assert.equal(app.libraryStatus, 'failed');
    assert.equal(app.loadErrorCode, 'UNAUTHORIZED');
    assert.equal(app.loadError, 'Open the complete access link');
    assert.equal(subscriptions, 0); assert.equal(snapshots, 0);
    app.api = { ...app.api, whenReady: async () => {}, snapshot: async () => discSnapshot() };
    await app.boot();
    assert.equal(app.libraryStatus, 'loaded');
    assert.equal(app.loadErrorCode, null); assert.equal(app.loadError, null);
  } finally { app.disconnect(); app.api = api; }
});

test('native startup registers its event listener before awaiting readiness', async () => {
  const api = app.api;
  let subscribed = false;
  try {
    app.api = { ...api, kind: 'desktop', subscribe: () => { subscribed = true; return () => { subscribed = false; }; },
      whenReady: async () => { assert.equal(subscribed, true); }, snapshot: async () => discSnapshot() };
    await app.boot();
    assert.equal(app.libraryStatus, 'loaded');
    app.disconnect(); assert.equal(subscribed, false);
  } finally { app.disconnect(); app.api = api; }
});


test('Home never promotes catalogue discoveries to the personal default hero', () => {
  app.games = [fixtureGame('discovery', { source: 'catalogue', installed: false, lastPlayed: '2099-01-01', favorite: true, coverUrl: '/cover.jpg' }), fixtureGame('personal')];
  assert.equal(app.defaultHero().id, 'personal');
  app.games = app.games.slice(0, 1);
  assert.equal(app.defaultHero(), null);
});

test('a backend ready port stays ready after refresh', async () => {
  const api = app.api;
  try {
    app.api = { ...api, listPorts: async () => [{ id: 'shipwright', name: 'Ship of Harkinian', game: 'Ocarina of Time', family: 'Native', platform: 'n64', upstream: 'HarbourMasters/Shipwright', installed_version: '1', latest_version: null, status: 'ready', requirement: 'Supply your data', folder: '/test' }], checkPortUpdates: async () => app.api.listPorts() };
    await app.loadPorts();
    assert.equal(app.ports[0].status, 'ready');
    assert.equal(app.games.find((g) => g.id === 'port:shipwright').portStatus, 'ready');
  } finally { app.api = api; }
});


test('exact catalogue matching is offered only for available raw ISO media', () => {
  const snap = discSnapshot();
  snap.media[0].kind = 'ps1_cue'; snap.media[1].kind = 'ps2_iso';
  let entries = gamesFromSnapshot(snap);
  assert.equal(entries.find((g) => g.id === 'e1').catalogueMatchSupported, false);
  assert.equal(entries.find((g) => g.id === 'e2').catalogueMatchSupported, true);
  snap.media[1].available = false;
  entries = gamesFromSnapshot(snap);
  assert.equal(entries.find((g) => g.id === 'e2').catalogueMatchSupported, false);
});


test('emulator profiles use the shared desktop/browser command contract', async () => {
  const { commands } = await import('../src/lib/api/core');
  const calls = []; const api = commands(async (name, args) => { calls.push({name,args}); return {}; });
  const config = { mode:'custom', custom:{renderer:'Automatic',resolution_scale:2,vsync:true} };
  await api.emulatorProfile('duckstation'); await api.configureEmulatorProfile('duckstation',config);
  assert.deepEqual(calls,[{name:'emulator_profile',args:{id:'duckstation'}},{name:'configure_emulator_profile',args:{id:'duckstation',config}}]);
});


test('port dialog closes before navigation and retains the underlying Tools page', () => {
  app.route='tools'; app.portDialogId='shipwright';
  app.history=[{route:'home',gameId:null,heroId:null}];
  app.back(); assert.equal(app.portDialogId,null); assert.equal(app.route,'tools'); assert.equal(app.history.length,1);
});

test('shared port actions dispatch by availability without inventing a game session', async () => {
  const api=app.api; const calls=[];
  try {
    app.api={...api,openPortFolder:async id=>calls.push(['folder',id]),launchPort:async id=>calls.push(['launch',id]),installPort:async id=>{calls.push(['install',id]);return [];}};
    await app.runPortAction(fixturePort('missing-data',{status:'needs-data'}));
    await app.runPortAction(fixturePort('missing-rom',{status:'needs-rom'}));
    await app.runPortAction(fixturePort('installed',{status:'installed'}));
    await app.runPortAction(fixturePort('new',{status:'not-installed'}));
    assert.deepEqual(calls,[['folder','missing-data'],['folder','missing-rom'],['launch','installed'],['install','new']]);
    assert.equal(app.launching,null); assert.equal(app.running,null);
  } finally {app.api=api;}
});

test('port installation errors remain visible after busy clears and successful retry clears the error', async () => {
  const api=app.api; const port=fixturePort('shipwright',{status:'not-installed'}); let fail=true;
  try {
    app.api={...api,installPort:async()=>{if(fail)throw new Error('Download interrupted');return [];}};
    await app.runPortAction(port); assert.equal(app.portErrors.shipwright,'Download interrupted'); assert.equal(app.portBusy.shipwright,undefined);
    fail=false; await app.runPortAction(port); assert.equal(app.portErrors.shipwright,undefined);
  } finally {app.api=api;}
});

const addPlan = (path, route = 'unpack', over = {}) => ({ path, route, system: 'ps5', title: null, id: null, bytes: 5e9, needs_confirmation: false, setup: [], note: '', ...over });
const addReport = (plan, changed = true, message = 'Added.') => ({ plan, changed, message, source_removed: false });
async function withAddApi(over, run) {
  const api = app.api, apply = app.applySnapshot;
  let scans = 0, applied = 0;
  try {
    app.adds.open = false; app.adds.clear();
    app.api = { ...api, scan: async () => { scans++; return { added: 1, updated: 0, skipped_unsupported: 0, skipped_by_kind: [], unresolved_serial: 0, missing: 0 }; }, snapshot: async () => ({}), ...over };
    app.applySnapshot = () => { applied++; };
    await run(() => scans, () => applied);
  } finally { app.api = api; app.applySnapshot = apply; app.adds.clear(); app.adds.open = false; }
}

test('checking says what each thing is, changes nothing and leaves installers unticked', async () => {
  const calls = [];
  await withAddApi({
    identifyAdd: async (path) => { calls.push(path); return path === '/dl' ? [addPlan('/dl/a.rar'), addPlan('/dl/b.pkg', 'install_ps3', { needs_confirmation: true }), addPlan('/dl/c.part', 'refused', { note: 'Not finished' })] : []; },
    addPath: async () => { throw new Error('nothing may be added by checking'); },
  }, async (scans) => {
    await app.adds.check([' /dl ', '/dl', 'relative.rar', '/empty']);
    assert.deepEqual(calls, ['/dl', '/empty']);
    assert.equal(app.adds.open, true); assert.equal(app.adds.checking, false);
    assert.deepEqual(app.adds.items.map((i) => [i.plan.path, i.selected]), [['/dl/a.rar', true], ['/dl/b.pkg', false], ['/dl/c.part', false]]);
    assert.deepEqual(app.adds.problems.map((p) => p.path), ['relative.rar', '/empty']);
    app.adds.toggle('/dl/c.part', true);
    assert.deepEqual(app.adds.chosen.map((i) => i.plan.path), ['/dl/a.rar']);
    // A second check of the same file replaces its row.
    await app.adds.check(['/dl']);
    assert.equal(app.adds.items.length, 3);
    assert.equal(scans(), 0);
  });
});

test('adding continues after a failure, allows only ticked installers and rescans once', async () => {
  const calls = [];
  await withAddApi({
    identifyAdd: async () => [addPlan('/g/bad.rar'), addPlan('/g/good.rar'), addPlan('/g/dlc.pkg', 'install_ps3', { needs_confirmation: true }), addPlan('/g/gone.zip')],
    addPath: async (path, options) => {
      calls.push([path, options.deleteSource, options.allowInstall]);
      if (path.endsWith('bad.rar')) throw new Error('Unsafe archive');
      // The backend looks again and may now refuse.
      if (path.endsWith('gone.zip')) return addReport(addPlan(path, 'refused'), false, 'The download is not finished.');
      return addReport(addPlan(path));
    },
  }, async (scans) => {
    await app.adds.check(['/g']);
    app.adds.toggle('/g/dlc.pkg', true);
    await app.adds.addSelected();
    assert.deepEqual(calls, [['/g/bad.rar', false, false], ['/g/good.rar', false, false], ['/g/dlc.pkg', false, true], ['/g/gone.zip', false, false]]);
    assert.deepEqual(app.adds.items.map((i) => i.status), ['failed', 'added', 'added', 'failed']);
    assert.equal(app.adds.items[0].message, 'Unsafe archive');
    assert.equal(scans(), 1);
    assert.match(app.adds.progress, /Added 2 of 4 · 2 need attention/);
    // Added and refused rows are not added again; the failure can be retried.
    assert.deepEqual(app.adds.chosen.map((i) => i.plan.path), ['/g/bad.rar']);
  });
});

test('deleting archives is an explicit choice for one batch only', async () => {
  const deletes = [];
  await withAddApi({
    identifyAdd: async (path) => [addPlan(path)],
    addPath: async (path, options) => { deletes.push(options.deleteSource); return addReport(addPlan(path)); },
  }, async () => {
    await app.adds.check(['/g/one.rar']);
    assert.equal(app.adds.deleteSources, false);
    app.adds.deleteSources = true;
    await app.adds.addSelected();
    assert.equal(app.adds.deleteSources, false);
    await app.adds.check(['/g/two.rar']);
    await app.adds.addSelected();
    assert.deepEqual(deletes, [true, false]);
  });
});

test('a running import blocks a second one and closing the dialog does not stop it', async () => {
  let finish, adds = 0;
  await withAddApi({
    identifyAdd: async (path) => [addPlan(path)],
    addPath: async (path) => { adds++; await new Promise((done) => (finish = done)); return addReport(addPlan(path)); },
  }, async (scans) => {
    await app.adds.check(['/g/one.rar']);
    const pending = app.adds.addSelected();
    await app.adds.addSelected();
    await app.adds.check(['/g/two.rar']);
    app.adds.clear(); app.adds.remove('/g/one.rar');
    app.back();
    assert.equal(app.adds.open, false); assert.equal(adds, 1); assert.equal(app.adds.items.length, 1);
    finish(); await pending;
    assert.equal(app.adds.adding, false); assert.equal(scans(), 1);
  });
});

test('a failed library refresh is kept apart from the import and can be retried', async () => {
  let fail = true, adds = 0;
  await withAddApi({
    identifyAdd: async (path) => [addPlan(path)],
    addPath: async (path) => { adds++; return addReport(addPlan(path)); },
    scan: async () => { if (fail) throw new Error('Drive offline'); return { added: 0, updated: 0, skipped_unsupported: 0, skipped_by_kind: [], unresolved_serial: 0, missing: 0 }; },
  }, async (_scans, applied) => {
    await app.adds.check(['/g/one.rar']);
    await app.adds.addSelected();
    assert.equal(app.adds.items[0].status, 'added'); assert.equal(app.adds.scanError, 'Drive offline'); assert.equal(applied(), 0);
    fail = false; await app.adds.rescan();
    assert.equal(app.adds.scanError, null); assert.equal(adds, 1); assert.equal(applied(), 1);
  });
});

const need = (over = {}) => ({ id: 'kyty-re-engine', kind: 'build', name: 'RE Engine build', why: '', ready: false, required: true, automatic: true, ...over });

test('an added game that needs setting up is set up automatically, one at a time', async () => {
  const started = [];
  let status = { running: false, subject: null, step: null, error: null, finished: [] };
  await withAddApi({
    identifyAdd: async () => [
      addPlan('/g/pragmata.rar', 'unpack', { id: 'PPSA02530', setup: [need()] }),
      addPlan('/g/disc.rar', 'unpack', { system: 'ps2', id: 'SCES_517.19 (PAL)', setup: [need({ id: 'bios:ps2', kind: 'firmware', automatic: false })] }),
      addPlan('/g/other.rar', 'unpack', { id: 'PPSA09999', setup: [need()] }),
    ],
    addPath: async (path) => addReport((await app.api.identifyAdd()).find((p) => p.path === path)),
    startSetup: async (system, titleId) => { started.push(`${system}:${titleId}`); status = { running: false, subject: `${system}:${titleId}`, step: null, error: titleId === 'PPSA09999' ? { message: 'Building needs podman' } : null, finished: ['RE Engine build'] }; return status; },
    setupStatus: async () => status,
  }, async () => {
    app.setup.states = {};
    await app.adds.check(['/g']);
    await app.adds.addSelected();
    await app.setup.request('ps5', 'PPSA09999');
    // Firmware the owner must supply starts nothing.
    assert.deepEqual(started.slice(0, 2), ['ps5:PPSA02530', 'ps5:PPSA09999']);
    assert.equal(app.setup.states['ps5:PPSA02530'].state, 'done');
    assert.equal(app.setup.states['ps5:PPSA09999'].state, 'failed');
    assert.equal(app.setup.states['ps5:PPSA09999'].message, 'Building needs podman');
    assert.deepEqual(app.adds.items.map((i) => i.setupKey), ['ps5:PPSA02530', undefined, 'ps5:PPSA09999']);
  });
});

test('adding sends the same commands on both surfaces and leaves the rescan to the batch', async () => {
  const calls = [];
  const { commands } = await import('../src/lib/api/core');
  const api = commands(async (name, args) => { calls.push({ name, args }); });
  await api.identifyAdd('/dl'); await api.addPath('/dl/a.rar', { deleteSource: false, allowInstall: false });
  assert.deepEqual(calls, [{ name: 'identify_add', args: { path: '/dl' } }, { name: 'add_path', args: { path: '/dl/a.rar', delete_source: false, allow_install: false, scan: false } }]);
});

test('transfer persistence errors stay visible and clear after a successful refresh', async () => {
  const api=app.api, settings=app.runnerSettings;
  try {
    app.runnerSettings={...settings,torrents:{enabled:true,seeding:false,upload_kbps:0,download_kbps:0}};
    app.api={...api,transferStatus:async()=>{throw new Error('Saved transfer state is corrupt; preserved');}};
    await app.refreshTransfers(); assert.match(app.transferError,/corrupt/);
    app.api={...api,transferStatus:async()=>({enabled:true,seeding:false,items:[]})};
    await app.refreshTransfers(); assert.equal(app.transferError,''); assert.deepEqual(app.transfers.items,[]);
  } finally {app.api=api;app.runnerSettings=settings;app.transferError='';}
});

test('preparation commands keep review and execution separate and preserve exact job identity', async () => {
  const { commands } = await import('../src/lib/api/core');
  const calls = [];
  const api = commands(async (name, args) => { calls.push({name,args}); return []; });
  await api.preparationSystems();
  await api.inspectPreparation('/archives/game.zip', 'genesis');
  await api.preparationJobs();
  assert.equal(calls.some(c => c.name === 'start_preparation'), false);
  await api.startPreparation('stable-job', 'review-fingerprint');
  await api.cancelPreparation('other-job');
  assert.deepEqual(calls, [
    {name:'preparation_systems',args:undefined},
    {name:'inspect_preparation',args:{path:'/archives/game.zip',system:'genesis'}},
    {name:'preparation_jobs',args:undefined},
    {name:'start_preparation',args:{id:'stable-job',review_token:'review-fingerprint'}},
    {name:'cancel_preparation',args:{id:'other-job'}},
  ]);
});

test('manager controls share the desktop/browser transport and do not launch games', async () => {
  const { commands } = await import('../src/lib/api/core');
  const calls=[];
  const api=commands(async(name,args)=>{calls.push([name,args]);return {};});
  await api.managerStatus(); await api.startManager(); await api.stopManager();
  assert.deepEqual(calls,[['manager_status',undefined],['start_manager',undefined],['stop_manager',undefined]]);
});

test('legacy Ports navigation opens tagged Games and clears incompatible discovery filters', async () => {
  const {libraryView}=await import('../src/lib/libraryView.svelte');
  const view=libraryView('all');Object.assign(view,{discovery:true,query:'old',platform:'ps2',sourceFilter:'rom',region:'USA',favOnly:true,installedOnly:true});
  app.go('ports');
  assert.equal(app.route,'library');assert.equal(view.sourceFilter,'port');assert.equal(view.discovery,false);
  assert.equal(view.platform,'');assert.equal(view.query,'');assert.equal(view.region,'');assert.equal(view.favOnly,false);assert.equal(view.installedOnly,false);
});

test('reconnecting restores native install progress and keeps a ready port playable', async () => {
  const api=app.api;
  const pending={id:'shipwright',name:'Ship of Harkinian',game:'Ocarina of Time',family:'Native',platform:'n64',upstream:'HarbourMasters/Shipwright',installed_version:null,latest_version:null,status:'not_installed',requirement:'Supply game data',folder:null,job:{state:'installing',message:'Downloading engine…',error_code:null}};
  let list=[pending];
  app.api={...api,listPorts:async()=>list,checkPortUpdates:async()=>list,cancelPortInstall:async()=>{list=[{...pending,job:{state:'cancelled',message:'Engine installation cancelled',error_code:'PORT_CANCELLED'}}];return list;}};
  try {
    await app.loadPorts();
    assert.equal(app.portBusy.shipwright,'Downloading engine…');
    assert.equal(app.games.some(g=>g.id==='port:shipwright'),false);
    await app.cancelPortInstall(app.ports[0]);
    assert.equal(app.portBusy.shipwright,undefined);
    assert.equal(app.portErrors.shipwright,'Engine installation cancelled');
    list=[{...pending,installed_version:'pinned',status:'ready',folder:'/managed',job:{state:'installed',message:'Engine installed · game setup unchecked',error_code:null}}];
    await app.loadPorts();
    assert.equal(app.portErrors.shipwright,undefined);
    assert.equal(app.ports[0].status,'ready');
    assert.equal(app.games.find(g=>g.id==='port:shipwright').portStatus,'ready');
    const {portStatusLabel}=await import('../src/lib/presentation');
    assert.match(portStatusLabel(app.ports[0]),/Ready to play/);
  } finally { app.disconnect();app.api=api; }
});


test('TurboGrafx UI platform resolves PC Engine runners and defaults', () => {
  const runners=[{id:'runner.mesen.marquee',systems:['pce'],available:true,display_name:'Mesen'}];
  app.runners=runners; app.runnerSettings={selected_runner_ids:{pce:runners[0].id}};
  assert.deepEqual(app.runnersFor('tg16').map(r=>r.id),[runners[0].id]);
  assert.equal(app.runnerFor('tg16').id,runners[0].id);
});
test('emulator selection blocks launch and duplicate writes until confirmed, and can clear overrides', async () => {
  const api=app.api; let finish; let writes=0; const launches=[]; const snap=discSnapshot();
  snap.runners.push({id:'pcsx2-alt',kind:'pcsx2',display_name:'Alternative',available:true,bios_state:'unverified'});
  try {
    app.api={...api,setGameRunner:async(id,runner)=>{writes++; await new Promise(r=>finish=r); snap.editions[1].runner_override=runner;},snapshot:async()=>snap,launch:async(id)=>launches.push(id)};
    const pending=app.chooseGameRunner('e2','pcsx2-alt');
    assert.equal(app.runnerSelectionBusy,true); app.play(fixtureGame('e2'));
    await app.chooseGameRunner('e2',null);
    assert.equal(writes,1); assert.deepEqual(launches,[]);
    finish(); await pending;
    const selected=app.games.find(g=>g.id==='e2');
    assert.equal(selected.runnerName,'Alternative'); assert.equal(selected.runnerOverride,'pcsx2-alt');
    app.play(selected); assert.deepEqual(launches,['e2']); app.launching=null;
    app.api.setGameRunner=async(id,runner)=>{snap.editions[1].runner_override=runner;};
    await app.chooseGameRunner('e2',null);
    assert.equal(app.games.find(g=>g.id==='e2').runnerName,'PCSX2');
  } finally {app.api=api;}
});
test('failed selection reloads saved choice; failed confirmation blocks launch until retry', async () => {
  const api=app.api; let launches=0;
  try {
    app.api={...api,setGameRunner:async()=>{throw new Error('Unavailable emulator');},snapshot:async()=>discSnapshot(),launch:async()=>launches++};
    await app.chooseGameRunner('e2','missing');
    assert.equal(app.games.find(g=>g.id==='e2').runnerId,'pcsx2'); assert.equal(app.runnerSelectionBusy,false);
    app.api.snapshot=async()=>{throw new Error('Disconnected');};
    await app.chooseGameRunner('e2','missing');
    assert.equal(app.runnerSelectionUnconfirmed,true); app.play(fixtureGame('e2')); assert.equal(launches,0);
    app.api.snapshot=async()=>discSnapshot(); await app.chooseGameRunner('e2',null);
    assert.equal(app.runnerSelectionUnconfirmed,false);
  } finally {app.api=api;}
});

test('verified Xbox 360 installations map to Xenia and retain per-game selection', () => {
  const snap=discSnapshot();
  snap.editions=[{...snap.editions[0],system:'xbox360',runner_override:'runner.xenia.marquee'}];
  snap.runners=[{id:'runner.xenia.marquee',kind:'emulator',display_name:'Xenia Canary',systems:['xbox360'],available:true,bios_state:'unverified'}];
  const game=gamesFromSnapshot(snap)[0];
  assert.equal(game.platform,'xbox360'); assert.equal(game.runnerName,'Xenia Canary');
  assert.equal(game.setupState,'unverified'); assert.equal(game.runnerOverride,'runner.xenia.marquee');
});

const { emulatorChoices } = await import('../src/lib/runnerChoices');
test('emulator menu lists the default once and clears its override', () => {
  const a = { id:'xenia',display_name:'Xenia',available:true };
  const b = { id:'other',display_name:'Other',available:false };
  assert.deepEqual(emulatorChoices([a,a,b], 'xenia'), [
    { id:'xenia',value:'',label:'Xenia (default)',available:true },
    { id:'other',value:'other',label:'Other · unavailable',available:false },
  ]);
});

test('artwork refresh updates the page and releases busy state even without events', async () => {
  const api=app.api;let calls=0;
  try {
    app.fetchingArt=false;
    app.api={...api,refreshArtwork:async()=>{calls++;},snapshot:async()=>discSnapshot()};
    await app.refreshArtwork('disc-a');
    assert.equal(calls,1);assert.equal(app.fetchingArt,false);assert.ok(app.games.length);
    await app.refreshArtwork('disc-a');assert.equal(calls,2);
  } finally {app.api=api;app.fetchingArt=false;}
});


test('device link failures persist and concurrent submissions queue only once', async () => {
  const api = app.api, settings = app.runnerSettings;
  let finish, calls = 0;
  try {
    app.runnerSettings = {...settings, torrents:{enabled:true,seeding:false,upload_kbps:0,download_kbps:0}};
    app.api = {...api, transferGet:async()=>{ throw new Error('A local device address is required'); }};
    assert.equal(await app.getFromLink('magnet:?xt=bad'), false);
    assert.match(app.transferLinkError, /local device/);
    app.api = {...api, transferGet:()=>{ calls++; return new Promise(resolve => finish = resolve); }, transferStatus:async()=>({enabled:true,seeding:false,items:[]})};
    const first = app.getFromLink('  device-link  ');
    assert.equal(app.transferLinkBusy, true);
    assert.equal(await app.getFromLink('device-link'), false);
    assert.equal(calls, 1);
    finish();
    assert.equal(await first, true);
    assert.equal(app.transferLinkError, '');
    assert.equal(app.transferLinkBusy, false);
  } finally { app.api = api; app.runnerSettings = settings; app.transferLinkError = ''; app.transferLinkBusy = false; }
});
test('Stop survives a dismissed overlay, a second Stop forces it, and the end clears it', async () => {
  const api = app.api; const calls = [];
  try {
    app.api = { ...api, stopGame: async (force) => { calls.push(force); }, snapshot: async () => discSnapshot() };
    app.onEvent({ type: 'session_started', session: { id: 's', edition_id: 'disc-a', state: 'running' } });
    assert.equal(app.playingId, 'disc-a');
    app.dismissOverlay();
    assert.equal(app.running, null); assert.equal(app.playingId, 'disc-a');
    await app.stopGame(); await app.stopGame();
    assert.deepEqual(calls, [false, true]);
    app.onEvent({ type: 'session_ended', session: { id: 's', edition_id: 'disc-a', state: 'ended', duration_seconds: 5 } });
    assert.equal(app.playingId, null); assert.equal(app.stopping, false);
    await new Promise((resolve) => setImmediate(resolve));
  } finally { app.api = api; app.playingId = null; app.stopping = false; }
});

test('a runner made for one title is preferred for it and never used for another', () => {
  const runner = (id, titles = []) => ({ id, titles, systems: ['ps5'], available: true, source: 'marquee', kind: 'emulator' });
  const snap = {
    runners: [runner('runner.fork.marquee', ['PPSA01342']), runner('runner.general.marquee')],
    settings: { selected_runner_ids: {} }, systems: [],
  };
  const pick = (override, serial) => pickRunner(snap, 'ps5', override, serial)?.id;
  assert.equal(pick(null, 'PPSA01342'), 'runner.fork.marquee');
  assert.equal(pick(null, 'PPSA06732'), 'runner.general.marquee');
  assert.equal(pick(null, null), 'runner.general.marquee');
  // The owner's choice for a game still wins over the title's runner.
  assert.equal(pick('runner.general.marquee', 'PPSA01342'), 'runner.general.marquee');
  snap.settings.selected_runner_ids.ps5 = 'runner.general.marquee';
  assert.equal(pick(null, 'PPSA01342'), 'runner.fork.marquee');
  // With only the title runner installed, other games have none.
  assert.equal(pickRunner({ ...snap, runners: [snap.runners[0]], settings: { selected_runner_ids: {} } }, 'ps5', null, 'PPSA06732'), null);
});

test('saved transfers remain visible while disabled and late status responses cannot rewind them',async()=>{
  const api=app.api,settings=app.runnerSettings;
  try{
    app.runnerSettings={...settings,torrents:{enabled:false,seeding:false}};
    const pending=[];app.api={...api,transferStatus:()=>new Promise((resolve,reject)=>pending.push({resolve,reject}))};
    const old=app.refreshTransfers(),latest=app.refreshTransfers();
    pending[1].resolve({enabled:false,seeding:false,items:[{info_hash:'saved',state:'paused'}]});await latest;
    pending[0].reject(new Error('Stale failure'));await old;
    assert.equal(app.transfers.items[0].info_hash,'saved');assert.equal(app.transferError,'');
  }finally{app.api=api;app.runnerSettings=settings;app.transfers=null;app.transferError='';}
});

test('transfer controls suppress overlapping actions and retain retryable per-item errors',async()=>{
  const api=app.api;const item={info_hash:'hash',state:'downloading'};let finish,stops=0;
  try{
    app.transferBusy={};app.transferActionErrors={};
    app.api={...api,transferPause:()=>new Promise(resolve=>finish=resolve),transferStop:async()=>{stops++;throw new Error('Manager offline');},transferStatus:async()=>({enabled:true,seeding:false,items:[]})};
    const pause=app.pauseTransfer(item,true);assert.equal(app.transferBusy.hash,'pause');
    await app.stopTransfer(item);assert.equal(stops,0);
    finish();await pause;assert.equal(app.transferBusy.hash,undefined);
    await app.stopTransfer(item);assert.equal(app.transferActionErrors.hash,'Manager offline');
    app.api={...app.api,transferStop:async()=>{stops++;}};
    await app.stopTransfer(item);assert.equal(app.transferActionErrors.hash,undefined);assert.equal(stops,2);
  }finally{app.api=api;app.transferBusy={};app.transferActionErrors={};}
});

test('clipboard failure returns a manual-copy result instead of a disappearing share-link toast',async()=>{
  const previous=Object.getOwnPropertyDescriptor(globalThis,'navigator');
  try{
    Object.defineProperty(globalThis,'navigator',{configurable:true,value:{clipboard:{writeText:async()=>{throw new Error('Unavailable');}}}});
    assert.equal(await app.copyTransferLink({link:'magnet:?xt=example'}),false);
    let copied='';Object.defineProperty(globalThis,'navigator',{configurable:true,value:{clipboard:{writeText:async text=>{copied=text;}}}});
    assert.equal(await app.copyTransferLink({link:'magnet:?xt=example'}),true);assert.equal(copied,'magnet:?xt=example');
  }finally{if(previous)Object.defineProperty(globalThis,'navigator',previous);else delete globalThis.navigator;}
});

test('browser covers do not wait for tool discovery and its completion cannot replay an old snapshot', async () => {
  const api = app.api;
  const methods = ['loadPreferences', 'loadPorts', 'loadLaunchers', 'loadLutris', 'loadEmulators', 'loadBios'];
  const savedMethods = new Map(methods.map(name => [name, app[name]]));
  const globals = ['window', 'localStorage', 'history', 'fetch'];
  const savedGlobals = new Map(globals.map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)]));
  const stored = new Map();
  const location = { hash: '#token=boot-key', pathname: '/', search: '' };
  let finishTools, started;
  const toolsStarted = new Promise(resolve => started = resolve);
  const tools = new Promise(resolve => finishTools = resolve);
  let pending;
  try {
    globalThis.window = { location };
    globalThis.localStorage = { getItem: key => stored.get(key) ?? null, setItem: (key, value) => stored.set(key, value) };
    globalThis.history = { replaceState: () => { location.hash = ''; } };
    globalThis.fetch = async url => {
      assert.equal(url, '/api/art_key');
      return { ok: true, json: async () => 'cover-capability' };
    };
    for (const name of methods) app[name] = async () => {};
    app.loadPorts = async () => { started(); await tools; };
    const initial = discSnapshot(); initial.editions[0].cover_path = '/cache/art/cover.png';
    app.api = { ...api, kind: 'web', whenReady: async () => {}, snapshot: async () => initial,
      subscribe: () => () => {}, webUrl: async () => null };
    pending = app.boot();
    await toolsStarted;
    assert.match(app.games.find(g => g.id === 'e1').coverUrl, /\/art\/cover\.png\?key=cover-capability$/);
    const newer = structuredClone(initial); newer.editions[0].favorite = true;
    app.applySnapshot(newer);
    finishTools(); await pending;
    assert.equal(app.games.find(g => g.id === 'e1').favorite, true);
  } finally {
    finishTools(); await pending;
    app.disconnect(); app.api = api;
    for (const [name, value] of savedMethods) app[name] = value;
    for (const [name, descriptor] of savedGlobals) descriptor ? Object.defineProperty(globalThis, name, descriptor) : delete globalThis[name];
  }
});


test('renaming reports success and failures restore the old title for an editable retry', async () => {
  const api = app.api;
  try {
    app.api = { ...api, setDisplayTitle: async () => { throw new Error('Title rejected'); } };
    assert.equal(await app.rename(app.games[0], 'Draft title'), false);
    assert.equal(app.games[0].title, 'disc-a');
    assert.equal(app.toast, 'Title rejected');
    let complete;
    app.api = { ...api, setDisplayTitle: () => new Promise(resolve => { complete = resolve; }) };
    const pending = app.rename(app.games[0], 'Saved title');
    complete();assert.equal(await pending, true);
    assert.equal(app.games[0].title, 'Saved title');
    assert.equal(await app.rename(fixtureGame('missing'), 'New title'), false);
  } finally { app.api = api; }
});

test('build-backed launcher setup uses the reviewed setup target and is excluded from bulk downloads', async () => {
  const api = app.api, setup = app.setup, emulators = app.emulators, roots = app.roots;
  const calls = [];
  const emulator = { id: 'shadps4-ngs2', name: 'Patched shadPS4', integrated: true, source_build: false, systems: ['ps4'], status: 'not_installed', setup_build: { system: 'ps4', title_id: 'CUSA03745', ready: false } };
  try {
    app.emulators = [emulator];app.roots = [{ system: 'ps4' }];
    assert.equal(app.neededEmulators.length, 0);
    app.setup = { request: async (...args) => { calls.push(args);assert.ok(app.emulatorBusy[emulator.id]); } };
    app.api = { ...api, installEmulator: async () => { throw new Error('Must not install only the launcher'); }, listEmulators: async () => [{ ...emulator, status: 'ready' }] };
    await app.installEmulator(emulator);
    assert.deepEqual(calls, [['ps4', 'CUSA03745']]);assert.equal(app.emulators[0].status, 'ready');assert.equal(app.emulatorBusy[emulator.id], undefined);
  } finally { app.api = api;app.setup = setup;app.emulators = emulators;app.roots = roots; }
});


test('updating a launcher with a current build does not rebuild the emulator', async () => {
  const api = app.api, setup = app.setup;
  const calls = [];
  try {
    app.setup = { request: async () => { throw new Error('Current build must not rebuild'); } };
    app.api = { ...api, installEmulator: async id => { calls.push(id);return []; }, snapshot: async () => { throw new Error('No snapshot needed for this fixture'); } };
    await app.installEmulator({ id: 'shadps4-ngs2', name: 'Patched shadPS4', requirement: '', status: 'update', setup_build: { system: 'ps4', title_id: 'CUSA03745', ready: true } });
    assert.deepEqual(calls, ['shadps4-ngs2']);
  } finally { app.api = api;app.setup = setup; }
});
