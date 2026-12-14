// Bounded thumbnail load queue for LibraryCache.
//
// Split out of `library-cache.service.ts` (which sits against the 600-line
// hard budget) so the concurrency behaviour is unit-testable without TestBed,
// the same way `timeline-thumb-loader.ts` is for TimelineView.
//
// The bound comes from the caller (`thumb-load-bound.ts`): four over HTTP/1.1,
// where an unbounded grid would head-of-line block every other `/api/*` call
// behind a wall of thumbnails (#2219), sixteen over HTTP/2 and HTTP/3.
//
// `cancel` is what keeps scrolling responsive. The browse grid virtualizes, so
// a tile that scrolls out of view is destroyed — but its queued request used to
// survive and still spend one of the four connections. Scrolling through a
// large folder therefore left the thumbnails you are actually looking at
// waiting behind hundreds of requests for rows already passed. Dropping
// not-yet-started work on unmount mirrors `TimelineThumbLoader.dropMonth`.
//
// `setWanted` is the other half (#6465): the grid reports what is on screen
// first, then a page ahead and a page behind, and the next free slot goes to
// the best-ranked queued load. Unmount already drops what scrolled away, so
// ranking only orders; loads nobody ranked (the filmstrip, Preview) keep
// their arrival order behind the ranked ones.

import type { LibraryBackendKind } from '../workspace/library-backend.token';
import { MAX_CONCURRENT_THUMB_LOADS, thumbLoadBound } from './thumb-load-bound';

/**
 * Rejection message for work dropped by {@link ThumbLoadQueue.clear}. Expected
 * control flow (a source or folder switch), not a failure: `ThumbFailMemory`
 * refuses to brand the asset on it, and the loader's catch stays quiet rather
 * than logging one warning per queued thumbnail. Shared so those three call
 * sites cannot drift apart on a string literal.
 */
export const QUEUE_CLEARED_MESSAGE = 'Queue cleared';

interface QueuedLoad {
  id: string;
  seq: number;
  run: () => Promise<void>;
  resolve: () => void;
  reject: (err: unknown) => void;
}

export class ThumbLoadQueue {
  private readonly queue: QueuedLoad[] = [];
  private inFlight = 0;
  private nextSeq = 0;
  private wantedRank: ReadonlyMap<string, number> = new Map();

  /** @param bound How many loads may run at once; read each time a slot frees. */
  constructor(private readonly bound: () => number = () => MAX_CONCURRENT_THUMB_LOADS) {}

  /** Not-yet-started entries. Test hook. */
  get depth(): number {
    return this.queue.length;
  }

  /** Entries currently running. Test hook. */
  get active(): number {
    return this.inFlight;
  }

  /**
   * Queue `run` for `id`, subject to the concurrency bound. The returned
   * promise settles when the load finishes, fails, or is cancelled — callers
   * use it only to sequence, never to read a URL.
   */
  enqueue(id: string, run: () => Promise<void>): Promise<void> {
    return new Promise<void>((resolve, reject) => {
      this.queue.push({ id, seq: this.nextSeq++, run, resolve, reject });
      this._pump();
    });
  }

  /**
   * Rank queued loads by `ids`, best first: what the grid shows, then a page
   * ahead, then a page behind. Replaces the previous ranking. Ids with no
   * queued load are remembered for when their tile mounts.
   */
  setWanted(ids: readonly string[]): void {
    this.wantedRank = new Map(ids.map((id, index) => [id, index]));
  }

  /**
   * Drop `id`'s queued work if it has not started yet; returns whether
   * anything was dropped. Already-running loads are left to finish —
   * cancelling one would discard a response the server has already paid to
   * render.
   *
   * Resolves (never rejects) the waiter: a cancelled load was never attempted,
   * so it must not reach `ThumbFailMemory` and get branded unretryable.
   */
  cancel(id: string): boolean {
    const index = this.queue.findIndex((entry) => entry.id === id);
    if (index === -1) return false;
    const [entry] = this.queue.splice(index, 1);
    entry!.resolve();
    return true;
  }

  /**
   * Abandon everything still queued — the source or folder changed, so nothing
   * waiting is wanted. Rejects with the `Queue cleared` sentinel that
   * `ThumbFailMemory.record` ignores, so a cancelled asset stays retryable.
   */
  clear(): void {
    const dropped = this.queue.splice(0, this.queue.length);
    for (const entry of dropped) entry.reject(new Error(QUEUE_CLEARED_MESSAGE));
  }

  private _takeNext(): QueuedLoad | undefined {
    const ranked = (entry: QueuedLoad): number =>
      this.wantedRank.get(entry.id) ?? Number.MAX_SAFE_INTEGER;
    const bestIndex = this.queue.reduce((best, entry, index) => {
      const incumbent = this.queue[best]!;
      const better =
        ranked(entry) < ranked(incumbent) ||
        (ranked(entry) === ranked(incumbent) && entry.seq < incumbent.seq);
      return better ? index : best;
    }, 0);
    return this.queue.length > 0 ? this.queue.splice(bestIndex, 1)[0] : undefined;
  }

  private _pump(): void {
    const bound = this.bound();
    while (this.inFlight < bound) {
      const next = this._takeNext();
      if (!next) return;
      this.inFlight++;
      void next
        .run()
        .then(next.resolve, next.reject)
        .finally(() => {
          this.inFlight--;
          this._pump();
        });
    }
  }
}

/**
 * The queue for `backend`'s thumbnails. Self Hosted loads are requests to the
 * server and follow its protocol's bound; Hosted loads are local decodes and
 * keep the HTTP/1.1 bound whatever protocol served the page.
 */
export function thumbQueueFor(backend: LibraryBackendKind): ThumbLoadQueue {
  return new ThumbLoadQueue(backend === 'self-hosted' ? thumbLoadBound() : undefined);
}
