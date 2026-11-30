import type { LibraryApi } from './api';
import type { TorrentReview } from './api/contracts';
import { asError } from './api/core';

/** A review token and path are published together, never mixed across selections. */
export class TorrentFileReview {
  path = $state('');
  review = $state<TorrentReview|null>(null);
  busy = $state(false);
  error = $state('');
  private disposed=false;
  clear(){this.path='';this.review=null;this.error='';}
  dispose(){this.disposed=true;}
  async choose(api:Pick<LibraryApi,'pickTorrent'|'transferReview'>){
    if(this.busy||this.disposed)return;
    this.clear();this.busy=true;
    try{
      const path=await api.pickTorrent();
      if(!path||this.disposed)return;
      const review=await api.transferReview(path);
      if(!this.disposed){this.path=path;this.review=review;}
    }catch(error){if(!this.disposed)this.error=error instanceof Error?error.message:asError(error).message;}
    finally{this.busy=false;}
  }
}
