import type { ByteRangeReader } from '../addressing/exif-capture-dates';

const RAF_MAGIC = 'FUJIFILMCCD-RAW';
const JPEG_EXTENT_AT = 84;

/** The JPEG inside a Fujifilm RAF, which carries the photo's EXIF; any other
 * file is returned as it is. */
export async function rafJpegOrWhole(reader: ByteRangeReader): Promise<ByteRangeReader> {
  const head = await reader.read(0, JPEG_EXTENT_AT + 8);
  const magic = new TextDecoder('latin1').decode(head.subarray(0, RAF_MAGIC.length));
  if (magic !== RAF_MAGIC || head.length < JPEG_EXTENT_AT + 8) return reader;
  const view = new DataView(head.buffer, head.byteOffset, head.byteLength);
  const base = view.getUint32(JPEG_EXTENT_AT);
  const size = Math.min(view.getUint32(JPEG_EXTENT_AT + 4), Math.max(0, reader.size - base));
  return {
    size,
    read: (offset, length) =>
      reader.read(base + offset, Math.max(0, Math.min(length, size - offset))),
  };
}
