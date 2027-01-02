// asset-grid-scroll-reset.spec.ts — the grid's scroll position across folder
// navigation (#4792), rendered with the grid's real template.

import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Router } from '@angular/router';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';

import { AssetGridComponent } from './asset-grid.component';
import { BrowseReturnPositionService } from './browse-return-position.service';
import { LibraryStateService } from '../../state/library-state.service';
import type { Asset, AssetId } from '../../models/asset';

function makeAsset(id: string): Asset {
  return { id: id as AssetId, filename: `${id}.jpg` } as Asset;
}

describe('AssetGridComponent — scroll resets on folder navigation (#4792)', () => {
  let fixture: ComponentFixture<AssetGridComponent>;
  const selectedSourceId = signal('lib:2026');
  const assetsInSelectedFolder = signal<Asset[]>([]);

  beforeEach(() => {
    selectedSourceId.set('lib:2026');
    assetsInSelectedFolder.set([]);
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    TestBed.configureTestingModule({
      providers: [
        {
          provide: LibraryStateService,
          useValue: {
            currentFolder: () => undefined,
            selectedSourceLabel: () => 'lib',
            thumbSize: () => 140,
            sort: () => 'date',
            filter: () => 'all',
            selectedTotalCount: () => 0,
            foldersInSelectedFolder: () => [],
            assetsInSelectedFolder,
            selectedAssetIds: () => new Set<AssetId>(),
            isSelecting: () => false,
            selectedFolderIds: () => new Set<string>(),
            backendLoading: () => assetsInSelectedFolder().length === 0,
            backendError: () => undefined,
            ensureThumbnailUrl: vi.fn(),
            thumbnailFailed: () => false,
            subscribeThumbUrl: () => () => {},
            cancelQueuedThumbnail: vi.fn(),
            rankThumbnails: vi.fn(),
            selectedSourceId,
          },
        },
        { provide: Router, useValue: { navigate: vi.fn() } },
      ],
    });

    fixture = TestBed.createComponent(AssetGridComponent);
    fixture.detectChanges();
  });

  afterEach(() => vi.unstubAllGlobals());
  function scrolledGrid(): HTMLElement {
    const grid = fixture.componentInstance.gridContainerRef.nativeElement;
    Object.defineProperty(grid, 'scrollTop', { value: 500, writable: true, configurable: true });
    return grid;
  }

  it('scrolls back to the top when a different folder is opened', () => {
    const grid = scrolledGrid();

    selectedSourceId.set('lib:2026/France');
    fixture.detectChanges();

    expect(grid.scrollTop).toBe(0);
  });

  it('keeps the scroll offset when the same folder refreshes its contents', () => {
    const grid = scrolledGrid();

    assetsInSelectedFolder.set([{ ...makeAsset('a1'), aspectRatio: 3 / 2 }]);
    selectedSourceId.set('lib:2026');
    fixture.detectChanges();

    expect(grid.scrollTop).toBe(500);
  });

  it('restores the remembered offset after the grid has its scroll height', async () => {
    const memory = TestBed.inject(BrowseReturnPositionService);
    memory.remember({ sourceId: 'lib:2026', assetId: 'a1' as AssetId, scrollTop: 500 });
    fixture.destroy();

    fixture = TestBed.createComponent(AssetGridComponent);
    fixture.detectChanges();
    const grid = fixture.componentInstance.gridContainerRef.nativeElement;
    let scrollHeight = 0;
    Object.defineProperty(grid, 'scrollHeight', { get: () => scrollHeight });
    Object.defineProperty(grid, 'clientHeight', { value: 600 });
    expect(grid.scrollTop).toBe(0);

    assetsInSelectedFolder.set([{ ...makeAsset('a1'), aspectRatio: 3 / 2 }]);
    fixture.detectChanges();
    expect(memory.forSource('lib:2026')).not.toBeNull();
    scrollHeight = 1200;

    await vi.waitFor(() => expect(grid.scrollTop).toBe(500));
    expect(memory.forSource('lib:2026')).toBeNull();
    memory.remember({ sourceId: 'lib:2026', assetId: 'a1' as AssetId, scrollTop: 500 });
    assetsInSelectedFolder.set([{ ...makeAsset('a2'), aspectRatio: 3 / 2 }]);
    fixture.detectChanges();
    expect(memory.forSource('lib:2026')).toBeNull();
  });

  it('puts the photo back where it was on screen when the rows above it changed', async () => {
    const position = { sourceId: 'lib:2026', assetId: 'a1' as AssetId, scrollTop: 500 };
    TestBed.inject(BrowseReturnPositionService).remember({ ...position, photoTop: -100 });
    const grid = fixture.componentInstance.gridContainerRef.nativeElement;
    Object.defineProperty(grid, 'scrollHeight', { value: 1200 });
    Object.defineProperty(grid, 'clientHeight', { value: 600 });
    assetsInSelectedFolder.set([{ ...makeAsset('a1'), aspectRatio: 3 / 2 }]);
    fixture.detectChanges();

    const top = fixture.componentInstance['rustGrid']()?.topOf('a1' as AssetId);
    await vi.waitFor(() => expect(grid.scrollTop).toBe((top ?? NaN) + 100));
  });
});
