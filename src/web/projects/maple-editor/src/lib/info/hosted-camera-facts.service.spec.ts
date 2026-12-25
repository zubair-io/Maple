import { TestBed } from '@angular/core/testing';
import { expect, it, vi } from 'vitest';
import { ExifReaderService } from '../addressing/exif-reader.service';
import { LibraryCache } from '../state/library-cache.service';
import { LibraryStateService } from '../state/library-state.service';
import { HostedCameraFacts } from './hosted-camera-facts.service';

function setup(file: File | null) {
  const parse = vi.fn().mockResolvedValue({ Model: 'X-T5', FNumber: 8 });
  const bytesForAsset = vi.fn().mockResolvedValue(new Uint8Array([1, 2, 3]));
  const fileHandles = new Map(file ? [['photo', { getFile: async () => file }]] : []);
  TestBed.configureTestingModule({
    providers: [
      { provide: LibraryCache, useValue: { fileHandles } },
      { provide: LibraryStateService, useValue: { bytesForAsset } },
      { provide: ExifReaderService, useValue: { parse } },
    ],
  });
  return { facts: TestBed.inject(HostedCameraFacts), parse, bytesForAsset };
}

it("hands the reader the folder's file, without loading the RAW", async () => {
  const file = new File([new Uint8Array(200)], 'a.dng');
  const { facts, parse, bytesForAsset } = setup(file);
  expect(await facts.read('photo')).toEqual({ camera: 'X-T5', aperture: 'f/8' });
  expect(parse.mock.calls[0][0]).toBe(file);
  expect(bytesForAsset).not.toHaveBeenCalled();
});

it('reads a Fujifilm RAF from the JPEG inside it', async () => {
  const raf = new Uint8Array(200);
  raf.set(new TextEncoder().encode('FUJIFILMCCD-RAW'));
  new DataView(raf.buffer).setUint32(84, 100);
  new DataView(raf.buffer).setUint32(88, 4);
  raf.set([0xff, 0xd8, 0xff, 0xe1], 100);
  const { facts, parse } = setup(new File([raf], 'a.raf'));
  await facts.read('photo');
  expect([...parse.mock.calls[0][0]]).toEqual([0xff, 0xd8, 0xff, 0xe1]);
});

it('falls back to the bytes of a photo that has no file', async () => {
  const { facts, parse } = setup(null);
  await facts.read('photo');
  expect(parse.mock.calls[0][0]).toEqual(new Uint8Array([1, 2, 3]));
});
