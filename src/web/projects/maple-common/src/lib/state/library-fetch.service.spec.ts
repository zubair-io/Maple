// library-fetch.service.spec.ts — Task 9 (M2 web addressing cutover).
//
// Tests that the Self-Hosted listing path routes through LibrarySource
// and produces slug:relPath address-keyed asset/folder ids (not `fs:` strings).

import { describe, it, expect, vi, beforeEach } from 'vitest';
import type {
  LibrarySource,
  FolderListing,
  ImageEntry,
  LibraryFolderEntry,
} from '../addressing/library-source';
import { parseAddress, formatAddress } from '../addressing/maple-address';
import type { MapleAddress } from '../addressing/maple-address';
import { cameraLocationRows } from '../info/info-panel.vm';
import { selfHostedAssetFromImage } from './library-fetch.service';

// ---------------------------------------------------------------------------
// Helpers for building test fixtures
// ---------------------------------------------------------------------------

const LIB_SLUG = 'library';

function makeImage(name: string, relPath: string): ImageEntry {
  return {
    name,
    address: formatAddress({ slug: LIB_SLUG, relPath }),
    mapleId: null,
    indexed: false,
  };
}

function makeFolder(name: string, relPath: string): LibraryFolderEntry {
  return {
    name,
    address: formatAddress({ slug: LIB_SLUG, relPath }),
  };
}

function makeListing(
  relPath: string,
  images: ImageEntry[],
  folders: LibraryFolderEntry[],
  parent: string | null = null,
): FolderListing {
  return {
    address: formatAddress({ slug: LIB_SLUG, relPath }),
    parent,
    folders,
    images,
  };
}

// ---------------------------------------------------------------------------
// Mock LibrarySource
// ---------------------------------------------------------------------------

function createMockLibrarySource(listingsByAddress: Map<string, FolderListing>): LibrarySource {
  return {
    listFolder(a: MapleAddress): Promise<FolderListing> {
      const key = formatAddress(a);
      const listing = listingsByAddress.get(key);
      if (listing) return Promise.resolve(listing);
      return Promise.reject(new Error(`No listing for ${key}`));
    },
    imageBlob(_a: MapleAddress): Promise<Blob> {
      return Promise.resolve(new Blob());
    },
    thumbBlob(_a: MapleAddress): Promise<Blob> {
      return Promise.resolve(new Blob());
    },
    previewBlob(_a: MapleAddress): Promise<Blob> {
      return Promise.resolve(new Blob());
    },
  };
}

// ---------------------------------------------------------------------------
// Address contract tests (pure, no Angular DI)
// ---------------------------------------------------------------------------

describe('M2 addressing — library-source FolderListing contract', () => {
  it('ImageEntry.address round-trips through parseAddress', () => {
    const img = makeImage('IMG_001.dng', '2026/jan/IMG_001.dng');
    const addr = parseAddress(img.address);
    expect(addr.slug).toBe(LIB_SLUG);
    expect(addr.relPath).toBe('2026/jan/IMG_001.dng');
  });

  it('LibraryFolderEntry.address round-trips through parseAddress', () => {
    const folder = makeFolder('jan', '2026/jan');
    const addr = parseAddress(folder.address);
    expect(addr.slug).toBe(LIB_SLUG);
    expect(addr.relPath).toBe('2026/jan');
  });

  it('FolderListing.address for root has empty relPath', () => {
    const listing = makeListing('', [], []);
    const addr = parseAddress(listing.address);
    expect(addr.slug).toBe(LIB_SLUG);
    expect(addr.relPath).toBe('');
  });

  it('makeListing matches formatAddress', () => {
    const listing = makeListing('2026/jan', [], []);
    expect(listing.address).toBe(`${LIB_SLUG}:2026/jan`);
  });
});

describe('Self-Hosted indexed Info metadata', () => {
  it('hydrates saved grid filters from the folder response before Preview', () => {
    const asset = selfHostedAssetFromImage(
      {
        ...makeImage('edited.jpg', 'edited.jpg'),
        edited: true,
        rating: 4,
        flag: 'pick',
        colorLabel: 'red',
      },
      `${LIB_SLUG}:`,
    );
    expect(asset).toMatchObject({ edited: true, rating: 4, flag: 'pick', colorLabel: 'red' });
    const plain = selfHostedAssetFromImage(makeImage('plain.jpg', 'plain.jpg'), `${LIB_SLUG}:`);
    expect(plain).toMatchObject({ edited: false, rating: 0, flag: 'unflagged', colorLabel: null });
  });

  it('resolves the listing’s Live Photo partner filename to a sibling asset id', () => {
    const clip = selfHostedAssetFromImage(
      {
        ...makeImage('IMG_1.MOV', '2026/IMG_1.MOV'),
        livePhoto: { role: 'clip', partner: 'IMG_1.HEIC' },
      },
      `${LIB_SLUG}:`,
    );
    expect(clip.livePhoto).toEqual({ role: 'clip', partnerId: 'library:2026/IMG_1.HEIC' });
    const rootStill = selfHostedAssetFromImage(
      {
        ...makeImage('IMG_2.HEIC', 'IMG_2.HEIC'),
        livePhoto: { role: 'still', partner: 'IMG_2.MOV' },
      },
      `${LIB_SLUG}:`,
    );
    expect(rootStill.livePhoto).toEqual({ role: 'still', partnerId: 'library:IMG_2.MOV' });
    expect(
      selfHostedAssetFromImage(makeImage('plain.jpg', 'plain.jpg'), `${LIB_SLUG}:`),
    ).not.toHaveProperty('livePhoto');
  });

  it('maps the listing’s RAW+JPEG companion and file size onto the primary asset', () => {
    const raw = selfHostedAssetFromImage(
      {
        ...makeImage('IMG_1.CR3', '2026/IMG_1.CR3'),
        size: 25_000_000,
        stack: {
          companion: {
            name: 'IMG_1.JPG',
            address: 'library:2026/IMG_1.JPG',
            size: 4_000_000,
            ext: 'jpg',
          },
        },
      },
      `${LIB_SLUG}:`,
    );
    expect(raw.size).toBe(25_000_000);
    expect(raw.stack).toEqual({
      companion: { id: 'library:2026/IMG_1.JPG', name: 'IMG_1.JPG', ext: 'jpg', size: 4_000_000 },
    });
    expect(
      selfHostedAssetFromImage(makeImage('plain.jpg', 'plain.jpg'), `${LIB_SLUG}:`),
    ).not.toHaveProperty('stack');
  });

  it('projects the folder response EXIF into the Preview Info rows', () => {
    const image: ImageEntry = {
      ...makeImage('test_0003.CR2', 'test_0003.CR2'),
      indexed: true,
      exif: {
        camera_make: 'Canon',
        camera_model: 'Canon EOS 5DS R',
        lens: 'EF50mm f/1.2L USM',
        aperture: 5.6,
        shutter: '1/250',
        iso: 200,
        focal_length: 50,
        gps: { lat: 40.7128, lng: -74.006 },
      },
    };
    const asset = selfHostedAssetFromImage(image, `${LIB_SLUG}:`);
    expect(
      Object.fromEntries(cameraLocationRows(asset).map((row) => [row.label, row.value])),
    ).toMatchObject({
      Body: 'Canon EOS 5DS R',
      Lens: 'EF50mm f/1.2L USM',
      Aperture: 'f/5.6',
      Shutter: '1/250',
      ISO: '200',
      Focal: '50mm',
      Coords: '40.7128, -74.0060',
    });
  });

  it('keeps placeholders for genuinely absent metadata', () => {
    const asset = selfHostedAssetFromImage(makeImage('new.jpg', 'new.jpg'), `${LIB_SLUG}:`);
    expect(cameraLocationRows(asset).map((row) => row.value)).toEqual(Array(8).fill('—'));
  });
});

describe('M2 addressing — LibrarySource mock contract', () => {
  let mockSource: LibrarySource;
  const rootListing = makeListing(
    '',
    [makeImage('IMG_001.dng', 'IMG_001.dng')],
    [makeFolder('2026', '2026')],
    null,
  );
  const subListing = makeListing(
    '2026',
    [makeImage('IMG_002.dng', '2026/IMG_002.dng')],
    [],
    formatAddress({ slug: LIB_SLUG, relPath: '' }),
  );

  beforeEach(() => {
    const listings = new Map<string, FolderListing>([
      [formatAddress({ slug: LIB_SLUG, relPath: '' }), rootListing],
      [formatAddress({ slug: LIB_SLUG, relPath: '2026' }), subListing],
    ]);
    mockSource = createMockLibrarySource(listings);
  });

  it('listFolder root returns images with address-keyed ids (no fs: prefix)', async () => {
    const listing = await mockSource.listFolder({ slug: LIB_SLUG, relPath: '' });
    expect(listing.images).toHaveLength(1);
    expect(listing.images[0].address).toBe(`${LIB_SLUG}:IMG_001.dng`);
    expect(listing.images[0].address).not.toContain('fs:');
  });

  it('listFolder root returns folders with address-keyed ids (no fs: prefix)', async () => {
    const listing = await mockSource.listFolder({ slug: LIB_SLUG, relPath: '' });
    expect(listing.folders).toHaveLength(1);
    expect(listing.folders[0].address).toBe(`${LIB_SLUG}:2026`);
    expect(listing.folders[0].address).not.toContain('fs:');
  });

  it('listFolder sub-folder returns images keyed to full relPath', async () => {
    const listing = await mockSource.listFolder({ slug: LIB_SLUG, relPath: '2026' });
    expect(listing.images[0].address).toBe(`${LIB_SLUG}:2026/IMG_002.dng`);
  });

  it('listFolder rejects for unknown address', async () => {
    await expect(mockSource.listFolder({ slug: LIB_SLUG, relPath: 'missing' })).rejects.toThrow();
  });
});

// ---------------------------------------------------------------------------
// currentRegisteredFolder slug-matching tests (Library-store logic, pure)
// ---------------------------------------------------------------------------

describe('M2 addressing — currentRegisteredFolder slug matching', () => {
  // We test the slug-matching logic directly (extracted from the store method)
  // without spinning up Angular DI.

  function findByAddress(
    selectedSourceId: string,
    folders: { id: string; path: string; slug?: string }[],
  ): { id: string; path: string; slug?: string } | null {
    if (!selectedSourceId) return null;
    if (selectedSourceId.includes(':') && !selectedSourceId.startsWith('fs:')) {
      const addr = parseAddress(selectedSourceId);
      return folders.find((f) => f.slug === addr.slug || f.id === addr.slug) ?? null;
    }
    if (selectedSourceId.startsWith('fs:')) return deepestOwner(selectedSourceId.slice(3), folders);
    return null;
  }

  function deepestOwner<F extends { path: string }>(absPath: string, folders: F[]): F | null {
    return folders
      .filter((f) => absPath === f.path || absPath.startsWith(f.path + '/'))
      .reduce<F | null>((best, f) => (!best || f.path.length > best.path.length ? f : best), null);
  }

  const FOLDERS = [
    { id: 'aaaaaa', path: '/Volumes/Photos', slug: 'photos' },
    { id: 'bbbbbb', path: '/Volumes/Backup', slug: 'backup' },
  ];

  it('matches by slug on new slug:relPath address', () => {
    const result = findByAddress('photos:2026/jan', FOLDERS);
    expect(result?.slug).toBe('photos');
  });

  it('matches root address (empty relPath)', () => {
    const result = findByAddress('photos:', FOLDERS);
    expect(result?.slug).toBe('photos');
  });

  it('matches by id when slug field absent (pre-M1 server)', () => {
    const preMigratedFolders = FOLDERS.map((f) => ({ ...f, slug: undefined }));
    const result = findByAddress(`aaaaaa:2026`, preMigratedFolders);
    expect(result?.id).toBe('aaaaaa');
  });

  it('returns null for unknown slug', () => {
    const result = findByAddress('unknown-slug:2026', FOLDERS);
    expect(result).toBeNull();
  });

  it('falls back to path-match for legacy fs: prefix', () => {
    const result = findByAddress('fs:/Volumes/Photos/2026', FOLDERS);
    expect(result?.slug).toBe('photos');
  });

  it('falls back to longest path match for nested fs: path', () => {
    const nestedFolders = [
      { id: 'aaa', path: '/Volumes', slug: 'root' },
      { id: 'bbb', path: '/Volumes/Photos', slug: 'photos' },
    ];
    const result = findByAddress('fs:/Volumes/Photos/2026', nestedFolders);
    expect(result?.slug).toBe('photos');
  });

  it('returns null for legacy fs: prefix with non-matching path', () => {
    const result = findByAddress('fs:/Volumes/Other/2026', FOLDERS);
    expect(result).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// _selectInitialFolder logic tests (extracted, pure)
// ---------------------------------------------------------------------------

describe('M2 addressing — _selectInitialFolder fallback logic', () => {
  const FOLDERS = [
    { id: 'aaa', path: '/Volumes/A', slug: 'alpha' },
    { id: 'bbb', path: '/Volumes/B', slug: 'beta' },
  ];

  function hasOwningFolder(lastId: string): boolean {
    if (!lastId.includes(':') || lastId.startsWith('fs:')) return false;
    try {
      const addr = parseAddress(lastId);
      return FOLDERS.some((f) => f.slug === addr.slug || f.id === addr.slug);
    } catch {
      return false;
    }
  }

  function selectInitialFolder(
    lastId: string | null,
    existing: string | null,
  ): { action: string; sourceId?: string } {
    // Mirrors the logic in _selectInitialFolder after the M2 cutover.
    if (existing && existing.includes(':')) {
      return { action: 'keep-existing', sourceId: existing };
    }
    if (lastId && hasOwningFolder(lastId)) return { action: 'restore', sourceId: lastId };
    // Legacy fs: or unknown — open first
    const first = FOLDERS[0];
    if (first) {
      const rootId = formatAddress({ slug: first.slug ?? first.id, relPath: '' });
      return { action: 'open-first', sourceId: rootId };
    }
    return { action: 'empty' };
  }

  it('keeps existing selection when already set to a slug:relPath address', () => {
    const r = selectInitialFolder(null, 'alpha:2026');
    expect(r.action).toBe('keep-existing');
    expect(r.sourceId).toBe('alpha:2026');
  });

  it('restores saved slug:relPath from localStorage', () => {
    const r = selectInitialFolder('alpha:2026', null);
    expect(r.action).toBe('restore');
    expect(r.sourceId).toBe('alpha:2026');
  });

  it('falls back to first folder when stored slug is unknown', () => {
    const r = selectInitialFolder('unknown:2026', null);
    expect(r.action).toBe('open-first');
  });

  it('falls back to first folder when legacy fs: id is stored (hard cutover)', () => {
    const r = selectInitialFolder('fs:/Volumes/A', null);
    expect(r.action).toBe('open-first');
  });

  it('opens first folder when nothing is stored', () => {
    const r = selectInitialFolder(null, null);
    expect(r.action).toBe('open-first');
    expect(r.sourceId).toBe('alpha:');
  });
});

// ---------------------------------------------------------------------------
// Sidebar folder-tree ordering (mirrors _attachFolderChildren, pure)
// ---------------------------------------------------------------------------

describe('sidebar tree — folder children ordering', () => {
  type PriorEntry = { id: string; label: string };

  // Mirrors the child-building + sort in _attachFolderChildren: map each
  // listing folder to a sidebar entry (carrying over a prior entry's identity
  // if present) then sort alphabetically by display label.
  function attachChildLabels(
    folders: { name: string; address: string }[],
    prior: PriorEntry[] = [],
  ): string[] {
    const existingById = new Map(prior.map((c) => [c.id, c]));
    return folders
      .map((d) => {
        const p = existingById.get(d.address);
        return p ? { ...p, label: d.name } : { id: d.address, label: d.name };
      })
      .sort((a, b) => a.label.localeCompare(b.label))
      .map((c) => c.label);
  }

  it('sorts sidebar folder children alphabetically regardless of listing order', () => {
    const folders = [
      makeFolder('Zebra', 'Zebra'),
      makeFolder('apple', 'apple'),
      makeFolder('Mango', 'Mango'),
    ];
    expect(attachChildLabels(folders)).toEqual(['apple', 'Mango', 'Zebra']);
  });

  it('keeps ordering stable when a parent is refetched (existing children preserved)', () => {
    const folders = [makeFolder('Beta', 'Beta'), makeFolder('Alpha', 'Alpha')];
    const prior = [{ id: `${LIB_SLUG}:Alpha`, label: 'Alpha' }];
    expect(attachChildLabels(folders, prior)).toEqual(['Alpha', 'Beta']);
  });
});
