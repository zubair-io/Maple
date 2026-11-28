/**
 * The FFI pool under a capped decode memory budget (#5467): RAW-lane work
 * reserves its estimated peak before it reaches a child, and every way a
 * request settles gives the reservation back.
 */

import { afterEach, describe, expect, it } from 'bun:test';
import { closeSync, mkdtempSync, openSync, rmSync, truncateSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { _createFfiPoolForTests, type FfiWorkerPool, type PoolWorker } from './ffi-pool.ts';
import {
  DecodeMemoryBudget,
  DecodeMemoryBudgetError,
  estimateExtractPeakBytes,
  estimateFileScaledPeakBytes,
} from './decode-memory-budget.ts';
import type { PreviewProbe } from './raw_ffi-protocol.ts';

const MIB = 1024 ** 2;
const GIB = 1024 ** 3;

const probeAnswer: { value: PreviewProbe | null; hang: boolean } = { value: null, hang: false };

class FakeWorker implements PoolWorker {
  terminated = false;
  posted: Array<{ type: string; id: number }> = [];
  probes: Array<{ type: string; id: number; rawPath: string }> = [];
  private msgCb: ((e: { data: unknown }) => void) | null = null;
  private errCb: ((e: { message?: string }) => void) | null = null;

  postMessage(msg: unknown): void {
    const request = msg as { type: string; id: number; rawPath: string };
    if (request.type !== 'previewProbe') {
      this.posted.push(request);
      return;
    }
    this.probes.push(request);
    if (probeAnswer.hang) return;
    const probe = probeAnswer.value;
    queueMicrotask(() =>
      this.msgCb?.({
        data: { type: 'previewProbe', id: request.id, ok: true, ...(probe ? { probe } : {}) },
      }),
    );
  }

  terminate(): void {
    this.terminated = true;
  }

  addEventListener(type: 'message' | 'error', cb: (e: never) => void): void {
    if (type === 'message') this.msgCb = cb as (e: { data: unknown }) => void;
    else this.errCb = cb as (e: { message?: string }) => void;
  }

  reply(): void {
    const last = this.posted.at(-1)!;
    this.msgCb?.({ data: { type: last.type, id: last.id, ok: true } });
  }

  crash(): void {
    this.errCb?.({ message: 'ffi-decode child died — signal=SIGKILL' });
  }
}

const dirs: string[] = [];

/** A sparse file of `bytes`: the estimator reads only its size. */
function rawOfSize(bytes: number): string {
  const dir = mkdtempSync(path.join(tmpdir(), 'maple-admission-'));
  dirs.push(dir);
  const file = path.join(dir, 'frame.cr2');
  closeSync(openSync(file, 'w'));
  truncateSync(file, bytes);
  return file;
}

afterEach(() => {
  probeAnswer.value = null;
  probeAnswer.hang = false;
  for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

function harness(limitBytes: number) {
  const workers: FakeWorker[] = [];
  const budget = new DecodeMemoryBudget();
  budget.configure(limitBytes);
  const pool = _createFfiPoolForTests({
    workerFactory: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w;
    },
    budget,
  });
  pool.setPoolSize(4);
  return { pool, budget, workers };
}

/** Poll `check` until it holds. The deadline is a hang guard far above any
 * real wait, so a loaded runner cannot fail it; it still ends the loop, so a
 * test that times out leaves no timer chain keeping the process alive. */
async function until(check: () => boolean): Promise<void> {
  const deadline = Date.now() + 10_000;
  while (!check() && Date.now() < deadline) await Bun.sleep(1);
  expect(check()).toBe(true);
}

const posted = (workers: FakeWorker[]) => workers.reduce((n, w) => n + w.posted.length, 0);

const decodeChildren = (workers: FakeWorker[]) => workers.filter((w) => w.probes.length === 0);

/** Submit two develops in a known order. Each request is admitted only once its
 * cost estimate (an async `stat`) lands, so two requests submitted back to back
 * reach the budget in whichever order their stats finish (#5701). The second is
 * submitted only after the first holds the budget and runs on a child. */
async function developInOrder(
  pool: FfiWorkerPool,
  budget: DecodeMemoryBudget,
  workers: FakeWorker[],
  raw: string,
): Promise<[Promise<boolean>, Promise<boolean>]> {
  const first = pool.renderDevelopJpegToFile(raw, null, '/a.jpg', 1280);
  await until(() => posted(workers) === 1);
  const second = pool.renderDevelopJpegToFile(raw, null, '/b.jpg', 1280);
  await until(() => budget.snapshot().waiting === 1);
  return [first, second];
}

describe('FfiWorkerPool — decode memory admission', () => {
  it('holds a develop that does not fit until the running one answers', async () => {
    const raw = rawOfSize(64 * MIB);
    const { pool, budget, workers } = harness(10 * GIB);
    const [first, second] = await developInOrder(pool, budget, workers, raw);
    await Bun.sleep(5);
    expect(posted(workers)).toBe(1);
    expect(budget.snapshot()).toMatchObject({
      reservedBytes: 8 * GIB,
      running: 1,
      waiting: 1,
    });

    workers[0]!.reply();
    expect(await first).toBe(true);
    await until(() => posted(workers) === 2);
    workers.at(-1)!.reply();
    expect(await second).toBe(true);
    expect(budget.snapshot()).toMatchObject({
      reservedBytes: 0,
      running: 0,
      waiting: 0,
    });
  });

  it('retires the child after a develop, so its freed heap is not carried into the next decode', async () => {
    const raw = rawOfSize(64 * MIB);
    const { pool, workers } = harness(20 * GIB);
    const develop = pool.renderDevelopJpegToFile(raw, null, '/a.jpg', 1280);
    await until(() => posted(workers) === 1);
    workers[0]!.reply();
    await develop;
    expect(workers[0]!.terminated).toBe(true);
    expect(pool.stats().spawned).toBe(0);
  });

  it('keeps the child after an extraction', async () => {
    const raw = rawOfSize(32 * MIB);
    const { pool, workers } = harness(20 * GIB);
    const thumb = pool.renderThumbnailAvifToFile(raw, '/t.avif', 512);
    await until(() => posted(workers) === 1);
    const child = decodeChildren(workers)[0]!;
    child.reply();
    await thumb;
    expect(child.terminated).toBe(false);
  });

  it('gives the reservation back when the child is killed mid-decode', async () => {
    const raw = rawOfSize(64 * MIB);
    const { pool, budget, workers } = harness(10 * GIB);
    const [killed, next] = await developInOrder(pool, budget, workers, raw);
    workers[0]!.crash();
    // A plain `await`, not `await expect(killed).rejects`: Bun never times out
    // the latter on a promise that does not settle, and that hang held a CI job
    // for six hours (#5701).
    const error = await killed.then(
      () => null,
      (e: Error) => e.message,
    );
    expect(error).toContain('SIGKILL');
    await until(() => posted(workers) === 2);
    workers.at(-1)!.reply();
    await next;
    expect(budget.snapshot().reservedBytes).toBe(0);
  });

  it('rejects a decode larger than the whole budget without spawning a child', async () => {
    const raw = rawOfSize(64 * MIB);
    const { pool, budget, workers } = harness(2 * GIB);
    await expect(pool.renderDevelopJpegToFile(raw, null, '/a.jpg', 1280)).rejects.toBeInstanceOf(
      DecodeMemoryBudgetError,
    );
    expect(workers).toHaveLength(0);
    expect(budget.snapshot().reservedBytes).toBe(0);
  });

  it('lets extractions run side by side while a develop waits its turn', async () => {
    const raw = rawOfSize(64 * MIB);
    const { pool, workers } = harness(10 * GIB);
    const develop = pool.renderDevelopJpegToFile(raw, null, '/a.jpg', 1280);
    await until(() => posted(workers) === 1);
    const thumbs = [1, 2].map((n) => pool.renderThumbnailAvifToFile(raw, `/t${n}.avif`, 512));
    await until(() => posted(workers) === 3);
    for (const w of decodeChildren(workers).slice(1)) w.reply();
    await Promise.all(thumbs);
    workers[0]!.reply();
    await develop;
  });

  it('respawns after a transient spawn failure once a child has run', async () => {
    const raw = rawOfSize(64 * MIB);
    const workers: FakeWorker[] = [];
    const failNext = { value: false };
    const budget = new DecodeMemoryBudget();
    budget.configure(20 * GIB);
    const pool = _createFfiPoolForTests({
      workerFactory: () => {
        if (failNext.value) {
          failNext.value = false;
          throw new Error('EAGAIN');
        }
        const w = new FakeWorker();
        workers.push(w);
        return w;
      },
      budget,
    });
    const first = pool.renderDevelopJpegToFile(raw, null, '/a.jpg', 1280);
    await until(() => posted(workers) === 1);
    workers[0]!.reply();
    await first;
    failNext.value = true;
    await expect(pool.renderDevelopJpegToFile(raw, null, '/b.jpg', 1280)).rejects.toThrow(
      'failed to spawn worker',
    );
    const third = pool.renderDevelopJpegToFile(raw, null, '/c.jpg', 1280);
    await until(() => posted(workers) === 2);
    workers.at(-1)!.reply();
    expect(await third).toBe(true);
    expect(budget.snapshot().reservedBytes).toBe(0);
  });

  it('rejects decodes still waiting for memory when the pool shuts down', async () => {
    const raw = rawOfSize(64 * MIB);
    const { pool, budget, workers } = harness(10 * GIB);
    const outcomes = [1, 2].map((n) =>
      pool.renderDevelopJpegToFile(raw, null, `/${n}.jpg`, 1280).catch((e: Error) => e.message),
    );
    await until(() => posted(workers) === 1 && budget.snapshot().waiting === 1);
    pool.shutdown();
    expect(await Promise.all(outcomes)).toEqual([
      'ffi-pool: shutting down',
      'ffi-pool: shutting down',
    ]);
    expect(budget.snapshot()).toMatchObject({ reservedBytes: 0, waiting: 0 });
  });
});

describe('FfiWorkerPool — extraction reservation', () => {
  const hundredMegapixelFile = 129_500_000;
  const headlinePreview: PreviewProbe = { pixels: 614_400, path: 'int8' };

  async function reservedWhileRunning(
    maxPx: number,
    probe: PreviewProbe | null,
    fileBytes: number,
  ): Promise<number> {
    probeAnswer.value = probe;
    const { pool, budget, workers } = harness(64 * GIB);
    const extraction = pool.renderThumbnailAvifToFile(rawOfSize(fileBytes), '/t.avif', maxPx);
    await until(() => posted(workers) === 1);
    const { reservedBytes } = budget.snapshot();
    decodeChildren(workers)[0]!.reply();
    await extraction;
    return reservedBytes;
  }

  it('reserves from the preview the headers report and the size the caller asked for', async () => {
    const fullSizeDngPreview: PreviewProbe = { pixels: 101_756_928, path: 'int8' };
    const file = 305_279_638;
    const at1280 = await reservedWhileRunning(1280, fullSizeDngPreview, file);
    const at512 = await reservedWhileRunning(512, fullSizeDngPreview, file);
    expect(at1280).toBe(
      estimateExtractPeakBytes({ maxPx: 1280, preview: fullSizeDngPreview, sourceBytes: file }),
    );
    expect(at512).toBe(
      estimateExtractPeakBytes({ maxPx: 512, preview: fullSizeDngPreview, sourceBytes: file }),
    );
    expect(at1280).toBeGreaterThan(at512);
    expect(at1280).toBeGreaterThan(1.32e9 * 1.3);
  });

  it('keeps a small preview in a large file cheap', async () => {
    const reserved = await reservedWhileRunning(512, headlinePreview, hundredMegapixelFile);
    expect(reserved).toBe(
      estimateExtractPeakBytes({
        maxPx: 512,
        preview: headlinePreview,
        sourceBytes: hundredMegapixelFile,
      }),
    );
    expect(reserved).toBeLessThan(estimateFileScaledPeakBytes(hundredMegapixelFile) / 4);
  });

  it('reserves by file size when the headers cannot say', async () => {
    const reserved = await reservedWhileRunning(512, null, hundredMegapixelFile);
    expect(reserved).toBe(estimateFileScaledPeakBytes(hundredMegapixelFile));
  });

  it('reserves by file size and runs when the probing child never answers', async () => {
    probeAnswer.hang = true;
    const workers: FakeWorker[] = [];
    const budget = new DecodeMemoryBudget();
    budget.configure(64 * GIB);
    const pool = _createFfiPoolForTests({
      workerFactory: () => {
        const w = new FakeWorker();
        workers.push(w);
        return w;
      },
      budget,
      probeTimeoutMs: 20,
    });
    const extraction = pool.renderThumbnailAvifToFile(
      rawOfSize(hundredMegapixelFile),
      '/t.avif',
      512,
    );
    await until(() => posted(workers) === 1);
    expect(budget.snapshot().reservedBytes).toBe(estimateFileScaledPeakBytes(hundredMegapixelFile));
    decodeChildren(workers)[0]!.reply();
    await extraction;
  });

  it('retires the child a timed-out probe was stuck in, so a bitmap job behind it still completes', async () => {
    probeAnswer.hang = true;
    const workers: FakeWorker[] = [];
    const budget = new DecodeMemoryBudget();
    budget.configure(64 * GIB);
    const pool = _createFfiPoolForTests({
      workerFactory: () => {
        const w = new FakeWorker();
        workers.push(w);
        return w;
      },
      budget,
      probeTimeoutMs: 20,
    });
    const extraction = pool.renderThumbnailAvifToFile(
      rawOfSize(hundredMegapixelFile),
      '/t.avif',
      512,
    );
    await until(() => posted(workers) === 1);
    const stuck = workers.find((w) => w.probes.length > 0)!;
    expect(stuck.terminated).toBe(true);
    decodeChildren(workers)[0]!.reply();
    await extraction;

    probeAnswer.hang = false;
    const bitmap = pool.renderBitmapThumbToFile('/a.jpg', '/a.avif', 512, 55, 'jpg');
    await until(() => workers.some((w) => w !== stuck && w.posted.at(-1)?.type === 'renderBitmap'));
    const fresh = workers.find((w) => w !== stuck && w.posted.at(-1)?.type === 'renderBitmap')!;
    fresh.reply();
    expect(await bitmap).toEqual({ ok: true, error: undefined });
  });

  it('drops a timed-out probe still queued behind a running bitmap job without killing that job', async () => {
    probeAnswer.hang = true;
    const workers: FakeWorker[] = [];
    const budget = new DecodeMemoryBudget();
    budget.configure(64 * GIB);
    const pool = _createFfiPoolForTests({
      workerFactory: () => {
        const w = new FakeWorker();
        workers.push(w);
        return w;
      },
      budget,
      probeTimeoutMs: 20,
    });
    const bitmap = pool.renderBitmapThumbToFile('/a.jpg', '/a.avif', 512, 55, 'jpg');
    await until(() => workers[0]?.posted.at(-1)?.type === 'renderBitmap');
    const extraction = pool.renderThumbnailAvifToFile(
      rawOfSize(hundredMegapixelFile),
      '/t.avif',
      512,
    );
    await until(() => posted(workers) === 2);
    expect(workers[0]!.terminated).toBe(false);
    workers[0]!.reply();
    expect(await bitmap).toEqual({ ok: true, error: undefined });
    workers[1]!.reply();
    await extraction;
  });

  it('treats a missing or non-numeric size as unknown, and the next request still runs', async () => {
    probeAnswer.value = headlinePreview;
    const file = rawOfSize(hundredMegapixelFile);
    const { pool, budget, workers } = harness(64 * GIB);
    const odd = pool.renderThumbnailAvifToFile(file, '/odd.avif', Number.NaN);
    await until(() => posted(workers) === 1);
    expect(budget.snapshot().reservedBytes).toBe(estimateFileScaledPeakBytes(hundredMegapixelFile));
    const after = pool.renderThumbnailAvifToFile(file, '/ok.avif', 512);
    await until(() => posted(workers) === 2);
    for (const child of decodeChildren(workers)) child.reply();
    await Promise.all([odd, after]);
    expect(budget.snapshot().reservedBytes).toBe(0);
  });

  it('admits as many extractions at once as the reservation lets fit in the budget', async () => {
    probeAnswer.value = headlinePreview;
    const each = estimateExtractPeakBytes({
      maxPx: 512,
      preview: headlinePreview,
      sourceBytes: hundredMegapixelFile,
    });
    const budget = new DecodeMemoryBudget();
    budget.configure(each * 4 + 1);
    const workers: FakeWorker[] = [];
    const pool = _createFfiPoolForTests({
      workerFactory: () => {
        const w = new FakeWorker();
        workers.push(w);
        return w;
      },
      budget,
    });
    pool.setPoolSize(8);
    const file = rawOfSize(hundredMegapixelFile);
    const runs = Array.from({ length: 6 }, (_, n) =>
      pool.renderThumbnailAvifToFile(file, `/t${n}.avif`, 512),
    );
    await until(() => budget.snapshot().running === 4 && budget.snapshot().waiting === 2);
    expect(posted(workers)).toBe(4);
    const answered = new Map<FakeWorker, number>();
    let settled = false;
    const everything = Promise.all(runs).then(() => (settled = true));
    while (!settled) {
      for (const child of decodeChildren(workers)) {
        if (child.posted.length === (answered.get(child) ?? 0)) continue;
        answered.set(child, child.posted.length);
        child.reply();
      }
      await Bun.sleep(1);
    }
    await everything;
    expect(posted(workers)).toBe(6);
  });
});
