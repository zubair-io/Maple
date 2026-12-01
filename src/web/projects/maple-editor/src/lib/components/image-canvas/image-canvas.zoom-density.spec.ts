import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { watchDevicePixelRatio } from './image-canvas.zoom-density';

describe('watchDevicePixelRatio', () => {
  type Listener = () => void;
  let ratio: number;
  let queries: { media: string; listener: Listener | null }[];

  beforeEach(() => {
    ratio = 2;
    queries = [];
    vi.stubGlobal('window', {
      get devicePixelRatio() {
        return ratio;
      },
      matchMedia: (media: string) => {
        const entry = { media, listener: null as Listener | null };
        queries.push(entry);
        return {
          addEventListener: (_: string, l: Listener) => (entry.listener = l),
          removeEventListener: (_: string, l: Listener) => {
            if (entry.listener === l) entry.listener = null;
          },
        };
      },
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  function moveToDisplay(next: number): void {
    ratio = next;
    queries[queries.length - 1].listener?.();
  }

  it('reports each change and re-arms for the new ratio', () => {
    const seen: number[] = [];
    watchDevicePixelRatio((r) => seen.push(r));
    expect(queries.map((q) => q.media)).toEqual(['(resolution: 2dppx)']);

    moveToDisplay(1);
    moveToDisplay(3);

    expect(seen).toEqual([1, 3]);
    expect(queries.map((q) => q.media)).toEqual([
      '(resolution: 2dppx)',
      '(resolution: 1dppx)',
      '(resolution: 3dppx)',
    ]);
  });

  it('stops reporting once stopped, and leaves no listener behind', () => {
    const seen: number[] = [];
    const stop = watchDevicePixelRatio((r) => seen.push(r));
    moveToDisplay(1);
    stop();

    expect(queries[queries.length - 1].listener).toBeNull();
    moveToDisplay(2);
    expect(seen).toEqual([1]);
  });

  it('does nothing without matchMedia', () => {
    vi.stubGlobal('window', { devicePixelRatio: 2 });
    const stop = watchDevicePixelRatio(() => {});
    expect(() => stop()).not.toThrow();
  });
});
