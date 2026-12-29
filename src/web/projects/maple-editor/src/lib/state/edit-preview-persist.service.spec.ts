// Edit-time preview persistence across Hosted and Self-Hosted backends.
import { TestBed } from '@angular/core/testing';
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { Observable, of } from 'rxjs';

import { EditPreviewPersistService } from './edit-preview-persist.service';
import { LibraryStore } from './library-store.service';
import { LibraryCache } from './library-cache.service';
import { MapleCacheService } from '../maple-cache/maple-cache.service';
import { hostedSidecarFingerprint } from '../maple-cache/hosted-sidecar-fingerprint';
import { SERVER_WORKSPACE_PERSISTENCE } from '../workspace/workspace-persistence';
import { RawPipelineService } from '../raw-pipeline/raw-pipeline.service';
import { XmpSerializerService } from '../xmp/xmp-serializer.service';
import { XmpParserService } from '../xmp/xmp-parser.service';
import { XmpStoreService } from '../xmp/xmp-store.service';
import { HostedSidecarFreshnessService } from '../xmp/hosted-sidecar-freshness.service';
import type { Asset, AssetId } from '../models/asset';
import type { DecodedImage } from '../raw-pipeline/raw-pipeline.types';
import { defaultAdjustmentModel } from '../models/adjustment-model';

const PAST_DEBOUNCE_MS = 2100;
const settle = (): Promise<void> => Promise.resolve().then(() => Promise.resolve());
const canonicalDefaultXmp = new XmpSerializerService().serialize(defaultAdjustmentModel());
class FakeCtx {
  drawImage(): void {}
}
class FakeOffscreenCanvas {
  width: number;
  height: number;
  constructor(width = 0, height = 0) {
    this.width = width;
    this.height = height;
  }
  getContext(): FakeCtx {
    return new FakeCtx();
  }
  convertToBlob(opts: { type: string; quality?: number }): Promise<Blob> {
    return convertToBlobImpl(opts);
  }
}
let convertToBlobImpl: (opts: { type: string; quality?: number }) => Promise<Blob>;

const rawAsset = (filename = 'a.dng') => ({ filename }) as unknown as Asset;
const fakeDecodedImage = (): DecodedImage => ({
  width: 32,
  height: 24,
  rgb: new Uint8Array(32 * 24 * 3),
  asShotTemperature: 6500,
  asShotTint: 0,
});

interface Setup {
  variantId?: () => string;
  store?: Record<string, unknown>;
  cache?: Record<string, unknown>;
  mapleCache?: Record<string, unknown>;
  api?: Record<string, unknown>;
  pipeline?: Record<string, unknown>;
  sidecarFreshness?: Record<string, unknown>;
}

function setup(opts: Setup = {}) {
  const variantId = opts.variantId ?? (() => 'primary');
  const api = {
    putPreview: vi.fn((_path: string, _body: Blob, _contentType: string) => of(undefined)),
    ...opts.api,
  } as {
    putPreview: (path: string, body: Blob, contentType: string) => Observable<unknown>;
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      EditPreviewPersistService,
      {
        provide: LibraryStore,
        useValue: {
          findAsset: () => rawAsset(),
          adjustmentFor: () => () => defaultAdjustmentModel(),
          backend: 'self-hosted',
          absPathFor: () => '/lib/2026/a.dng',
          currentFolder: () => null,
          workflowVariants: { variantFor: variantId },
          ...opts.store,
        },
      },
      {
        provide: LibraryCache,
        useValue: {
          bytesFor: () => new Uint8Array([1, 2, 3]),
          bytesForAsset: vi.fn(async () => new Uint8Array([1, 2, 3])),
          hostedBytes: {
            snapshotFor: vi.fn(async () => ({
              bytes: new Uint8Array([1, 2, 3]),
              source: { size: 3, lastModified: 1234 },
            })),
            identityFor: vi.fn(async () => ({ size: 3, lastModified: 1234 })),
          },
          publishPreview: vi.fn(),
          ...opts.cache,
        },
      },
      {
        provide: MapleCacheService,
        useValue: { writePreview: vi.fn(async () => {}), ...opts.mapleCache },
      },
      {
        provide: SERVER_WORKSPACE_PERSISTENCE,
        useValue: {
          writePreview: (path: string, bytes: Blob, contentType: 'image/avif' | 'image/jpeg') =>
            api.putPreview(path, bytes, contentType) as Observable<void>,
        },
      },
      {
        provide: RawPipelineService,
        useValue: { decode: vi.fn(async () => fakeDecodedImage()), ...opts.pipeline },
      },
      XmpSerializerService,
      XmpParserService,
      {
        provide: XmpStoreService,
        useValue: {
          bindingFor: () => ({ variantId: variantId(), filename: 'a.xmp' }),
        },
      },
      {
        provide: HostedSidecarFreshnessService,
        useValue: {
          readCurrent: vi.fn(async () => canonicalDefaultXmp),
          assertUnchanged: vi.fn(),
          ...opts.sidecarFreshness,
        },
      },
    ],
  });
  return TestBed.inject(EditPreviewPersistService);
}

// `imageDataToBitmap` constructs a real `ImageData` before handing it to
// `createImageBitmap` — jsdom has neither (see `image-utils.spec.ts`'s
// identical fake for why both need stubbing).
class FakeImageData {
  constructor(
    public data: Uint8ClampedArray,
    public width: number,
    public height: number,
  ) {}
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('OffscreenCanvas', FakeOffscreenCanvas);
  vi.stubGlobal('ImageData', FakeImageData);
  vi.stubGlobal(
    'createImageBitmap',
    vi.fn(async () => ({ width: 32, height: 24, close: () => {} })),
  );
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('EditPreviewPersistService — write policy (idle debounce, not per-tick)', () => {
  it('schedule() does not persist immediately — only after the idle debounce elapses', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const api = { putPreview: vi.fn(() => of(undefined)) };
    const svc = setup({ api });

    svc.schedule('a' as AssetId);
    await settle();
    expect(api.putPreview).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    expect(api.putPreview).toHaveBeenCalledTimes(1);
  });

  it('re-scheduling before the debounce elapses coalesces into ONE persist, not per-tick', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const decode = vi.fn(async () => fakeDecodedImage());
    const svc = setup({ pipeline: { decode } });

    // Five "slider ticks" in quick succession, each re-arming the timer.
    for (let i = 0; i < 5; i++) {
      svc.schedule('a' as AssetId);
      await vi.advanceTimersByTimeAsync(200);
    }
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(decode).toHaveBeenCalledTimes(1);
  });

  it('flushAll() fires immediately without waiting out the remaining debounce', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const api = { putPreview: vi.fn(() => of(undefined)) };
    const svc = setup({ api });

    svc.schedule('a' as AssetId);
    svc.flushAll();
    // Drain the decode → encode → write chain immediately under fake timers.
    await vi.advanceTimersByTimeAsync(0);

    expect(api.putPreview).toHaveBeenCalledTimes(1);

    // The debounce timer was cleared by flushAll — letting it elapse must
    // NOT trigger a second persist.
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    expect(api.putPreview).toHaveBeenCalledTimes(1);
  });
});

describe('EditPreviewPersistService — non-RAW persistence (#3048)', () => {
  // Self Hosted reads persisted non-RAW previews; Hosted's resolver skips them.

  it('self-hosted: non-RAW asset decodes and PUTs to the SAME target a RAW asset would', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const decode = vi.fn(async (_bytes: Uint8Array, _ext: string, _xmp?: string) =>
      fakeDecodedImage(),
    );
    const api = {
      putPreview: vi.fn((_path: string, _body: Blob, _contentType: string) => of(undefined)),
    };
    const svc = setup({
      store: {
        findAsset: () => rawAsset('a.jpg'),
        backend: 'self-hosted',
        absPathFor: () => '/lib/2026/a.jpg',
      },
      pipeline: { decode },
      api,
    });

    svc.schedule('a' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    // Same decode() call shape as the RAW path (bytes, ext, xmp, preview
    // size, full-quality) — only `ext` differs ('jpg' vs 'dng').
    expect(decode).toHaveBeenCalledTimes(1);
    expect(decode.mock.calls[0][1]).toBe('jpg');
    // Same PUT target a RAW asset at this path would resolve to — the write
    // path (`_persistServerBacked` / `PUT /api/preview`) is keyed on the
    // asset's absolute path, not its extension.
    expect(api.putPreview).toHaveBeenCalledTimes(1);
    const [path, body, contentType] = api.putPreview.mock.calls[0];
    expect(path).toBe('/lib/2026/a.jpg');
    expect(body.type).toBe('image/avif');
    expect(contentType).toBe('image/avif');
    // The one on screen from before the edit gives way to it.
    const edits = TestBed.inject(XmpSerializerService).serialize(defaultAdjustmentModel());
    expect(TestBed.inject(LibraryCache).publishPreview).toHaveBeenCalledWith('a', body, edits);
  });

  it('hosted: non-RAW asset stays gated — the narrowed branch never decodes or writes', async () => {
    const decode = vi.fn();
    const writePreview = vi.fn();
    const folder = { write: true };
    const svc = setup({
      store: { findAsset: () => rawAsset('a.jpg'), backend: 'hosted', currentFolder: () => folder },
      pipeline: { decode },
      mapleCache: { writePreview },
    });

    // A writable location still cannot make a Hosted non-RAW cache useful.
    svc.schedule('lib:2026/a.jpg' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(decode).not.toHaveBeenCalled();
    expect(writePreview).not.toHaveBeenCalled();
  });

  it('hosted single-file session (no folder handle, non-addressable id): non-RAW also no-ops', async () => {
    // A single-file workspace has no writable folder or addressable asset id.
    const decode = vi.fn();
    const writePreview = vi.fn();
    const svc = setup({
      store: {
        findAsset: () => rawAsset('a.jpg'),
        backend: 'hosted',
        currentFolder: () => null,
      },
      pipeline: { decode },
      mapleCache: { writePreview },
    });

    svc.schedule('9f2c9b1e-not-addressable' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(decode).not.toHaveBeenCalled();
    expect(writePreview).not.toHaveBeenCalled();
  });

  it('unknown asset (store has no record): never decodes or writes', async () => {
    const decode = vi.fn();
    const svc = setup({ store: { findAsset: () => undefined }, pipeline: { decode } });

    svc.schedule('missing' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(decode).not.toHaveBeenCalled();
  });
});

describe('EditPreviewPersistService — server-backed (Self-Hosted)', () => {
  it('encodes genuine AVIF and PUTs it when this browser can encode AVIF', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const api = {
      putPreview: vi.fn((_path: string, _body: Blob, _contentType: string) => of(undefined)),
    };
    const svc = setup({ store: { backend: 'self-hosted' }, api });

    svc.schedule('a' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(api.putPreview).toHaveBeenCalledTimes(1);
    const [path, body, contentType] = api.putPreview.mock.calls[0];
    expect(path).toBe('/lib/2026/a.dng');
    expect(body.type).toBe('image/avif');
    expect(contentType).toBe('image/avif');
  });

  it('falls back to a JPEG PUT when this browser cannot genuinely encode AVIF (#2018 — never deferred here)', async () => {
    // Silent substitution: the fake "encoder" returns PNG for an AVIF
    // request — the #2010 Chrome-148 reality `canEncodeAvif()` detects.
    convertToBlobImpl = async ({ type }) =>
      new Blob(['x'], { type: type === 'image/avif' ? 'image/png' : type });
    const api = {
      putPreview: vi.fn((_path: string, _body: Blob, _contentType: string) => of(undefined)),
    };
    const svc = setup({ store: { backend: 'self-hosted' }, api });

    svc.schedule('a' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(api.putPreview).toHaveBeenCalledTimes(1);
    const [, body, contentType] = api.putPreview.mock.calls[0];
    expect(body.type).toBe('image/jpeg');
    expect(contentType).toBe('image/jpeg');
  });

  it('no known on-disk path yet: no-ops without calling putPreview', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const api = { putPreview: vi.fn(() => of(undefined)) };
    const svc = setup({ store: { backend: 'self-hosted', absPathFor: () => undefined }, api });

    svc.schedule('a' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(api.putPreview).not.toHaveBeenCalled();
  });
});

describe('EditPreviewPersistService — Hosted (File System Access folder handle)', () => {
  it('recovers from a sidecar read error and conflict before caching an unedited RAW', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const folder = { write: true };
    const writePreview = vi.fn(async () => {});
    const assertUnchanged = vi.fn().mockImplementationOnce(() => {
      throw new Error('external edit');
    });
    const readCurrent = vi
      .fn(async () => null)
      .mockRejectedValueOnce(new Error('permission revoked'));
    const svc = setup({
      store: { backend: 'hosted', currentFolder: () => folder },
      mapleCache: { writePreview },
      sidecarFreshness: { readCurrent, assertUnchanged },
    });
    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    await svc.whenIdle();
    expect(writePreview).not.toHaveBeenCalled();
    expect(assertUnchanged).not.toHaveBeenCalled();
    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    await svc.whenIdle();
    expect(writePreview).not.toHaveBeenCalled();
    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    await svc.whenIdle();
    expect(assertUnchanged).toHaveBeenCalledWith(folder, '2026/a.xmp', null);
    expect(writePreview).toHaveBeenCalledWith(
      folder,
      '2026',
      'a.dng',
      expect.any(Blob),
      { size: 3, lastModified: 1234 },
      'absent',
    );
  });

  it('does not cache unsaved edits as an absent-sidecar preview', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const writePreview = vi.fn();
    const folder = { write: true };
    const svc = setup({
      store: {
        backend: 'hosted',
        currentFolder: () => folder,
        adjustmentFor: () => () => ({ ...defaultAdjustmentModel(), exposure: 1 }),
      },
      mapleCache: { writePreview },
      sidecarFreshness: { readCurrent: vi.fn(async () => null) },
    });

    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    await svc.whenIdle();

    expect(writePreview).not.toHaveBeenCalled();
  });

  it('writes genuine AVIF via MapleCacheService when the folder is writable and the id resolves', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const writePreview = vi.fn(
      async (_folder: unknown, _dir: string, _filename: string, _blob: Blob) => {},
    );
    const folder = { write: true };
    const svc = setup({
      store: { backend: 'hosted', currentFolder: () => folder },
      mapleCache: { writePreview },
    });

    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    await svc.whenIdle();

    expect(writePreview).toHaveBeenCalledTimes(1);
    expect(writePreview).toHaveBeenCalledWith(
      folder,
      '2026',
      'a.dng',
      expect.any(Blob),
      {
        size: 3,
        lastModified: 1234,
      },
      await hostedSidecarFingerprint(canonicalDefaultXmp),
    );
    const written = writePreview.mock.calls[0][3];
    expect(written.type).toBe('image/avif');
  });

  it('browser cannot genuinely encode AVIF: writes a JPEG with source identity', async () => {
    convertToBlobImpl = async ({ type }) =>
      new Blob(['x'], { type: type === 'image/avif' ? 'image/png' : type });
    const writePreview = vi.fn();
    const folder = { write: true };
    const svc = setup({
      store: { backend: 'hosted', currentFolder: () => folder },
      mapleCache: { writePreview },
    });

    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
    await svc.whenIdle();

    expect(writePreview).toHaveBeenCalledWith(
      expect.anything(),
      '2026',
      'a.dng',
      expect.any(Blob),
      { size: 3, lastModified: 1234 },
      await hostedSidecarFingerprint(canonicalDefaultXmp),
    );
    expect(writePreview.mock.calls[0][3].type).toBe('image/jpeg');
  });

  it('does not publish old developed pixels when the RAW is replaced during decode', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const writePreview = vi.fn();
    const snapshotFor = vi.fn(async () => ({
      bytes: new Uint8Array([1, 2, 3]),
      source: { size: 3, lastModified: 100 },
    }));
    const identityFor = vi.fn(async () => ({ size: 4, lastModified: 200 }));
    const folder = { write: true };
    const svc = setup({
      store: { backend: 'hosted', currentFolder: () => folder },
      cache: { hostedBytes: { snapshotFor, identityFor } },
      mapleCache: { writePreview },
    });

    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(snapshotFor).toHaveBeenCalledTimes(1);
    expect(identityFor).toHaveBeenCalledTimes(1);
    expect(writePreview).not.toHaveBeenCalled();
  });

  it('read-only folder: writes nothing', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const writePreview = vi.fn();
    const svc = setup({
      store: { backend: 'hosted', currentFolder: () => ({ write: false }) },
      mapleCache: { writePreview },
    });

    svc.schedule('lib:2026/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(writePreview).not.toHaveBeenCalled();
  });

  it('no addressable folder location (e.g. an imported asset id): writes nothing', async () => {
    convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
    const writePreview = vi.fn();
    const svc = setup({
      store: { backend: 'hosted', currentFolder: () => ({ write: true }) },
      mapleCache: { writePreview },
    });

    svc.schedule('fs:/abs/path/a.dng' as AssetId);
    await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);

    expect(writePreview).not.toHaveBeenCalled();
  });
});

describe('EditPreviewPersistService — failure isolation', () => {
  it('a decode failure is caught and logged, never thrown to the caller', async () => {
    const decode = vi.fn(async () => {
      throw new Error('boom');
    });
    const svc = setup({ pipeline: { decode } });
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      svc.schedule('a' as AssetId);
      await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
      expect(warnSpy).toHaveBeenCalled();
    } finally {
      warnSpy.mockRestore();
    }
  });
});

describe('an edit made while the preview is written', () => {
  for (const backend of ['hosted', 'self-hosted'])
    it(`${backend}: the older picture is saved, but not put back on screen`, async () => {
      let model = defaultAdjustmentModel();
      const folder = { write: true };
      const edit = () => (model = { ...model, exposure: 1 });
      const putPreview = vi.fn(() => (edit(), of(undefined)));
      const writePreview = vi.fn(async () => void edit());
      convertToBlobImpl = async ({ type }) => new Blob(['x'], { type });
      const svc = setup({
        store: { backend, currentFolder: () => folder, adjustmentFor: () => () => model },
        api: { putPreview },
        mapleCache: { writePreview },
      });
      svc.schedule('lib:2026/a.dng');
      await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
      await svc.whenIdle();
      expect(backend === 'hosted' ? writePreview : putPreview).toHaveBeenCalledTimes(1);
      expect(TestBed.inject(LibraryCache).publishPreview).not.toHaveBeenCalled();
    });
});

describe('selected variants never replace the canonical primary preview (#4063)', () => {
  for (const backend of ['hosted', 'self-hosted']) {
    for (const changeAt of ['before-decode', 'during-decode', 'during-encode']) {
      it(`${backend}: refuses primary publication after selection changes ${changeAt}`, async () => {
        let selected = changeAt === 'before-decode' ? 'named' : 'primary';
        const folder = { write: true };
        const putPreview = vi.fn(() => of(undefined));
        const writePreview = vi.fn(async () => {});
        const decode = vi.fn(async () => {
          if (changeAt === 'during-decode') selected = 'named';
          return fakeDecodedImage();
        });
        convertToBlobImpl = async ({ type }) => {
          if (changeAt === 'during-encode') selected = 'named';
          return new Blob(['x'], { type });
        };
        const svc = setup({
          variantId: () => selected,
          store: { backend, currentFolder: () => folder },
          api: { putPreview },
          mapleCache: { writePreview },
          pipeline: { decode },
        });
        svc.schedule('lib:2026/a.dng');
        await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
        expect(decode).toHaveBeenCalledTimes(changeAt === 'before-decode' ? 0 : 1);
        expect(putPreview).not.toHaveBeenCalled();
        expect(writePreview).not.toHaveBeenCalled();
      });
    }
  }
});
