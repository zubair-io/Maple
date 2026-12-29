// Shared test-only support for the edit-preview-persist specs: the service over fake
// Hosted and Self-Hosted backends, and an image encoder each test can set.
import { TestBed } from '@angular/core/testing';
import { vi, beforeEach, afterEach } from 'vitest';
import { Observable, of } from 'rxjs';

import { EditPreviewPersistService } from './edit-preview-persist.service';
import { LibraryStore } from './library-store.service';
import { LibraryCache } from './library-cache.service';
import { MapleCacheService } from '../maple-cache/maple-cache.service';
import { SERVER_WORKSPACE_PERSISTENCE } from '../workspace/workspace-persistence';
import { RawPipelineService } from '../raw-pipeline/raw-pipeline.service';
import { XmpSerializerService } from '../xmp/xmp-serializer.service';
import { XmpParserService } from '../xmp/xmp-parser.service';
import { XmpStoreService } from '../xmp/xmp-store.service';
import { HostedSidecarFreshnessService } from '../xmp/hosted-sidecar-freshness.service';
import type { Asset } from '../models/asset';
import type { DecodedImage } from '../raw-pipeline/raw-pipeline.types';
import { defaultAdjustmentModel } from '../models/adjustment-model';

export const PAST_DEBOUNCE_MS = 2100;
export const canonicalDefaultXmp = new XmpSerializerService().serialize(defaultAdjustmentModel());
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
    return encoder.convertToBlob(opts);
  }
}
/** What the fake browser's image encoder does; each test sets its own. */
export const encoder = {
  convertToBlob: async ({ type }: { type: string; quality?: number }): Promise<Blob> =>
    new Blob(['x'], { type }),
};

export const rawAsset = (filename = 'a.dng') => ({ filename }) as unknown as Asset;
export const fakeDecodedImage = (): DecodedImage => ({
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

export function setup(opts: Setup = {}) {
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

/** Fake timers and the browser's image classes, around every test of the calling spec. */
export function usePreviewPersistFakes(): void {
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
}
