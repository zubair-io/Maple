import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { Asset } from '../../models/asset';
import { GridFolderItem } from '../../models/folder';
import { LibraryStateService } from '../../state/library-state.service';
import { RustGrid, createRustGrid } from './rust-grid-wasm';
import { RustGridPinch } from './rust-grid-pinch';
import { GridPicture, tilePixels } from './rust-grid-tile';
import { RustGridWholes } from './rust-grid-wholes';
import { folderTileColors, folderTilePixels } from './rust-grid-folder';

interface TileLoad {
  readonly asset: Asset;
  readonly generation: number;
  unsubscribe: () => void;
  decoding: boolean;
}

interface RustGridClick {
  readonly asset: Asset;
  readonly event: MouseEvent | KeyboardEvent;
}

interface RustGridFolderClick {
  readonly folder: GridFolderItem;
  readonly event: MouseEvent | KeyboardEvent;
}

const ARROWS: Readonly<Record<string, readonly [number, number]>> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** Keys that go one level larger or smaller. */
const STEPS: Readonly<Record<string, number>> = { '+': -1, '=': -1, '-': 1 };

/** Browse's photo grid drawn by Rust (`maple-surfaces`) in one canvas
 * (#6598, behind the Rust grid setting). The page scrolls a tall spacer and
 * hands the offset to Rust; thumbnails come from the same loader as the
 * Angular grid's tiles. */
@Component({
  selector: 'maple-rust-grid',
  standalone: true,
  templateUrl: './rust-grid.component.html',
  styleUrl: './rust-grid.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class RustGridComponent implements AfterViewInit, OnDestroy {
  readonly folders = input<readonly GridFolderItem[]>([]);
  readonly assets = input.required<readonly Asset[]>();
  readonly thumbClick = output<RustGridClick>();
  readonly folderClick = output<RustGridFolderClick>();

  protected readonly failure = signal<string | null>(null);

  private readonly state = inject(LibraryStateService);
  private readonly stage = viewChild.required<ElementRef<HTMLElement>>('stage');
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  private readonly scroller = viewChild.required<ElementRef<HTMLElement>>('scroller');
  private readonly spacer = viewChild.required<ElementRef<HTMLElement>>('spacer');

  private readonly itemIds = computed(
    () => [...this.folders().map((folder) => folder.id), ...this.assets().map((asset) => asset.id)],
    {
      equal: (a, b) => a.length === b.length && a.every((id, i) => id === b[i]),
    },
  );

  private readonly folderColors = computed(() => folderTileColors(this.stage().nativeElement));

  private grid: RustGrid | null = null;
  private pinch: RustGridPinch | null = null;
  private readonly wholes = new RustGridWholes(this.state);
  private isZooming = false;
  private lastFrame = 0;
  private readonly loads = new Map<number, TileLoad>();
  private generation = 0;
  private selected = -1;
  private lastScroll = -1;
  private frame = 0;
  private resizer?: ResizeObserver;
  private destroyed = false;

  constructor() {
    effect(() => {
      this.itemIds();
      untracked(() => this.reset());
    });
  }

  async ngAfterViewInit(): Promise<void> {
    const grid = await createRustGrid(this.canvas().nativeElement).catch((error: unknown) => {
      this.failure.set(error instanceof Error ? error.message : String(error));
      return null;
    });
    if (!grid) return;
    if (this.destroyed) {
      grid.free();
      return;
    }
    this.grid = grid;
    grid.setZoom(TypedStorage.get<number>(STORAGE_KEYS.RUST_GRID_ZOOM) ?? -1);
    this.pinch = new RustGridPinch(
      this.scroller().nativeElement,
      this.canvas().nativeElement,
      grid,
    );
    this.resizer = new ResizeObserver(() => this.resize());
    this.resizer.observe(this.stage().nativeElement);
    this.resize();
    this.reset();
    this.frame = requestAnimationFrame(this.tick);
  }

  ngOnDestroy(): void {
    this.destroyed = true;
    cancelAnimationFrame(this.frame);
    this.resizer?.disconnect();
    this.dropLoads();
    this.pinch?.stop();
    this.grid?.free();
    this.grid = null;
  }

  protected onClick(event: MouseEvent): void {
    if (!this.grid) return;
    const box = this.canvas().nativeElement.getBoundingClientRect();
    this.open(this.grid.click(event.clientX - box.left, event.clientY - box.top), event);
  }

  protected onKey(event: KeyboardEvent): void {
    if (!this.grid) return;
    if (event.key === 'Enter') {
      event.stopPropagation();
      this.open(this.selected, event);
      return;
    }
    const step = event.ctrlKey || event.metaKey ? undefined : STEPS[event.key];
    if (step !== undefined) {
      event.preventDefault();
      event.stopPropagation();
      this.pinch?.step(step);
      return;
    }
    const move = ARROWS[event.key];
    if (!move) return;
    event.preventDefault();
    event.stopPropagation();
    this.selected = this.grid.moveSelection(move[0], move[1]);
    this.state.focusedAssetId.set(this.assetAt(this.selected)?.id ?? null);
    this.scroller().nativeElement.scrollTop = this.grid.scroll;
  }

  private open(id: number, event: MouseEvent | KeyboardEvent): void {
    const folder = this.folders()[id];
    const asset = this.assetAt(id);
    if (folder) this.folderClick.emit({ folder, event });
    else if (asset) this.thumbClick.emit({ asset, event });
    else return;
    this.selected = id;
  }

  private assetAt(id: number): Asset | undefined {
    return id < this.folders().length ? undefined : this.assets()[id - this.folders().length];
  }

  private reset(): void {
    if (!this.grid) return;
    this.generation += 1;
    this.dropLoads();
    this.selected = -1;
    this.grid.setItems(this.folders().length, this.assets().length);
    this.spacer().nativeElement.style.height = `${this.grid.contentHeight()}px`;
    this.scroller().nativeElement.scrollTop = 0;
    this.lastScroll = -1;
  }

  private resize(): void {
    if (!this.grid) return;
    const height = this.stage().nativeElement.clientHeight;
    const scale = window.devicePixelRatio || 1;
    const canvas = this.canvas().nativeElement;
    // Before the width: a canvas taller than the scroller would add a scrollbar.
    canvas.style.height = `${height}px`;
    const width = this.scroller().nativeElement.clientWidth;
    canvas.style.width = `${width}px`;
    canvas.width = Math.max(1, Math.round(width * scale));
    canvas.height = Math.max(1, Math.round(height * scale));
    this.grid.resize(width, height, scale);
    this.spacer().nativeElement.style.height = `${this.grid.contentHeight()}px`;
  }

  /** The page goes where the grid put itself: after a pinch, or when photos
   * above turned out taller or lower. A scroll since the last frame is kept. */
  private followGrid(grid: RustGrid): void {
    const scroller = this.scroller().nativeElement;
    const scrolled = scroller.scrollTop - Math.max(0, this.lastScroll);
    const target = grid.scroll + scrolled;
    this.spacer().nativeElement.style.height = `${grid.contentHeight()}px`;
    scroller.scrollTop = target;
    this.lastScroll = -1;
  }

  /** Moves a zoom on, and remembers its level once it rests. */
  private advance(grid: RustGrid, now: number): void {
    const wasZooming = this.isZooming;
    this.isZooming = grid.advance((now - this.lastFrame) / 1000);
    this.lastFrame = now;
    if (wasZooming && !this.isZooming) TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, grid.zoom);
  }

  private readonly tick = (now: number): void => {
    const grid = this.grid;
    if (!grid) return;
    if (grid.takeMoved()) this.followGrid(grid);
    const top = this.scroller().nativeElement.scrollTop;
    if (top !== this.lastScroll) {
      this.lastScroll = top;
      grid.setScroll(top);
    }
    this.advance(grid, now);
    this.startLoads(grid);
    this.failLoads(grid);
    this.wholes.update(grid, (id) => this.assetAt(id), now);
    try {
      grid.render();
    } catch (error) {
      this.failure.set(error instanceof Error ? error.message : String(error));
      return;
    }
    this.frame = requestAnimationFrame(this.tick);
  };

  private startLoads(grid: RustGrid): void {
    for (let id = grid.nextRequest(); id >= 0; id = grid.nextRequest()) {
      const folder = this.folders()[id];
      if (folder) {
        void this.drawFolder(grid, id, folder.name);
        continue;
      }
      const asset = this.assetAt(id);
      if (!asset) {
        grid.fail(id);
        continue;
      }
      const load: TileLoad = {
        asset,
        generation: this.generation,
        unsubscribe: () => undefined,
        decoding: false,
      };
      this.loads.set(id, load);
      this.state.ensureThumbnailUrl(asset);
      load.unsubscribe = this.state.subscribeThumbUrl(asset.id, (url) => {
        if (url && !load.decoding) void this.decode(grid, id, load, url);
      });
    }
  }

  private failLoads(grid: RustGrid): void {
    for (const [id, load] of this.loads) {
      if (!load.decoding && this.state.thumbnailFailed(load.asset.id)) this.finish(grid, id, null);
    }
  }

  /** Folder tiles are drawn after the frame, so they stay within the grid's in-flight bound. */
  private async drawFolder(grid: RustGrid, id: number, name: string): Promise<void> {
    const generation = this.generation;
    await new Promise((resolve) => setTimeout(resolve));
    if (generation !== this.generation || this.grid !== grid) return;
    grid.deliver(id, folderTilePixels(name, grid.cell, grid.folderRows(), this.folderColors()));
  }

  private async decode(grid: RustGrid, id: number, load: TileLoad, url: string): Promise<void> {
    load.decoding = true;
    const picture = await tilePixels(url, grid.cell).catch(() => null);
    if (load.generation !== this.generation || this.grid !== grid) return;
    this.finish(grid, id, picture);
  }

  private finish(grid: RustGrid, id: number, picture: GridPicture | null): void {
    const load = this.loads.get(id);
    if (!load) return;
    this.loads.delete(id);
    load.unsubscribe();
    if (!picture) {
      grid.fail(id);
      return;
    }
    grid.setAspect(id, picture.aspect);
    grid.deliver(id, picture.pixels);
  }

  private dropLoads(): void {
    for (const load of this.loads.values()) {
      load.unsubscribe();
      this.state.cancelQueuedThumbnail(load.asset.id);
    }
    this.loads.clear();
    this.wholes.stopAll();
  }
}
