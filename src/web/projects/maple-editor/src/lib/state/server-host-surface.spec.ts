// The part of the library a server-backed host builds on that the
// browser-only app never touches (#6346). Everything here is imported the
// way a host imports it, through the entry points, so an export or a member
// that goes missing fails this spec instead of failing the host later.

import { Component, input, reflectComponentType } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  ASSET_OPEN_HANDLER,
  AssetGridComponent,
  BatchPreviewService,
  CURRENT_WHITE_BALANCE_SCALE_VERSION,
  CanvasColorSpacePref,
  FOLDER_TREE_EXTENSIONS,
  LIBRARY_SOURCE,
  LibrarySelection,
  LibraryStateService,
  LibraryStore,
  MAX_CONCURRENT_THUMB_LOADS,
  MULTIPLEXED_THUMB_LOADS,
  PRIMARY_VARIANT_ID,
  TRANSFER_XMP_ATTRIBUTES,
  TRANSFER_XMP_ELEMENTS,
  XmpAdjustmentRestoreService,
  cacheLensProfile,
  lensProfileDigest,
  provideAssetOpenHandler,
  provideFolderTreeExtensions,
  stackFromSearchWire,
  stackTiles,
  thumbLoadBound,
  whiteBalanceCorrection,
} from '@maple-editor';
import type {
  ApiFolder,
  Asset,
  AssetGridToolbarMode,
  AssetOpenHandler,
  FolderListing,
  FolderTreeExtensions,
  LibrarySource,
  SearchStackWire,
  SelectedFolderAccessoryInputs,
  StackCompanion,
  StackTile,
} from '@maple-editor';
import {
  PointerCaptureDragBase,
  SizedCanvasPlotBase,
  beginSizedPlotDraw,
  isPointerDragEnd,
  isPointerDragMove,
  resolveColor,
  watchAndDraw,
} from '@maple-ui';
import type { PlotFrame } from '@maple-ui';
import { STORAGE_KEYS } from '@maple-ui/util';
import { FOLDER_LISTING_CACHE, type FolderListingCacheApi } from './folder-listing-cache';
import { provideInTestServerWorkspace } from '../workspace/testing/in-test-server-workspace';

type HostTypes = [SearchStackWire, StackCompanion, StackTile, PlotFrame];

@Component({ standalone: true, template: '' })
class HostSlot {}

@Component({ standalone: true, template: '{{ address() }} {{ depth() }}' })
class HostFolderAccessory {
  readonly address = input.required<SelectedFolderAccessoryInputs['address']>();
  readonly depth = input.required<SelectedFolderAccessoryInputs['depth']>();
}

function folder(patch: Partial<ApiFolder>): ApiFolder {
  return {
    id: 'f1',
    path: '/photos',
    label: 'photos',
    last_scan: null,
    file_count: 0,
    created_at: '2026-01-01T00:00:00Z',
    ...patch,
  };
}

const clearPrefKeys = (): void => {
  for (const key of Object.values(STORAGE_KEYS)) localStorage.removeItem(key);
};

describe('what a server-backed host builds on', () => {
  let listing: FolderListing;
  let listFolder: ReturnType<typeof vi.fn<LibrarySource['listFolder']>>;
  let state: LibraryStateService;
  let store: LibraryStore;
  let clearListings: () => Promise<void>;

  beforeEach(() => {
    clearPrefKeys();
    clearListings = () => Promise.resolve();
    listing = { address: 'lib:trip', parent: 'lib:', folders: [], images: [] };
    listFolder = vi.fn<LibrarySource['listFolder']>(() => Promise.resolve(listing));
    const source: LibrarySource = {
      listFolder,
      imageBlob: () => new Promise<Blob>(() => undefined),
      thumbBlob: () => Promise.resolve(null),
      previewBlob: () => Promise.resolve(null),
    };
    const listingCache: FolderListingCacheApi = {
      peek: () => null,
      get: () => Promise.resolve(null),
      put: () => undefined,
      clear: () => clearListings(),
    };
    TestBed.configureTestingModule({
      providers: [
        provideInTestServerWorkspace(),
        { provide: LIBRARY_SOURCE, useValue: source },
        { provide: FOLDER_LISTING_CACHE, useValue: listingCache },
      ],
    });
    state = TestBed.inject(LibraryStateService);
    store = TestBed.inject(LibraryStore);
  });

  afterEach(clearPrefKeys);

  it('exports the helpers a host shares with the editor', () => {
    const helpers = [
      BatchPreviewService,
      LibrarySelection,
      XmpAdjustmentRestoreService,
      PointerCaptureDragBase,
      SizedCanvasPlotBase,
      beginSizedPlotDraw,
      cacheLensProfile,
      isPointerDragEnd,
      isPointerDragMove,
      lensProfileDigest,
      resolveColor,
      stackFromSearchWire,
      stackTiles,
      thumbLoadBound,
      watchAndDraw,
      whiteBalanceCorrection,
    ];
    expect(helpers.every((helper) => typeof helper === 'function')).toBe(true);
    expect(typeof PRIMARY_VARIANT_ID).toBe('string');
    expect(CURRENT_WHITE_BALANCE_SCALE_VERSION).toBeGreaterThan(0);
    expect(Object.keys(TRANSFER_XMP_ATTRIBUTES).length).toBeGreaterThan(0);
    expect(Object.keys(TRANSFER_XMP_ELEMENTS).length).toBeGreaterThan(0);
    expect(MAX_CONCURRENT_THUMB_LOADS).toBeGreaterThan(0);
    expect(MULTIPLEXED_THUMB_LOADS).toBeGreaterThan(MAX_CONCURRENT_THUMB_LOADS);
    const types: HostTypes | null = null;
    expect(types).toBeNull();
  });

  it('finds the registered library that owns the open folder, by slug', () => {
    store.registeredFolders.set([folder({ id: 'a', slug: 'lib' }), folder({ id: 'b', slug: 'x' })]);
    expect(store.currentRegisteredFolder('lib:2026/trip')?.id).toBe('a');
    expect(store.currentRegisteredFolder('gone:2026')).toBeNull();
    expect(store.currentRegisteredFolder('')).toBeNull();
    expect(state.currentRegisteredFolder()).toBeNull();
  });

  it('finds the owner of a legacy path id by its longest path prefix', () => {
    store.registeredFolders.set([
      folder({ id: 'outer', path: '/photos' }),
      folder({ id: 'inner', path: '/photos/2026' }),
    ]);
    expect(store.currentRegisteredFolder('fs:/photos/2026/trip')?.id).toBe('inner');
    expect(store.currentRegisteredFolder('fs:/photos/2025')?.id).toBe('outer');
    expect(store.currentRegisteredFolder('fs:/elsewhere')).toBeNull();
  });

  it('answers the server id of an asset', () => {
    store.apiAssetIds.set('lib:a.dng', 'server-1');
    expect(state.apiIdFor('lib:a.dng')).toBe('server-1');
    expect(state.apiIdFor('lib:b.dng')).toBeUndefined();
  });

  it('re-pulls a folder listing and shows the folders the server now has', async () => {
    listing = {
      address: 'lib:trip',
      parent: 'lib:',
      folders: [{ name: 'day-1', address: 'lib:trip/day-1' }],
      images: [],
    };
    state.refreshFolderListing('lib:trip');
    await vi.waitFor(() =>
      expect(state.gridFolders().map((f) => f.id)).toEqual(['lib:trip/day-1']),
    );
    expect(listFolder).toHaveBeenCalledTimes(1);
  });

  it('refreshes only the tree when asked for children, leaving the grid alone', async () => {
    listing = {
      address: 'lib:trip',
      parent: 'lib:',
      folders: [{ name: 'day-1', address: 'lib:trip/day-1' }],
      images: [],
    };
    state.refreshFolderChildren('lib:trip');
    await vi.waitFor(() => expect(listFolder).toHaveBeenCalledTimes(1));
    await Promise.resolve();
    expect(state.gridFolders()).toEqual([]);
  });

  it('ignores a refresh for an id that has no address', () => {
    state.refreshFolderListing('imported');
    expect(listFolder).not.toHaveBeenCalled();
  });

  it('drops cached listings and re-pulls the open folder when listings are reloaded', async () => {
    const selection = TestBed.inject(LibrarySelection);
    selection.selectedSourceId.set('lib:trip');
    state.refreshFolderListing('lib:trip');
    await vi.waitFor(() => expect(listFolder).toHaveBeenCalledTimes(1));

    state.reloadListings();

    await vi.waitFor(() => expect(listFolder).toHaveBeenCalledTimes(2));
  });

  it('still re-pulls the open folder when the persisted listings cannot be cleared', async () => {
    clearListings = () => Promise.reject(new Error('IndexedDB is unavailable'));
    TestBed.inject(LibrarySelection).selectedSourceId.set('lib:trip');

    state.reloadListings();

    await vi.waitFor(() => expect(listFolder).toHaveBeenCalledTimes(1));
  });

  it('clears the selection', () => {
    const selection = TestBed.inject(LibrarySelection);
    selection.selectedAssetIds.set(new Set(['lib:a.dng']));
    state.clearSelection();
    expect(state.selectedAssetIds().size).toBe(0);
  });

  it('says whether the canvas colour space was chosen or defaulted', () => {
    const pref: CanvasColorSpacePref = TestBed.inject(CanvasColorSpacePref);
    expect(pref.isExplicit()).toBe(false);
    pref.set('srgb');
    expect(pref.isExplicit()).toBe(true);
  });

  it('takes a view under the selected folder row, a photo-open handler and a toolbar mode', () => {
    const opened: Asset[] = [];
    const handler: AssetOpenHandler = (asset) => opened.push(asset) > 0;
    const extensions: FolderTreeExtensions = {
      header: HostSlot,
      body: HostSlot,
      selectedFolderAccessory: HostFolderAccessory,
    };
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [provideFolderTreeExtensions(extensions), provideAssetOpenHandler(() => handler)],
    });

    expect(TestBed.inject(FOLDER_TREE_EXTENSIONS)?.selectedFolderAccessory).toBe(
      HostFolderAccessory,
    );
    const asset = { id: 'lib:a.dng' } as Asset;
    expect(TestBed.inject(ASSET_OPEN_HANDLER)?.(asset)).toBe(true);
    expect(opened).toEqual([asset]);

    const modes: AssetGridToolbarMode[] = ['full', 'compact', 'hidden'];
    const gridInputs = reflectComponentType(AssetGridComponent)?.inputs ?? [];
    expect(gridInputs.map((gridInput) => gridInput.templateName)).toContain('toolbar');
    expect(modes).toHaveLength(3);
  });
});
