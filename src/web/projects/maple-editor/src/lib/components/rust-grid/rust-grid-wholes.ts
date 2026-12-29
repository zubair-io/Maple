import { Asset } from '../../models/asset';
import { LibraryStateService } from '../../state/library-state.service';
import { GridPicture, wholePixels } from './rust-grid-tile';
import { RustGrid } from './rust-grid-wasm';

interface WholeLoad {
  readonly started: number;
  holdsPlace: boolean;
  hasSharp: boolean;
  readonly unsubscribe: (() => void)[];
}

interface ReadyPhoto {
  readonly id: number;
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
  ) {}

  /** Once a frame: hands over at most one photo, each being several megabytes
   * to copy, and starts what the grid wants next. */
  update(grid: RustGrid, assetAt: (id: number) => Asset | undefined, now: number): void {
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
  }

  stopAll(): void {
    for (const id of [...this.loads.keys()]) this.stop(id);
  }

  private handOver(grid: RustGrid): void {
    const next = this.ready.shift();
    if (!next) return;
    const { id, picture, isSharp } = next;
    if (isSharp) this.stop(id);
    grid.setAspect(id, picture.aspect);
    grid.deliverWhole(id, picture.width, picture.height, picture.pixels, isSharp);
  }

  private start(id: number, asset: Asset, side: number, now: number): void {
    this.stop(id);
    const load: WholeLoad = { started: now, holdsPlace: true, hasSharp: false, unsubscribe: [] };
    this.loads.set(id, load);
    const show = (isSharp: boolean) => (url: string | undefined) => {
      if (url) void this.decode(id, load, url, side, isSharp);
    };
    load.unsubscribe.push(
      this.state.subscribeThumbUrl(asset.id, show(false)),
      this.state.subscribePreviewUrl(asset.id, show(true)),
    );
  }

  private async decode(
    id: number,
    load: WholeLoad,
    url: string,
    side: number,
    isSharp: boolean,
  ): Promise<void> {
    if (load.hasSharp) return;
    const picture = await this.read(url, side).catch(() => null);
    if (!picture || load.hasSharp || this.loads.get(id) !== load) return;
    load.hasSharp = isSharp;
    // A sharp photo makes a stand-in that is still waiting pointless.
    this.ready = [
      ...this.ready.filter((other) => other.load !== load),
      { id, load, picture, isSharp },
    ];
  }

  private stop(id: number): void {
    const load = this.loads.get(id);
    if (!load) return;
    this.loads.delete(id);
    this.ready = this.ready.filter((other) => other.load !== load);
    for (const unsubscribe of load.unsubscribe) unsubscribe();
  }
}
