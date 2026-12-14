// Pure bookkeeping behind the release-build UI stall log (#6467): which long
// animation frames count as stalls, how repeats coalesce, and which frames
// to ignore because the tab was hidden (a backgrounded tab's frame can span
// minutes without the user waiting on anything).

/** The fields of a `PerformanceLongAnimationFrameTiming` this log reads. */
export interface LongFrame {
  startTime: number;
  duration: number;
  blockingDuration: number;
  scripts: readonly {
    duration: number;
    invoker?: string;
    sourceFunctionName?: string;
    sourceURL?: string;
  }[];
}

export interface StallRecord {
  /** What the main thread was running: the longest script's invoker. */
  tag: string;
  startTime: number;
  /** Longest stall seen for this tag in the current run of repeats, in ms. */
  duration: number;
  blockingDuration: number;
  /** Stalls coalesced into this record. */
  count: number;
  lastSeen: number;
}

const STALL_THRESHOLD_MS = 250;
const COALESCE_WINDOW_MS = 5_000;
export const MAX_STALL_RECORDS = 200;

export function stallTag(frame: LongFrame): string {
  const longest = [...frame.scripts].sort((a, b) => b.duration - a.duration)[0];
  return longest?.invoker || longest?.sourceFunctionName || longest?.sourceURL || 'render';
}

/** Hidden spans of the page, from `visibilitychange` timestamps. */
export class VisibilitySpans {
  private readonly spans: { start: number; end: number }[] = [];
  private hiddenSince: number | null;

  constructor(hiddenNow: boolean, now: number) {
    this.hiddenSince = hiddenNow ? now : null;
  }

  change(hidden: boolean, now: number): void {
    if (hidden && this.hiddenSince === null) this.hiddenSince = now;
    if (!hidden && this.hiddenSince !== null) {
      this.spans.push({ start: this.hiddenSince, end: now });
      this.hiddenSince = null;
      if (this.spans.length > MAX_STALL_RECORDS) this.spans.shift();
    }
  }

  overlaps(start: number, end: number): boolean {
    const stillHidden = this.hiddenSince !== null && this.hiddenSince < end;
    return stillHidden || this.spans.some((span) => span.start < end && span.end > start);
  }
}

export class UiStallRecorder {
  private readonly log: StallRecord[] = [];

  constructor(private readonly visibility: VisibilitySpans) {}

  /** The records kept, oldest first. */
  records(): readonly StallRecord[] {
    return this.log;
  }

  /**
   * Adds `frame` if it is a stall. Returns the new record when it starts one
   * (the caller logs it), or null when it was ignored or coalesced into the
   * previous record for the same tag.
   */
  add(frame: LongFrame): StallRecord | null {
    const end = frame.startTime + frame.duration;
    if (frame.duration < STALL_THRESHOLD_MS || this.visibility.overlaps(frame.startTime, end)) {
      return null;
    }
    const tag = stallTag(frame);
    const repeat = [...this.log]
      .reverse()
      .find(
        (record) => record.tag === tag && frame.startTime - record.lastSeen <= COALESCE_WINDOW_MS,
      );
    if (repeat) {
      repeat.count += 1;
      repeat.lastSeen = end;
      repeat.duration = Math.max(repeat.duration, frame.duration);
      repeat.blockingDuration = Math.max(repeat.blockingDuration, frame.blockingDuration);
      return null;
    }
    const record: StallRecord = {
      tag,
      startTime: frame.startTime,
      duration: frame.duration,
      blockingDuration: frame.blockingDuration,
      count: 1,
      lastSeen: end,
    };
    this.log.push(record);
    if (this.log.length > MAX_STALL_RECORDS) this.log.shift();
    return record;
  }
}

/** A fixed-size ring of frame intervals, oldest first when read. */
export class FrameIntervalRing {
  private readonly intervals: Float64Array;
  private written = 0;

  constructor(readonly capacity: number) {
    this.intervals = new Float64Array(capacity);
  }

  push(intervalMs: number): void {
    this.intervals[this.written % this.capacity] = intervalMs;
    this.written += 1;
  }

  values(): number[] {
    const kept = Math.min(this.written, this.capacity);
    const start = this.written - kept;
    return Array.from({ length: kept }, (_, i) => this.intervals[(start + i) % this.capacity]!);
  }
}
