import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RustGridPinch } from './rust-grid-pinch';
import type { RustGrid } from './rust-grid-wasm';

function touch(type: string, ...points: [number, number][]): Event {
  const event = new Event(type, { cancelable: true, bubbles: true });
  const touches = points.map(([clientX, clientY]) => ({ clientX, clientY }));
  return Object.assign(event, { touches });
}

describe('Rust grid pinch', () => {
  const grid = {
    pinchBegin: vi.fn(() => true),
    pinchMove: vi.fn(),
    pinchEnd: vi.fn(),
    zoomStep: vi.fn(),
    setCalm: vi.fn(),
  };
  let scroller: HTMLElement;
  let pinch: RustGridPinch;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
    vi.clearAllMocks();
    scroller = document.createElement('div');
    pinch = new RustGridPinch(
      scroller,
      document.createElement('canvas'),
      grid as unknown as RustGrid,
    );
  });

  afterEach(() => {
    pinch.stop();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('zooms around the middle of two fingers and holds the page still', () => {
    scroller.dispatchEvent(touch('touchstart', [100, 100]));
    expect(grid.pinchBegin).not.toHaveBeenCalled();
    const start = touch('touchstart', [100, 100], [200, 100]);
    scroller.dispatchEvent(start);
    expect(start.defaultPrevented).toBe(true);
    expect(grid.pinchBegin).toHaveBeenCalledWith(150, 100);
    expect(scroller.style.overflowY).toBe('hidden');
    scroller.dispatchEvent(touch('touchmove', [50, 120], [250, 120]));
    expect(grid.pinchMove).toHaveBeenCalledWith(150, 120, 2, expect.any(Number));
    scroller.dispatchEvent(touch('touchend', [50, 120]));
    scroller.dispatchEvent(touch('touchend'));
    expect(grid.pinchEnd).toHaveBeenCalledTimes(1);
    expect(scroller.style.overflowY).toBe('');
  });

  it('leaves scrolling alone and ends a trackpad pinch when its events stop', () => {
    const scroll = new WheelEvent('wheel', { deltaY: 40, cancelable: true });
    scroller.dispatchEvent(scroll);
    expect(scroll.defaultPrevented).toBe(false);
    const wheel = () => new WheelEvent('wheel', { deltaY: -10, ctrlKey: true, cancelable: true });
    scroller.dispatchEvent(wheel());
    scroller.dispatchEvent(wheel());
    expect(grid.pinchBegin).toHaveBeenCalledTimes(1);
    expect(grid.pinchMove.mock.lastCall?.[2]).toBeCloseTo(Math.exp(0.2));
    vi.advanceTimersByTime(100);
    expect(grid.pinchEnd).not.toHaveBeenCalled();
    vi.advanceTimersByTime(100);
    expect(grid.pinchEnd).toHaveBeenCalledTimes(1);
  });

  it('does nothing without photos', () => {
    grid.pinchBegin.mockReturnValueOnce(false);
    scroller.dispatchEvent(touch('touchstart', [100, 100], [200, 100]));
    scroller.dispatchEvent(touch('touchmove', [50, 100], [250, 100]));
    expect(grid.pinchMove).not.toHaveBeenCalled();
    expect(scroller.style.overflowY).toBe('');
  });
});
