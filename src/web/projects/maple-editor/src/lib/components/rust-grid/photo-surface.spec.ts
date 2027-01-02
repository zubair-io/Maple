import { describe, expect, it, vi } from 'vitest';
import type { Asset } from '../../models/asset';
import { PhotoLoader, PhotoSurface } from './photo-surface';
import type { GridPicture } from './rust-grid-tile';
import type { RustGrid } from './rust-grid-wasm';

const photo = (id: string) => ({ id }) as unknown as Asset;
const photos = (...ids: string[]) => ids.map(photo);
const settled = () => new Promise((resolve) => setTimeout(resolve));

function setUp() {
  const wanted: number[] = [];
  const dropped: number[] = [];
  const grid = {
    arrange: vi.fn(),
    setLook: vi.fn(),
    setAspect: vi.fn(),
    shownFirst: 0,
    shownEnd: 1,
    nextRequest: () => wanted.shift() ?? -1,
    nextDropped: () => dropped.shift() ?? -1,
    wait: vi.fn(),
    fail: vi.fn(),
    reload: vi.fn(),
    deliver: vi.fn(() => true),
    nextWholeRequest: () => -1,
    nextWholeDropped: () => -1,
    free: vi.fn(),
  };
  const urls = new Map<string, string>();
  const listeners = new Map<string, (url: string | undefined) => void>();
  const failed = new Set<string>();
  const loader = {
    ensureThumbnailUrl: vi.fn(),
    cancelQueuedThumbnail: vi.fn(),
    thumbnailFailed: (id: string) => failed.has(id),
    subscribePreviewUrl: () => () => undefined,
    subscribeThumbUrl: (id: string, listener: (url: string | undefined) => void) => {
      listeners.set(id, listener);
      listener(urls.get(id));
      return () => listeners.delete(id);
    },
  };
  const arrived = vi.fn();
  const read = (url: string): Promise<GridPicture> =>
    url === 'broken'
      ? Promise.reject(new Error('broken'))
      : Promise.resolve({ pixels: new Uint8Array(24), width: 3, height: 2, aspect: 1.5 });
  const surface = new PhotoSurface(
    grid as unknown as RustGrid,
    loader as unknown as PhotoLoader,
    arrived,
    read,
  );
  const arrange = (list: Asset[]) => surface.arrange(list, new Float32Array(list.length * 4), 1);
  return { surface, grid, wanted, dropped, urls, listeners, failed, loader, arrived, arrange };
}

describe('PhotoSurface', () => {
  it('gives the grid a picture that is there, and waits for one that is not', async () => {
    const { surface, grid, wanted, urls, listeners, arrived, arrange } = setUp();
    urls.set('a', 'url-a');
    arrange(photos('a', 'b'));
    wanted.push(0, 1);
    expect(surface.load(0)).toBe(true);
    await settled();
    expect(grid.deliver).toHaveBeenCalledTimes(1);
    expect(grid.deliver).toHaveBeenLastCalledWith(0, 3, 2, expect.anything());
    expect(grid.wait).toHaveBeenCalledWith(1);
    listeners.get('b')?.('url-b');
    await settled();
    expect(grid.deliver).toHaveBeenLastCalledWith(1, 3, 2, expect.anything());
    expect(arrived).toHaveBeenCalledTimes(2);
    expect(surface.load(0)).toBe(false);
  });

  it('delivers to where a photo is by then', async () => {
    const { surface, grid, wanted, listeners, loader, arrange } = setUp();
    arrange(photos('a', 'b'));
    wanted.push(0, 1);
    surface.load(0);
    arrange(photos('c', 'b'));
    expect(grid.arrange.mock.lastCall?.[2]).toEqual(Int32Array.of(-1, 1));
    expect(loader.cancelQueuedThumbnail).toHaveBeenCalledWith('a');
    expect([...listeners.keys()]).toEqual(['b']);
    arrange(photos('b', 'c'));
    listeners.get('b')?.('url-b');
    await settled();
    expect(grid.deliver).toHaveBeenLastCalledWith(0, 3, 2, expect.anything());
  });

  it('only moves the photos when they are the same', () => {
    const { grid, arrange } = setUp();
    arrange(photos('a', 'b'));
    arrange(photos('a', 'b'));
    expect(grid.arrange.mock.lastCall).toHaveLength(2);
  });

  it('replaces the picture of an edited photo', async () => {
    const { surface, grid, wanted, urls, listeners, arrange } = setUp();
    urls.set('a', 'before');
    arrange(photos('a'));
    wanted.push(0);
    surface.load(0);
    await settled();
    expect(grid.reload).not.toHaveBeenCalled();
    listeners.get('a')?.('after');
    await settled();
    expect(grid.reload).toHaveBeenCalledWith(0);
    expect(grid.deliver).toHaveBeenCalledTimes(2);
  });

  it('marks what failed, and shows it when a picture comes after all', async () => {
    const { surface, grid, wanted, urls, listeners, failed, arrange } = setUp();
    urls.set('a', 'broken');
    arrange(photos('a', 'b'));
    wanted.push(0, 1);
    surface.load(0);
    await settled();
    expect(grid.fail).toHaveBeenCalledWith(0);
    failed.add('b');
    expect(surface.load(0)).toBe(false);
    expect(grid.fail).toHaveBeenLastCalledWith(1);
    listeners.get('b')?.('url-b');
    await settled();
    expect(grid.deliver).toHaveBeenCalledWith(1, 3, 2, expect.anything());
  });

  it('stops what was scrolled away and everything when it closes', async () => {
    const { surface, grid, wanted, dropped, listeners, arrange } = setUp();
    arrange(photos('a', 'b'));
    wanted.push(0, 1);
    surface.load(0);
    dropped.push(0);
    surface.load(0);
    expect([...listeners.keys()]).toEqual(['b']);
    const late = listeners.get('b');
    surface.free();
    late?.('url-b');
    await settled();
    expect(grid.deliver).not.toHaveBeenCalled();
    expect(listeners.size).toBe(0);
  });

  it('tells the grid only the looks that changed', () => {
    const { surface, grid, arrange } = setUp();
    arrange(photos('a', 'b'));
    surface.setLooks([1, 2]);
    surface.setLooks([1, 3]);
    expect(grid.setLook.mock.calls).toEqual([
      [0, 1],
      [1, 2],
      [1, 3],
    ]);
  });
});
