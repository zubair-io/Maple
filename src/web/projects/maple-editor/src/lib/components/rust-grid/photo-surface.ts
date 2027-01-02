import type { Asset, AssetId } from '../../models/asset';
import type { LibraryStateService } from '../../state/library-state.service';
import { GridPicture, tilePixels } from './rust-grid-tile';
import { RustGrid } from './rust-grid-wasm';
import { RustGridWholes } from './rust-grid-wholes';

export type PhotoLoader = Pick<
  LibraryStateService,
  | 'ensureThumbnailUrl'
  | 'subscribeThumbUrl'
  | 'subscribePreviewUrl'
  | 'thumbnailFailed'
  | 'cancelQueuedThumbnail'
>;

interface Watch {
  readonly asset: Asset;
  url?: string;
  /** The picture the grid got, which an edit replaces. */
  drawnUrl?: string;
  isAsked: boolean;
  isWaiting: boolean;
  unsubscribe: () => void;
}

/** Photos away from the screen whose changes are still followed. */
const FOLLOWED = 300;

/** Loads what a grid asks for, and follows a photo whose picture changes.
 * Loads belong to photos, not to places, so they survive a sort or a filter. */
export class PhotoSurface {
  private readonly watches = new Map<AssetId, Watch>();
  private readonly wholes: RustGridWholes;
  private photos: readonly Asset[] = [];
  private places = new Map<AssetId, number>();
  private looks: readonly number[] = [];
  private isFreed = false;
  private readonly photoAt = (at: number): Asset | undefined => this.photos[at];

  constructor(
    readonly grid: RustGrid,
    private readonly loader: PhotoLoader,
    private readonly onArrival: () => void,
    private readonly read: (url: string) => Promise<GridPicture> = tilePixels,
  ) {
    this.wholes = new RustGridWholes(loader, undefined, onArrival);
  }

  free(): void {
    this.isFreed = true;
    for (const id of [...this.watches.keys()]) this.stop(id);
    this.wholes.stopAll();
    this.grid.free();
  }

  holds(photos: readonly Asset[]): boolean {
    return (
      photos.length === this.photos.length &&
      photos.every((photo, at) => photo.id === this.photos[at].id)
    );
  }

  arrange(photos: readonly Asset[], rects: Float32Array, height: number): void {
    const [before, old] = [this.places, this.photos];
    const isSame = this.holds(photos);
    this.photos = photos;
    if (isSame) {
      this.grid.arrange(rects, height);
      return;
    }
    this.places = new Map(photos.map((photo, at) => [photo.id, at]));
    const previous = Int32Array.from(photos, (photo) => before.get(photo.id) ?? -1);
    this.wholes.renumber((at) => this.places.get(old[at]?.id));
    this.looks = [];
    for (const id of [...this.watches.keys()]) if (!this.places.has(id)) this.stop(id);
    this.grid.arrange(rects, height, previous);
  }

  setLooks(looks: readonly number[]): void {
    const before = this.looks;
    this.looks = looks;
    looks.forEach((look, at) => {
      if (before[at] !== look) this.grid.setLook(at, look);
    });
  }

  /** Starts what the grid wants next; returns whether photos on their way
   * should be looked at again soon. */
  load(now: number): boolean {
    for (let at = this.grid.nextDropped(); at >= 0; at = this.grid.nextDropped()) {
      const photo = this.photos[at];
      if (photo) this.stop(photo.id);
    }
    for (let at = this.grid.nextRequest(); at >= 0; at = this.grid.nextRequest()) {
      const photo = this.photos[at];
      if (photo) this.start(photo, at);
      else this.grid.fail(at);
    }
    const isWaiting = this.failLoads();
    return this.wholes.update(this.grid, this.photoAt, now) || isWaiting;
  }

  /** Lets go of photos far from the screen. */
  prune(): void {
    if (this.watches.size <= FOLLOWED * 2) return;
    const { shownFirst: first, shownEnd: end } = this.grid;
    for (const id of this.watches.keys()) {
      const at = this.places.get(id) ?? -1;
      if (at < first - FOLLOWED || at > end + FOLLOWED) this.stop(id);
    }
  }

  private start(photo: Asset, at: number): void {
    const known = this.watches.get(photo.id);
    if (known) {
      this.request(known, at);
      return;
    }
    const watch: Watch = {
      asset: photo,
      isAsked: false,
      isWaiting: false,
      unsubscribe: () => undefined,
    };
    this.watches.set(photo.id, watch);
    this.loader.ensureThumbnailUrl(photo);
    watch.unsubscribe = this.loader.subscribeThumbUrl(photo.id, (url) => {
      const isNew = url !== undefined && url !== watch.url;
      watch.url = url;
      if (isNew && watch.isAsked) void this.draw(watch, url);
    });
    this.request(watch, at);
  }

  private request(watch: Watch, at: number): void {
    watch.isAsked = true;
    if (watch.url) {
      void this.draw(watch, watch.url);
      return;
    }
    watch.isWaiting = true;
    this.grid.wait(at);
  }

  private async draw(watch: Watch, url: string): Promise<void> {
    watch.isWaiting = false;
    const picture = await this.read(url).catch(() => null);
    const at = this.places.get(watch.asset.id);
    if (this.isFreed || at === undefined || this.watches.get(watch.asset.id) !== watch) return;
    if (watch.url !== undefined && watch.url !== url) return;
    if (!picture) {
      this.grid.fail(at);
    } else {
      if (watch.drawnUrl && watch.drawnUrl !== url) this.grid.reload(at);
      this.grid.setAspect(at, picture.aspect);
      this.grid.deliver(at, picture.width, picture.height, picture.pixels);
      watch.drawnUrl = url;
    }
    this.onArrival();
  }

  private failLoads(): boolean {
    let isWaiting = false;
    for (const watch of this.watches.values()) {
      if (!watch.isWaiting) continue;
      const at = this.places.get(watch.asset.id);
      if (at !== undefined && this.loader.thumbnailFailed(watch.asset.id)) {
        watch.isWaiting = false;
        this.grid.fail(at);
      } else {
        isWaiting = true;
      }
    }
    return isWaiting;
  }

  private stop(id: AssetId): void {
    const watch = this.watches.get(id);
    if (!watch) return;
    this.watches.delete(id);
    watch.unsubscribe();
    this.loader.cancelQueuedThumbnail(id);
  }
}
