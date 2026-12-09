// A folder selected before the tree was walked to it — a deep link or a
// reload on `/browse/<slug>/<relPath>` — shows in the tree the same as one
// reached by clicking down from the library root: every folder above it open,
// its own row present and current, and a host's view drawn under that row.
// Runs the real library state against an in-test server.

import { Component, input } from '@angular/core';
import { type ComponentFixture, TestBed } from '@angular/core/testing';
import { STORAGE_KEYS } from '@maple-ui/util';
import { of } from 'rxjs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  LIBRARY_SOURCE,
  type FolderListing,
  type LibrarySource,
} from '../../addressing/library-source';
import { FOLDER_LISTING_CACHE, type FolderListingCacheApi } from '../../state/folder-listing-cache';
import { LibraryStateService } from '../../state/library-state.service';
import type { ApiFolder } from '../../workspace/server-library-io';
import { provideInTestServerWorkspace } from '../../workspace/testing/in-test-server-workspace';
import { provideFolderTreeExtensions } from './folder-tree-extension';
import { FolderTreeComponent } from './folder-tree.component';

@Component({ standalone: true, template: '' })
class HostSlot {}

@Component({
  standalone: true,
  template: '<div data-testid="folder-accessory">{{ address() }} at {{ depth() }}</div>',
})
class HostFolderAccessory {
  readonly address = input.required<string>();
  readonly depth = input.required<number>();
}

const LIBRARY: ApiFolder = {
  id: 'f1',
  slug: 'lib',
  path: '/photos',
  label: 'Photos',
  last_scan: null,
  file_count: 0,
  created_at: '2026-01-01T00:00:00Z',
};

function listingOf(address: string, children: string[]): FolderListing {
  const prefix = address.endsWith(':') ? address : `${address}/`;
  return {
    address,
    parent: null,
    folders: children.map((name) => ({ name, address: `${prefix}${name}` })),
    images: [],
  };
}

const LISTINGS: Record<string, FolderListing> = {
  'lib:': listingOf('lib:', ['2025', '2026']),
  'lib:2026': listingOf('lib:2026', ['Spring', 'Trip']),
  'lib:2026/Trip': listingOf('lib:2026/Trip', ['Day 1']),
};

const clearPrefKeys = (): void => {
  for (const key of Object.values(STORAGE_KEYS)) localStorage.removeItem(key);
};

function rows(fixture: ComponentFixture<FolderTreeComponent>): HTMLElement[] {
  return Array.from(fixture.nativeElement.querySelectorAll('.mui-tree-row'));
}

function rowFor(fixture: ComponentFixture<FolderTreeComponent>, label: string): HTMLElement {
  const row = rows(fixture).find((r) => r.textContent?.trim() === label);
  if (!row) throw new Error(`no tree row for "${label}"`);
  return row;
}

const accessories = (fixture: ComponentFixture<FolderTreeComponent>): HTMLElement[] =>
  Array.from(fixture.nativeElement.querySelectorAll('[data-testid="folder-accessory"]'));

describe('FolderTreeComponent — a folder selected before the tree reached it', () => {
  let listFolder: ReturnType<typeof vi.fn<LibrarySource['listFolder']>>;

  beforeEach(() => {
    clearPrefKeys();
    listFolder = vi.fn<LibrarySource['listFolder']>((addr) => {
      const listing = LISTINGS[`${addr.slug}:${addr.relPath}`];
      return listing ? Promise.resolve(listing) : Promise.reject(new Error('missing'));
    });
  });

  afterEach(clearPrefKeys);

  async function render(
    withAccessory: boolean,
    cached: Record<string, FolderListing> = {},
    expandSelectedLibraryRoot = true,
  ) {
    const source: LibrarySource = {
      listFolder,
      imageBlob: () => new Promise<Blob>(() => undefined),
      thumbBlob: () => Promise.resolve(null),
      previewBlob: () => Promise.resolve(null),
    };
    const memory = new Map<string, FolderListing>(Object.entries(cached));
    const listingCache: FolderListingCacheApi = {
      peek: (address) => memory.get(address) ?? null,
      get: () => Promise.resolve(null),
      put: (address, listing) => void memory.set(address, listing),
      clear: () => Promise.resolve(),
    };
    TestBed.configureTestingModule({
      imports: [FolderTreeComponent],
      providers: [
        provideInTestServerWorkspace({ listFolders: () => of([LIBRARY]) }),
        { provide: LIBRARY_SOURCE, useValue: source },
        { provide: FOLDER_LISTING_CACHE, useValue: listingCache },
        ...(withAccessory
          ? [
              provideFolderTreeExtensions({
                header: HostSlot,
                expandSelectedLibraryRoot,
                body: HostSlot,
                selectedFolderAccessory: HostFolderAccessory,
              }),
            ]
          : []),
      ],
    });
    await TestBed.compileComponents();
    const state = TestBed.inject(LibraryStateService);
    const fixture = TestBed.createComponent(FolderTreeComponent);
    fixture.autoDetectChanges();
    return { fixture, state };
  }

  /** What a reload on `/browse/lib/2026/Trip` does: BrowseShell opens the
   * route's folder first, then the library list arrives. */
  async function reloadOnTrip(withAccessory: boolean) {
    const { fixture, state } = await render(withAccessory);
    state.openSelfHostedSubfolder('2026/Trip', 'lib:2026/Trip');
    state.loadFolderTree();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(rowFor(fixture, 'Day 1')).toBeTruthy();
    });
    return { fixture, state };
  }

  it.each([undefined, false, true])(
    'retains the root fold preference %s when restoring the root',
    async (fold) => {
      const { fixture, state } = await render(true, {}, false);
      if (fold !== undefined) state.setFolderOpen('lib:', fold);
      state.openSelfHostedSubfolder('', 'lib:');
      state.loadFolderTree();
      await vi.waitFor(() => {
        fixture.detectChanges();
        expect(rowFor(fixture, 'Photos').getAttribute('aria-current')).toBe('true');
        expect(listFolder).toHaveBeenCalledWith({ slug: 'lib', relPath: '' });
      });
      await fixture.whenStable();
      expect(state.folderOpen()['lib:']).toBe(fold);
      expect(rowFor(fixture, 'Photos').getAttribute('aria-expanded')).toBe(String(fold ?? false));
    },
  );

  it('opens the library and each folder above the selected one, and marks its row current', async () => {
    const { fixture, state } = await reloadOnTrip(false);

    expect(rows(fixture).map((r) => r.textContent?.trim())).toEqual([
      'Photos',
      '2025',
      '2026',
      'Spring',
      'Trip',
      'Day 1',
    ]);
    for (const label of ['Photos', '2026', 'Trip']) {
      expect(rowFor(fixture, label).getAttribute('aria-expanded')).toBe('true');
    }
    expect(rowFor(fixture, '2025').getAttribute('aria-expanded')).not.toBe('true');
    expect(rowFor(fixture, 'Trip').getAttribute('aria-current')).toBe('true');
    expect(state.selectedSourceId()).toBe('lib:2026/Trip');
    expect(accessories(fixture)).toEqual([]);
    // The selected folder is read once, by the grid; the tree reuses it.
    expect(listFolder.mock.calls.filter(([a]) => a.relPath === '2026/Trip')).toHaveLength(1);
  });

  it("draws the host's view under the selected row, at its depth", async () => {
    const { fixture } = await reloadOnTrip(true);
    const [accessory] = accessories(fixture);

    expect(accessories(fixture)).toHaveLength(1);
    expect(accessory.textContent).toBe('lib:2026/Trip at 2');
    expect(accessory.parentElement?.previousElementSibling).toBe(
      rowFor(fixture, 'Trip').closest('mui-tree-row'),
    );
    expect(
      accessory.compareDocumentPosition(rowFor(fixture, 'Day 1')) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it('reveals a folder opened after the library list has loaded', async () => {
    const { fixture, state } = await render(true);
    state.loadFolderTree();
    await vi.waitFor(() => expect(state.selectedSourceId()).toBe('lib:'));

    state.openSelfHostedSubfolder('2026/Trip', 'lib:2026/Trip');

    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(accessories(fixture).map((a) => a.textContent)).toEqual(['lib:2026/Trip at 2']);
    });
    expect(rowFor(fixture, '2026').getAttribute('aria-expanded')).toBe('true');
  });

  it('waits for the network listing when a cached one painted first and lacks the next folder', async () => {
    // The root's cached listing predates 2026; its network read is held back.
    let releaseRoot!: () => void;
    const rootHeld = new Promise<void>((resolve) => (releaseRoot = resolve));
    listFolder.mockImplementation(async (addr) => {
      const key = `${addr.slug}:${addr.relPath}`;
      if (key === 'lib:') await rootHeld;
      const listing = LISTINGS[key];
      if (!listing) throw new Error('missing');
      return listing;
    });
    const { fixture, state } = await render(true, { 'lib:': listingOf('lib:', ['2025']) });
    state.loadFolderTree();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(rowFor(fixture, '2025')).toBeTruthy();
    });

    // The cached root painted (2025 only) and the root reads as loaded while
    // its network listing is pending; a reveal now must wait for that listing.
    state.openSelfHostedSubfolder('2026/Trip', 'lib:2026/Trip');
    // Let the reveal walk as far as it can on the cached listing first.
    await new Promise((resolve) => setTimeout(resolve, 50));
    releaseRoot();

    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(accessories(fixture).map((a) => a.textContent)).toEqual(['lib:2026/Trip at 2']);
    });
    expect(rowFor(fixture, 'Day 1')).toBeTruthy();
  });

  it('waits for a chevron load whose cached listing painted first and lacks the next folder', async () => {
    // 2026's cached listing predates Trip; its network read is held back.
    let release2026!: () => void;
    const held = new Promise<void>((resolve) => (release2026 = resolve));
    listFolder.mockImplementation(async (addr) => {
      const key = `${addr.slug}:${addr.relPath}`;
      if (key === 'lib:2026') await held;
      const listing = LISTINGS[key];
      if (!listing) throw new Error('missing');
      return listing;
    });
    const { fixture, state } = await render(true, {
      'lib:2026': listingOf('lib:2026', ['Spring']),
    });
    state.loadFolderTree();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(rowFor(fixture, '2026')).toBeTruthy();
    });

    // Expanding 2026 paints the cached listing (Spring only) and marks the row
    // loaded while the network listing is still pending.
    // What the row's chevron does.
    state.setFolderOpen('lib:2026', true);
    state.expandFsFolder({ id: 'lib:2026' });
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(rowFor(fixture, 'Spring')).toBeTruthy();
    });

    state.openSelfHostedSubfolder('2026/Trip', 'lib:2026/Trip');
    // Let the reveal walk as far as it can on the cached listing first.
    await new Promise((resolve) => setTimeout(resolve, 50));
    release2026();

    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(accessories(fixture).map((a) => a.textContent)).toEqual(['lib:2026/Trip at 2']);
    });
  });
});
