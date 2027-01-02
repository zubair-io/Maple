import { Component, signal, viewChild } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Asset } from '../../models/asset';
import { BrowsePreferencesService } from '../../state/browse-preferences.service';
import { LibraryStateService } from '../../state/library-state.service';
import type { GridRow } from '../asset-grid/grid-rows';
import { gridPlan } from './grid-plan';
import { GRID_OPENER, OpenGrid } from './open-grid';
import { RustGridComponent } from './rust-grid.component';
import type { RustGrid } from './rust-grid-wasm';

const HEIGHT = 600;
const ROW = 100;

const rowsOf = (ids: readonly string[]): GridRow[] =>
  ids.map((id) => ({
    kind: 'images',
    items: [{ kind: 'image', asset: { id, aspectRatio: 1 } as unknown as Asset }],
    height: ROW,
    gap: 0,
    spacingBelow: 0,
  }));
const planOf = (ids: readonly string[]) => gridPlan(rowsOf(ids), () => ROW);
const ids = (count: number) => Array.from({ length: count }, (_, at) => `p${at}`);

/** Behaves as Rust's grid does with one column, and half as tall rows when it
 * is zoomed. */
function fakeGrid() {
  const grid = {
    count: 0,
    scroll: 0,
    head: 0,
    zoom: -1,
    missing: 1,
    moved: false,
    zooming: false,
    get row() {
      return grid.zoom < 0 ? ROW : ROW / 2;
    },
    get offset() {
      return grid.scroll;
    },
    get isPlaced() {
      return grid.zoom < 0;
    },
    arrange: vi.fn((rects: Float32Array, _height: number, previous?: Int32Array) => {
      grid.count = rects.length / 4;
      if (previous?.every((old) => old < 0)) Object.assign(grid, { scroll: 0, moved: true });
      return true;
    }),
    contentHeight: () => grid.head + grid.count * grid.row,
    rect: (id: number) => Float32Array.of(0, grid.head + id * grid.row, grid.row, grid.row),
    get shownFirst() {
      return Math.floor(grid.scroll / grid.row);
    },
    get shownEnd() {
      return Math.min(grid.count, Math.ceil((grid.scroll + HEIGHT) / grid.row));
    },
    setHead: (head: number) => (grid.head = head),
    setScroll: (scroll: number) => (grid.scroll = scroll),
    setZoom: (zoom: number) => (grid.zoom = zoom),
    takeMoved: () => {
      const { moved } = grid;
      grid.moved = false;
      return moved;
    },
    advance: () => grid.zooming,
    setLook: vi.fn(),
    nextRequest: () => -1,
    nextDropped: () => -1,
    nextWholeRequest: () => -1,
    nextWholeDropped: () => -1,
    setBottomInset: vi.fn(),
    resize: vi.fn(),
    render: vi.fn(() => false),
    free: vi.fn(),
  };
  return grid;
}

@Component({
  imports: [RustGridComponent],
  template: `
    <maple-rust-grid
      [plan]="plan()"
      [looks]="looks()"
      [pieceTemplate]="piece"
      (photoFocused)="focused.push($event.id)"
    />
    <ng-template #piece let-piece
      ><button>{{ piece.key }}</button></ng-template
    >
  `,
})
class HostComponent {
  readonly plan = signal(planOf(ids(100)));
  readonly looks = signal<readonly number[]>([]);
  readonly focused: string[] = [];
  readonly grid = viewChild.required(RustGridComponent);
}

describe('RustGridComponent', () => {
  let fixture: ComponentFixture<HostComponent>;
  let opened: ReturnType<typeof fakeGrid>[];
  let isGpuThere: boolean;
  let gpu: Promise<void>;
  const rankThumbnails = vi.fn();

  beforeEach(() => {
    opened = [];
    isGpuThere = true;
    gpu = Promise.resolve();
    vi.clearAllMocks();
    TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, -1);
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(HEIGHT);
    vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(1e6);
    TestBed.configureTestingModule({
      imports: [HostComponent],
      providers: [
        { provide: LibraryStateService, useValue: { rankThumbnails } },
        {
          provide: GRID_OPENER,
          useValue: async (pin: HTMLElement): Promise<OpenGrid> => {
            await gpu;
            if (!isGpuThere) throw new Error('no GPU');
            const grid = fakeGrid();
            opened.push(grid);
            const canvas = document.createElement('canvas');
            canvas.getContext = () => null;
            pin.prepend(canvas);
            return { grid: grid as unknown as RustGrid, canvas };
          },
        },
      ],
    });
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, -1);
  });

  function render(): HostComponent {
    fixture = TestBed.createComponent(HostComponent);
    fixture.detectChanges();
    return fixture.componentInstance;
  }
  const element = (): HTMLElement => fixture.nativeElement.querySelector('maple-rust-grid');
  const keys = () => [...element().querySelectorAll('button')].map((tile) => tile.textContent);
  const scrollTo = (top: number) => {
    element().scrollTop = top;
    element().dispatchEvent(new Event('scroll'));
  };

  it('makes elements only for what is near the screen, and follows a scroll', async () => {
    render();
    expect(keys()[0]).toBe('p0');
    expect(keys().length).toBeLessThan(20);
    scrollTo(5000);
    await expect.poll(keys).toContain('p50');
    expect(keys()).toContain('p45');
    expect(keys()).not.toContain('p20');
    expect(opened[0].scroll).toBe(5000);
    await expect.poll(() => rankThumbnails.mock.lastCall?.[0].slice(0, 2)).toEqual(['p50', 'p51']);
  });

  it('lets the tiles show their own pictures until the canvas has them', async () => {
    const host = render();
    await expect.poll(() => opened.length).toBe(1);
    expect(host.grid().drawn()).toBe(false);
    opened[0].missing = 0;
    scrollTo(1);
    await expect.poll(() => host.grid().drawn()).toBe(true);
  });

  it('keeps the place the page was scrolled to before the canvas came', async () => {
    let arrive = () => undefined as void;
    gpu = new Promise((resolve) => (arrive = resolve));
    const host = render();
    scrollTo(5000);
    await expect.poll(keys).toContain('p50');
    arrive();
    await expect.poll(() => opened[0]?.scroll).toBe(5000);
    expect(element().scrollTop).toBe(5000);
    expect(host.grid().ready()).toBe(true);
  });

  it('stays usable without a GPU', async () => {
    isGpuThere = false;
    TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, 0);
    const host = render();
    expect(host.grid().ready()).toBe(false);
    await expect.poll(() => host.grid().ready()).toBe(true);
    scrollTo(5000);
    await expect.poll(keys).toContain('p50');
    expect(host.grid().drawn()).toBe(false);
  });

  it('opens a new grid when the GPU goes away, a few times at most', async () => {
    const host = render();
    for (const count of [1, 2, 3]) {
      await expect.poll(() => element().querySelectorAll('canvas').length).toBe(1);
      expect(opened).toHaveLength(count);
      opened[count - 1].missing = 0;
      scrollTo(count);
      await expect.poll(() => host.grid().drawn()).toBe(true);
      element().querySelector('canvas')?.dispatchEvent(new Event('webglcontextlost'));
      expect(opened[count - 1].free).toHaveBeenCalledTimes(1);
      expect(host.grid().drawn()).toBe(false);
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(opened).toHaveLength(3);
    expect(keys()).toContain('p0');
  });

  it('opens at the zoom the reader left, and remembers a new one', async () => {
    TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, 50);
    const host = render();
    await expect.poll(() => host.grid().ready()).toBe(true);
    const [grid] = opened;
    expect(grid.zoom).toBe(50);
    scrollTo(1000);
    await expect.poll(keys).toContain('p25');
    expect(host.grid().topOf('p25' as never)).toBe(25 * 50);

    grid.zooming = true;
    scrollTo(1001);
    await expect.poll(() => element().querySelector('.is-zooming')).not.toBeNull();
    const arranged = grid.arrange.mock.calls.length;
    host.plan.set(planOf(ids(100)));
    fixture.detectChanges();
    expect(grid.arrange).toHaveBeenCalledTimes(arranged);
    grid.zoom = -1;
    grid.zooming = false;
    await expect.poll(() => element().querySelector('.is-zooming')).toBeNull();
    expect(TypedStorage.get<number>(STORAGE_KEYS.RUST_GRID_ZOOM)).toBe(-1);
    expect(grid.arrange.mock.calls.length).toBeGreaterThan(arranged);
  });

  it('says which photo an arrow key went to, and keeps that key from the page', () => {
    const host = render();
    const onPage = vi.fn();
    document.addEventListener('keydown', onPage);
    const pieces = [...element().querySelectorAll<HTMLElement>('.piece')];
    pieces.forEach((piece, at) => {
      piece.getBoundingClientRect = () => new DOMRect((at % 3) * 100, Math.floor(at / 3) * 100);
    });
    document.body.append(fixture.nativeElement);
    const tile = pieces[1].querySelector('button')!;
    const press = (key: string) =>
      document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    tile.focus();
    press('ArrowDown');
    expect(document.activeElement?.textContent).toBe('p4');
    expect(host.focused).toEqual(['p4']);
    expect(onPage).not.toHaveBeenCalled();
    press('p');
    expect(onPage).toHaveBeenCalledTimes(1);
    document.removeEventListener('keydown', onPage);
  });

  it('ends a pinch when a photo size is picked, the same one too', async () => {
    TypedStorage.set(STORAGE_KEYS.RUST_GRID_ZOOM, 50);
    const host = render();
    await expect.poll(() => host.grid().ready()).toBe(true);
    const prefs = TestBed.inject(BrowsePreferencesService);
    for (const _ of [1, 2]) {
      opened[0].zoom = 50;
      prefs.setThumbSize(180);
      fixture.detectChanges();
      expect(opened[0].zoom).toBe(-1);
      expect(TypedStorage.get<number>(STORAGE_KEYS.RUST_GRID_ZOOM)).toBe(-1);
    }
  });

  it('goes where the grid put itself, and keeps a scroll made meanwhile', async () => {
    const host = render();
    await expect.poll(() => opened.length).toBe(1);
    scrollTo(1000);
    await expect.poll(() => opened[0].scroll).toBe(1000);
    element().scrollTop = 1030;
    Object.assign(opened[0], { scroll: 1400, moved: true });
    host.plan.set(planOf(['new', ...ids(100)]));
    fixture.detectChanges();
    expect(element().scrollTop).toBe(1430);
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(element().scrollTop).toBe(1430);
  });
});
