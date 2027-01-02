import { Asset } from '../../models/asset';
import { LibraryStateService } from '../../state/library-state.service';
import { GridPicture, wholePixels } from './rust-grid-tile';
import { RustGrid } from './rust-grid-wasm';

interface WholeLoad {
  /** Follows the photo when the grid lists its photos anew. */
  id: number;
  readonly started: number;
  holdsPlace: boolean;
  hasSharp: boolean;
  readonly unsubscribe: (() => void)[];
}

interface ReadyPhoto {
  readonly load: WholeLoad;
  readonly picture: GridPicture;
  readonly isSharp: boolean;
}

/** How long a load keeps one of the grid's places. */
const PLACE_LIMIT_MS = 1000;

/** Large, uncropped photos for the largest zoom (#6876), where every photo
 * fills the width. The thumbnail stands in until the preview arrives. */
export class RustGridWholes {
  private readonly loads = new Map<number, WholeLoad>();
  private ready: ReadyPhoto[] = [];

  constructor(
    private readonly state: Pick<LibraryStateService, 'subscribeThumbUrl' | 'subscribePreviewUrl'>,
    private readonly read: (url: string, side: number) => Promise<GridPicture> = wholePixels,
    private readonly onArrival: () => void = () => undefined,
  ) {}

  /** Hands over at most one photo, each being several megabytes to copy, and
   * starts what the grid wants next. Returns whether to call it again soon. */
  update(grid: RustGrid, assetAt: (id: number) => Asset | undefined, now: number): boolean {
    this.handOver(grid);
    for (const [id, load] of this.loads) {
      if (!load.holdsPlace || now - load.started <= PLACE_LIMIT_MS) continue;
      load.holdsPlace = false;
      grid.waitWhole(id);
    }
    for (let id = grid.nextWholeDropped(); id >= 0; id = grid.nextWholeDropped()) this.stop(id);
    for (let id = grid.nextWholeRequest(); id >= 0; id = grid.nextWholeRequest()) {
      const asset = assetAt(id);
      if (asset) this.start(id, asset, grid.wholeSide, now);
      else grid.failWhole(id);
    }
    return this.ready.length > 0 || this.hasPlaceHeld();
  }

  private hasPlaceHeld(): boolean {
    for (const load of this.loads.values()) if (load.holdsPlace) return true;
    return false;
  }

  /** The photos have other indexes now; the load of one that left stops. */
  renumber(next: (id: number) => number | undefined): void {
    const before = [...this.loads.values()];
    const moved = before.map((load) => ({ load, id: next(load.id) }));
    for (const { load, id } of moved) if (id === undefined) this.stop(load.id);
    this.loads.clear();
    for (const { load, id } of moved) {
      if (id === undefined) continue;
      load.id = id;
      this.loads.set(id, load);
    }
  }

  stopAll(): void {
    for (const id of [...this.loads.keys()]) this.stop(id);
  }

  private handOver(grid: RustGrid): void {
    const next = this.ready.shift();
    if (!next) return;
    const { picture, isSharp } = next;
    const { id } = next.load;
    if (isSharp) this.stop(id);
    grid.setAspect(id, picture.aspect);
    grid.deliverWhole(id, picture.width, picture.height, picture.pixels, isSharp);
  }

  private start(id: number, asset: Asset, side: number, now: number): void {
    this.stop(id);
    const load: WholeLoad = {
      id,
      started: now,
      holdsPlace: true,
      hasSharp: false,
      unsubscribe: [],
    };
    this.loads.set(id, load);
    const show = (isSharp: boolean) => (url: string | undefined) => {
      if (url) void this.decode(load, url, side, isSharp);
    };
    load.unsubscribe.push(
      this.state.subscribeThumbUrl(asset.id, show(false)),
      this.state.subscribePreviewUrl(asset.id, show(true)),
    );
  }

  private async decode(
    load: WholeLoad,
    url: string,
    side: number,
    isSharp: boolean,
  ): Promise<void> {
    if (load.hasSharp) return;
    const picture = await this.read(url, side).catch(() => null);
    if (!picture || load.hasSharp || this.loads.get(load.id) !== load) return;
    load.hasSharp = isSharp;
    // A sharp photo makes a stand-in that is still waiting pointless.
    this.ready = [...this.ready.filter((other) => other.load !== load), { load, picture, isSharp }];
    this.onArrival();
  }

  private stop(id: number): void {
    const load = this.loads.get(id);
    if (!load) return;
    this.loads.delete(id);
    this.ready = this.ready.filter((other) => other.load !== load);
    for (const unsubscribe of load.unsubscribe) unsubscribe();
  }
}
