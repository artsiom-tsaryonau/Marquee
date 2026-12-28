import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MusicPlayer, trackTitle, musicTime } from '../src/lib/music.svelte';
import { commands } from '../src/lib/api/core';
import { musicAccent, musicAccents, musicPalette, contrastRatio } from '../src/lib/musicAppearance';

test('audio acquisition uses the same start, status and cancel commands on both clients',async()=>{
  const calls=[];const api=commands(async(command,args)=>{calls.push([command,args]);return command==='music_audio_status'?{running:true}:undefined;});
  await api.musicAudioStart('album','https://www.youtube.com/watch?v=abcdefghijk','Opening');
  assert.deepEqual(await api.musicAudioStatus(),{running:true});await api.musicAudioCancel();
  assert.deepEqual(calls,[['music_audio_start',{album_id:'album',url:'https://www.youtube.com/watch?v=abcdefghijk',title:'Opening'}],['music_audio_status',undefined],['music_audio_cancel',undefined]]);
});

const album = {id:'album',title:'OST',artist:'Composer',source_url:'',tracks:[{id:'one',title:'Opening',available:true},{id:'missing',title:'Missing',available:false},{id:'two',title:'Stage',available:true}]};
function setup() {
  const player = new MusicPlayer();
  const output = {src:'',volume:.5,muted:false,duration:120,currentTime:0,plays:0,pauses:0,loads:0,load(){this.loads++;},pause(){this.pauses++;},async play(){this.plays++;}};
  player.attach(output);
  return {player,output};
}
test('album queue skips missing tracks and advances without wrapping after the end', async () => {
  const {player,output} = setup();const api={musicUrl:async id=>`/music/${id}`};
  await player.play(api,album,'one');assert.equal(output.src,'/music/one');assert.equal(player.queue.length,2);
  await player.next(api);assert.equal(output.src,'/music/two');assert.equal(player.current.id,'two');
  await player.next(api);assert.equal(player.paused,true);assert.equal(output.plays,2);
});
test('game launch cancels in-flight music loading and does not resume later', async () => {
  const {player,output} = setup();let finish;
  const pending=player.play({musicUrl:()=>new Promise(resolve=>finish=resolve)},album,'one');
  player.pauseForGame();finish('/music/one');await pending;
  assert.equal(output.plays,0);assert.equal(player.paused,true);assert.equal(player.loading,false);
  assert.match(player.note,/Paused for gameplay/);
});
test('latest track selection wins when URL responses arrive out of order', async () => {
  const {player,output}=setup();let first;
  const api={musicUrl:id=>id==='one'?new Promise(resolve=>first=resolve):Promise.resolve('/music/two')};
  const pending=player.play(api,album,'one');await player.play(api,album,'two');first('/music/one');await pending;
  assert.equal(output.src,'/music/two');assert.equal(output.plays,1);
});
test('failure is visible, retry works, opt-out preserves playback and removing current stops it', async () => {
  const {player,output}=setup();
  await player.play({musicUrl:async()=>{throw {code:'MISSING',message:'File unavailable'};}},album,'one');
  assert.match(player.error,/File unavailable/);assert.equal(player.paused,true);
  await player.play({musicUrl:async()=>'/music/one'},album,'one');assert.equal(player.error,'');
  player.pauseOnGame=false;player.pauseForGame();assert.equal(player.paused,false);
  player.removed('one');assert.equal(player.current,undefined);assert.equal(player.paused,true);assert.ok(output.pauses>0);
});
test('shared transport keeps music separate from game ingestion and stores explicit links', async () => {
  const calls=[];const api=commands(async(cmd,args)=>calls.push([cmd,args]));
  await api.musicImport('album',['/audio/01.mp3']);await api.musicLink('game','album',false);
  assert.deepEqual(calls,[['music_import',{album_id:'album',paths:['/audio/01.mp3']}],['music_unlink',{game_key:'game',album_id:'album'}]]);
});

test('selecting the current track toggles pause and resume without resetting seek or fetching again', async () => {
  const {player,output}=setup();let requests=0;
  const api={musicUrl:async()=>{requests++;return '/music/one';}};
  await player.select(api,album,'one');output.currentTime=42;player.syncTime();
  await player.select(api,album,'one');assert.equal(player.paused,true);assert.equal(output.currentTime,42);
  await player.select(api,album,'one');assert.equal(player.paused,false);assert.equal(output.currentTime,42);
  assert.equal(requests,1);assert.equal(output.loads,1);assert.equal(output.plays,2);
});
test('seek clamps to real duration and previous restarts after three seconds', async () => {
  const {player,output}=setup();const api={musicUrl:async id=>'/music/'+id};
  await player.play(api,album,'two');output.currentTime=10;player.syncTime();
  await player.previous(api);assert.equal(player.current.id,'two');assert.equal(output.currentTime,0);
  player.seek(-5);assert.equal(output.currentTime,0);player.seek(500);assert.equal(output.currentTime,120);
  player.seek(Number.NaN);assert.equal(output.currentTime,120);
  player.seek(1);await player.previous(api);assert.equal(player.current.id,'one');
  output.duration=Number.POSITIVE_INFINITY;player.syncTime();assert.equal(player.duration,0);
});
test('volume preserves the last audible level and zero-volume unmute restores it', () => {
  const {player,output}=setup();player.setVolume(.4);player.toggleMute();assert.equal(output.muted,true);
  player.toggleMute();assert.equal(output.muted,false);assert.equal(output.volume,.4);
  player.setVolume(0);player.toggleMute();assert.equal(output.volume,.4);assert.equal(output.muted,false);
  player.setVolume(5);assert.equal(output.volume,1);player.setVolume(Number.NaN);assert.equal(output.volume,1);
});
test('display names remove only matching ordinals and time labels reject nonfinite metadata', () => {
  assert.equal(trackTitle('001 Title Theme',1),'Title Theme');assert.equal(trackTitle('002 Emerald Hill',2),'Emerald Hill');
  assert.equal(trackTitle('007 James Bond',1),'007 James Bond');assert.equal(trackTitle('2048',1),'2048');
  assert.equal(musicTime(142.9),'2:22');assert.equal(musicTime(Number.POSITIVE_INFINITY),'0:00');assert.equal(musicTime(-4),'0:00');
});

test('resuming after cancelling another track load cannot play the previous track under new metadata', async () => {
  const {player,output}=setup();let finish;
  await player.play({musicUrl:async()=>'/music/one'},album,'one');
  const pending=player.play({musicUrl:()=>new Promise(resolve=>finish=resolve)},album,'two');
  player.pause();finish('/music/two');await pending;
  assert.equal(output.src,'/music/one');
  await player.toggle({musicUrl:async()=>'/music/two'});
  assert.equal(output.src,'/music/two');assert.equal(player.current.id,'two');assert.equal(output.plays,2);
});

test('music colors validate saved values and keep icons and selected text readable in both themes', () => {
  assert.equal(musicAccent('not a color'),'#63e6be');assert.equal(musicAccent({color:'red'}),'#63e6be');
  assert.equal(musicAccent('#AABBCC'),'#aabbcc');
  for (const fill of [...musicAccents.map(p=>p.value),'#ffffff','#000000','#777777','#ff0000','#ffff00','#0000ff']) {
    for (const theme of ['light','dark']) {
      const palette=musicPalette(fill,theme);
      assert.equal(palette.fill,fill);
      assert.ok(contrastRatio(palette.fill,palette.ink)>=4.5,fill);
      assert.ok(contrastRatio(palette.text,theme==='light'?'#eef0f7':'#181826')>=4.5,`${fill}/${theme}`);
    }
  }
});

test('queue inserts next, reorders only upcoming tracks and preserves the active media', async () => {
  const {player,output}=setup();const api={musicUrl:async id=>'/music/'+id};
  await player.play(api,album,'one');
  player.enqueue(album,'one',true);
  assert.deepEqual(player.queue.map(t=>t.id),['one','one','two']);
  player.moveQueued(2,-1);assert.deepEqual(player.queue.map(t=>t.id),['one','two','one']);
  player.moveQueued(1,-1);player.removeQueued(0);
  assert.equal(player.current.id,'one');assert.equal(output.loads,1);assert.equal(output.currentTime,0);
  player.removeQueued(2);assert.equal(player.queue.length,2);
  await player.selectQueued(api,1);assert.equal(player.current.id,'two');assert.equal(output.src,'/music/two');
  await player.selectQueued(api,1);assert.equal(player.paused,true);
  await player.selectQueued(api,-1);assert.equal(player.current.id,'two');
});
test('queueing after a cleared queue selects its first track without starting playback', async () => {
  const {player,output}=setup();player.index=5;
  player.enqueue(album,'missing');assert.equal(player.queue.length,0);
  player.enqueue(album,'two',true);assert.equal(player.index,0);assert.equal(player.current.id,'two');
  assert.equal(output.plays,0);assert.equal(player.paused,true);
  await player.toggle({musicUrl:async id=>'/music/'+id});assert.equal(output.src,'/music/two');assert.equal(output.plays,1);
});

test('album artwork prefers the release image and uses only explicit game links for fallback', async () => {
  const {albumArtwork}=await import('../src/lib/musicArtwork');
  const games=[{id:'other',title:'Other',coverUrl:'/other.jpg'},{id:'sonic',title:'Sonic 2',coverUrl:'/sonic.jpg'}];
  assert.equal(albumArtwork({...album,game_keys:[]},games),null);
  const fallback=albumArtwork({...album,game_keys:['sonic']},games);
  assert.equal(fallback.url,'/sonic.jpg');assert.equal(fallback.fallback,true);assert.match(fallback.label,/Game artwork/);
  const release=albumArtwork({...album,game_keys:['sonic'],cover_data_url:'data:image/jpeg;base64,test',cover_source:'Chosen locally'},games);
  assert.equal(release.fallback,false);assert.equal(release.url,'data:image/jpeg;base64,test');
  const {player}=setup();await player.play({musicUrl:async()=>'/one'},{...album,cover_data_url:release.url,cover_source:release.label},'one');
  assert.equal(player.current.artwork,release.url);assert.equal(player.current.artworkSource,'Chosen locally');
});

test('soundtrack availability distinguishes sources, missing audio and partially available albums', async () => {
  const {albumAvailability}=await import('../src/lib/musicArtwork');
  assert.equal(albumAvailability({tracks:[],source_url:'https://example.com/album'}),'Source linked · No local audio');
  assert.equal(albumAvailability({tracks:[],source_url:''}),'No audio attached');
  assert.equal(albumAvailability({tracks:[{available:false}],source_url:''}),'Audio files unavailable');
  assert.equal(albumAvailability({tracks:[{available:true},{available:false}],source_url:''}),'1 of 2 tracks available');
  assert.equal(albumAvailability({tracks:[{available:true}],source_url:''}),'1 track available');
});

test('custom music accents stay readable against Aircloud panel surfaces', () => {
  for (const theme of ['light','dark']) {
    const surface=theme==='light'?'#edf2fb':'#20273b';
    for (const fill of ['#000000','#ffffff','#777777',...musicAccents.map(p=>p.value)]) {
      const palette=musicPalette(fill,theme,surface);
      assert.ok(contrastRatio(palette.text,surface)>=4.5);
      assert.ok(contrastRatio(palette.fill,palette.ink)>=4.5);
    }
  }
});


test('music lists publish atomically and ignore older refreshes and replies after closing', async () => {
  const { MusicLibrary } = await import('../src/lib/musicLibrary.svelte');
  const library = new MusicLibrary();
  let finishOld;
  const old = library.load({ musicAlbums: () => new Promise(resolve => { finishOld = resolve; }) });
  const latest = { ...album, id: 'latest' };
  assert.equal(await library.load({ musicAlbums: async () => [latest] }), true);
  finishOld([album]);
  assert.equal(await old, false);
  assert.equal(library.albums[0].id, 'latest');
  let finishClosed;
  const closed = library.load({ musicAlbums: () => new Promise(resolve => { finishClosed = resolve; }) });
  library.dispose();finishClosed([album]);
  assert.equal(await closed, false);
  assert.equal(library.albums[0].id, 'latest');
});

test('music load failures preserve healthy lists and a retry recovers an initial failure', async () => {
  const { MusicLibrary } = await import('../src/lib/musicLibrary.svelte');
  const library = new MusicLibrary();
  assert.equal(await library.load({ musicAlbums: async () => { throw new Error('Offline'); } }), false);
  assert.equal(library.loaded, false);assert.match(library.error, /Offline/);
  await library.load({ musicAlbums: async () => [album] });
  assert.equal(library.loaded, true);assert.equal(library.error, '');
  await library.load({ musicAlbums: async key => { if (!key) throw new Error('Full list unavailable'); return []; } }, 'game');
  assert.match(library.error, /Full list unavailable/);
  assert.equal(library.albums[0].id, album.id);assert.equal(library.all[0].id, album.id);
});

test('an older music load failure cannot replace a newer successful result', async () => {
  const { MusicLibrary } = await import('../src/lib/musicLibrary.svelte');
  const library = new MusicLibrary();let rejectOld;
  const old = library.load({ musicAlbums: () => new Promise((_, reject) => { rejectOld = reject; }) });
  await library.load({ musicAlbums: async () => [album] });
  rejectOld(new Error('Old failure'));await old;
  assert.equal(library.error, '');assert.equal(library.albums[0].id, album.id);
});

const four = {id:'four',title:'Four',artist:'',source_url:'',tracks:['a','b','c','d'].map(id=>({id,title:id,available:true}))};
const urls = {musicUrl:async id=>'/music/'+id};
test('repeat all starts the queue again and repeat one is left to the audio element', async () => {
  const {player,output}=setup();
  await player.play(urls,four,'d');assert.equal(player.hasNext,false);
  player.cycleRepeat();assert.equal(player.repeat,'all');assert.equal(player.hasNext,true);
  await player.next(urls);assert.equal(player.current.id,'a');assert.equal(output.src,'/music/a');assert.equal(player.paused,false);
  player.cycleRepeat();assert.equal(player.repeat,'one');assert.equal(output.loop,true);
  await player.next(urls);assert.equal(player.current.id,'b');
  player.cycleRepeat();assert.equal(player.repeat,'off');assert.equal(output.loop,false);
});
test('a saved repeat setting reaches an audio element attached later', () => {
  const player=new MusicPlayer();player.setRepeat('one');
  const output={volume:0,muted:false,loop:false};player.attach(output);assert.equal(output.loop,true);
});
test('shuffle plays every song once, keeps the current one and gives the order back', async () => {
  const {player,output}=setup();
  await player.play(urls,four,'c');output.currentTime=30;
  player.setShuffle(true);
  assert.equal(player.current.id,'c');assert.equal(player.index,0);assert.equal(output.loads,1);assert.equal(output.currentTime,30);
  const heard=['c'];while(player.hasNext){await player.next(urls);heard.push(player.current.id);}
  assert.deepEqual([...heard].sort(),['a','b','c','d']);
  const last=player.current.id;player.setShuffle(false);
  assert.deepEqual(player.queue.map(t=>t.id),['a','b','c','d']);assert.equal(player.current.id,last);
});
test('shuffle with repeat never starts a round with the song just heard, and new albums are shuffled too', async () => {
  const {player}=setup();player.setShuffle(true);player.setRepeat('all');
  await player.play(urls,four,'b');assert.equal(player.current.id,'b');
  for(let i=0;i<60;i++){const before=player.current.id;await player.next(urls);assert.notEqual(player.current.id,before);assert.equal(player.queue.length,4);}
});
test('a song queued while shuffled keeps its place after shuffle is off', async () => {
  const {player}=setup();await player.play(urls,four,'a');player.setShuffle(true);
  player.enqueue(four,'d',true);assert.equal(player.queue[1].id,'d');
  player.setShuffle(false);assert.deepEqual(player.queue.map(t=>t.id),['a','d','b','c','d']);
});
test('songs for an own album come from the other albums and match every word', async () => {
  const {songsFor,moved}=await import('../src/lib/musicSongs');
  const night={...four,id:'night',title:'Night Drive',artist:'Me',tracks:[{id:'n',title:'Rain',available:true}]};
  assert.deepEqual(songsFor(four,[four,night],'').map(s=>s.id),['n']);
  assert.deepEqual(songsFor(night,[four,night],'').length,4);
  assert.deepEqual(songsFor(four,[four,night],'drive RAIN').map(s=>s.album),['Night Drive']);
  assert.equal(songsFor(four,[four,night],'drive snow').length,0);
  assert.deepEqual(moved(['a','b','c'],1,-1),['b','a','c']);assert.deepEqual(moved(['a','b'],1,1),['a','b']);
});
test('own albums use the same commands on both clients', async () => {
  const calls=[];const api=commands(async(cmd,args)=>calls.push([cmd,args]));
  await api.musicAddSongs('al',['t']);await api.musicOrder('al',['t']);await api.musicRenameTrack('al','t','New');await api.musicDeleteAlbum('al');await api.musicMoveFolder('/old','/new');
  assert.deepEqual(calls,[['music_add_songs',{album_id:'al',track_ids:['t']}],['music_order',{album_id:'al',track_ids:['t']}],['music_rename_track',{album_id:'al',track_id:'t',title:'New'}],['music_delete_album',{album_id:'al'}],['music_move_folder',{path:'/old',to:'/new'}]]);
});

const separated=(name,model)=>`Beast In Black - Lost Children_(${name})_${model}`;
const versionAlbums=[
  {id:'songs',title:'batch2',artist:'',source_url:'',in_folder:true,tracks:[
    {id:'lost',title:'Beast In Black - Lost Children',file:'Beast In Black - Lost Children',available:true,duration_seconds:246.1},
    {id:'live',title:'Lost Children',file:'Beast In Black - Lost Children',available:true,duration_seconds:290},
    {id:'other',title:'Lost Children',file:'Someone - Lost Children',available:true,duration_seconds:246}]},
  {id:'mel',title:'melband_roformer_inst',artist:'',source_url:'',in_folder:true,tracks:[
    {id:'inst',title:separated('Instrumental','melband_roformer_inst_v2'),available:true,duration_seconds:246.1},
    {id:'voc',title:separated('Vocals','melband_roformer_inst_v2'),available:true,duration_seconds:246.1},
    {id:'alone',title:'Nobody - Unknown_(Instrumental)_x',available:true,duration_seconds:100}]},
  {id:'bs',title:'model_bs_roformer',artist:'',source_url:'',in_folder:true,tracks:[
    {id:'inst2',title:separated('Instrumental','model_bs_roformer_ep_317_sdr_12'),available:true,duration_seconds:246.1}]},
];
test('version names from separation programs and people are read, titles are left alone', async () => {
  const {readVersion}=await import('../src/lib/musicVersions');
  assert.deepEqual(readVersion(separated('Instrumental','melband_roformer_inst_v2')),{name:'Beast In Black - Lost Children',kind:'Instrumental',label:'Instrumental · melband roformer inst',unofficial:true});
  assert.equal(readVersion(separated('Vocals','model_bs_roformer_ep_317_sdr_12')).label,'Vocals only · bs roformer');
  assert.deepEqual(readVersion('Killed By Death (Instrumental, evened)'),{name:'Killed By Death',kind:'Instrumental',label:'Instrumental · evened',unofficial:false});
  assert.equal(readVersion('kbd_(Bass)_htdemucs_ft').kind,'Bass only');
  for(const title of ['Dancing With The Dead (album)','All About That (Bass)','Instrumental','Song (Live)','Vocals and Drums'])assert.deepEqual(readVersion(title),{name:title,kind:'Original',label:'Original',unofficial:false});
});
test('instrumentals become versions of their song, not of a live recording or another band', async () => {
  const {findVersions,foldVersions}=await import('../src/lib/musicVersions');
  const versions=findVersions(versionAlbums);
  assert.deepEqual(versions.get('lost').map(v=>v.id).sort(),['inst','inst2','lost','voc']);
  assert.equal(versions.get('lost')[0].id,'lost');
  for(const id of ['live','other','alone'])assert.equal(versions.has(id),false,id);
  const folded=foldVersions(versionAlbums,versions);
  assert.deepEqual(folded.map(a=>[a.id,a.tracks.map(t=>t.id)]),[['songs',['lost','live','other']],['mel',['alone']]]);
  const own={id:'own',title:'Mine',artist:'',source_url:'',tracks:[{...versionAlbums[1].tracks[0],id:'picked'}]};
  const withOwn=[...versionAlbums,own];
  assert.equal(foldVersions(withOwn,findVersions(withOwn)).find(a=>a.id==='own').tracks.length,1);
  assert.ok(findVersions(withOwn).get('picked').some(v=>v.id==='picked'));
});
test('changing the version keeps the place in the song and carries on with the next songs', async () => {
  const {findVersions}=await import('../src/lib/musicVersions');
  const {player,output}=setup();player.versions=findVersions(versionAlbums);
  await player.play(urls,versionAlbums[0],'lost');assert.equal(output.src,'/music/lost');
  output.currentTime=61;player.syncTime();
  const pick=label=>player.currentVersions.find(v=>v.label.startsWith(label));
  await player.setVersion(urls,pick('Instrumental · melband'));
  assert.equal(output.src,'/music/inst');assert.equal(output.currentTime,61);assert.equal(player.current.id,'lost');assert.equal(player.playedVersion.id,'inst');
  await player.next(urls);assert.equal(output.src,'/music/live');
  await player.previous(urls);assert.equal(output.src,'/music/inst');
  output.currentTime=20;player.syncTime();player.pause();const plays=output.plays;
  await player.setVersion(urls,pick('Original'));assert.equal(output.plays,plays);assert.equal(player.version,'');
  await player.toggle(urls);assert.equal(output.src,'/music/lost');assert.equal(output.currentTime,20);
});
test('a song with another program\'s instrumental still plays one, and picked versions stay', async () => {
  const {findVersions}=await import('../src/lib/musicVersions');
  const {player,output}=setup();player.versions=findVersions(versionAlbums);
  player.version='Instrumental · something else';
  await player.play(urls,versionAlbums[0],'lost');assert.match(output.src,/inst/);
  await player.play(urls,versionAlbums[1],'voc');assert.equal(output.src,'/music/voc');
});

test('versions can be looked at on their own with the details of the original album', async () => {
  const {findVersions,versionAlbums:only,versionKinds}=await import('../src/lib/musicVersions');
  const official=[{...versionAlbums[0],title:'From Hell with Love',artist:'Beast In Black'},...versionAlbums.slice(1)];
  const versions=findVersions(official);
  assert.deepEqual(versionKinds(versions),['Instrumental','Vocals only']);
  const [album,...rest]=only(official,versions,'Instrumental');
  assert.equal(rest.length,0);assert.equal(album.title,'From Hell with Love');assert.equal(album.artist,'Beast In Black');
  assert.deepEqual(album.tracks.map(t=>t.title),['Beast In Black - Lost Children']);assert.match(album.tracks[0].id,/^inst/);
});
test('playing one version from an album leaves the other songs as they are', async () => {
  const {findVersions}=await import('../src/lib/musicVersions');
  const {player,output}=setup();player.versions=findVersions(versionAlbums);
  const [original,...made]=player.versions.get('lost');
  await player.selectVersion(urls,versionAlbums[0],'lost',made[0]);
  assert.equal(output.src,'/music/'+made[0].id);assert.equal(player.current.id,'lost');assert.equal(player.version,'');
  await player.selectVersion(urls,versionAlbums[0],'lost',made[0]);assert.equal(player.paused,true);
  output.currentTime=33;player.syncTime();
  await player.selectVersion(urls,versionAlbums[0],'lost',original);assert.equal(output.src,'/music/lost');assert.equal(output.currentTime,33);assert.equal(player.paused,false);
});

test('media keys work the player, name the version, and leave a film alone', async () => {
  const {MediaControls,nowPlaying}=await import('../src/lib/mediaControls');
  const {findVersions}=await import('../src/lib/musicVersions');
  globalThis.MediaMetadata??=class{constructor(init){Object.assign(this,init);}};
  const handlers={};const session={metadata:null,playbackState:'none',setActionHandler(name,run){if(name==='stop')throw new Error('unknown');handlers[name]=run;},setPositionState(state){this.position=state;}};
  const {player,output}=setup();player.versions=findVersions(versionAlbums);
  const controls=new MediaControls(session,player,urls);
  controls.take();assert.equal(session.metadata,null);
  await player.play(urls,versionAlbums[0],'lost');output.currentTime=12;player.syncTime();
  controls.take();controls.progress();
  assert.equal(session.metadata.title,'Beast In Black - Lost Children');assert.equal(session.playbackState,'playing');assert.deepEqual(session.position,{duration:120,position:12,playbackRate:1});
  await player.setVersion(urls,player.currentVersions.find(v=>v.kind==='Instrumental'));
  assert.equal(nowPlaying(player).title,'Beast In Black - Lost Children (Instrumental)');
  handlers.pause();assert.equal(player.paused,true);handlers.play();await new Promise(r=>setTimeout(r));assert.equal(player.paused,false);
  handlers.nexttrack();await new Promise(r=>setTimeout(r));assert.equal(player.current.id,'live');
  player.syncTime();handlers.seekto({seekTime:40});assert.equal(output.currentTime,40);
  controls.release();assert.equal(handlers.play,null);assert.equal(session.metadata,null);assert.equal(session.playbackState,'none');
});
