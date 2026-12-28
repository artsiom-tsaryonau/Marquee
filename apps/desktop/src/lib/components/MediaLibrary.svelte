<script lang="ts">
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { app } from '../state.svelte';
  import { musicTime } from '../music.svelte';
  import { asError } from '../api/core';
  import { bytes } from '../format';
  import type { MediaAsset, MediaCollection, MediaDisc } from '../api/contracts';
  import MediaVideo from './MediaVideo.svelte';
  import Icon from './Icon.svelte';
  import { mediaContext, BrowseScroll } from '../browseContext';
  import { MediaUrls } from '../mediaUrls.svelte';
  import { browseCollections, collectionTitle, collectionPreview, collectionSummary, mediaInView } from '../mediaBrowser';
  import MediaMenu from './MusicMenu.svelte';
  import MediaHeader from './MediaHeader.svelte';
  import MediaSearch from './MediaSearch.svelte';
  let { gameKey='',gameTitle='',editionId='',library=false,view='all' }:{gameKey?:string;gameTitle?:string;editionId?:string;library?:boolean;view?:'all'|'image'|'video'}=$props();
  const saved=untrack(()=>mediaContext(library,gameKey)[view]);
  let scroll:BrowseScroll|undefined;
  let linkingVideo=$state(false);let videoTitle=$state('');let videoUrl=$state('');
  let collections=$state<MediaCollection[]>([]);let all=$state<MediaCollection[]>([]);let collectionId=$state(saved.collectionId);
  let title=$state('');let creating=$state(false);let existing=$state('');let busy=$state(false);let error=$state('');let loadError=$state('');let note=$state('');
  let positions=$state<Record<string,number>>({});let selected=$state<MediaAsset|null>(null);let filter=$state<string>(saved.filter);let disc=$state<MediaDisc|null>(null);
  const media = new MediaUrls(id => app.api.mediaUrl(id));
  let stage=$state<HTMLDivElement>();let disposed=false;let editing=$state<MediaAsset|null>(null);let editTitle=$state('');let editSpoiler=$state(true);
  let query=$state(saved.query);let assetQuery=$state(saved.assetQuery);let visibleCount=$state(saved.visibleCount);let assetVisible=$state(saved.assetVisible);let loaded=$state(false);
  let root=$state<HTMLElement>();let galleryHeading=$state<HTMLHeadingElement>();let editInput=$state<HTMLInputElement>();let collectionInput=$state<HTMLInputElement>();
  const eligible=$derived(browseCollections(collections,view,''));
  const matches=$derived(browseCollections(collections,view,query));
  const cards=$derived(matches.slice(0,visibleCount));
  const current=$derived(collections.find(c=>c.id===collectionId)??(!library&&eligible.length===1?eligible[0]:undefined));
  const allAssets=$derived(mediaInView(current?.assets??[],view==='all'&&filter!=='all'?filter as 'image'|'video':view));
  const assets=$derived(allAssets.filter(asset=>asset.title.toLocaleLowerCase().includes(assetQuery.trim().toLocaleLowerCase())));
  const shownAssets=$derived(assets.slice(0,assetVisible));
  const unlinked=$derived(browseCollections(all.filter(c=>!collections.some(link=>link.id===c.id)),view,''));
  const images=$derived(allAssets.filter(asset=>asset.kind==='image'&&asset.available));
  const imageIndex=$derived(images.findIndex(asset=>asset.id===selected?.id));
  let previousQuery=saved.query;let previousGallery=JSON.stringify([saved.collectionId,saved.assetQuery,saved.filter]);
  $effect(()=>{const next=query;untrack(()=>{if(next!==previousQuery){previousQuery=next;visibleCount=36;}});});
  $effect(()=>{const next=JSON.stringify([collectionId,assetQuery,filter]);untrack(()=>{if(next!==previousGallery){previousGallery=next;assetVisible=48;}});});
  $effect(()=>{
    const preview=current?collectionPreview(current,app.games):null;
    const displayed=current ? [...(view==='video'&&preview?.image?[preview.image]:[]),...shownAssets.filter(asset=>asset.kind==='image'),...(selected?[selected]:[])]
      : cards.flatMap(collection=>{const preview=collectionPreview(collection,app.games);return preview.image?[preview.image]:[];});
    untrack(()=>{void media.load(displayed);});
  });
  async function findImages() {
    if (app.fetchingArt) return;
    await run(async () => {
      app.fetchingArt = true;
      try {
        const report = await app.api.refreshArtwork(editionId);
        app.applySnapshot(await app.api.snapshot());
        note = `${report.fetched} covers and ${report.media_added ?? 0} gallery pictures added. ${report.failed ? `${report.failed} downloads failed; try again.` : 'Existing artwork is kept.'}`;
      } finally { app.fetchingArt = false; }
    });
  }
  async function refresh() {
    const list=await app.api.mediaCollections(library?undefined:gameKey);
    const complete=library?list:await app.api.mediaCollections();
    if(disposed)return;collections=list;all=complete;loaded=true;loadError='';
    if(selected&&!list.some(collection=>collection.assets.some(asset=>asset.id===selected?.id)))selected=null;
    if(collectionId&&!list.some(collection=>collection.id===collectionId))collectionId='';
    await tick();scroll?.restore();
  }
  async function reloadCollections() {
    try { await refresh(); } catch (e) { if (!disposed) loadError = asError(e).message; }
  }
  async function retryLoading() {
    if (busy) return;
    busy = true;
    try { await reloadCollections(); } finally { busy = false; }
  }
  async function run(action:()=>Promise<unknown>) {
    if(busy)return;busy=true;error='';note='';
    try { await action(); } catch(e) { if (!disposed) error=asError(e).message; }
    finally { await reloadCollections(); busy=false; }
  }
  onMount(()=>{
    scroll=new BrowseScroll(saved);
    void run(async()=>{});
    const keyboard=(event:KeyboardEvent)=>{if(stage?.contains(document.activeElement)&&!event.defaultPrevented)viewerKey(event);};
    document.addEventListener('keydown',keyboard,true);
    return ()=>document.removeEventListener('keydown',keyboard,true);
  });
  onDestroy(()=>{Object.assign(saved,{query,collectionId,assetQuery,filter,visibleCount,assetVisible});scroll?.dispose();disposed=true;media.dispose();});
  async function choose(asset:MediaAsset) {
    if(asset.external_url){if(app.api.kind==='desktop')await run(()=>app.api.mediaOpenLink(asset.id));else window.open(asset.external_url,'_blank','noopener,noreferrer');return;}
    selected={...asset,position:positions[asset.id]??asset.position};error='';
    await tick();stage?.focus({preventScroll:true});stage?.scrollIntoView({block:'nearest',behavior:app.motionReduced?'auto':'smooth'});
  }
  async function chooseCollection(id:string){linkingVideo=false;videoTitle='';videoUrl='';selected=null;editing=null;collectionId=id;disc=null;assetQuery='';await tick();galleryHeading?.focus({preventScroll:true});}
  async function backToCollections(){linkingVideo=false;videoTitle='';videoUrl='';const previous=current?.id;selected=null;editing=null;collectionId='';disc=null;assetQuery='';await tick();root?.querySelector<HTMLButtonElement>(`[data-collection-id="${previous}"]`)?.focus();}
  async function closeViewer(){const id=selected?.id;selected=null;await tick();root?.querySelector<HTMLButtonElement>(`[data-asset-id="${id}"]`)?.focus();}
  function viewerKey(event:KeyboardEvent){
    if(event.altKey||event.ctrlKey||event.metaKey)return;
    if(event.key==='Escape'){event.stopPropagation();if(document.fullscreenElement)return;event.preventDefault();void closeViewer();}
    else if(selected?.kind==='image'&&['ArrowLeft','ArrowRight'].includes(event.key)){
      event.preventDefault();event.stopPropagation();move(event.key==='ArrowLeft'?-1:1);
    }
  }
  async function remove(asset:MediaAsset){await run(async()=>{if(selected?.id===asset.id)selected=null;await app.api.mediaRemove(asset.id);});}

  async function edit(asset:MediaAsset){editing=asset;editTitle=asset.title;editSpoiler=asset.spoiler;await tick();editInput?.focus();editInput?.scrollIntoView({block:'nearest'});}
  async function beginCreate(){title=library?'':`${gameTitle} — Extras`;creating=!creating;if(creating){await tick();collectionInput?.focus();}}
  async function saveEdit(event:SubmitEvent){event.preventDefault();if(!editing)return;const id=editing.id;await run(async()=>{await app.api.mediaUpdate(id,editTitle,editSpoiler);if(selected?.id===id)selected={...selected,title:editTitle,spoiler:editSpoiler};editing=null;});}
  async function create(event:SubmitEvent){event.preventDefault();await run(async()=>{collectionId=await app.api.mediaCreate(title,library?undefined:gameKey);title='';creating=false;query='';assetQuery='';});}
  async function add(){if(!current)return;const id=current.id;await run(async()=>{const paths=await app.api.pickMedia(view==='all'?undefined:view);if(paths.length)await app.api.mediaImport(id,paths);});}
  async function linkVideo(event:SubmitEvent){event.preventDefault();if(!current)return;const id=current.id;await run(async()=>{await app.api.mediaLinkVideo(id,videoTitle,videoUrl);videoTitle='';videoUrl='';linkingVideo=false;note='Video link saved. It opens on YouTube without downloading the video.';});}
  async function inspect(){await run(async()=>{const path=await app.api.pickMediaDisc();if(path){disc=await app.api.mediaInspectDisc(path);note=`Found ${disc.items.length} pictures and videos. Choose only the extras you want to copy.`;}});}
  async function importDisc(member:string){if(!disc||!current)return;const d=disc;const id=current.id;await run(async()=>{await app.api.mediaImportDisc(id,d.path,d.signature,member);note='Selected media added. The original disc image is unchanged.';});}
  async function fullscreen(){if(!stage)return;try{if(document.fullscreenElement)await document.exitFullscreen();else await stage.requestFullscreen();}catch{error='Fullscreen is unavailable in this window.';}}
  function move(offset:number){if(!selected)return;const i=images.findIndex(a=>a.id===selected?.id);if(images.length)void choose(images[(i+offset+images.length)%images.length]);}
</script>

<section bind:this={root} class="media-library media-browse" aria-label={library?'Media library':'Game media library'}>
  <MediaHeader eyebrow={library&&view!=='video'?'YOUR MEDIA LIBRARY':'GAME EXTRAS'} title={view==='image'?'Pictures':view==='video'?(library?'Videos of your games':'Videos'):'Media'} description={view==='image'?'Artwork and screenshots from your collection.':view==='video'?'Linked videos, trailers and local bonus features.':'Artwork, bonus features and moments worth keeping.'}>
    {#if editionId && view!=='video'}<button class="btn glass" data-nav disabled={busy || app.fetchingArt} onclick={findImages}><Icon name="search" size={16}/>Find pictures</button>{/if}
    <button class="btn primary" data-nav disabled={busy} aria-expanded={creating} onclick={beginCreate}>Add collection</button>
  </MediaHeader>
  {#if error}<p class="error" role="alert">{error}</p>{/if}{#if note}<p class="note" role="status">{note}</p>{/if}{#if busy}<p role="status" class="note">Working… Selected videos may take a moment to copy.</p>{/if}
  {#if loadError}<div class="load-error"><p class="error" role="alert">{loaded ? 'Could not refresh collections' : 'Could not load collections'}: {loadError}</p><button class="btn glass small" data-nav disabled={busy} onclick={retryLoading}>Retry loading collections</button></div>{/if}
  {#if creating}<form class="glass-panel editor" onsubmit={create}><label>Collection title<input data-nav bind:this={collectionInput} bind:value={title} maxlength="300" required placeholder="Game title — Extras"/></label><button class="btn primary small" data-nav disabled={busy||!title.trim()}>Create collection</button><button type="button" class="btn glass small" data-nav disabled={busy} onclick={()=>creating=false}>Cancel</button></form>{/if}
  {#if !library&&unlinked.length}<details class="link-existing"><summary data-nav>Link an existing collection</summary><form class="link" onsubmit={e=>{e.preventDefault();void run(async()=>{await app.api.mediaLink(existing,gameKey,true);existing='';});}}><label>Collection<select data-nav bind:value={existing}><option value="">Choose collection</option>{#each unlinked as c}<option value={c.id}>{collectionTitle(c)}</option>{/each}</select></label><button class="btn glass small" data-nav disabled={busy||!existing}>Link</button></form></details>{/if}
  {#if !current}
    <MediaSearch bind:value={query} placeholder={view==='video'?'Search collections or video titles':'Search collections or picture titles'} label="Search media collections"/>
    <p class="media-browse-count" aria-live="polite" aria-atomic="true">{#if loaded}{matches.length} {matches.length===1?'collection':'collections'} · {matches.reduce((count,collection)=>count+mediaInView(collection.assets,view).length,0)} {view==='video'?'videos':view==='image'?'images':'files'}{:else}{loadError ? 'Collections unavailable' : 'Loading collections…'}{/if}</p>
    {#if cards.length}<div class="media-browse-grid">
      {#each cards as collection (collection.id)}
        {@const preview=collectionPreview(collection,app.games)}
        {@const imageUrl=preview.image?media.urls[preview.image.id]:preview.cover}
        <button class="media-browse-card" data-nav data-collection-id={collection.id} onclick={()=>chooseCollection(collection.id)} aria-label={`Open ${collectionTitle(collection)} · ${collectionSummary(collection,view)}`}>
          <span class="media-browse-art" aria-hidden="true">
            {#if imageUrl}<img src={imageUrl} alt="" loading="lazy" decoding="async" onerror={()=>{if(preview.image)media.fail(preview.image.id);}}/>{:else}<Icon name={view==='video'?'play':'image'} size={38}/>{/if}
            <span class="collection-count"><Icon name={view==='video'?'play':'image'} size={13}/>{mediaInView(collection.assets,view).length}</span>
          </span>
          <strong title={collection.title}>{collectionTitle(collection)}</strong>
          <span class="media-browse-meta">{collectionSummary(collection,view)}</span>
        </button>
      {/each}
    </div>{/if}
    {#if matches.length>visibleCount}<button class="btn glass more" data-nav onclick={()=>visibleCount+=36}>Show more collections · {visibleCount} of {matches.length}</button>{/if}
    {#if loaded&&!matches.length&&!busy&&!error&&!loadError&&!creating}<div class="empty glass-panel"><Icon name={view==='video'?'play':'image'} size={40}/><h3>{query?'No matching collections':view==='video'?'A home for your videos':'A place for your game extras'}</h3><p>{query?'Try a collection name or media title.':editionId&&view==='image'?'Find pictures to fetch artwork and screenshots, or create a collection for your own files.':'Create a collection, then add local files or browse a disc for extras.'}</p>{#if query}<button class="btn glass small" data-nav onclick={()=>query=''}>Clear search</button>{/if}</div>{/if}
  {:else}
    {#if library||eligible.length>1}<button class="back-collections" data-nav onclick={backToCollections}><Icon name="back" size={16}/>All collections</button>{/if}
    <div class="collection-head"><div><span class="eyebrow">{collectionSummary(current,view)}</span><h3 tabindex="-1" bind:this={galleryHeading}>{collectionTitle(current)}</h3></div><div class="actions"><button class="btn glass small" data-nav disabled={busy} onclick={add}><Icon name="plus" size={16}/>Add {view==='video'?'videos':view==='image'?'images':'files'}</button>{#if view!=='image'}<button class="btn glass small" data-nav aria-expanded={linkingVideo} onclick={()=>linkingVideo=!linkingVideo}>Link video</button>{/if}<MediaMenu label="Collection options" text="Collection options"><button data-nav disabled={busy} onclick={inspect}><Icon name="folder" size={16}/>Browse disc extras</button>{#if current.hidden_count}<button data-nav disabled={busy} onclick={()=>run(()=>app.api.mediaRestoreHidden(current!.id))}><Icon name="refresh" size={16}/>Restore removed media ({current.hidden_count})</button>{/if}{#if !library}<button data-nav disabled={busy} title="Collection stays in Media" onclick={()=>run(()=>app.api.mediaLink(current!.id,gameKey,false))}>Unlink from this game</button>{/if}</MediaMenu></div></div>
    {#if linkingVideo && view!=='image'}<form class="glass-panel editor" onsubmit={linkVideo}><label>Video title<input data-nav bind:value={videoTitle} maxlength="300" required disabled={busy}/></label><label>YouTube link<input data-nav type="url" bind:value={videoUrl} maxlength="2048" placeholder="https://www.youtube.com/watch?v=…" required disabled={busy}/></label><p class="hint">The video opens on YouTube. Its audio can be downloaded separately in Soundtrack.</p><button class="btn primary small" data-nav disabled={busy||!videoTitle.trim()||!videoUrl.trim()}>Save video link</button><button class="btn glass small" type="button" data-nav disabled={busy} onclick={()=>linkingVideo=false}>Cancel</button></form>{/if}
    {#if selected}
      <div class="viewer glass-panel" role="region" aria-label="Media viewer" tabindex="-1" bind:this={stage}>
        <div class="viewer-head"><div><span class="eyebrow">{selected.kind==='video'?'NOW WATCHING':`PICTURE ${imageIndex+1} OF ${images.length}`}</span><h3>{selected.title}</h3></div><div class="actions">{#if selected.kind==='image'&&images.length>1}<button class="icon" data-nav aria-label="Previous picture" onclick={()=>move(-1)}><Icon name="previous" size={18}/></button><button class="icon" data-nav aria-label="Next picture" onclick={()=>move(1)}><Icon name="next" size={18}/></button>{/if}<button class="icon" data-nav aria-label="Fullscreen media" onclick={fullscreen}><Icon name="tv" size={18}/></button><button class="icon" data-nav aria-label="Close media" onclick={closeViewer}><Icon name="x" size={18}/></button></div></div>
        {#key selected.id}
          {#if media.errors[selected.id]}
            <div class="media-unavailable"><p role="status">{media.errors[selected.id]}</p><button class="btn glass small" data-nav onclick={()=>media.retry(selected!.id)}>Retry {selected.kind==='image'?'image':'video'}</button></div>
          {:else if !media.urls[selected.id]}<p role="status">Loading {selected.kind==='image'?'image':'video'}…</p>
          {:else if selected.kind==='video'}
            <MediaVideo asset={selected} url={media.urls[selected.id]} onposition={(id,position)=>positions={...positions,[id]:position}} onerror={()=>error='This video could not play. Its codec may need conversion to H.264/AAC MP4 or WebM.'}/>
          {:else}<div class="image-stage">{#if selected.spoiler}<span class="spoiler-badge">Contains spoilers</span>{/if}<img class="full-image" src={media.urls[selected.id]} alt={selected.title} onerror={()=>media.fail(selected!.id)}/></div>{/if}
        {/key}

      </div>
    {/if}
    {#if view==='all'}<div class="filters"><div>{#each [['all','All'],['video','Videos'],['image','Pictures']] as [value,label]}<button data-nav class:active={filter===value} aria-pressed={filter===value} onclick={()=>{filter=value;selected=null;assetQuery='';}}>{label}</button>{/each}</div></div>{/if}
    {#if allAssets.length>8||assetQuery}<MediaSearch bind:value={assetQuery} placeholder="Search this collection" label="Search this collection"/>{/if}
    {#if editing}<form class="editor glass-panel" onsubmit={saveEdit}><label>Media title<input data-nav bind:this={editInput} required bind:value={editTitle} maxlength="300"/></label><label class="reveal"><input type="checkbox" data-nav bind:checked={editSpoiler}/>Contains spoilers</label><button class="btn primary small" data-nav disabled={busy}>Save details</button><button type="button" class="btn glass small" data-nav onclick={()=>editing=null}>Cancel</button></form>{/if}
    {#if assets.length}<div class="asset-grid">{#each shownAssets as asset (asset.id)}
      <article class="asset" class:selected={selected?.id===asset.id}>
        <button class="thumbnail" data-nav data-asset-id={asset.id} disabled={!asset.available} onclick={()=>choose(asset)} aria-label={`${asset.external_url?'Watch on YouTube: ' : 'Open '}${asset.title}${asset.spoiler ? " (contains spoilers)" : ""}`}>
          {#if asset.spoiler}<span class="spoiler-badge">Contains spoilers</span>{/if}
          {#if asset.kind==='image'&&media.urls[asset.id]}<img src={media.urls[asset.id]} alt="" loading="lazy" onerror={()=>media.fail(asset.id)}/>{:else}<div class="video-placeholder">{#if asset.kind==='video'}{@const poster=collectionPreview(current,app.games)}{@const posterUrl=poster.image?media.urls[poster.image.id]:poster.cover}{#if posterUrl}<img class="video-poster" src={posterUrl} alt="" loading="lazy" aria-hidden="true"/>{/if}{/if}<Icon name={asset.kind==='image'?'image':'play'} size={32}/><span>{!asset.available?'File unavailable':media.errors[asset.id]?(asset.kind==='image'?'Picture unavailable':'Video unavailable'):asset.kind==='image'?'Loading picture…':(positions[asset.id]??asset.position)>0?`Resume · ${musicTime(positions[asset.id]??asset.position)}`:asset.external_url?'Watch on YouTube ↗':'Video'}</span></div>{/if}
        </button>{#if asset.available&&media.errors[asset.id]}<button class="btn glass small retry-media" data-nav aria-label={`Retry ${asset.title}`} onclick={()=>media.retry(asset.id)}>Retry {asset.kind==='image'?'image':'video'}</button>{/if}<div class="asset-caption"><div><strong>{asset.title}</strong><span>{asset.external_url?'Linked video · YouTube ↗':asset.available?`${asset.kind==='image'?'Picture':'Video'} · ${bytes(asset.bytes)}`:'File unavailable'}</span></div><MediaMenu label={`Options for ${asset.title}`}><button data-nav onclick={()=>edit(asset)}><Icon name="edit" size={16}/>Edit details</button><button class="danger" data-nav disabled={busy} onclick={()=>remove(asset)} title="Original files are kept"><Icon name="x" size={16}/>Remove from collection</button></MediaMenu></div>
      </article>
    {/each}</div>{:else}<div class="empty glass-panel"><Icon name={view==='video'?'play':'image'} size={36}/><h3>{assetQuery?'No matching media':current.assets.length ? (view==='video'?'No videos in this collection':view==='image'?'No pictures in this collection':'No matching media'):'Build this collection'}</h3><p>{assetQuery?'Try another media title or clear your search.':view==='video'?'Save a YouTube video link, add local MP4/WebM files, or browse a disc for bonus features.':'Add artwork and screenshots, or browse a disc for extras.'}</p>{#if assetQuery}<button class="btn glass small" data-nav onclick={()=>assetQuery=''}>Clear search</button>{:else}<button class="btn primary small" data-nav disabled={busy} onclick={add}><Icon name="plus" size={16}/>Add {view==='video'?'videos':view==='image'?'images':'files'}</button>{/if}</div>{/if}
    {#if assets.length>assetVisible}<button class="btn glass more" data-nav onclick={()=>assetVisible+=48}>Show more · {assetVisible} of {assets.length}</button>{/if}
    {#if disc}<section class="disc glass-panel"><div class="collection-head"><div><h3>Disc extras</h3><p>{disc.items.length} candidates · {bytes(disc.source_bytes)} image</p></div><button class="btn glass small" data-nav onclick={()=>disc=null}>Close browser</button></div><p>Directory inspection only. Import copies one selected item. Raw M2V cinematics need conversion; audio pairing is not implemented.</p><ul>{#each disc.items.filter(i=>view==='all'||i.kind===view) as item}<li><div><strong>{item.path.split('/').pop()}</strong><small>{item.path} · {bytes(item.bytes)}</small></div><button class="btn glass small" data-nav disabled={busy||!item.supported||item.bytes>2*1024*1024*1024} onclick={()=>importDisc(item.path)}>{!item.supported?'Needs conversion':item.bytes>2*1024*1024*1024?'Over 2 GiB':'Add to collection'}</button></li>{/each}</ul></section>{/if}
  {/if}
</section>

<style>
  .collection-head, .viewer-head { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  h3 { margin: 6px 0 12px; overflow-wrap: anywhere; }
  p { color: var(--text-soft); font-size: var(--font-body); line-height: 1.65; margin: 8px 0; }
  .eyebrow { font-size: var(--font-caption); letter-spacing: .06em; color: var(--text-dim); }
  .actions { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  .collection-count { position: absolute; bottom: 7px; right: 7px; display: flex; align-items: center; gap: 5px; padding: 3px 7px; border-radius: 5px; color: #fff; background: #101621d9; font-size: var(--font-caption); }
  .more { justify-self: center; }
  .back-collections { display: flex; align-items: center; gap: 6px; justify-self: start; border: 0; padding: 8px 0; background: transparent; color: var(--text-soft); font: inherit; cursor: pointer; }
  .collection-head { padding-bottom: 16px; border-bottom: 1px solid var(--line); }
  .collection-head h3 { font-size: 22px; }
  .collection-head h3:focus { outline: none; }
  .editor, .link { display: flex; align-items: end; gap: 12px; flex-wrap: wrap; }
  .editor { padding: 24px; border-radius: 18px; max-width: 680px; }
  .editor label, .link label { display: grid; gap: 8px; font-size: var(--font-small); min-width: 0; flex: 1 1 220px; }
  .editor input:not([type=checkbox]), .link select { width: 100%; min-width: 0; box-sizing: border-box; }
  input:not([type=checkbox]), select { color: var(--text); background-color: var(--field); border: 1px solid var(--line); padding: 11px; border-radius: 8px; min-width: 0; font: inherit; }
  .link-existing { color: var(--text-soft); font-size: var(--font-small); }
  .link-existing summary { cursor: pointer; padding-block: 6px; } .link { padding-top: 12px; }
  .filters, .filters>div { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .filters button { border: 1px solid var(--line); background: var(--field); color: var(--text-soft); padding: 9px 13px; border-radius: 8px; cursor: pointer; font: inherit; font-size: var(--font-small); }
  .filters .active { color: var(--text); border-color: var(--accent); background: var(--field-strong); }
  .reveal { display: flex !important; gap: 8px; align-items: center; }
  .asset-grid { display: grid; grid-template-columns: repeat(auto-fill,minmax(min(240px,100%),1fr)); gap: 24px; }
  .asset { min-width: 0; --music-text: var(--accent); }
  .thumbnail { position: relative; width: 100%; aspect-ratio: 16/10; background: var(--field); border: 1px solid var(--line); border-radius: 10px; overflow: hidden; padding: 0; cursor: pointer; color: var(--text-soft); }
  .thumbnail:hover:not(:disabled), .selected .thumbnail { border-color: var(--accent); }
  .thumbnail:disabled { cursor: default; }
  .thumbnail img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .video-placeholder { position: relative; display: grid; place-content: center; justify-items: center; gap: 14px; height: 100%; background: radial-gradient(ellipse at top right,color-mix(in srgb,var(--accent) 12%,transparent),transparent 75%); }
  .video-placeholder .video-poster { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: .18; }
  .video-placeholder :global(svg), .video-placeholder span { position: relative; }
  .video-placeholder span { font-size: var(--font-caption); }
  .asset-caption { display: flex; align-items: start; justify-content: space-between; gap: 8px; margin-top: 10px; }
  .asset-caption>div { min-width: 0; display: grid; gap: 5px; }
  .asset-caption strong { font-size: var(--font-small); overflow-wrap: anywhere; }
  .asset-caption span { font-size: var(--font-caption); color: var(--text-dim); }
  .icon { display: grid; place-items: center; width: 36px; height: 36px; border: 1px solid var(--line); border-radius: 7px; background: var(--field); color: var(--text-soft); cursor: pointer; flex-shrink: 0; }
  .viewer { position: relative; padding: 16px; border-radius: 12px; overflow: hidden; scroll-margin-top: 24px; }
  .viewer-head { margin-bottom: 14px; } .viewer h3 { font-size: 18px; }
  .spoiler-badge { position: absolute; right: 10px; top: 10px; z-index: 1; background: #101621df; color: #f0ce86; border: 1px solid #94743a80; border-radius: 4px; padding: 4px 7px; font-size: 10px; line-height: 1.2; max-width: calc(100% - 20px); box-sizing: border-box; }
  .image-stage { position: relative; min-height: 0; }
  .full-image { display: block; width: 100%; max-height: 65vh; object-fit: contain; background: #06080c; border-radius: 6px; }
  .viewer:fullscreen { display: flex; flex-direction: column; background: #080a10; box-sizing: border-box; }
  .viewer:fullscreen .image-stage { display: flex; flex: 1; }
  .viewer:fullscreen .full-image { flex: 1; height: 100%; min-height: 0; max-height: none; }
  .media-unavailable { padding: 24px; text-align: center; }
  .retry-media { margin-top: 8px; }
  .empty { padding: 44px 24px; text-align: center; border-radius: 12px; }
  .empty> :global(svg) { margin-bottom: 15px; color: var(--text-dim); }
  .error { color: var(--bad); } .note { color: var(--text-soft); }
  .disc { padding: 20px; border-radius: 12px; min-width: 0; }
  .disc ul { list-style: none; padding: 0; max-height: 480px; overflow: auto; }
  .disc li { display: flex; align-items: center; justify-content: space-between; gap: 15px; border-top: 1px solid var(--line); padding: 12px 0; }
  .disc li>div { display: grid; gap: 5px; min-width: 0; }
  .disc strong { font-size: var(--font-small); overflow-wrap: anywhere; }
  .disc small { color: var(--text-dim); font-size: var(--font-caption); overflow-wrap: anywhere; }
  .disc li button { flex-shrink: 0; }
  button:focus-visible, summary:focus-visible, input:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
  @media(max-width:640px) { .asset-grid { grid-template-columns: minmax(0,1fr); } .disc li { align-items: start; flex-direction: column; } }
</style>
