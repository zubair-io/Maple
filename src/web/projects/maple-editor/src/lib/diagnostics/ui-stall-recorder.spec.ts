// UI stall log bookkeeping (#6467).

import { describe, it, expect } from 'vitest';
import {
  FrameIntervalRing,
  MAX_STALL_RECORDS,
  UiStallRecorder,
  VisibilitySpans,
  stallTag,
  type LongFrame,
} from './ui-stall-recorder';

const frame = (startTime: number, duration: number, invoker = 'click'): LongFrame => ({
  startTime,
  duration,
  blockingDuration: duration - 50,
  scripts: [{ duration: duration - 10, invoker }],
});

const visible = (): VisibilitySpans => new VisibilitySpans(false, 0);

describe('UiStallRecorder', () => {
  it('ignores frames under 250 ms', () => {
    const recorder = new UiStallRecorder(visible());
    expect(recorder.add(frame(0, 249))).toBeNull();
    expect(recorder.records()).toHaveLength(0);
  });

  it('records a stall with what was running', () => {
    const recorder = new UiStallRecorder(visible());
    const record = recorder.add(frame(1_000, 400, 'IMG.onload'));
    expect(record).toMatchObject({ tag: 'IMG.onload', duration: 400, count: 1 });
  });

  it('coalesces repeats of one tag within 5 s and keeps the worst', () => {
    const recorder = new UiStallRecorder(visible());
    recorder.add(frame(0, 300));
    expect(recorder.add(frame(4_000, 600))).toBeNull();
    expect(recorder.records()).toEqual([
      expect.objectContaining({ tag: 'click', count: 2, duration: 600, lastSeen: 4_600 }),
    ]);
    expect(recorder.add(frame(20_000, 300))).not.toBeNull();
    expect(recorder.records()).toHaveLength(2);
  });

  it('does not coalesce different tags', () => {
    const recorder = new UiStallRecorder(visible());
    recorder.add(frame(0, 300, 'a'));
    expect(recorder.add(frame(10, 300, 'b'))).not.toBeNull();
  });

  it('ignores frames that overlap a hidden tab', () => {
    const spans = visible();
    spans.change(true, 1_000);
    spans.change(false, 90_000);
    const recorder = new UiStallRecorder(spans);
    expect(recorder.add(frame(500, 89_000))).toBeNull();
    expect(recorder.add(frame(100_000, 300))).not.toBeNull();
  });

  it('ignores frames while still hidden', () => {
    const spans = new VisibilitySpans(true, 0);
    expect(new UiStallRecorder(spans).add(frame(10, 5_000))).toBeNull();
  });

  it('keeps the last 200 records', () => {
    const recorder = new UiStallRecorder(visible());
    for (let i = 0; i < MAX_STALL_RECORDS + 5; i++) recorder.add(frame(i * 10_000, 300));
    expect(recorder.records()).toHaveLength(MAX_STALL_RECORDS);
    expect(recorder.records()[0]!.startTime).toBe(50_000);
  });
});

describe('stallTag', () => {
  it('falls back from invoker to function name, URL, then render', () => {
    const base = { startTime: 0, duration: 300, blockingDuration: 0 };
    expect(stallTag({ ...base, scripts: [{ duration: 5, sourceFunctionName: 'layout' }] })).toBe(
      'layout',
    );
    expect(stallTag({ ...base, scripts: [{ duration: 5, sourceURL: 'main.js' }] })).toBe('main.js');
    expect(stallTag({ ...base, scripts: [] })).toBe('render');
  });

  it('names the longest script', () => {
    expect(
      stallTag({
        startTime: 0,
        duration: 300,
        blockingDuration: 0,
        scripts: [
          { duration: 5, invoker: 'short' },
          { duration: 200, invoker: 'long' },
        ],
      }),
    ).toBe('long');
  });
});

describe('FrameIntervalRing', () => {
  it('returns the newest intervals, oldest first', () => {
    const ring = new FrameIntervalRing(3);
    [1, 2, 3, 4].forEach((value) => ring.push(value));
    expect(ring.values()).toEqual([2, 3, 4]);
  });
});
