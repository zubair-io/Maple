/**
 * Byte-denominated admission for native decodes and panorama stitches (#5467).
 *
 * A worker count bounds how many decodes run, not how much memory they take:
 * a 50 MP CR2 extraction peaks near 0.4 GB while developing the same file with
 * its sidecar peaks at 4–7 GB, so sixteen develops at once asked for ~100 GB
 * of a 44 GB container and the kernel killed decode children. Each RAW-lane
 * request therefore reserves its estimated peak here before it reaches a
 * child, and releases it when the child answers or dies. Work that does not
 * fit waits in FIFO order, so a large request is never starved by a stream of
 * small ones. A panorama stitch reserves the whole budget, so it never runs
 * beside a decode.
 *
 * Each process that owns a decode pool meters its own: the worker tier, where
 * the stages and the job runner run, and the request-serving process, which
 * renders on demand (#6101). The configured percentage is split between them.
 * A null limit disables the cap entirely (the operator escape hatch: percent 0
 * on Settings → Workers): decodes then bypass admission altogether.
 */

import { stat } from '../fs/mirrored.ts';
import type { PreviewDecodePath, PreviewProbe } from './raw_ffi-protocol.ts';

const MIB = 1024 * 1024;
const GIB = 1024 * MIB;

/** `baseline` is the as-shot white balance, which decodes the RAW. */
export type DecodeWeight = 'extract' | 'baseline' | 'develop';

export type DecodeCost =
  | {
      weight: 'extract';
      sourcePath: string;
      /** Anything but a positive number is unknown. */
      maxPx: number;
      preview: PreviewProbe | null;
    }
  | { weight: 'baseline' | 'develop'; sourcePath: string };

/**
 * Measured over RAW fixtures in a fresh process: develop 69–124× the file (3.5–12 GB), a sidecar
 * recipe render 2.7–3.8 GB, the as-shot white balance 6.7–6.8× the file. Compressed RAW stores
 * 1–2 bytes per photosite, so the file size tracks what the decoder allocates. An extraction whose
 * preview the headers cannot size reserves the same way, as the file may be held whole.
 */
const FILE_SCALED_BYTES_PER_SOURCE_BYTE = 12;
const FILE_SCALED_FLOOR_BYTES = 512 * MIB;
const DEVELOP_BYTES_PER_SOURCE_BYTE = 128;
const DEVELOP_FLOOR_BYTES = 1 * GIB;

/**
 * An extraction's peak follows the one image it decodes, so each constant is an envelope over
 * whole-process RSS, 1.00–1.12× the peak at 512 and 1280 px output. The file term covers the
 * paged reader holding the whole file. The lines extend past 1280 px and stop below 512.
 */
const EXTRACT_MARGIN = 1.3;
const EXTRACT_MIN_MAX_PX = 512;
// An idle child plus the encode of a small preview at 512 px, and how that grows to 1280 px.
const EXTRACT_BASE_BYTES = 100_000_000;
const EXTRACT_BASE_BYTES_PER_EXTRA_OUTPUT_PX = 80_000;
// CR2, NEF and ARW previews of 1.7–50 MP at 512 px, and the growth of the slope to 1280 px.
const CAMERA_JPEG_BYTES_PER_PIXEL = 4.1;
const CAMERA_JPEG_BYTES_PER_PIXEL_PER_EXTRA_OUTPUT_PX = 0.00182;
// Synthetic and real DNG previews of 12–102 MP: 8-bit raw and JPEG-compressed, 16-bit at 12 and
// 50 MP, float at 12 and 25 MP.
const GENERAL_READER_BYTES_PER_PIXEL: Record<Exclude<PreviewDecodePath, 'cameraJpeg'>, number> = {
  int8: 12.8,
  jpeg: 12.8,
  int16: 14,
  float: 28,
};

export function estimateFileScaledPeakBytes(sourceBytes: number): number {
  return Math.max(FILE_SCALED_FLOOR_BYTES, sourceBytes * FILE_SCALED_BYTES_PER_SOURCE_BYTE);
}

function bytesPerPixel(path: PreviewDecodePath, extraOutputPx: number): number | null {
  if (path === 'cameraJpeg') {
    return (
      CAMERA_JPEG_BYTES_PER_PIXEL + CAMERA_JPEG_BYTES_PER_PIXEL_PER_EXTRA_OUTPUT_PX * extraOutputPx
    );
  }
  return GENERAL_READER_BYTES_PER_PIXEL[path] ?? null;
}

/** Falls back to the file-size estimate when the headers or the requested size are unknown. */
export function estimateExtractPeakBytes(args: {
  maxPx: number;
  preview: PreviewProbe | null;
  sourceBytes: number;
}): number {
  const { maxPx, preview, sourceBytes } = args;
  const extraPx = Math.max(maxPx, EXTRACT_MIN_MAX_PX) - EXTRACT_MIN_MAX_PX;
  const perPixel = preview ? bytesPerPixel(preview.path, extraPx) : null;
  const known =
    preview !== null &&
    perPixel !== null &&
    Number.isFinite(maxPx) &&
    maxPx > 0 &&
    Number.isFinite(preview.pixels) &&
    preview.pixels > 0;
  if (!known) return estimateFileScaledPeakBytes(sourceBytes);
  const measured =
    EXTRACT_BASE_BYTES +
    EXTRACT_BASE_BYTES_PER_EXTRA_OUTPUT_PX * extraPx +
    perPixel * preview.pixels;
  return Math.ceil(measured * EXTRACT_MARGIN) + sourceBytes;
}

export function estimateDecodePeakBytes(
  weight: 'baseline' | 'develop',
  sourceBytes: number,
): number {
  return weight === 'baseline'
    ? estimateFileScaledPeakBytes(sourceBytes)
    : Math.max(DEVELOP_FLOOR_BYTES, sourceBytes * DEVELOP_BYTES_PER_SOURCE_BYTE);
}

/** An unreadable source counts as empty, so it costs the floor; the decode itself reports why. */
export async function estimateDecodeCost(cost: DecodeCost): Promise<number> {
  const sourceBytes = await stat(cost.sourcePath).then(
    (s) => s.size,
    () => 0,
  );
  return cost.weight === 'extract'
    ? estimateExtractPeakBytes({ maxPx: cost.maxPx, preview: cost.preview, sourceBytes })
    : estimateDecodePeakBytes(cost.weight, sourceBytes);
}

/** The request-serving process and the worker tier hold separate budgets out of one configured
 * percentage; the background stages carry the develops and the bulk of the extractions, so the
 * request process takes the smaller share. */
export const REQUEST_PROCESS_BUDGET_SHARE = 0.25;
export const WORKER_TIER_BUDGET_SHARE = 1 - REQUEST_PROCESS_BUDGET_SHARE;

/** The budget for a percent of the container limit; 0 means no cap. */
export function budgetBytesForPercent(
  percent: number,
  containerLimitBytes: number,
  share = 1,
): number | null {
  return percent <= 0 ? null : Math.floor(((containerLimitBytes * percent) / 100) * share);
}

function gib(bytes: number): string {
  return `${(bytes / GIB).toFixed(1)} GiB`;
}

/** One decode needs more than the whole budget. Says nothing about the file. */
export class DecodeMemoryBudgetError extends Error {
  override readonly name = 'DecodeMemoryBudgetError';
  constructor(
    readonly requestedBytes: number,
    readonly limitBytes: number,
  ) {
    super(
      `decode needs an estimated ${gib(requestedBytes)} but the decode memory budget is ` +
        `${gib(limitBytes)}; raise "Decode memory budget" on Settings → Workers, or set it to 0 to remove the cap`,
    );
  }
}

export type ReleaseReservation = () => void;

export interface DecodeBudgetSnapshot {
  limitBytes: number | null;
  reservedBytes: number;
  running: number;
  waiting: number;
}

interface Waiter {
  /** Read at admission: a whole-budget waiter takes whatever the limit is then. */
  bytes: () => number;
  whole: boolean;
  resolve: (release: ReleaseReservation) => void;
  reject: (error: Error) => void;
}

export class DecodeMemoryBudget {
  private limitBytes: number | null = null;
  private oversizeRunsAlone = false;
  private reservedBytes = 0;
  private running = 0;
  /** Whole-budget holders. Tracked apart from bytes: raising the limit while a
   * stitch runs must not admit decodes beside it. */
  private exclusive = 0;
  private readonly waiters: Waiter[] = [];

  capped(): boolean {
    return this.limitBytes !== null;
  }

  /** `oversizeRunsAlone`: a decode estimated above the limit waits for an idle budget and then
   * runs by itself, instead of being rejected. The request process sets it so a RAW that develops
   * today still renders on demand under its smaller share. */
  configure(limitBytes: number | null, options?: { oversizeRunsAlone?: boolean }): void {
    this.limitBytes = limitBytes;
    this.oversizeRunsAlone = options?.oversizeRunsAlone ?? false;
    this.pump();
  }

  acquire(bytes: number): Promise<ReleaseReservation> {
    return this.enqueue(() => bytes, false);
  }

  /** Reserve the entire budget: waits for every running decode to finish. */
  acquireAll(): Promise<ReleaseReservation> {
    return this.enqueue(() => this.limitBytes ?? 0, true);
  }

  /** Shutdown: nothing will ever release for these. */
  rejectWaiters(error: Error): void {
    for (const waiter of this.waiters.splice(0)) waiter.reject(error);
  }

  snapshot(): DecodeBudgetSnapshot {
    return {
      limitBytes: this.limitBytes,
      reservedBytes: this.reservedBytes,
      running: this.running,
      waiting: this.waiters.length,
    };
  }

  private enqueue(bytes: () => number, whole: boolean): Promise<ReleaseReservation> {
    const { promise, resolve, reject } = Promise.withResolvers<ReleaseReservation>();
    this.waiters.push({ bytes, whole, resolve, reject });
    this.pump();
    return promise;
  }

  private oversize(waiter: Waiter, bytes: number): DecodeMemoryBudgetError | null {
    return !waiter.whole &&
      !this.oversizeRunsAlone &&
      this.limitBytes !== null &&
      bytes > this.limitBytes
      ? new DecodeMemoryBudgetError(bytes, this.limitBytes)
      : null;
  }

  private fits(bytes: number): boolean {
    if (this.limitBytes === null) return true;
    if (this.exclusive > 0) return false;
    return bytes > this.limitBytes
      ? this.running === 0
      : this.reservedBytes + bytes <= this.limitBytes;
  }

  private pump(): void {
    while (this.waiters.length > 0) {
      const head = this.waiters[0]!;
      const bytes = head.bytes();
      const tooLarge = this.oversize(head, bytes);
      if (!tooLarge && !this.fits(bytes)) return;
      this.waiters.shift();
      if (tooLarge) head.reject(tooLarge);
      else head.resolve(this.grant(bytes, head.whole));
    }
  }

  private grant(bytes: number, whole: boolean): ReleaseReservation {
    this.reservedBytes += bytes;
    this.running++;
    if (whole) this.exclusive++;
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.reservedBytes -= bytes;
      this.running--;
      if (whole) this.exclusive--;
      this.pump();
    };
  }
}

let processBudget: DecodeMemoryBudget | null = null;

/** This process's budget. Unconfigured (no cap) until the process applies the setting at boot. */
export function decodeMemoryBudget(): DecodeMemoryBudget {
  processBudget ??= new DecodeMemoryBudget();
  return processBudget;
}
