// A saved preview goes on screen in place of the one from before the edit.
import { TestBed } from '@angular/core/testing';
import { describe, it, expect, vi } from 'vitest';
import { of } from 'rxjs';

import { LibraryCache } from './library-cache.service';
import { XmpSerializerService } from '../xmp/xmp-serializer.service';
import type { AssetId } from '../models/asset';
import { defaultAdjustmentModel } from '../models/adjustment-model';
import {
  PAST_DEBOUNCE_MS,
  encoder,
  setup,
  usePreviewPersistFakes,
} from './edit-preview-persist.service.test-helpers';

usePreviewPersistFakes();

describe('EditPreviewPersistService publishing', () => {
  for (const backend of ['hosted', 'self-hosted']) {
    it(`${backend}: the saved preview takes the place of the one from before the edit`, async () => {
      encoder.convertToBlob = async ({ type }) => new Blob(['x'], { type });
      const folder = { write: true };
      const svc = setup({ store: { backend, currentFolder: () => folder } });
      const id = 'lib:2026/a.dng' as AssetId;
      svc.schedule(id);
      await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
      await svc.whenIdle();
      const edits = TestBed.inject(XmpSerializerService).serialize(defaultAdjustmentModel());
      const { publishPreview } = TestBed.inject(LibraryCache);
      expect(publishPreview).toHaveBeenCalledExactlyOnceWith(id, expect.any(Blob), edits);
    });

    it(`${backend}: an older picture is saved, but not put back over an edit made meanwhile`, async () => {
      let model = defaultAdjustmentModel();
      const folder = { write: true };
      const edit = () => (model = { ...model, exposure: 1 });
      const putPreview = vi.fn(() => (edit(), of(undefined)));
      const writePreview = vi.fn(async () => void edit());
      encoder.convertToBlob = async ({ type }) => new Blob(['x'], { type });
      const svc = setup({
        store: { backend, currentFolder: () => folder, adjustmentFor: () => () => model },
        api: { putPreview },
        mapleCache: { writePreview },
      });
      svc.schedule('lib:2026/a.dng' as AssetId);
      await vi.advanceTimersByTimeAsync(PAST_DEBOUNCE_MS);
      await svc.whenIdle();
      expect(backend === 'hosted' ? writePreview : putPreview).toHaveBeenCalledTimes(1);
      expect(TestBed.inject(LibraryCache).publishPreview).not.toHaveBeenCalled();
    });
  }
});
