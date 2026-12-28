<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { app } from '../state.svelte';
  import { music, musicTime } from '../music.svelte';
  import type { FilmTracks, MediaAsset } from '../api/contracts';
  import { trackName } from '../films';
  import type { VideoQueue } from '../videoQueue.svelte';
  import type { Take } from '../videoVersions';
  import { showCues, SpeechSubtitles } from '../filmSpeech.svelte';
  import Icon from './Icon.svelte';
  /** A film is converted while it plays unless its file plays as it is. A conversion
   *  has no length and no ranges: the length comes from the library, and a seek asks
   *  for a new conversion from that second. */
  interface FilmPlayback { direct:boolean; duration:number; canEnhance:boolean; save:(id:string,position:number)=>void }
  /** A video in a list. `frame` stays fullscreen while one follows another; another
   *  version goes on at the same second. */
  interface InList { queue:VideoQueue; frame?:HTMLElement; versions:Take[]; choose:(version:Take,at:number)=>void; step:(by:1|-1)=>void; changed:()=>void }
  const repeats={off:'Repeat is off',all:'Repeating all videos',one:'Repeating this video'};
  let { asset, url, onerror, onposition, film, list }:{asset:Pick<MediaAsset,'id'|'position'|'spoiler'>;url:string;onerror:()=>void;onposition:(id:string,position:number)=>void;film?:FilmPlayback;list?:InList}=$props();
  let enhance=$state(false);let tracks=$state<FilmTracks|null>(null);let sound=$state<number|null>(null);let subtitle=$state<number|null>(null);const speech=untrack(()=>film?new SpeechSubtitles(app.api,asset.id):null);let speechTrack:TextTrack|undefined;let shownCues=0;let shownFor='';let captions=$state<HTMLTrackElement>();let offset=$state(untrack(()=>asset.position));let resume=untrack(()=>!!list);let startAt=untrack(()=>asset.position);
  const SPEECH=-2,WRITE=-3,STOP=-4;
  const burn=$derived(tracks?.subtitles.some(track=>track.id===subtitle&&track.picture)?subtitle:null);
  const converted=$derived(!!film&&(!film.direct||enhance||sound!==null||burn!==null));
  const source=$derived(converted?`${url}&start=${offset.toFixed(2)}${enhance?'&enhance=1':''}${sound===null?'':`&audio=${sound}`}${burn===null?'':`&burn=${burn}`}`:url);
  /** Subtitles are timed from the same second as the picture they go with. */
  const subtitles=$derived(subtitle===null||subtitle<0||burn!==null?'':`${url}&subtitles=${subtitle}${converted?`&start=${offset.toFixed(2)}`:''}`);
  $effect(()=>{if(captions&&subtitles)captions.track.mode='showing';});
  /** Lines written from speech are added as they come; a new start or writing begins over. */
  $effect(()=>{
    if(!video||!speech)return;
    if(subtitle!==SPEECH){if(speechTrack)speechTrack.mode='disabled';return;}
    const from=converted?offset:0,key=`${from}|${speech.state?.sound}`;
    speechTrack??=video.addTextTrack('subtitles','Written from speech');speechTrack.mode='showing';
    if(key!==shownFor||speech.cues.length<shownCues){shownCues=0;shownFor=key;}
    showCues(speechTrack,speech.cues,from,shownCues);shownCues=speech.cues.length;
  });
  async function chooseSubtitle(value:number,list:HTMLSelectElement){
    if(value===STOP){await speech?.stop();if(!speech?.state?.available)subtitle=null;}
    else if(value===WRITE){if(await speech?.start(sound))subtitle=SPEECH;}
    else{
      const next=value===-1?null:value,drawn=(id:number|null)=>!!tracks?.subtitles.some(track=>track.id===id&&track.picture);
      // Picture subtitles are part of the film's own stream, so they need another one.
      if(drawn(next)||burn!==null)reload(position,()=>subtitle=next);else subtitle=next;
    }
    list.value=String(subtitle??-1);
  }
  let video=$state<HTMLVideoElement>();let player=$state<HTMLDivElement>();
  let ready=$state(false);let paused=$state(true);let position=$state(0);let duration=$state(0);let volume=$state(.8);let muted=$state(false);let waiting=$state(false);let seeking=$state(false);let failure=$state('');let fullscreen=$state(false);let saved=0;
  const loop=$derived(list?.queue.repeat==='one');
  const fill=$derived(duration>0?Math.min(100,position/duration*100):0);
  function remember(){if(ready&&video&&Number.isFinite(video.currentTime)){const at=now();
    // A finished film reports its full length, which marks it watched.
    if(film){film.save(asset.id,video.ended&&!cutShort()?film.duration:at);return;}
    const value=video.ended?0:at;onposition(asset.id,value);void app.api.mediaPosition(asset.id,value).catch(()=>{});}}
  function now(){return (converted?offset:0)+(video?.currentTime||0);}
  function cutShort(){return converted&&!!film&&now()<film.duration*.98-2;}
  /** Point the player at another source, keeping the moment and whether it plays. */
  function reload(at:number,change:()=>void){resume=!!video&&!video.paused&&!video.ended;ready=false;failure='';startAt=at;change();offset=at;position=at;}
  /** The file's first sound needs no conversion, so it is not a choice of its own. */
  function chooseSound(value:number){reload(position,()=>sound=value===tracks?.audio[0]?.id?null:value);}
  function toggleEnhance(){reload(position,()=>enhance=!enhance);}
  function sync(){if(!video)return;paused=video.paused;duration=converted&&film?film.duration:Number.isFinite(video.duration)?video.duration:0;if(!seeking&&(ready||!converted))position=now();}
  function loaded(){ready=true;seeking=false;sync();if(converted)saved=offset;else if(video&&startAt>0&&startAt<duration-2){video.currentTime=startAt;position=startAt;saved=startAt;}if(resume){resume=false;void video?.play().catch(()=>{});}}
  function progress(){sync();if(video&&!seeking&&Math.abs(now()-saved)>=10){saved=now();remember();}}
  function ended(){
    sync();const cut=cutShort();if(cut)failure='Playback stopped early. Press play or move the timeline to continue.';remember();
    if(cut||!list)return;
    if(!loop){list.step(1);return;}
    // Only a converted video ends here; the element repeats a file by itself.
    if(offset>0)reload(0,()=>{});else{ready=false;startAt=0;video?.load();}
    resume=true;
  }
  async function toggle(){if(!video)return;failure='';if(!video.paused){video.pause();return;}try{await video.play();}catch{failure='Playback could not start. Try again or choose another video.';}}
  function seek(value:number){if(!video||!duration)return;const target=Math.max(0,Math.min(duration,value));if(converted){reload(Math.min(target,Math.max(0,duration-1)),()=>{});return;}seeking=true;position=target;video.currentTime=target;}
  function updateVolume(value:number){if(!video)return;video.volume=value;video.muted=value===0;try{localStorage.setItem('marquee.media.volume',String(value));}catch{/* optional preference */}}
  function volumeChanged(){if(video){volume=video.volume;muted=video.muted;}}
  async function toggleFullscreen(){if(!player)return;try{if(document.fullscreenElement)await document.exitFullscreen();else await (list?.frame??player).requestFullscreen();}catch{failure='Fullscreen is unavailable in this window.';}}
  onMount(()=>{try{const stored=Number(localStorage.getItem('marquee.media.volume')??'.8');if(Number.isFinite(stored))volume=Math.max(0,Math.min(1,stored));}catch{/* default volume */}if(video)video.volume=volume;if(film)void speech?.load();if(film)void app.api.filmTracks(asset.id).then(found=>tracks=found).catch(()=>{/* the film plays without a choice */});const changed=()=>fullscreen=!!document.fullscreenElement&&document.fullscreenElement===(list?.frame??player);changed();document.addEventListener('fullscreenchange',changed);return()=>document.removeEventListener('fullscreenchange',changed);});
  onDestroy(()=>{speech?.dispose();remember();video?.pause();});
</script>

<div class="video-player" bind:this={player}>
  {#if asset.spoiler}<span class="spoiler-tag">Contains spoilers</span>{/if}
  <!-- Controls are rendered by Marquee: native WebKit controls may classify a
       finite HTTP file as live or disappear while video is fullscreen. -->
  <!-- svelte-ignore a11y_media_has_caption -->
  <video bind:this={video} src={source} crossorigin={film?'anonymous':undefined} playsinline preload="metadata" onloadedmetadata={loaded} ondurationchange={sync} ontimeupdate={progress} onpause={()=>{sync();remember();}} onended={ended} loop={loop&&!converted} onplay={()=>{music.pause();sync();}} onwaiting={()=>waiting=true} onplaying={()=>waiting=false} onseeked={()=>{seeking=false;sync();remember();}} onvolumechange={volumeChanged} onerror={()=>{failure='This video could not be decoded.';onerror();}}>{#if subtitles}{#key subtitles}<track bind:this={captions} kind="subtitles" src={subtitles} label="Subtitles"/>{/key}{/if}</video>
  <div class="video-controls" role="group" aria-label="Video playback controls">
    <div class="timeline"><span>{musicTime(position)}</span><input data-nav type="range" class="seek" aria-label="Seek video" aria-valuetext={`${musicTime(position)} of ${duration?musicTime(duration):'unknown duration'}`} min="0" max={duration||0} step=".1" value={position} disabled={!duration} style={`--filled:${fill}%`} oninput={e=>{if(converted){seeking=true;position=Number(e.currentTarget.value);}else seek(Number(e.currentTarget.value));}} onchange={e=>{if(converted){seeking=false;seek(Number(e.currentTarget.value));}}}/><span>{duration?musicTime(duration):'--:--'}</span></div>
    <div class="toolbar"><div class="transport"><button data-nav class="control play" aria-label={paused?'Play video':'Pause video'} title={paused?'Play':'Pause'} onclick={toggle}><Icon name={paused?'play':'pause'} filled size={20}/></button><button data-nav class="control" aria-label="Rewind video 10 seconds" title="Back 10 seconds" disabled={!duration} onclick={()=>seek(position-10)}><Icon name="previous" size={17}/><span class="skip-number">10</span></button><button data-nav class="control" aria-label="Forward video 10 seconds" title="Forward 10 seconds" disabled={!duration} onclick={()=>seek(position+10)}><Icon name="next" size={17}/><span class="skip-number">10</span></button><span class="state" role="status">{!ready?'Loading video…':seeking?'Seeking…':waiting&&!paused?'Buffering…':!duration?'Duration unavailable':''}</span></div>
      <div class="utilities">
        {#if list}{@const queue=list.queue}
          {#if list.versions.length>1}<select data-nav aria-label="Version of this video" title="Version" value={asset.id} onchange={e=>{const version=list.versions.find(one=>one.id===e.currentTarget.value);if(version)list.choose(version,position);}}>{#each list.versions as version (version.id)}<option value={version.id}>{version.label}</option>{/each}</select>{/if}
          <button data-nav class="control" aria-label="Previous video" title="Previous video" disabled={!queue.hasPrevious} onclick={()=>list.step(-1)}><Icon name="previous" filled size={17}/></button>
          <button data-nav class="control" aria-label="Next video" title="Next video" disabled={!queue.hasNext} onclick={()=>list.step(1)}><Icon name="next" filled size={17}/></button>
          <button data-nav class="control" class:active={queue.shuffle} aria-label="Shuffle videos" aria-pressed={queue.shuffle} title={queue.shuffle?'Shuffle is on':'Shuffle is off'} onclick={()=>{queue.setShuffle(!queue.shuffle);list.changed();}}><Icon name="shuffle" size={17}/></button>
          <button data-nav class="control" class:active={queue.repeat!=='off'} aria-label={repeats[queue.repeat]} title={repeats[queue.repeat]} onclick={()=>{queue.cycleRepeat();list.changed();}}><Icon name={queue.repeat==='one'?'repeatOne':'repeat'} size={17}/></button>
        {/if}
        {#if tracks&&tracks.audio.length>1}<select data-nav aria-label="Audio language" title="Audio" value={sound??tracks.audio[0].id} onchange={e=>chooseSound(Number(e.currentTarget.value))}>{#each tracks.audio as track,i (track.id)}<option value={track.id}>{trackName(track,i)}</option>{/each}</select>{/if}
        {#if tracks&&(tracks.subtitles.length||tracks.audio.length)}<select data-nav aria-label="Subtitles" title="Subtitles" value={subtitle??-1} onchange={e=>chooseSubtitle(Number(e.currentTarget.value),e.currentTarget)}>
          <option value={-1}>Subtitles off</option>
          {#each tracks.subtitles as track,i (track.id)}<option value={track.id}>{trackName(track,i)}</option>{/each}
          {#if speech?.state?.available}<option value={SPEECH}>Written by AI</option>{/if}
          {#if speech?.state?.running}<option value={STOP}>Stop writing</option>
          {:else if tracks.audio.length&&!speech?.state?.busy}<option value={WRITE}>{speech?.state?.available?'Write again with AI':'Write with AI…'}</option>{/if}
        </select>{/if}
        {#if film?.canEnhance}<button data-nav class="enhance" aria-pressed={enhance} title="Sharpen and upscale with AI on this computer's graphics card" onclick={toggleEnhance}>Enhance</button>{/if}<button data-nav class="control" aria-label={muted||volume===0?'Unmute video':'Mute video'} title={muted||volume===0?'Unmute':'Mute'} onclick={()=>{if(video)video.muted=!video.muted;}}><Icon name={muted||volume===0?'muted':'volume'} size={18}/></button><input data-nav class="volume" type="range" aria-label="Video volume" min="0" max="1" step=".01" value={muted?0:volume} aria-valuetext={muted?'Muted':`${Math.round(volume*100)} percent`} style={`--filled:${(muted?0:volume)*100}%`} oninput={e=>updateVolume(Number(e.currentTarget.value))}/><button data-nav class="control" aria-label={fullscreen?'Exit video fullscreen':'Fullscreen video'} title={fullscreen?'Exit fullscreen':'Fullscreen'} onclick={toggleFullscreen}><Icon name="fullscreen" size={19}/></button></div>
    </div>
    {#if speech?.state?.running}<p class="note" role="status">{speech.state.message||`Subtitles written up to ${musicTime(speech.state.reached)}`}</p>{/if}
    {#if failure||speech?.error}<p class="failure" role="alert">{failure||speech?.error}</p>{/if}
  </div>
</div>

<style>
  .video-player{position:relative;display:flex;flex-direction:column;min-height:0;background:#080b12;border:1px solid var(--line);border-radius:8px;overflow:hidden}.spoiler-tag{position:absolute;right:10px;top:10px;z-index:2;padding:4px 7px;border-radius:4px;background:#101621df;color:#f0ce86;border:1px solid #94743a80;font-size:10px;pointer-events:none}video{display:block;width:100%;max-height:60vh;aspect-ratio:16/9;object-fit:contain;background:#06080c;min-height:0}video::cue{font-size:85%;background:#000000b3}.video-controls{background:var(--surface-strong);padding:6px 12px;flex-shrink:0}.timeline{display:flex;align-items:center;gap:12px}.timeline>span{font-size:11px;color:var(--text-soft);min-width:36px;text-align:center;font-variant-numeric:tabular-nums}.toolbar,.transport,.utilities{display:flex;align-items:center;gap:10px}.toolbar{justify-content:space-between;margin-top:2px}.control{display:flex;align-items:center;justify-content:center;gap:2px;width:30px;height:30px;padding:0;border:0;background:transparent;color:var(--text-soft);border-radius:6px;cursor:pointer;flex-shrink:0}.control:hover:not(:disabled){background:var(--field);color:var(--text)}.control:disabled{opacity:.35;cursor:default}.control.active{color:var(--accent)}.control.play{border-radius:50%;background:var(--accent);color:var(--bg);margin-right:4px}.control.play:hover{filter:brightness(1.12);background:var(--accent);color:var(--bg)}.skip-number{font-size:9px}.utilities select{height:28px;max-width:170px;padding:0 24px 0 8px;border:1px solid var(--line);border-radius:6px;background-color:var(--field);background-position:right 6px center;color:var(--text-soft);font-size:11px}.enhance{height:28px;padding:0 10px;border:1px solid var(--line);border-radius:6px;background:transparent;color:var(--text-soft);font:inherit;font-size:var(--font-caption);cursor:pointer}.enhance:hover{color:var(--text);background:var(--field)}.enhance[aria-pressed=true]{color:var(--text);border-color:var(--accent);background:var(--field-strong)}.enhance:focus-visible{outline:2px solid var(--accent);outline-offset:3px}.state{font-size:11px;color:var(--text-dim)}input[type=range]{appearance:none;-webkit-appearance:none;min-width:0;height:24px;padding:0;margin:0;background:transparent;cursor:pointer}input[type=range]::-webkit-slider-runnable-track{height:4px;border-radius:4px;background:linear-gradient(to right,var(--text-soft) 0 var(--filled),var(--field-strong) var(--filled) 100%)}input[type=range]::-webkit-slider-thumb{-webkit-appearance:none;width:10px;height:10px;margin-top:-3px;border-radius:50%;background:var(--text)}input[type=range]::-moz-range-track{height:4px;border-radius:4px;background:var(--field-strong)}input[type=range]::-moz-range-progress{height:4px;background:var(--text-soft)}input[type=range]::-moz-range-thumb{width:10px;height:10px;border:0;border-radius:50%;background:var(--text)}input:disabled{opacity:.35;cursor:default}.seek{width:100%}.volume{width:80px}.control:focus-visible,input:focus-visible{outline:2px solid var(--accent);outline-offset:3px}.note{font-size:12px;color:var(--text-soft);margin:8px 0 0}.failure{font-size:12px;color:var(--danger);margin:8px 0 0}.video-player:fullscreen{box-sizing:border-box;border:0;border-radius:0}.video-player:fullscreen video,:global(.viewer:fullscreen) .video-player video{flex:1;max-height:none}.video-player:fullscreen,:global(.viewer:fullscreen) .video-player{flex:1;min-height:0}@media(max-width:520px){.video-controls{padding:10px}.toolbar{gap:8px;flex-wrap:wrap}.transport,.utilities{gap:5px}.utilities{margin-left:auto}.volume{width:60px}.state{display:none}}
</style>
