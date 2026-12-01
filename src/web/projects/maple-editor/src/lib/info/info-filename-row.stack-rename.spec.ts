// A stacked RAW's JPEG that cannot follow its rename must stay visible in the
// Info row (#5846 review). Real LibraryStateService and an in-test rename
// capability that does to shared state what a server-backed one does: the
// RAW's rename re-keys the focused asset, which is exactly what used to
// unmount the field before the JPEG's error could show.

import { Component, inject, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { InfoFilenameRowComponent } from './info-filename-row.component';
import { provideInTestServerWorkspace } from '../workspace/testing/in-test-server-workspace';
import {
  ASSET_RENAME_CAPABILITY,
  type AssetRenameCapability,
} from '../workspace/capabilities/asset-rename-capability';
import { LibraryStateService } from '../state/library-state.service';
import { LibraryStore } from '../state/library-store.service';
import { LibrarySelection } from '../state/library-selection.service';
import { STORAGE_KEYS } from '@maple-ui/util';
import type { Asset, AssetId } from '../models/asset';
import { NEVER, of } from 'rxjs';

const RAW: Asset = {
  id: 'library:2026/IMG_0001.CR3',
  filename: 'IMG_0001.CR3',
  folderId: 'library:2026',
  rating: 0,
  flag: 'unflagged',
  colorLabel: null,
  thumbnailGradient: '',
  aspectRatio: 1.5,
  stack: {
    companion: { id: 'library:2026/IMG_0001.JPG', name: 'IMG_0001.JPG', ext: 'jpg', size: 1 },
  },
};

@Component({
  standalone: true,
  imports: [InfoFilenameRowComponent],
  template: `<app-info-filename-row [asset]="state.focusedAsset()" />`,
})
class HostComponent {
  protected readonly state = inject(LibraryStateService);
}

const clearPrefKeys = (): void => {
  for (const key of Object.values(STORAGE_KEYS)) localStorage.removeItem(key);
};

/** Renames the RAW in shared state, keeps the field on the renamed RAW, and
 * reports that the JPEG could not follow. */
function renameThatLosesTheJpeg(): AssetRenameCapability {
  const state = inject(LibraryStateService);
  const editingAssetId = signal<AssetId | null>(null);
  const error = signal<string | null>(null);
  return {
    editingAssetId,
    error,
    busy: signal(false),
    collision: signal(null),
    disabledReason: () => null,
    startEditing: (asset) => editingAssetId.set(asset.id),
    cancel: () => editingAssetId.set(null),
    commit: (asset, newFilename) => {
      const renamedId = asset.id.replace(asset.filename, newFilename);
      state.renameAsset(asset.id, renamedId, newFilename);
      editingAssetId.set(renamedId);
      error.set(
        `${newFilename} was renamed, but IMG_0001.JPG could not be renamed to Trip_01.JPG: disk full`,
      );
    },
    resolveCollision: () => undefined,
  };
}

describe('Info filename row — stacked rename (real state)', () => {
  beforeEach(() => {
    clearPrefKeys();
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        provideInTestServerWorkspace({ listFolders: () => of([]), getThumb: () => NEVER }),
        { provide: ASSET_RENAME_CAPABILITY, useFactory: renameThatLosesTheJpeg },
      ],
    });
  });

  afterEach(clearPrefKeys);

  it('keeps the field, and the JPEG’s error, on the renamed RAW', async () => {
    TestBed.inject(LibraryStore).assets.set([RAW]);
    TestBed.inject(LibrarySelection).focusedAssetId.set(RAW.id);
    const fixture = TestBed.createComponent(HostComponent);
    fixture.detectChanges();

    const rename = TestBed.inject(ASSET_RENAME_CAPABILITY);
    rename.startEditing(RAW);
    rename.commit(RAW, 'Trip_01.CR3');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(TestBed.inject(LibraryStateService).focusedAsset()?.id).toBe('library:2026/Trip_01.CR3');
    const alert = (fixture.nativeElement as HTMLElement).querySelector('[role="alert"]');
    expect(alert?.textContent).toContain('IMG_0001.JPG could not be renamed to Trip_01.JPG');
    expect(alert?.textContent).toContain('disk full');
  });
});
