import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Asset } from '../../models/asset';
import type { GridItem, GridRow } from '../asset-grid/grid-rows';
import { FrameLoop } from './frame-loop';
import { measureGrid } from './grid-box';
import { moveFocus } from './grid-keys';
import { gridPlan } from './grid-plan';
import { tileLook } from './tile-look';
import { zoomedPieces } from './zoomed-pieces';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe('pieces of a zoomed grid', () => {
  const items = (kind: 'folder' | 'image', count: number) =>
    Array.from({ length: count }, (_, at) =>
      kind === 'folder'
        ? { kind, folder: { id: `f${at}` } }
        : { kind, asset: { id: `p${at}`, aspectRatio: 1 } as unknown as Asset },
    ) as GridItem[];
  const row = (kind: GridRow['kind'], list: GridItem[], extra = {}): GridRow => ({
    kind,
    items: list,
    height: 100,
    gap: 0,
    spacingBelow: 0,
    ...extra,
  });
  const plan = gridPlan(
    [
      row('folders', items('folder', 1)),
      row('day', [], { day: { name: 'sat 7', detail: '' } }),
      row('images', items('image', 20)),
    ],
    () => 100,
  );
  const rect = (id: number) => Float32Array.of(10 + (id % 2) * 50, 120 + (id >> 1) * 50, 50, 50);

  it('puts the photos where Rust has them, without headings', () => {
    const grid = { rect, shown: () => Uint32Array.of(4, 6) };
    const pieces = zoomedPieces(grid, plan, { top: 50, bottom: 240 }, { x: 10, y: 20 });
    expect(pieces.map(({ key }) => key)).toEqual(['f0', 'p0', 'p1', 'p2', 'p3', 'p4', 'p5']);
    expect(pieces[1].place).toEqual({ x: 0, y: 100, width: 50, height: 50 });
  });
});

describe('moving between tiles with the arrow keys', () => {
  function layer(...places: [number, number][]): HTMLElement {
    const element = document.createElement('div');
    for (const [x, y] of places) {
      const piece = document.createElement('div');
      piece.className = 'piece';
      piece.append(document.createElement('button'));
      piece.getBoundingClientRect = () => new DOMRect(x, y, 100, 100);
      element.append(piece);
    }
    document.body.append(element);
    return element;
  }
  const focused = (element: HTMLElement) =>
    [...element.querySelectorAll('button')].indexOf(document.activeElement as HTMLButtonElement);
  const press = (element: HTMLElement, key: string) =>
    moveFocus(element, new KeyboardEvent('keydown', { key }));

  it('goes along a row and to the nearest tile of the next one', () => {
    const grid = layer([0, 0], [100, 0], [200, 0], [0, 100], [180, 100]);
    grid.querySelectorAll('button')[1].focus();
    press(grid, 'ArrowRight');
    expect(focused(grid)).toBe(2);
    press(grid, 'ArrowDown');
    expect(focused(grid)).toBe(4);
    press(grid, 'ArrowLeft');
    expect(focused(grid)).toBe(3);
    press(grid, 'ArrowUp');
    expect(focused(grid)).toBe(0);
    expect(press(grid, 'ArrowUp')).toBe(true);
    expect(focused(grid)).toBe(0);
  });

  it('leaves the keys to the page when no tile has the focus', () => {
    expect(press(layer([0, 0]), 'ArrowDown')).toBe(false);
  });
});

describe('the frame loop', () => {
  it('sleeps once nothing changes and starts again when woken', () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', (run: FrameRequestCallback) => frames.push(run));
    vi.stubGlobal('cancelAnimationFrame', (id: number) => frames.splice(id - 1, 1));
    const ticks: number[] = [];
    const loop = new FrameLoop((_, seconds) => ticks.push(seconds) < 3);
    const runAll = () => {
      for (let now = 1000; frames.length; now += 20) frames.shift()?.(now);
    };
    loop.wake();
    loop.wake();
    runAll();
    expect(ticks).toHaveLength(8);
    expect(ticks.slice(0, 2)).toEqual([0, 0.02]);
    loop.wake();
    runAll();
    expect(ticks).toHaveLength(14);
    loop.stop();
    loop.wake();
    expect(frames).toHaveLength(0);
  });
});

describe('what Rust is told', () => {
  it('packs a look as TileLook::from_bits reads it', () => {
    expect(tileLook({ isFaint: false, isFramed: false })).toBe((100 << 25) >>> 0);
    expect(tileLook({ isFaint: true, isFramed: true })).toBe(((45 << 25) | (1 << 24)) >>> 0);
  });

  it('measures the page around a grid that something else scrolls', () => {
    const [scroller, page, grid] = [0, 1, 2].map(() => document.createElement('div'));
    scroller.append(page);
    page.append(grid);
    scroller.getBoundingClientRect = () => new DOMRect(100, 50, 800, 600);
    page.getBoundingClientRect = () => new DOMRect(100, -150, 800, 2000);
    grid.getBoundingClientRect = () => new DOMRect(164, 0, 672, 1700);
    expect(measureGrid(scroller, grid)).toMatchObject({ top: 150, left: 64, below: 150 });
    expect(measureGrid(grid, grid)).toMatchObject({ top: 0, left: 0, below: 0 });
  });
});
