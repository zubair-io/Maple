// Visible-first thumbnail ranking for `app-asset-grid` (#6465).
//
// Each time the viewport scrolls onto a different set of rows, the grid ranks
// queued thumbnail loads: the rows on screen first, then a screenful ahead,
// then a screenful behind (nearest first). The ranking is computed here from
// the exact row offsets the scroll strategy uses, never in a template.

import { DestroyRef, Directive, computed, inject, input, type OnInit } from '@angular/core';
import { CdkVirtualScrollViewport } from '@angular/cdk/scrolling';
import { takeUntilDestroyed, toObservable } from '@angular/core/rxjs-interop';
import { animationFrameScheduler, auditTime, distinctUntilChanged, map, merge } from 'rxjs';
import { LibraryStateService } from '../../state/library-state.service';
import { cumulativeOffsets, indexAtOffset } from './row-heights-virtual-scroll';

/** The part of a grid row this ranking reads: image items carry asset ids. */
export interface RankedRow {
  items: readonly ({ kind: 'image'; asset: { id: string } } | { kind: 'folder' })[];
}

/** First and last row index on screen, inclusive. */
export interface ScreenRows {
  first: number;
  last: number;
}

/** The rows covering `[scrollTop, scrollTop + viewportHeight)`. */
export function screenRows(
  offsets: readonly number[],
  scrollTop: number,
  viewportHeight: number,
): ScreenRows {
  const first = indexAtOffset(offsets, scrollTop);
  return {
    first,
    last: Math.max(first, indexAtOffset(offsets, scrollTop + viewportHeight - 1)),
  };
}

/** Asset ids in load order: on screen, a screenful ahead, a screenful behind. */
export function wantedThumbIds(rows: readonly RankedRow[], screen: ScreenRows): string[] {
  if (rows.length === 0) return [];
  const count = screen.last - screen.first + 1;
  const visible = range(screen.first, screen.last + 1);
  const ahead = range(screen.last + 1, Math.min(rows.length, screen.last + 1 + count));
  const behind = range(Math.max(0, screen.first - count), screen.first).reverse();
  return [...visible, ...ahead, ...behind].flatMap((index) =>
    (rows[index]?.items ?? []).flatMap((item) => (item.kind === 'image' ? [item.asset.id] : [])),
  );
}

function range(start: number, end: number): number[] {
  return Array.from({ length: Math.max(0, end - start) }, (_, offset) => start + offset);
}

/**
 * `<cdk-virtual-scroll-viewport [mapleThumbPriority]="rows" [mapleThumbRowHeights]="heights">`
 * ranks the library's queued thumbnail loads each time the rows on screen, or
 * the rows themselves, change.
 */
@Directive({
  selector: 'cdk-virtual-scroll-viewport[mapleThumbPriority]',
  standalone: true,
})
export class GridThumbPriorityDirective implements OnInit {
  readonly mapleThumbPriority = input.required<readonly RankedRow[]>();
  readonly mapleThumbRowHeights = input.required<readonly number[]>();

  private readonly viewport = inject(CdkVirtualScrollViewport);
  private readonly state = inject(LibraryStateService);
  private readonly destroyRef = inject(DestroyRef);
  private readonly offsets = computed(() => cumulativeOffsets(this.mapleThumbRowHeights()));
  // A re-sort can swap the rows without moving the rendered range or scrolling.
  private readonly rowInputChanges = merge(
    toObservable(this.mapleThumbPriority),
    toObservable(this.mapleThumbRowHeights),
  );

  ngOnInit(): void {
    merge(this.viewport.elementScrolled(), this.viewport.renderedRangeStream, this.rowInputChanges)
      .pipe(
        auditTime(0, animationFrameScheduler),
        map(() => ({
          rows: this.mapleThumbPriority(),
          screen: screenRows(
            this.offsets(),
            this.viewport.measureScrollOffset('top'),
            this.viewport.getViewportSize(),
          ),
        })),
        distinctUntilChanged(
          (a, b) =>
            a.rows === b.rows &&
            a.screen.first === b.screen.first &&
            a.screen.last === b.screen.last,
        ),
        takeUntilDestroyed(this.destroyRef),
      )
      .subscribe(({ rows, screen }) => this.state.rankThumbnails(wantedThumbIds(rows, screen)));
  }
}
