import { describe, expect, it, vi } from 'vitest';
import type { Asset } from '../../models/asset';
import type { GridPicture } from './rust-grid-tile';
import type { RustGrid } from './rust-grid-wasm';
import { RustGridWholes } from './rust-grid-wholes';

type Listener = (url: string | undefined) => void;

function setUp(wanted: number[]) {
  const dropped: number[] = [];
  const grid = {
    wholeSide: 1280,
    nextWholeRequest: () => wanted.shift() ?? -1,
    nextWholeDropped: () => dropped.shift() ?? -1,
    waitWhole: vi.fn(),
    failWhole: vi.fn(),
    setAspect: vi.fn(),
    deliverWhole: vi.fn(() => true),
  };
  const thumbs = new Map<string, Listener>();
  const previews = new Map<string, Listener>();
  const subscribe = (listeners: Map<string, Listener>) => (id: string, listener: Listener) => {
    listeners.set(id, listener);
    listener(undefined);
    return () => listeners.delete(id);
  };
  const picture = (url: string): GridPicture => ({
    pixels: new Uint8Array(url.length),
    width: 3,
    height: 2,
    aspect: 1.5,
  });
  const wholes = new RustGridWholes(
    { subscribeThumbUrl: subscribe(thumbs), subscribePreviewUrl: subscribe(previews) },
    (url) =>
      url === 'broken' ? Promise.reject(new Error('broken')) : Promise.resolve(picture(url)),
  );
  const asset = (id: number) =>
    id < 100 ? ({ id: `photo:${id}` } as unknown as Asset) : undefined;
  const update = (now = 0) => wholes.update(grid as unknown as RustGrid, asset, now);
  const settled = () => new Promise((resolve) => setTimeout(resolve));
  return { grid, thumbs, previews, wholes, dropped, update, settled };
}

describe('whole photos for the Rust grid', () => {
  it('shows the thumbnail until the preview arrives', async () => {
    const { grid, thumbs, previews, update, settled } = setUp([4]);
    update();
    thumbs.get('photo:4')?.('thumb');
    await settled();
    update();
    expect(grid.setAspect).toHaveBeenCalledWith(4, 1.5);
    expect(grid.deliverWhole).toHaveBeenLastCalledWith(4, 3, 2, expect.anything(), false);
    previews.get('photo:4')?.('preview');
    await settled();
    update();
    expect(grid.deliverWhole).toHaveBeenLastCalledWith(4, 3, 2, expect.anything(), true);
    expect(thumbs.size + previews.size).toBe(0);
  });

  it('hands over one photo a frame, and no stand-in once the sharp one is there', async () => {
    const { grid, thumbs, previews, update, settled } = setUp([1, 2]);
    update();
    thumbs.get('photo:1')?.('thumb');
    previews.get('photo:1')?.('preview');
    previews.get('photo:2')?.('preview');
    await settled();
    update();
    expect(grid.deliverWhole).toHaveBeenCalledTimes(1);
    update();
    update();
    expect(grid.deliverWhole).toHaveBeenCalledTimes(2);
    expect(grid.deliverWhole.mock.calls.every((call: unknown[]) => call[4] === true)).toBe(true);
  });

  it('lets the next photo start when one takes long', () => {
    const { grid, update } = setUp([1]);
    update(0);
    update(900);
    expect(grid.waitWhole).not.toHaveBeenCalled();
    update(1100);
    update(1200);
    expect(grid.waitWhole).toHaveBeenCalledTimes(1);
  });

  it('stops what nobody waits for any more', async () => {
    const { grid, previews, dropped, wholes, update, settled } = setUp([1, 2, 200]);
    update();
    expect(grid.failWhole).toHaveBeenCalledWith(200);
    previews.get('photo:1')?.('preview');
    dropped.push(1);
    update();
    await settled();
    update();
    expect(grid.deliverWhole).not.toHaveBeenCalled();
    expect([...previews.keys()]).toEqual(['photo:2']);
    wholes.stopAll();
    expect(previews.size).toBe(0);
  });

  it('survives a picture that does not decode', async () => {
    const { grid, previews, update, settled } = setUp([1]);
    update();
    previews.get('photo:1')?.('broken');
    await settled();
    update();
    expect(grid.deliverWhole).not.toHaveBeenCalled();
  });

  it('follows a photo to its new place, and stops the load of one that left', async () => {
    const { grid, previews, wholes, update, settled } = setUp([4, 5]);
    update();
    wholes.renumber((id) => (id === 4 ? 7 : undefined));
    expect([...previews.keys()]).toEqual(['photo:4']);
    previews.get('photo:4')?.('preview');
    await settled();
    update();
    expect(grid.deliverWhole).toHaveBeenCalledExactlyOnceWith(7, 3, 2, expect.anything(), true);
  });
});
