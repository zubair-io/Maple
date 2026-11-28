import { describe, expect, it } from 'bun:test';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import {
  budgetBytesForPercent,
  DecodeMemoryBudget,
  DecodeMemoryBudgetError,
  estimateDecodeCost,
  estimateDecodePeakBytes,
  estimateExtractPeakBytes,
  estimateFileScaledPeakBytes,
  REQUEST_PROCESS_BUDGET_SHARE,
  WORKER_TIER_BUDGET_SHARE,
  type ReleaseReservation,
} from './decode-memory-budget.ts';
import type { PreviewDecodePath, PreviewProbe } from './raw_ffi-protocol.ts';

const MIB = 1024 ** 2;
const GIB = 1024 ** 3;

async function settled(): Promise<void> {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

/** Acquire and record the order grants arrive in. */
function track(budget: DecodeMemoryBudget, bytes: number, label: string, order: string[]) {
  const held: { release: ReleaseReservation | null; error: unknown } = {
    release: null,
    error: null,
  };
  budget
    .acquire(bytes)
    .then((release) => {
      order.push(label);
      held.release = release;
    })
    .catch((error: unknown) => {
      held.error = error;
    });
  return held;
}

describe('budget math', () => {
  it('derives the budget from a percent of the container limit; 0 means no cap', () => {
    expect(budgetBytesForPercent(50, 44 * GIB)).toBe(22 * GIB);
    expect(budgetBytesForPercent(0, 44 * GIB)).toBeNull();
  });

  describe('extraction', () => {
    /** Whole-process peak RSS in MB (median of 3, release build, 2026-11-28) against the size and
     * decode path `maple_embedded_preview_probe` reports for the same file. */
    const measured: Array<{
      file: string;
      maxPx: number;
      pixels: number;
      path: PreviewDecodePath;
      peakMb: number;
    }> = [
      { file: 'CR2 50 MP', maxPx: 512, pixels: 50_320_896, path: 'cameraJpeg', peakMb: 297 },
      { file: 'CR2 50 MP', maxPx: 1280, pixels: 50_320_896, path: 'cameraJpeg', peakMb: 390 },
      { file: 'CR2 30 MP', maxPx: 1280, pixels: 30_105_600, path: 'cameraJpeg', peakMb: 297 },
      { file: 'NEF 45 MP', maxPx: 1280, pixels: 45_441_024, path: 'cameraJpeg', peakMb: 371 },
      { file: 'ARW 1.7 MP', maxPx: 1280, pixels: 1_745_280, path: 'cameraJpeg', peakMb: 135 },
      { file: 'DNG 24 MP', maxPx: 512, pixels: 23_617_536, path: 'int8', peakMb: 326 },
      { file: 'DNG 24 MP', maxPx: 1280, pixels: 23_617_536, path: 'int8', peakMb: 402 },
      { file: 'DNG 0.6 MP', maxPx: 1280, pixels: 614_400, path: 'int8', peakMb: 98 },
      { file: 'DNG 12 MP', maxPx: 1280, pixels: 12_000_000, path: 'int8', peakMb: 304 },
      { file: 'DNG 50 MP', maxPx: 512, pixels: 50_000_000, path: 'int8', peakMb: 729 },
      { file: 'DNG 102 MP', maxPx: 512, pixels: 101_756_928, path: 'int8', peakMb: 1370 },
      { file: 'DNG 102 MP', maxPx: 1280, pixels: 101_756_928, path: 'int8', peakMb: 1319 },
      { file: 'DNG 12 MP 16-bit', maxPx: 512, pixels: 12_000_000, path: 'int16', peakMb: 249 },
      { file: 'DNG 12 MP 16-bit', maxPx: 1280, pixels: 12_000_000, path: 'int16', peakMb: 309 },
      { file: 'DNG 50 MP 16-bit', maxPx: 512, pixels: 50_000_000, path: 'int16', peakMb: 732 },
      { file: 'DNG 50 MP 16-bit', maxPx: 1280, pixels: 50_000_000, path: 'int16', peakMb: 832 },
      { file: 'DNG 12 MP float', maxPx: 512, pixels: 12_000_000, path: 'float', peakMb: 390 },
      { file: 'DNG 12 MP float', maxPx: 1280, pixels: 12_000_000, path: 'float', peakMb: 463 },
      { file: 'DNG 25 MP float', maxPx: 512, pixels: 25_000_000, path: 'float', peakMb: 721 },
      { file: 'DNG 25 MP float', maxPx: 1280, pixels: 25_000_000, path: 'float', peakMb: 823 },
      { file: 'DNG 12 MP JPEG', maxPx: 512, pixels: 12_000_000, path: 'jpeg', peakMb: 195 },
      { file: 'DNG 12 MP JPEG', maxPx: 1280, pixels: 12_000_000, path: 'jpeg', peakMb: 280 },
      { file: 'DNG 50 MP JPEG', maxPx: 512, pixels: 50_000_000, path: 'jpeg', peakMb: 634 },
      { file: 'DNG 50 MP JPEG', maxPx: 1280, pixels: 50_000_000, path: 'jpeg', peakMb: 609 },
    ];

    it.each(measured)('bounds the measured peak with the 30% margin: $file at $maxPx px', (m) => {
      const reserved = estimateExtractPeakBytes({
        maxPx: m.maxPx,
        preview: { pixels: m.pixels, path: m.path },
        sourceBytes: 0,
      });
      expect(reserved).toBeGreaterThanOrEqual(m.peakMb * 1e6 * 1.3);
    });

    it('follows the preview, not the file: a 100 MP RAW with a small preview is cheap', () => {
      const small: PreviewProbe = { pixels: 614_400, path: 'int8' };
      const file = 129_500_000;
      const reserved = estimateExtractPeakBytes({ maxPx: 512, preview: small, sourceBytes: file });
      expect(reserved).toBeLessThan(300e6);
      expect(estimateFileScaledPeakBytes(file)).toBeGreaterThan(1.5e9);
    });

    it('reserves a full-size 100 MP DNG preview above the 1.32 GB it measured, plus the file', () => {
      const preview: PreviewProbe = { pixels: 101_756_928, path: 'int8' };
      const reserved = estimateExtractPeakBytes({
        maxPx: 1280,
        preview,
        sourceBytes: 305_279_638,
      });
      expect(reserved).toBeGreaterThan(1.32e9 * 1.3 + 305e6);
      expect(reserved).toBeLessThan(2.5e9);
    });

    it('costs each decode path at its own rate', () => {
      const reserve = (decodePath: PreviewDecodePath) =>
        estimateExtractPeakBytes({
          maxPx: 1280,
          preview: { pixels: 20_000_000, path: decodePath },
          sourceBytes: 0,
        });
      expect(reserve('cameraJpeg')).toBeLessThan(reserve('int8'));
      expect(reserve('int8')).toBeLessThan(reserve('int16'));
      expect(reserve('int16')).toBeLessThan(reserve('float'));
      expect(reserve('jpeg')).toBe(reserve('int8'));
    });

    it('costs a larger output more, and a bigger preview more', () => {
      const preview: PreviewProbe = { pixels: 20_000_000, path: 'cameraJpeg' };
      const reserve = (maxPx: number, p = preview) =>
        estimateExtractPeakBytes({ maxPx, preview: p, sourceBytes: 0 });
      expect(reserve(1280)).toBeGreaterThan(reserve(512));
      expect(reserve(512, { ...preview, pixels: 40_000_000 })).toBeGreaterThan(reserve(512));
    });

    it('adds the whole file on top of the decode', () => {
      const preview: PreviewProbe = { pixels: 20_000_000, path: 'cameraJpeg' };
      const bare = estimateExtractPeakBytes({ maxPx: 512, preview, sourceBytes: 0 });
      expect(estimateExtractPeakBytes({ maxPx: 512, preview, sourceBytes: 77_000_000 })).toBe(
        bare + 77_000_000,
      );
    });

    const someJpeg: PreviewProbe = { pixels: 1_000_000, path: 'cameraJpeg' };
    it.each([
      ['no probe result', 512, null],
      ['a missing size', undefined, someJpeg],
      ['a NaN size', Number.NaN, someJpeg],
      ['a zero size', 0, someJpeg],
      ['an infinite size', Infinity, someJpeg],
      ['a probe of zero pixels', 512, { pixels: 0, path: 'int8' }],
      ['a NaN pixel count', 512, { pixels: Number.NaN, path: 'int8' }],
      ['a path this build does not know', 512, { pixels: 1_000_000, path: 'wavelet' }],
    ])('falls back to the file-size multiple for %s', (_name, maxPx, preview) => {
      const reserve = (sourceBytes: number) =>
        estimateExtractPeakBytes({
          maxPx: maxPx as number,
          preview: preview as PreviewProbe | null,
          sourceBytes,
        });
      expect(reserve(129_500_000)).toBe(129_500_000 * 12);
      expect(reserve(1 * MIB)).toBe(512 * MIB);
    });

    it('reads the file size from disk, and an unreadable file counts as empty', async () => {
      const dir = mkdtempSync(path.join(tmpdir(), 'maple-budget-'));
      try {
        const file = path.join(dir, 'a.dng');
        writeFileSync(file, Buffer.alloc(16 * MIB));
        const preview: PreviewProbe = { pixels: 2_000_000, path: 'cameraJpeg' };
        const cost = (sourcePath: string) =>
          estimateDecodeCost({ weight: 'extract', sourcePath, maxPx: 512, preview });
        const unreadable = await cost(path.join(dir, 'gone.dng'));
        expect(await cost(file)).toBe(unreadable + 16 * MIB);
        expect(unreadable).toBe(estimateExtractPeakBytes({ maxPx: 512, preview, sourceBytes: 0 }));
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    });
  });

  it('keeps the white-balance baseline on the file-size multiple it was measured at', () => {
    expect(estimateDecodePeakBytes('baseline', 1 * MIB)).toBe(512 * MIB);
    expect(estimateDecodePeakBytes('baseline', 129_500_000)).toBe(129_500_000 * 12);
    expect(estimateDecodePeakBytes('baseline', 129_500_000)).toBeGreaterThan(873e6);
  });

  it('estimates a develop above the measured 7.2 GB peak of a 63 MB CR2', () => {
    expect(estimateDecodePeakBytes('develop', 63_000_000)).toBeGreaterThan(7.2 * 1e9);
    expect(estimateDecodePeakBytes('develop', 0)).toBe(1 * GIB);
  });

  it('sizes a real file from disk, and an unreadable one at the floor', async () => {
    const dir = mkdtempSync(path.join(tmpdir(), 'maple-budget-'));
    try {
      const file = path.join(dir, 'a.cr2');
      writeFileSync(file, Buffer.alloc(16 * MIB));
      expect(await estimateDecodeCost({ weight: 'develop', sourcePath: file })).toBe(
        16 * MIB * 128,
      );
      expect(
        await estimateDecodeCost({
          weight: 'develop',
          sourcePath: path.join(dir, 'gone.cr2'),
        }),
      ).toBe(1 * GIB);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe('DecodeMemoryBudget', () => {
  it('admits everything while uncapped', async () => {
    const budget = new DecodeMemoryBudget();
    const order: string[] = [];
    track(budget, 100 * GIB, 'a', order);
    track(budget, 100 * GIB, 'b', order);
    await settled();
    expect(order).toEqual(['a', 'b']);
    expect(budget.snapshot()).toEqual({
      limitBytes: null,
      reservedBytes: 200 * GIB,
      running: 2,
      waiting: 0,
    });
  });

  it('holds work that does not fit and releases waiters in arrival order', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(10 * GIB);
    const order: string[] = [];
    const a = track(budget, 7 * GIB, 'a', order);
    const b = track(budget, 7 * GIB, 'b', order);
    const c = track(budget, 1 * GIB, 'c', order);
    await settled();
    expect(order).toEqual(['a']);
    expect(budget.snapshot().waiting).toBe(2);

    a.release!();
    await settled();
    expect(order).toEqual(['a', 'b', 'c']);
    b.release!();
    c.release!();
    expect(budget.snapshot()).toEqual({
      limitBytes: 10 * GIB,
      reservedBytes: 0,
      running: 0,
      waiting: 0,
    });
  });

  it('does not let small requests overtake a large one at the head (no starvation)', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(10 * GIB);
    const order: string[] = [];
    const small = track(budget, 4 * GIB, 'small-1', order);
    track(budget, 8 * GIB, 'large', order);
    track(budget, 1 * GIB, 'small-2', order);
    await settled();
    expect(order).toEqual(['small-1']);
    small.release!();
    await settled();
    expect(order).toEqual(['small-1', 'large', 'small-2']);
  });

  it('rejects a request larger than the whole budget without blocking the queue', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(4 * GIB);
    const order: string[] = [];
    const huge = track(budget, 12 * GIB, 'huge', order);
    track(budget, 1 * GIB, 'next', order);
    await settled();
    expect(huge.error).toBeInstanceOf(DecodeMemoryBudgetError);
    expect((huge.error as Error).message).toContain('Decode memory budget');
    expect(order).toEqual(['next']);
  });

  it('rejects a waiting request that a lowered budget can no longer hold', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(10 * GIB);
    const order: string[] = [];
    const first = track(budget, 6 * GIB, 'first', order);
    const second = track(budget, 6 * GIB, 'second', order);
    await settled();
    budget.configure(5 * GIB);
    await settled();
    expect(second.error).toBeInstanceOf(DecodeMemoryBudgetError);
    first.release!();
    expect(budget.snapshot().reservedBytes).toBe(0);
  });

  it('admits waiters at once when the cap is removed (the escape hatch)', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(2 * GIB);
    const order: string[] = [];
    track(budget, 2 * GIB, 'a', order);
    track(budget, 2 * GIB, 'b', order);
    await settled();
    expect(order).toEqual(['a']);
    budget.configure(null);
    await settled();
    expect(order).toEqual(['a', 'b']);
  });

  it('releases a reservation once even when release is called twice', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(10 * GIB);
    const order: string[] = [];
    const a = track(budget, 3 * GIB, 'a', order);
    track(budget, 3 * GIB, 'b', order);
    await settled();
    a.release!();
    a.release!();
    expect(budget.snapshot()).toMatchObject({
      reservedBytes: 3 * GIB,
      running: 1,
    });
  });

  it('rejects every waiter on shutdown', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(1 * GIB);
    const order: string[] = [];
    track(budget, 1 * GIB, 'a', order);
    const waiting = track(budget, 1 * GIB, 'b', order);
    await settled();
    budget.rejectWaiters(new Error('shutting down'));
    await settled();
    expect((waiting.error as Error).message).toBe('shutting down');
    expect(budget.snapshot().waiting).toBe(0);
  });
});

describe('DecodeMemoryBudget — the request process (#6101)', () => {
  it('holds concurrent develops to its share, however many workers are saved', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(11 * GIB, { oversizeRunsAlone: true });
    const order: string[] = [];
    const develops = Array.from({ length: 16 }, (_, i) => track(budget, 5 * GIB, `d${i}`, order));
    await settled();
    expect(order).toEqual(['d0', 'd1']);
    expect(budget.snapshot()).toMatchObject({ reservedBytes: 10 * GIB, running: 2, waiting: 14 });

    develops[0]!.release!();
    await settled();
    expect(order).toEqual(['d0', 'd1', 'd2']);
    expect(budget.snapshot().reservedBytes).toBeLessThanOrEqual(11 * GIB);
  });

  it('runs a decode larger than its share by itself, and nothing beside it', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(5 * GIB, { oversizeRunsAlone: true });
    const order: string[] = [];
    const small = track(budget, 1 * GIB, 'small', order);
    const big = track(budget, 16 * GIB, 'big', order);
    const behind = track(budget, 1 * GIB, 'behind', order);
    await settled();
    expect(order).toEqual(['small']);

    small.release!();
    await settled();
    expect(order).toEqual(['small', 'big']);
    expect(budget.snapshot()).toMatchObject({ reservedBytes: 16 * GIB, running: 1, waiting: 1 });

    big.release!();
    await settled();
    expect(order).toEqual(['small', 'big', 'behind']);
    behind.release!();
    expect(budget.snapshot()).toMatchObject({ reservedBytes: 0, running: 0, waiting: 0 });
  });

  it('still rejects an oversize decode when the process was not told to run it alone', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(5 * GIB, { oversizeRunsAlone: true });
    budget.configure(5 * GIB);
    const big = track(budget, 16 * GIB, 'big', []);
    await settled();
    expect(big.error).toBeInstanceOf(DecodeMemoryBudgetError);
  });

  it('splits the configured percentage between the two processes without losing any bytes', () => {
    const container = 44 * GIB;
    const request = budgetBytesForPercent(50, container, REQUEST_PROCESS_BUDGET_SHARE)!;
    const worker = budgetBytesForPercent(50, container, WORKER_TIER_BUDGET_SHARE)!;
    expect(request).toBe(5.5 * GIB);
    expect(worker).toBe(16.5 * GIB);
    expect(request + worker).toBe(budgetBytesForPercent(50, container)!);
    expect(budgetBytesForPercent(0, container, REQUEST_PROCESS_BUDGET_SHARE)).toBeNull();
  });
});

describe('DecodeMemoryBudget — whole-budget reservation (panorama)', () => {
  it('waits for running decodes, then excludes new ones until it releases', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(20 * GIB);
    const order: string[] = [];
    const decode = track(budget, 7 * GIB, 'decode-1', order);
    let releasePano: ReleaseReservation | null = null;
    void budget.acquireAll().then((release) => {
      order.push('pano');
      releasePano = release;
    });
    track(budget, 1 * GIB, 'decode-2', order);
    await settled();
    expect(order).toEqual(['decode-1']);

    decode.release!();
    await settled();
    expect(order).toEqual(['decode-1', 'pano']);
    expect(budget.snapshot()).toMatchObject({
      reservedBytes: 20 * GIB,
      waiting: 1,
    });

    releasePano!();
    await settled();
    expect(order).toEqual(['decode-1', 'pano', 'decode-2']);
  });

  it('is never rejected as oversize, even after the budget shrinks', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(20 * GIB);
    const order: string[] = [];
    const decode = track(budget, 7 * GIB, 'decode', order);
    await settled();
    let admitted = false;
    void budget.acquireAll().then(() => {
      admitted = true;
    });
    budget.configure(8 * GIB);
    decode.release!();
    await settled();
    expect(admitted).toBe(true);
    expect(budget.snapshot().reservedBytes).toBe(8 * GIB);
  });

  it('keeps decodes out while it runs even when the budget is raised', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(20 * GIB);
    const releasePano = await budget.acquireAll();
    const order: string[] = [];
    track(budget, 1 * GIB, 'decode', order);
    budget.configure(30 * GIB);
    await settled();
    expect(order).toEqual([]);
    releasePano();
    await settled();
    expect(order).toEqual(['decode']);
  });

  it('keeps decodes out while it runs when the budget shrinks below its reservation', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(20 * GIB);
    const releasePano = await budget.acquireAll();
    const order: string[] = [];
    track(budget, 1 * GIB, 'decode', order);
    budget.configure(10 * GIB);
    await settled();
    expect(order).toEqual([]);
    releasePano();
    await settled();
    expect(order).toEqual(['decode']);
    expect(budget.snapshot()).toMatchObject({ reservedBytes: 1 * GIB, running: 1 });
  });

  it('lets the no-cap escape hatch release decodes waiting behind a running stitch', async () => {
    const budget = new DecodeMemoryBudget();
    budget.configure(20 * GIB);
    const releasePano = await budget.acquireAll();
    const order: string[] = [];
    track(budget, 1 * GIB, 'decode', order);
    budget.configure(null);
    await settled();
    expect(order).toEqual(['decode']);
    releasePano();
  });

  it('runs at once and reserves nothing while uncapped', async () => {
    const budget = new DecodeMemoryBudget();
    const release = await budget.acquireAll();
    expect(budget.snapshot().reservedBytes).toBe(0);
    release();
  });
});
