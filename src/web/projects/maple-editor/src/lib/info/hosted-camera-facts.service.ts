import { Injectable, inject } from '@angular/core';
import { blobReader, type ByteRangeReader } from '../addressing/exif-capture-dates';
import { ExifReaderService } from '../addressing/exif-reader.service';
import type { Asset, AssetId } from '../models/asset';
import { LibraryCache } from '../state/library-cache.service';
import { LibraryStateService } from '../state/library-state.service';
import { rafJpegOrWhole } from '../state/raf-embedded-jpeg';
import { HOSTED_INFO_EXIF_TAGS, hostedInfoFields } from './hosted-info-exif';

/** A JPEG's EXIF sits in one segment of at most 64 KB near its start. */
const JPEG_HEAD_BYTES = 256 * 1024;

/** Camera, lens and exposure of one Hosted photo, from its own EXIF. A photo
 * in a folder is read from its file's header, not from the whole RAW. */
@Injectable({ providedIn: 'root' })
export class HostedCameraFacts {
  private readonly cache = inject(LibraryCache);
  private readonly state = inject(LibraryStateService);
  private readonly exif = inject(ExifReaderService);

  /** Rejects when the file can't be read or carries no EXIF the reader knows. */
  // fallow-ignore-next-line unused-class-member
  async read(id: AssetId): Promise<Partial<Asset>> {
    const file = await this.cache.fileHandles.get(id)?.getFile();
    const source = file ?? (await this.state.bytesForAsset(id));
    const whole = source instanceof Uint8Array ? bytesReader(source) : blobReader(source);
    const photo = await rafJpegOrWhole(whole);
    const data = photo === whole ? source : await photo.read(0, JPEG_HEAD_BYTES);
    return hostedInfoFields(await this.exif.parse(data, HOSTED_INFO_EXIF_TAGS, true));
  }
}

function bytesReader(bytes: Uint8Array): ByteRangeReader {
  return {
    size: bytes.byteLength,
    read: async (offset, length) => bytes.slice(offset, offset + length),
  };
}
