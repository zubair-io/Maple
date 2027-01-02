import { NgTemplateOutlet } from '@angular/common';
import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  TemplateRef,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  input,
  output,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import type { Asset, AssetId } from '../../models/asset';
import { BrowsePreferencesService } from '../../state/browse-preferences.service';
import { LibraryStateService } from '../../state/library-state.service';
import { FrameLoop } from './frame-loop';
import {
  GridPlan,
  PlacedPiece,
  linesBetween,
  photoEndingAfter,
  photoStartingFrom,
  wantedPhotos,
} from './grid-plan';
import { measureGrid, type GridBox } from './grid-box';
import { moveFocus } from './grid-keys';
import { PhotoSurface } from './photo-surface';
import { GRID_OPENER, OpenGrid, closeCanvas, pixelRatio, sizeCanvas, watchLoss } from './open-grid';
import { RustGridPinch } from './rust-grid-pinch';
import type { RustGrid } from './rust-grid-wasm';
import { zoomedPieces } from './zoomed-pieces';

/** Elements are made this far past the screen, and again once less than half
 * of it is left. */
const BUFFER = 600;
/** How long the tiles show their own pictures while the grid loads its first. */
const TAKEOVER_MS = 1500;
/** How often photos still to come are looked at. */
const WAITING_MS = 250;
/** A GPU that goes away this often in a row is left alone. */
const MOST_OPENINGS = 3;
const LASTED_MS = 60_000;

/** Keys that go one level larger or smaller. */
const STEPS: Readonly<Record<string, number>> = { '+': -1, '=': -1, '-': 1 };

interface Span {
  readonly top: number;
  readonly bottom: number;
}

/** A page of photos in rows, with folders and headings between them, that
 * scrolls and zooms. Rust (`maple-surfaces`) draws the pictures in one canvas;
 * `pieceTemplate` gives the element over each picture and everything else.
 * Until the pictures are there, or where there is no GPU, `drawn` is false and
 * the elements show their own. */
@Component({
  selector: 'maple-rust-grid',
  standalone: true,
  imports: [NgTemplateOutlet],
  templateUrl: './rust-grid.component.html',
  styleUrl: './rust-grid.component.scss',
  host: { '[class.own-scroll]': '!outerScroller()', '(keydown)': 'onKey($event)' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class RustGridComponent {
  readonly plan = input.required<GridPlan>();
  /** One number a photo, as Rust's `TileLook::from_bits` takes them. */
  readonly looks = input.required<readonly number[]>();
  /** What scrolls the grid, when it isn't the grid itself. */
  readonly outerScroller = input<HTMLElement | undefined>(undefined);
  /** Room around the rows. */
  readonly inset = input(0);
  readonly pieceTemplate = input.required<TemplateRef<{ $implicit: PlacedPiece }>>();

  /** An arrow key went to this photo. */
  readonly photoFocused = output<Asset>();

  /** Whether the canvas holds the pictures. */
  readonly drawn = signal(false);
  /** Whether the photos are where they stay: a level from last time takes the
   * grid to be open. */
  readonly ready = signal((TypedStorage.get<number>(STORAGE_KEYS.RUST_GRID_ZOOM) ?? -1) < 0);

  protected readonly isZooming = signal(false);
  private readonly span = signal<Span>({ top: -BUFFER, bottom: BUFFER * 2 });
  private readonly zoomed = signal<readonly PlacedPiece[] | null>(null);
  protected readonly pieces = computed<readonly PlacedPiece[]>(() => {
    const zoomed = this.zoomed();
    if (zoomed) return zoomed;
    const { top, bottom } = this.span();
    return linesBetween(this.plan(), top, bottom).flatMap((line) => line.pieces);
  });

  private readonly state = inject(LibraryStateService);
  private readonly prefs = inject(BrowsePreferencesService);
  private readonly openGrid = inject(GRID_OPENER);
  private readonly destroyRef = inject(DestroyRef);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly spacer = viewChild.required<ElementRef<HTMLElement>>('spacer');
  private readonly stage = viewChild.required<ElementRef<HTMLElement>>('stage');
  private readonly pin = viewChild.required<ElementRef<HTMLElement>>('pin');
  private readonly layer = viewChild.required<ElementRef<HTMLElement>>('layer');

  private readonly loop = new FrameLoop((now, seconds) => this.tick(now, seconds));
  private surface: PhotoSurface | null = null;
  private pinch: RustGridPinch | null = null;
  private box: GridBox = { top: 0, left: 0, below: 0, width: 0, height: 0 };
  private canvas: HTMLCanvasElement | null = null;
  private needsMeasure = false;
  private openings = 0;
  private openedAt = 0;
  private lastScroll = -1;
  /** The elements are for places that have changed since. */
  private isStale = true;
  private ranked: { plan: GridPlan; first: number; end: number } | null = null;
  private isDestroyed = false;

  constructor() {
    afterNextRender(() => this.start());
    afterRenderEffect(() => {
      const plan = this.plan();
      untracked(() => this.arrange(plan));
    });
    afterRenderEffect(() => {
      this.plan();
      this.surface?.setLooks(this.looks());
      this.loop.wake();
    });
    const picks = this.prefs.sizePicks();
    afterRenderEffect(() => {
      if (this.prefs.sizePicks() === picks) return;
      this.surface?.grid.setZoom(-1);
      this.loop.wake();
    });
  }

  /** How far down the scrolled page a photo is. */
  topOf(asset: AssetId): number | undefined {
    const plan = this.plan();
    const id = plan.photos.findIndex((photo) => photo.id === asset);
    if (id < 0) return undefined;
    const zoomed = this.zoomed() ? this.surface?.grid.rect(id) : undefined;
    return zoomed?.[1] ?? this.box.top + this.inset() + plan.head + plan.rects[id * 4 + 1];
  }

  protected onKey(event: KeyboardEvent): void {
    if (event.ctrlKey || event.metaKey || event.altKey || isTyping(event.target)) return;
    const step = STEPS[event.key];
    if (step !== undefined && this.pinch) {
      event.preventDefault();
      this.pinch.step(step);
      return;
    }
    this.goToTile(event);
  }

  private goToTile(event: KeyboardEvent): void {
    const at = moveFocus(this.layer().nativeElement, event);
    if (at < 0) return;
    event.preventDefault();
    // The page has arrow keys of its own, which go by one photo at a time.
    event.stopPropagation();
    const piece = this.pieces()[at];
    if (piece?.kind === 'photo') this.photoFocused.emit(piece.asset);
  }

  private get scroller(): HTMLElement {
    return this.outerScroller() ?? this.host;
  }

  private start(): void {
    const scroller = this.scroller;
    const options = { passive: true };
    const wake = () => this.loop.wake();
    scroller.addEventListener('scroll', wake, options);
    const sizes = new ResizeObserver(() => {
      this.needsMeasure = true;
      wake();
    });
    for (const element of [scroller, this.host, scroller.firstElementChild]) {
      if (element) sizes.observe(element);
    }
    this.measure();
    void this.open();
    this.destroyRef.onDestroy(() => {
      this.isDestroyed = true;
      scroller.removeEventListener('scroll', wake);
      sizes.disconnect();
      this.loop.stop();
      this.close();
    });
  }

  private measure(): void {
    this.needsMeasure = false;
    const before = this.box;
    const box = measureGrid(this.scroller, this.host);
    this.box = box;
    const stage = this.stage().nativeElement.style;
    stage.top = `${-box.top}px`;
    stage.left = `${-box.left}px`;
    stage.bottom = `${-box.below}px`;
    stage.width = `${box.width}px`;
    this.pin().nativeElement.style.height = `${box.height}px`;
    const width = this.host.clientWidth - 2 * this.inset();
    this.layer().nativeElement.style.width = `${width}px`;
    this.isStale = true;
    if (this.surface) this.fit(this.surface.grid, before);
  }

  /** Gives the grid the room there is now. */
  private fit(grid: RustGrid, before?: GridBox): void {
    const { box, canvas } = this;
    if (canvas && (box.width !== before?.width || box.height !== before.height)) {
      sizeCanvas(canvas, box);
    }
    grid.resize(box.width, box.height, pixelRatio());
    grid.setHead(box.top + this.inset() + this.plan().head);
    grid.setBottomInset(box.below + this.inset());
    if (box.left !== before?.left) this.arrange(this.plan());
  }

  private arrange(plan: GridPlan): void {
    this.isStale = true;
    this.loop.wake();
    const spacer = this.spacer().nativeElement;
    if (!this.surface) {
      spacer.style.height = `${plan.height + this.inset() * 2}px`;
      return;
    }
    // New shapes or dates arrive while photos load, and would end a zoom.
    if (this.isZooming() && this.surface.holds(plan.photos)) return;
    const left = this.box.left + this.inset();
    const rects = plan.rects.map((value, at) => (at % 4 === 0 ? value + left : value));
    const photosHeight = plan.height - plan.head;
    this.surface.grid.setHead(this.box.top + this.inset() + plan.head);
    this.surface.arrange(plan.photos, rects, photosHeight);
    this.followGrid(this.surface.grid);
  }

  /** The page goes where the grid put itself: after a pinch, or when photos
   * above turned out taller or lower. A scroll since the last frame is kept. */
  private followGrid(grid: RustGrid): void {
    const scroller = this.scroller;
    const scrolled = scroller.scrollTop - Math.max(0, this.lastScroll);
    const height = grid.contentHeight() - this.box.top - this.box.below;
    this.spacer().nativeElement.style.height = `${height}px`;
    if (!grid.takeMoved()) return;
    scroller.scrollTop = grid.scroll + scrolled;
    grid.setScroll(scroller.scrollTop);
    this.lastScroll = scroller.scrollTop;
    this.isStale = true;
  }

  private async open(): Promise<void> {
    this.openings = performance.now() - this.openedAt > LASTED_MS ? 1 : this.openings + 1;
    this.openedAt = performance.now();
    const opened =
      this.openings > MOST_OPENINGS
        ? null
        : await this.openGrid(this.pin().nativeElement, this.box).catch(() => null);
    if (this.isDestroyed) {
      if (opened) discard(opened);
      return;
    }
    if (opened) this.adopt(opened);
    this.ready.set(true);
    this.loop.wake();
  }

  private adopt({ grid, canvas }: OpenGrid): void {
    const top = this.scroller.scrollTop;
    const surface = new PhotoSurface(grid, this.state, () => this.loop.wake());
    watchLoss(canvas, () => {
      if (this.canvas === canvas) this.onLost();
    });
    this.canvas = canvas;
    this.surface = surface;
    this.openedAt = performance.now();
    this.fit(grid);
    surface.setLooks(this.looks());
    grid.setZoom(TypedStorage.get<number>(STORAGE_KEYS.RUST_GRID_ZOOM) ?? -1);
    this.followGrid(grid);
    // A grid starts at the top and takes the page there.
    this.scroller.scrollTop = top;
    this.lastScroll = this.scroller.scrollTop;
    grid.setScroll(this.lastScroll);
    this.pinch = new RustGridPinch(this.scroller, canvas, grid, () => this.loop.wake());
  }

  /** The elements show their own pictures until a new grid is there. */
  private onLost(): void {
    this.close();
    this.drawn.set(false);
    this.isZooming.set(false);
    this.zoomed.set(null);
    this.arrange(this.plan());
    void this.open();
  }

  private close(): void {
    this.pinch?.stop();
    this.pinch = null;
    this.surface?.free();
    this.surface = null;
    const canvas = this.canvas;
    this.canvas = null;
    if (canvas) closeCanvas(canvas);
  }

  private tick(now: number, seconds: number): boolean {
    if (this.needsMeasure) this.measure();
    const scrolled = this.followPage();
    const surface = this.surface;
    const isZooming = surface !== null && this.advance(surface.grid, seconds);
    const offset = surface?.grid.offset ?? this.lastScroll;
    this.show(offset, !isZooming && !(this.drawn() && scrolled > this.box.height));
    const hasDrawn = surface !== null && this.draw(surface, now, isZooming);
    return scrolled > 0 || isZooming || hasDrawn;
  }

  /** Takes the grid to where the page is now. Returns how far that was. */
  private followPage(): number {
    const grid = this.surface?.grid;
    if (grid) this.followGrid(grid);
    const before = this.lastScroll;
    const scroller = this.scroller;
    const most = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
    const top = Math.min(most, Math.max(0, scroller.scrollTop));
    this.lastScroll = top;
    if (top !== before) grid?.setScroll(top);
    return Math.abs(top - before);
  }

  /** Moves the elements to `offset`, and makes the ones due there. */
  private show(offset: number, isPlacing: boolean): void {
    const x = this.box.left + this.inset();
    const y = this.box.top + this.inset();
    this.layer().nativeElement.style.transform = `translate3d(${x}px, ${y - offset}px, 0)`;
    if (isPlacing) this.place(offset - y);
    this.rank(offset - y);
  }

  /** Moves a zoom on, and remembers its level once it rests. */
  private advance(grid: RustGrid, seconds: number): boolean {
    const isZooming = grid.advance(seconds);
    const hasRested = this.isZooming() && !isZooming;
    this.isZooming.set(isZooming);
    if (isZooming) this.isStale = true;
    if (hasRested) {
      TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, grid.zoom);
      this.arrange(this.plan());
    }
    return isZooming;
  }

  /** Makes the elements for what shows from `top` down, ahead of it. */
  private place(top: number): void {
    const bottom = top + this.box.height;
    const span = this.span();
    const isCovered = top - BUFFER / 2 >= span.top && bottom + BUFFER / 2 <= span.bottom;
    if (isCovered && !this.isStale) return;
    this.isStale = false;
    const next = isCovered ? span : { top: top - BUFFER, bottom: bottom + BUFFER };
    this.span.set(next);
    const grid = this.surface?.grid;
    const origin = { x: this.box.left + this.inset(), y: this.box.top + this.inset() };
    this.zoomed.set(!grid || grid.isPlaced ? null : zoomedPieces(grid, this.plan(), next, origin));
  }

  /** Has the library load what is on screen first. */
  private rank(top: number): void {
    const plan = this.plan();
    const grid = this.surface?.grid;
    if (grid) this.rankRange(plan, grid.shownFirst, grid.shownEnd);
    else {
      const bottom = top + this.box.height;
      this.rankRange(plan, photoEndingAfter(plan, top), photoStartingFrom(plan, bottom));
    }
  }

  private rankRange(plan: GridPlan, first: number, end: number): void {
    const ranked = this.ranked;
    if (ranked?.plan === plan && ranked.first === first && ranked.end === end) return;
    this.ranked = { plan, first, end };
    this.state.rankThumbnails(wantedPhotos(plan.photos, first, end).map((photo) => photo.id));
  }

  private draw(surface: PhotoSurface, now: number, isZooming: boolean): boolean {
    const { grid } = surface;
    if (surface.load(now)) this.loop.wakeIn(WAITING_MS);
    surface.prune();
    const hasDrawn = tryDraw(grid);
    if (hasDrawn === null) {
      this.onLost();
      return true;
    }
    const isLate = now - this.openedAt > TAKEOVER_MS;
    if (!this.drawn() && (grid.missing === 0 || isLate || isZooming)) this.drawn.set(true);
    return hasDrawn;
  }
}

/** Whether it drew, or null when the GPU can't any more. */
function tryDraw(grid: RustGrid): boolean | null {
  try {
    return grid.render();
  } catch {
    return null;
  }
}

function discard({ grid, canvas }: OpenGrid): void {
  grid.free();
  closeCanvas(canvas);
}

function isTyping(target: EventTarget | null): boolean {
  return target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
}
