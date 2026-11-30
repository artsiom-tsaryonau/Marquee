import type { LibraryApi } from './api';
import type { MediaCollection } from './api/contracts';

export function featuredImages(collections:MediaCollection[]){
  const seen=new Set<string>();
  return collections.flatMap(collection=>collection.assets).filter(asset=>{
    if(asset.kind!=='image'||!asset.available||asset.spoiler||seen.has(asset.id)||!/background|screenshot|wallpaper|fanart|landscape/i.test(asset.title))return false;
    seen.add(asset.id);return true;
  }).sort((a,b)=>Number(/background|wallpaper|fanart|landscape/i.test(b.title))-Number(/background|wallpaper|fanart|landscape/i.test(a.title))).slice(0,8);
}
export type FeaturedArt={url:string;caption:string;kind:'hero'|'screenshot'};
/** Shared gallery artwork is available to Home and details on both clients. */
export class GameArtwork {
  items=$state<FeaturedArt[]>([]);
  private revision=0;
  async load(api:Pick<LibraryApi,'mediaCollections'|'mediaUrl'>,key:string){
    const revision=++this.revision;this.items=[];
    try{
      const collections=await api.mediaCollections(key);if(revision!==this.revision)return;
      const items=await Promise.all(featuredImages(collections).map(async asset=>{
        try{return {url:await api.mediaUrl(asset.id),caption:asset.title,kind:/background|wallpaper|fanart|landscape/i.test(asset.title)?'hero':'screenshot'} as FeaturedArt;}catch{return null;}
      }));
      if(revision===this.revision)this.items=items.filter((item):item is FeaturedArt=>!!item);
    }catch{/* Keep the existing cover when collection artwork is unavailable. */}
  }
  dispose(){this.revision++;}
}
