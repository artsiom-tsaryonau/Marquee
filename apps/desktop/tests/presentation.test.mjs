import assert from 'node:assert/strict';
import { test } from 'node:test';
import { canPlay, gameStatus, portAction, portReviewNote, emulatorName } from '../src/lib/presentation';

test('controls preserve actual keys, separate controller buttons and keep unavailable controls explicit',async()=>{
  const {controlBindings}=await import('../src/lib/controls');
  const bindings=controlBindings('J Cross · L Circle · WASD move · Q/E L1/R1 · J K U I = A B X Y · F11 fullscreen · Left Shift Circle · arrows D-pad · no L2/R2');
  assert.deepEqual(bindings[0],{keys:['J'],action:'Cross',symbol:'✕',unavailable:false});
  assert.deepEqual(bindings.find(row=>row.action==='move').keys,['W','A','S','D']);
  assert.deepEqual(bindings.find(row=>row.action==='L1').keys,['Q']);
  assert.deepEqual(bindings.find(row=>row.action==='R1').keys,['E']);
  assert.deepEqual(bindings.find(row=>row.action==='X').keys,['U']);
  assert.deepEqual(bindings.find(row=>row.action==='fullscreen').keys,['F11']);
  assert.ok(bindings.some(row=>row.keys.includes('ShiftLeft')));
  assert.deepEqual(bindings.at(-1),{keys:[],action:'L2/R2',symbol:'',unavailable:true});
});

test('genre tags split provider lists without splitting hyphenated names',async()=>{
  const {genreTags}=await import('../src/lib/gameMedia');
  assert.deepEqual(genreTags('Action, Adventure; RPG | Action / Action-adventure'),['Action','Adventure','RPG','Action-adventure']);
  assert.deepEqual(genreTags(''),[]);
});

test('select menu scrolling reveals wrapped options without moving a visible option',async()=>{
  const {optionScrollTop}=await import('../src/lib/selectPopup');
  assert.equal(optionScrollTop(6,72,0,160),0);
  assert.equal(optionScrollTop(78,44,0,160),0);
  assert.equal(optionScrollTop(200,44,0,120),130);
  assert.equal(optionScrollTop(6,72,130,120),0);
});

test('platform shortcuts stay bounded while retaining a selected uncommon or removed platform', async () => {
  const {platformShortcuts}=await import('../src/lib/platformBrowse');
  const platforms=['windows','ps2','ps1','gba','ds','dreamcast','saturn','unknown'];
  assert.deepEqual(platformShortcuts(platforms,''),platforms.slice(0,5));
  assert.deepEqual(platformShortcuts(platforms,'ps2'),platforms.slice(0,5));
  assert.deepEqual(platformShortcuts(platforms,'saturn'),[...platforms.slice(0,5),'saturn']);
  assert.deepEqual(platformShortcuts(platforms,'wii'),[...platforms.slice(0,5),'wii']);
  assert.deepEqual(platformShortcuts(['ps1','ps2'],''),['ps1','ps2']);
  assert.deepEqual(platforms,['windows','ps2','ps1','gba','ds','dreamcast','saturn','unknown']);
});

test('My platforms includes library games and folders, deduplicates aliases and excludes discovery', async () => {
  const {libraryToolPlatforms,toolInLibrary,toolMatchesFilters}=await import('../src/lib/toolBrowser');
  const platforms=libraryToolPlatforms([
    {source:'rom',platform:'pc-windows'}, {source:'rom',platform:'windows'},
    {source:'rom',platform:'wiiware'}, {source:'rom',platform:'xbox360-digital'},
    {source:'catalogue',platform:'ps5'}, {source:'steam',platform:'unknown'},
  ],[{system:'tg16'},{system:'pce'},{system:'ps2'}]);
  assert.deepEqual([...platforms],['windows','wii','xbox360','pce','ps2','pc']);
  const multi={t:'emulator',ready:false,platforms:['ps1','ps2']};
  assert.equal(toolInLibrary(multi,platforms),true);
  assert.equal(toolMatchesFilters(multi,{platform:'',kind:'',availability:'attention'}),true);
  assert.equal(toolInLibrary({platforms:['pc']},platforms),true);
  assert.equal(toolInLibrary({platforms:['ps5']},platforms),false);
  assert.equal(toolInLibrary({platforms:['pc-windows']},platforms),true);
  assert.equal(toolInLibrary({platforms:['ps2']},libraryToolPlatforms([],[])),false);
  assert.equal(toolInLibrary({platforms:['pc']},libraryToolPlatforms([{source:'rom',platform:'ps2'}],[])),false);
});

test('tool platform facets merge Windows aliases without double-counting a multi-system tool', async () => {
  const {toolPlatformCounts,toolMatchesFilters}=await import('../src/lib/toolBrowser');
  const item={t:'emulator',ready:true,platforms:['windows','pc-windows']};
  assert.deepEqual(toolPlatformCounts([item,{platforms:['pc-windows']},{platforms:['pc-linux']}]),[['windows',2],['pc-linux',1]]);
  assert.equal(toolMatchesFilters(item,{platform:'windows',kind:'',availability:'all'}),true);
  assert.equal(toolMatchesFilters(item,{platform:'pc-linux',kind:'',availability:'all'}),false);
});

test('tool attention includes installed updates and missing firmware while availability remains distinct from game readiness', async () => {
  const {toolNeedsAttention,toolMatchesFilters}=await import('../src/lib/toolBrowser');
  const emulator={t:'emulator',ready:true,platforms:['ps1'],e:{status:'ready',firmware:[{required:true,present:false}]}};
  assert.equal(toolNeedsAttention(emulator),true);
  assert.equal(toolMatchesFilters(emulator,{platform:'',kind:'emulator',availability:'available'}),true);
  assert.equal(toolMatchesFilters(emulator,{platform:'',kind:'emulator',availability:'attention'}),true);
  assert.equal(toolNeedsAttention({...emulator,e:{status:'update'}}),true);
  assert.equal(toolNeedsAttention({...emulator,e:{status:'ready',firmware:[{required:false,present:false}]}}),false);
  assert.equal(toolNeedsAttention({t:'runner',ready:true,platforms:['ps2'],r:{bios_state:'missing'}}),true);
  assert.equal(toolNeedsAttention({t:'port',ready:true,platforms:['n64'],p:{status:'needs-rom'}}),true);
  assert.equal(toolMatchesFilters({t:'bios-empty',ready:false,platforms:['ps1']},{platform:'',kind:'bios',availability:'all'}),true);
});

test('tool metadata palettes meet normal-text contrast against their opaque artwork-independent surfaces', async () => {
  const {toolBadgePalette}=await import('../src/lib/toolBrowser');
  const {contrastRatio}=await import('../src/lib/musicAppearance');
  for(const palette of Object.values(toolBadgePalette))assert.ok(contrastRatio(palette.ink,palette.background)>=4.5);
});

test('dropdown positioning fits both viewport edges and opens upward when needed', async () => {
  const {popupPosition,nextOption}=await import('../src/lib/selectPopup');
  const view={width:800,height:600};
  const top=popupPosition({left:20,top:20,bottom:60,width:300},view,200);
  assert.equal(top.top,66);assert.equal(top.width,300);assert.equal(top.height,200);
  const bottom=popupPosition({left:700,top:530,bottom:570,width:200},view,200);
  assert.equal(bottom.top,324);assert.equal(bottom.left+bottom.width,788);
  const narrow=popupPosition({left:20,top:100,bottom:140,width:320},{width:240,height:400},100);
  assert.equal(narrow.width,216);assert.equal(narrow.left,12);
  assert.equal(nextOption([false,true,false],0,'ArrowDown'),2);
  assert.equal(nextOption([false,true,false],0,'ArrowUp'),2);
  assert.equal(nextOption([false,true,false],2,'ArrowDown'),0);
  assert.equal(nextOption([true,false,true],0,'Home'),1);
  assert.equal(nextOption([false,true,false],0,'End'),2);
  assert.equal(nextOption([true,true],0,'ArrowDown'),-1);
});

test('metadata coverage excludes discoveries and treats blank or unknown facts as missing', async () => {
  const {metadataCoverage}=await import('../src/lib/metadataCoverage');
  const result=metadataCoverage([
    {source:'rom',coverUrl:'/cover.png',year:2001,genre:'Action',players:1},
    {source:'port',year:0,genre:' ',description:'A description',publisher:'Studio'},
    {source:'catalogue',coverUrl:'/discovery.png',year:2005,genre:'Puzzle'},
  ]);
  assert.equal(result.total,2);
  assert.deepEqual(Object.fromEntries(result.fields.map(f=>[f.label,f.count])),{
    Covers:1,'Release year':1,Genre:1,Developer:0,Publisher:1,Players:1,Description:1,
  });
});

test('metadata review filtering agrees with coverage and uses catalogue player counts when available',async()=>{
  const {metadataFields,metadataCoverage,metadataMissing}=await import('../src/lib/metadataCoverage');
  const games=[
    {source:'rom',coverUrl:'cover.png',year:2001,genre:'Action',developer:'Studio',publisher:'Publisher',metadata:{players:2},description:'A game'},
    {source:'rom',coverUrl:' ',year:0,genre:'Unknown',developer:'n/a',publisher:'Not set',players:0,description:' '},
    {source:'catalogue',coverUrl:'cover.png',year:2005,genre:'Puzzle'},
  ];
  const coverage=metadataCoverage(games);assert.equal(coverage.total,2);
  for(const [field] of metadataFields){
    assert.equal(metadataMissing(games[0],field),false,field);
    assert.equal(metadataMissing(games[1],field),true,field);
    const row=coverage.fields.find(row=>row.id===field);
    assert.equal(coverage.total-row.count,games.filter(game=>game.source!=='catalogue'&&metadataMissing(game,field)).length);
  }
});

const game = (overrides = {}) => ({ source: 'rom', platform: 'ps2', installed: true, ...overrides });

test('files on disk do not imply a playable installation', () => {
  for (const overrides of [
    { source: 'catalogue' }, { wanted: 'owned' }, { wanted: 'wishlist' }, { rootOffline: true },
    { mediaMissing: true }, { setupState: 'missing' }, { setupState: 'runner_missing' },
    { source: 'port', portStatus: 'needs-rom' }, { source: 'port', portStatus: 'needs-data' },
    { source: 'port', portStatus: 'installed' }, { source: 'port', portStatus: 'update' }, { installed: false },
  ]) assert.equal(canPlay(game(overrides)), false, JSON.stringify(overrides));
  assert.equal(canPlay(game({ setupState: 'unverified' })), true, 'optional verification never gates launch');
  assert.equal(canPlay(game({ source: 'port', portStatus: 'ready' })), true);
});

test('an offline drive and a missing file retain different recovery states', () => {
  assert.equal(gameStatus(game({ rootOffline: true, mediaMissing: true })).label, 'Drive unavailable');
  assert.equal(gameStatus(game({ mediaMissing: true })).label, 'Files unavailable');
  assert.equal(gameStatus(game({ installed: false })).label, 'Not installed');
  assert.equal(gameStatus(game({ wanted: 'owned', installer: 'D:/Moon' })).label, 'Not installed');
  assert.equal(gameStatus(game({ source: 'catalogue', installed: false })).label, 'Catalogue only');
});

test('missing port data never dispatches to engine installation', () => {
  for (const status of ['needs-rom', 'needs-data']) {
    assert.equal(portAction({ status }).operation, 'folder');
    assert.match(portAction({ status }).label, /folder/);
  }
  for (const id of ['shipwright', '2ship2harkinian', 'sm64coopdx']) {
    assert.deepEqual(portAction({ id, status: 'needs-rom' }), { label: 'Choose ROM', operation: 'setup' });
  }
  assert.equal(portAction({ id: 'uzdoom', status: 'needs-rom' }).operation, 'folder');
  assert.equal(portAction({ status: 'not-installed' }).operation, 'install');
  assert.equal(portAction({ status: 'update' }).operation, 'install');
  assert.equal(portAction({ status: 'review' }).operation, 'launch');
  assert.match(portReviewNote({ status: 'review', installedVersion: '9.3.1', latestVersion: '9.4.0', upstream: 'HarbourMasters/Shipwright' }), /Installed 9\.3\.1, upstream 9\.4\.0/);
  assert.match(portReviewNote({ status: 'review', installedVersion: '9.3.1', latestVersion: '9.4.0', upstream: 'HarbourMasters/Shipwright' }), /Marquee update must review/);
  assert.equal(portReviewNote({ status: 'ready', installedVersion: '9.3.1', latestVersion: '9.3.1', upstream: 'HarbourMasters/Shipwright' }), null);
  assert.deepEqual(portAction({ status: 'installed' }), { label: 'Open port', operation: 'launch' });
  assert.deepEqual(portAction({ status: 'ready' }), { label: 'Play', operation: 'launch' });
});

test('launch names follow the selected emulator rather than defaulting every ROM to PCSX2', () => {
  assert.equal(emulatorName(game({ platform: 'ps1' })), 'DuckStation');
  assert.equal(emulatorName(game({ platform: 'ds' })), 'melonDS');
  assert.equal(emulatorName(game({ platform: 'ps2', runnerName: 'Custom PCSX2 (Marquee)' })), 'Custom PCSX2');
});

test('recent local systems retain platform, runner and launch method in the desktop projection', async () => {
  const {editionToGame, runnerSupports}=await import('../src/lib/api/map');
  const {gameSourceLabel,platformLabel}=await import('../src/lib/labels');
  const {launchMethod}=await import('../src/lib/unified');
  for (const [system,runnerId,method,label] of [
    ['vita','vita3k','emulation','Emulated'],
    ['renpy','renpy','native','Native game'],
    ['windows','windows','compatibility','Windows game'],
  ]) {
    const runner={id:`runner.${runnerId}.marquee`,available:true,kind:'emulator',source:'marquee',bios_state:'unverified'};
    const entry=editionToGame({id:system,system,title:system,playtime_seconds:0}, {runners:[runner],media:[],roots:[],settings:{}});
    assert.equal(entry.platform,system);
    assert.notEqual(platformLabel[system],'Platform unknown');
    assert.equal(entry.runnerId,runner.id);
    assert.equal(runnerSupports(runner,system),true);
    assert.equal(launchMethod(entry),method);
    assert.equal(gameSourceLabel(entry),label);
    assert.equal(canPlay(entry),true);
  }
});

test('a console has the same name on every page and in the phone apps', async () => {
  const {readdirSync, readFileSync} = await import('node:fs');
  const {platformLabel, systemLabel} = await import('../src/lib/labels');
  const {cataloguePlatform} = await import('../src/lib/metadata');
  // The phone apps show the catalogue's names.
  const folder = new URL('../../../catalog/systems/', import.meta.url);
  for (const file of readdirSync(folder).filter(name => name.endsWith('.json'))) {
    const {id, display_name} = JSON.parse(readFileSync(new URL(file, folder), 'utf8'));
    assert.equal(platformLabel[cataloguePlatform(id)], display_name, id);
    assert.ok([display_name, id.toUpperCase()].includes(systemLabel(id)), id);
  }
});

test('game media gallery orders real assets and deduplicates URLs without inventing screenshots', async () => {
  const {gameMedia}=await import('../src/lib/gameMedia');
  assert.deepEqual(gameMedia({title:'Sonic 2'}),[]);
  const cover=gameMedia({title:'Sonic 2',coverUrl:'/cover.png'});
  assert.equal(cover.length,1);assert.equal(cover[0].kind,'cover');
  const items=gameMedia({title:'Game',heroUrl:'/hero.jpg',coverUrl:'/cover.jpg',screenshots:[{url:'/hero.jpg',caption:'duplicate'},{url:'/shot.jpg',caption:'Actual gameplay'}]});
  assert.deepEqual(items.map(i=>i.kind),['hero','screenshot','cover']);
  assert.equal(items[1].caption,'Actual gameplay');
});

test('platform shelves preserve filtered order inside each system and keep every game once', async () => {
  const {caseRatio,platformShelves}=await import('../src/lib/coverLayout');
  const games=[{id:'unknown',platform:'unknown'},{id:'ps2-b',platform:'ps2'},{id:'ps1-a',platform:'ps1'},{id:'ps2-a',platform:'ps2'}];
  const shelves=platformShelves(games);
  assert.deepEqual(shelves.map(([p])=>p),['ps2','ps1','unknown']);
  assert.deepEqual(shelves[0][1].map(g=>g.id),['ps2-b','ps2-a']);
  assert.equal(new Set(shelves.flatMap(([,list])=>list.map(g=>g.id))).size,games.length);
  assert.deepEqual(games.map(g=>g.id),['unknown','ps2-b','ps1-a','ps2-a']);
  assert.equal(caseRatio('ps1'),1);assert.equal(caseRatio('ps2'),2/3);assert.ok(caseRatio('snes')>1);
});

test('game detail tabs include Media and Metadata; keyboard navigation wraps across all three', async () => {
  const {gameDetailTabs,nextGameDetailTab}=await import('../src/lib/gameDetails');
  assert.deepEqual(gameDetailTabs,['overview','media','metadata']);
  assert.equal(nextGameDetailTab('overview','ArrowLeft'),'metadata');
  assert.equal(nextGameDetailTab('metadata','ArrowRight'),'overview');
  assert.equal(nextGameDetailTab('overview','ArrowRight'),'media');
  assert.equal(nextGameDetailTab('media','Home'),'overview');
  assert.equal(nextGameDetailTab('overview','End'),'metadata');
  assert.equal(nextGameDetailTab('media','Enter'),'media');
});

test('console icon profiles distinguish common systems and missing artwork initials stay decorative', async () => {
  const {platformIconStyle,gameInitials}=await import('../src/lib/platformIcons');
  assert.equal(platformIconStyle('gbc').hardware,'handheld');
  assert.notEqual(platformIconStyle('gbc').shell,platformIconStyle('gb').shell);
  assert.equal(platformIconStyle('nes').hardware,'nes');assert.equal(platformIconStyle('genesis').hardware,'genesis');
  assert.equal(platformIconStyle('ps1').hardware,'ps1');assert.equal(platformIconStyle('ps2').hardware,'ps2');
  assert.equal(platformIconStyle('virtualboy').hardware,'headset');
  assert.equal(platformIconStyle('constructor').hardware,'console');assert.equal(platformIconStyle('unlisted').hardware,'console');
  assert.equal(gameInitials('The Legend of Zelda (USA)'),'LZ');assert.equal(gameInitials('2048'),'20');
  assert.equal(gameInitials('Sonic the Hedgehog 2'),'SH');assert.equal(gameInitials(''),'?' );
});

test('GB defaults and per-game overrides use compatible engines without hiding a missing selection', async () => {
  const { pickRunner, editionToGame } = await import('../src/lib/api/map');
  const runner = (id, systems, available = true) => ({id:`runner.${id}.marquee`,systems,kind:'emulator',source:'marquee',display_name:id,available,bios_state:'unverified'});
  const mesen = runner('mesen',['gb','gbc','nes']);
  const mgba = runner('mgba',['gb','gbc']);
  const snap = {runners:[mgba,mesen],settings:{},media:[],roots:[]};
  assert.equal(pickRunner(snap,'gb').id,mesen.id);
  snap.settings.selected_runner_ids = {gb:mgba.id,gbc:mesen.id};
  assert.equal(pickRunner(snap,'gb').id,mgba.id);
  assert.equal(pickRunner(snap,'gbc').id,mesen.id);
  assert.equal(pickRunner(snap,'gb',mesen.id).id,mesen.id);
  assert.equal(pickRunner(snap,'nes',mgba.id),null);
  mgba.available = false;
  const game = editionToGame({id:'game',system:'gb',title:'Test',playtime_seconds:0},snap);
  assert.equal(game.runnerId,mgba.id);
  assert.equal(game.setupState,'runner_missing');
  snap.runners = [mesen];
  assert.equal(pickRunner(snap,'gb'),null);
  assert.equal(pickRunner(snap,'gb',mesen.id).id,mesen.id);
});

 test('PS3 discs require an RPCS3 runner and never claim PCSX2 readiness',async()=>{
 const {editionToGame}=await import('../src/lib/api/map');
 const snap={runners:[],settings:{},roots:[],media:[{id:'disc',kind:'ps3_iso',path:'/game.iso',available:true}]};
 const entry=editionToGame({id:'gow3',system:'ps3',title:'God of War III',media_id:'disc',missing:false,playtime_seconds:0},snap);
 assert.equal(entry.platform,'ps3');assert.equal(entry.installed,true);assert.equal(canPlay(entry),false);assert.match(gameStatus(entry).label,/install|setup|emulator/i);assert.equal(emulatorName(entry),'RPCS3');
 const ready=editionToGame({id:'gow3',system:'ps3',title:'God of War III',media_id:'disc',missing:false,playtime_seconds:0},{...snap,runners:[{id:'runner.rpcs3.marquee',kind:'emulator',systems:['ps3'],available:true,bios_state:'unverified',source:'marquee'}]});
 assert.equal(canPlay(ready),true);assert.equal(ready.runnerId,'runner.rpcs3.marquee');
 });
