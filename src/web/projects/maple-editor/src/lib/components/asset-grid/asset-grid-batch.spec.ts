// asset-grid-batch.spec.ts (#6433) — the grid's side of the batch flow: a
// click on a tile's select circle starts a batch instead of opening the
// photo, and the toolbar hands the "N selected" count to the batch bar.

import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { Router } from '@angular/router';
import { describe, expect, it, vi } from 'vitest';

import { AssetGridComponent } from './asset-grid.component';
import { LibraryStateService } from '../../state/library-state.service';
import type { Asset, AssetId } from '../../models/asset';

const asset = { id: 'lib:2026/a1' as AssetId, filename: 'a1.jpg', aspectRatio: 1.5 } as Asset;

function clickOn(target: Element): MouseEvent {
  return { target, metaKey: false, ctrlKey: false, shiftKey: false } as unknown as MouseEvent;
}

describe('AssetGridComponent — batch selection', () => {
  const selecting = signal(false);
  const selected = signal<Set<AssetId>>(new Set());
  let selectAsset: ReturnType<typeof vi.fn>;
  let navigate: ReturnType<typeof vi.fn>;

  function grid(): AssetGridComponent {
    selecting.set(false);
    selected.set(new Set());
    selectAsset = vi.fn();
    navigate = vi.fn();
    TestBed.configureTestingModule({
      providers: [
        {
          provide: LibraryStateService,
          useValue: {
            isSelecting: selecting,
            toggleSelectMode: () => selecting.update((v) => !v),
            selectAsset,
            selectedAssetIds: selected,
            selectedTotalCount: () => selected().size,
            foldersInSelectedFolder: () => [],
            assetsInSelectedFolder: () => [asset, asset, asset],
            selectedSourceId: () => 'lib:2026',
          },
        },
        { provide: Router, useValue: { navigate } },
      ],
    });
    return TestBed.runInInjectionContext(() => new AssetGridComponent());
  }

  it('starts Select mode with the photo when its select circle is clicked', () => {
    const component = grid();
    const circle = document.createElement('span');
    circle.className = 'select-circle';

    component.onThumbClick(asset, clickOn(circle));

    expect(selecting()).toBe(true);
    expect(selectAsset).toHaveBeenCalledWith(asset.id);
    expect(navigate).not.toHaveBeenCalled();
  });

  it('still opens the photo when the rest of the tile is clicked', () => {
    const component = grid();

    component.onThumbClick(asset, clickOn(document.createElement('img')));

    expect(selecting()).toBe(false);
    expect(navigate).toHaveBeenCalled();
  });

  it('leaves the selected count to the batch bar while it shows', () => {
    const component = grid();
    selected.set(new Set(['lib:2026/a1' as AssetId]));
    expect(component.countLabel()).toBe('1 selected');

    selecting.set(true);
    expect(component.countLabel()).toBe('3 photos');
    expect(component.compactCount()).toBe(3);
  });
});
