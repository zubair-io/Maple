// LibraryCache — subscribePreviewUrl: best display-still per backend.
//
// Three routes (see previewLoader):
//   - Self-Hosted slug:relPath id → LibrarySource.previewBlob (/api/preview).
//   - Hosted (FS-Access) id → HostedPreviewResolver.resolve (embedded-preview
//     extraction + .maple/previews AVIF cache, #2010).
//   - Self-Hosted legacy fs: id → falls through to the thumbnail URL.
//
// The thumbnail-as-base-layer fallback for a Hosted RAW that has no extractable
// preview now lives in the PreviewShell template (it subscribes to thumb + full
// separately), NOT in subscribePreviewUrl — so a Hosted miss yields `undefined`
// here rather than echoing the thumb URL.

import { TestBed } from '@angular/core/testing';
import { describe, it, expect, vi } from 'vitest';

import { BlobUrlChannel } from './blob-url-channel';
import { LibraryCache } from './library-cache.service';
import { LibraryStore } from './library-store.service';
import { HostedPreviewResolver } from './hosted-preview-resolver.service';
import { MapleCacheService } from '../maple-cache/maple-cache.service';
import { RawPipelineService } from '../raw-pipeline/raw-pipeline.service';
import { LIBRARY_SOURCE } from '../addressing/library-source';
import type { AssetId } from '../models/asset';
import { SERVER_PATH_MEDIA } from '../workspace/server-library-io';

// subscribePreviewUrl's loader is fire-and-forget (kicked off via .ensure);
// let the loader promise + microtasks settle before asserting.
const settle = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

function setup(
  libSource: Record<string, unknown>,
  store: Record<string, unknown> = { backend: 'self-hosted' },
  hostedPreview: { resolve: ReturnType<typeof vi.fn> } = { resolve: vi.fn(async () => null) },
  fsBrowse: Record<string, unknown> = {},
) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      LibraryCache,
      { provide: LibraryStore, useValue: store },
      { provide: SERVER_PATH_MEDIA, useValue: fsBrowse },
      { provide: MapleCacheService, useValue: {} },
      { provide: RawPipelineService, useValue: {} },
      { provide: HostedPreviewResolver, useValue: hostedPreview },
      { provide: LIBRARY_SOURCE, useValue: libSource },
    ],
  });
  return { svc: TestBed.inject(LibraryCache), hostedPreview };
}

/** Every `edits …` the cache holds on to, in its own maps or its channels'. */
function rememberedEdits(svc: LibraryCache): string[] {
  const channels = Object.values(svc).filter((it) => it instanceof BlobUrlChannel);
  return [svc, ...channels]
    .flatMap((owner) => Object.values(owner))
    .filter((it): it is Map<unknown, unknown> => it instanceof Map)
    .flatMap((map) => [...map.values()].map((it) => JSON.stringify(it) ?? ''))
    .filter((it) => it.includes('edits '));
}

describe('LibraryCache.subscribePreviewUrl', () => {
  it('Self-Hosted slug:relPath id resolves via LibrarySource.previewBlob (/api/preview)', async () => {
    const previewBlob = vi.fn(async () => new Blob(['x'], { type: 'image/jpeg' }));
    const thumbBlob = vi.fn(async () => new Blob(['x'], { type: 'image/jpeg' }));
    const { svc, hostedPreview } = setup({ previewBlob, thumbBlob });

    const originalCreate = URL.createObjectURL;
    URL.createObjectURL = vi.fn(() => 'blob:mock-preview-url-/api/preview/');
    try {
      const seen: (string | undefined)[] = [];
      svc.subscribePreviewUrl('lib:2026/a.jpg' as AssetId, (url) => seen.push(url));
      await settle();

      expect(previewBlob).toHaveBeenCalledWith({ slug: 'lib', relPath: '2026/a.jpg' });
      expect(thumbBlob).not.toHaveBeenCalled();
      expect(hostedPreview.resolve).not.toHaveBeenCalled();
      expect(seen[seen.length - 1]).toContain('/api/preview/');
    } finally {
      URL.createObjectURL = originalCreate;
    }
  });

  it('keeps the preview just saved when an older one lands with nobody watching', async () => {
    let load!: (blob: Blob) => void;
    const previewBlob = vi.fn(() => new Promise<Blob>((resolve) => (load = resolve)));
    const { svc } = setup({ previewBlob, thumbBlob: vi.fn() });
    const id = 'lib:2026/a.jpg' as AssetId;

    const originalCreate = URL.createObjectURL;
    URL.createObjectURL = vi.fn((blob: Blob) => `blob:${blob.size}`) as typeof originalCreate;
    try {
      svc.subscribePreviewUrl(id, () => {})();
      await settle();
      svc.publishPreview(id, new Blob(['new']), 'exposure 2');
      load(new Blob(['before the edit']));
      await settle();
      const seen: (string | undefined)[] = [];
      svc.subscribePreviewUrl(id, (url) => seen.push(url))();
      expect(seen).toEqual(['blob:3']);
    } finally {
      URL.createObjectURL = originalCreate;
    }
  });

  it('shows the preview just saved, also over one that was still loading', async () => {
    let load!: (blob: Blob) => void;
    const previewBlob = vi.fn(() => new Promise<Blob>((resolve) => (load = resolve)));
    const { svc } = setup({ previewBlob, thumbBlob: vi.fn() });
    const id = 'lib:2026/a.jpg' as AssetId;

    const originalCreate = URL.createObjectURL;
    URL.createObjectURL = vi.fn((blob: Blob) => `blob:${blob.size}`) as typeof originalCreate;
    try {
      const seen: (string | undefined)[] = [];
      svc.publishPreview(id, new Blob(['unseen']), 'exposure 1');
      expect(svc.previewShows(id, 'exposure 1')).toBe(false);
      const unsubscribe = svc.subscribePreviewUrl(id, (url) => seen.push(url));
      await settle();
      svc.publishPreview(id, new Blob(['new']), 'exposure 2');
      load(new Blob(['before the edit']));
      await settle();
      expect(seen).toEqual([undefined, 'blob:3']);
      expect(svc.previewShows(id, 'exposure 2')).toBe(true);
      expect(svc.previewShows(id, 'exposure 3')).toBe(false);
      unsubscribe();
    } finally {
      URL.createObjectURL = originalCreate;
    }
  });

  it('forgets which edits a saved preview shows once it has left the cache', async () => {
    const previewBlob = vi.fn(async () => new Blob(['loaded']));
    const { svc } = setup({ previewBlob, thumbBlob: vi.fn() });
    const id = 'lib:2026/a.jpg' as AssetId;

    const { createObjectURL, revokeObjectURL } = URL;
    let made = 0;
    URL.createObjectURL = vi.fn(() => `blob:${++made}`);
    URL.revokeObjectURL = vi.fn();
    try {
      svc.subscribePreviewUrl(id, () => {})();
      await settle();
      svc.publishPreview(id, new Blob(['saved']), 'exposure 1');
      expect(svc.previewShows(id, 'exposure 1')).toBe(true);

      for (let i = 0; i < 64; i++) {
        svc.subscribePreviewUrl(`lib:2026/other-${i}.jpg` as AssetId, () => {})();
      }
      await settle();
      expect(svc.previewShows(id, 'exposure 1'), 'evicted').toBe(false);

      const seen: (string | undefined)[] = [];
      svc.subscribePreviewUrl(id, (url) => seen.push(url))();
      expect(seen, 'it is gone from the cache').toEqual([undefined]);
      await settle();
      expect(svc.previewShows(id, 'exposure 1'), 'another one loaded').toBe(false);
    } finally {
      Object.assign(URL, { createObjectURL, revokeObjectURL });
    }
  });

  it('remembers the edits of no more previews than it keeps', async () => {
    const { svc } = setup({ previewBlob: vi.fn(async () => null), thumbBlob: vi.fn() });
    const { createObjectURL, revokeObjectURL } = URL;
    let made = 0;
    URL.createObjectURL = vi.fn(() => `blob:${++made}`);
    URL.revokeObjectURL = vi.fn();
    try {
      const id = (i: number) => `lib:2026/${i}.jpg` as AssetId;
      for (let i = 0; i < 100; i++) {
        const unsubscribe = svc.subscribePreviewUrl(id(i), () => {});
        svc.publishPreview(id(i), new Blob(['saved']), `edits ${i}`);
        unsubscribe();
      }
      expect(URL.revokeObjectURL, 'previews evicted').toHaveBeenCalledTimes(36);
      expect(rememberedEdits(svc)).toHaveLength(64);
      expect(svc.previewShows(id(35), 'edits 35')).toBe(false);
      expect(svc.previewShows(id(36), 'edits 36')).toBe(true);

      svc.clearAll();
      expect(rememberedEdits(svc)).toEqual([]);
    } finally {
      Object.assign(URL, { createObjectURL, revokeObjectURL });
    }
  });

  it('Hosted (FS-Access) id routes through HostedPreviewResolver and shows its blob', async () => {
    const resolve = vi.fn(async (_id, _getBytes, getSourceIdentity, getSourceSnapshot) => {
      expect(await getSourceIdentity('lib:2026/a.dng')).toEqual({
        size: 3,
        lastModified: 1234,
      });
      const snapshot = await getSourceSnapshot('lib:2026/a.dng');
      expect(new TextDecoder().decode(snapshot.bytes)).toBe('raw');
      expect(snapshot.source).toEqual({ size: 3, lastModified: 1234 });
      return new Blob(['avif'], { type: 'image/avif' });
    });
    const { svc } = setup({ previewBlob: vi.fn() }, { backend: 'hosted' }, { resolve });
    svc.registerHandle('lib:2026/a.dng', {
      name: 'a.dng',
      kind: 'file',
      getFile: async () => new File(['raw'], 'a.dng', { lastModified: 1234 }),
      getSubFolder: async () => {
        throw new Error('not a folder');
      },
    });

    const originalCreate = URL.createObjectURL;
    URL.createObjectURL = vi.fn(() => 'blob:hosted-embedded-preview');
    try {
      const seen: (string | undefined)[] = [];
      svc.subscribePreviewUrl('lib:2026/a.dng' as AssetId, (url) => seen.push(url));
      await settle();

      // The fourth callback returns bytes + identity from one Hosted File snapshot.
      expect(resolve).toHaveBeenCalledTimes(1);
      expect(resolve).toHaveBeenCalledWith(
        'lib:2026/a.dng',
        expect.any(Function),
        expect.any(Function),
        expect.any(Function),
      );
      expect(seen[seen.length - 1]).toBe('blob:hosted-embedded-preview');
    } finally {
      URL.createObjectURL = originalCreate;
    }
  });

  it('Hosted miss (resolver returns null) yields undefined, NOT the thumb URL', async () => {
    const resolve = vi.fn(async () => null);
    const { svc } = setup({ previewBlob: vi.fn() }, { backend: 'hosted' }, { resolve });

    // A thumb is cached, but subscribePreviewUrl no longer echoes it — the
    // PreviewShell layers the thumbnail separately.
    svc.cacheThumbnailUrl('lib:2026/nope.dng' as AssetId, 'blob:thumb-url');

    const seen: (string | undefined)[] = [];
    svc.subscribePreviewUrl('lib:2026/nope.dng' as AssetId, (url) => seen.push(url));
    await settle();

    expect(resolve).toHaveBeenCalledTimes(1);
    expect(seen[seen.length - 1]).toBeUndefined();
    expect(seen).not.toContain('blob:thumb-url');
  });

  it('Self-Hosted legacy fs: id falls through to the thumbnail URL', () => {
    const previewBlob = vi.fn();
    const resolve = vi.fn();
    const { svc } = setup(
      { previewBlob, thumbBlob: vi.fn() },
      { backend: 'self-hosted' },
      { resolve },
    );

    svc.cacheThumbnailUrl('fs:/abs/path/a.jpg' as AssetId, 'blob:thumb-url');

    const seen: (string | undefined)[] = [];
    svc.subscribePreviewUrl('fs:/abs/path/a.jpg' as AssetId, (url) => seen.push(url));

    expect(previewBlob).not.toHaveBeenCalled();
    expect(resolve).not.toHaveBeenCalled();
    expect(seen).toEqual(['blob:thumb-url']);
  });

  it('Self-Hosted fs: id resolves via the path-media port getPreviewBlob when provided', async () => {
    const getPreviewBlob = vi.fn(async () => new Blob(['preview'], { type: 'image/jpeg' }));
    const { svc } = setup(
      { previewBlob: vi.fn(), thumbBlob: vi.fn() },
      { backend: 'self-hosted' },
      { resolve: vi.fn() },
      { getPreviewBlob },
    );

    const originalCreate = URL.createObjectURL;
    URL.createObjectURL = vi.fn(() => 'blob:fs-preview-url');
    try {
      const seen: (string | undefined)[] = [];
      svc.subscribePreviewUrl('fs:/abs/path/a.jpg' as AssetId, (url) => seen.push(url));
      await settle();

      expect(getPreviewBlob).toHaveBeenCalledWith('/abs/path/a.jpg');
      expect(seen[seen.length - 1]).toBe('blob:fs-preview-url');
    } finally {
      URL.createObjectURL = originalCreate;
    }
  });
});
