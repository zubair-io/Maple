// Visible-first thumbnail ranking (#6465).

import { Component, signal } from '@angular/core';
import { ScrollingModule } from '@angular/cdk/scrolling';
import { TestBed } from '@angular/core/testing';
import { describe, it, expect, vi } from 'vitest';
import { LibraryStateService } from '../../state/library-state.service';
import { cumulativeOffsets } from './row-heights-virtual-scroll';
import {
  GridThumbPriorityDirective,
  screenRows,
  wantedThumbIds,
  type RankedRow,
} from './grid-thumb-priority';

const row = (...ids: string[]): RankedRow => ({
  items: ids.map((id) => ({ kind: 'image' as const, asset: { id } })),
});

const rows: RankedRow[] = [
  { items: [{ kind: 'folder' }] },
  row('a', 'b'),
  row('c', 'd'),
  row('e'),
  row('f', 'g'),
  row('h'),
  row('i'),
];
const offsets = cumulativeOffsets(rows.map(() => 100));

describe('screenRows', () => {
  it('covers every row the viewport touches', () => {
    expect(screenRows(offsets, 150, 200)).toEqual({ first: 1, last: 3 });
  });

  it('a viewport ending exactly on a row edge does not include the next row', () => {
    expect(screenRows(offsets, 200, 200)).toEqual({ first: 2, last: 3 });
  });

  it('clamps past the end', () => {
    expect(screenRows(offsets, 650, 500)).toEqual({ first: 6, last: 6 });
  });
});

describe('wantedThumbIds', () => {
  it('ranks on screen, then a screenful ahead, then a screenful behind', () => {
    expect(wantedThumbIds(rows, { first: 3, last: 4 })).toEqual([
      'e',
      'f',
      'g',
      'h',
      'i',
      'c',
      'd',
      'a',
      'b',
    ]);
  });

  it('skips folder tiles', () => {
    expect(wantedThumbIds(rows, { first: 0, last: 1 })).toEqual(['a', 'b', 'c', 'd', 'e']);
  });

  it('is empty for an empty grid', () => {
    expect(wantedThumbIds([], { first: 0, last: 0 })).toEqual([]);
  });
});

@Component({
  standalone: true,
  imports: [ScrollingModule, GridThumbPriorityDirective],
  template: `
    <cdk-virtual-scroll-viewport
      itemSize="100"
      style="height: 300px"
      [mapleThumbPriority]="rows()"
      [mapleThumbRowHeights]="heights()"
    >
      <div *cdkVirtualFor="let row of rows()" style="height: 100px"></div>
    </cdk-virtual-scroll-viewport>
  `,
})
class RankedGridHost {
  readonly rows = signal<readonly RankedRow[]>([row('a', 'b'), row('c')]);
  readonly heights = signal<readonly number[]>([100, 100]);
}

describe('GridThumbPriorityDirective', () => {
  it('re-ranks when the rows are re-sorted without a scroll or range change', async () => {
    const rankThumbnails = vi.fn();
    TestBed.configureTestingModule({
      providers: [{ provide: LibraryStateService, useValue: { rankThumbnails } }],
    });
    const fixture = TestBed.createComponent(RankedGridHost);
    fixture.detectChanges();
    await nextFrame();
    rankThumbnails.mockClear();

    fixture.componentInstance.rows.set([row('c'), row('b', 'a')]);
    fixture.detectChanges();
    await nextFrame();

    expect(rankThumbnails).toHaveBeenLastCalledWith(['c', 'b', 'a']);
  });
});

function nextFrame(): Promise<void> {
  return new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));
}
