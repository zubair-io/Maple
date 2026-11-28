/**
 * `bun:ffi` binding of `maple_embedded_preview_probe` against the real native library, on DNGs
 * generated here with known preview sizes and encodings. A fake binding cannot catch the two
 * output values being read in the wrong order, which would under-reserve every DNG preview.
 */
import { afterAll, describe, expect, it } from 'bun:test';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { nativeLibAvailable, tryGetRawFfi } from './raw_ffi.ts';

const BYTE = 1;
const ASCII = 2;
const SHORT = 3;
const LONG = 4;
const RATIONAL = 5;
const SRATIONAL = 10;
const FLOAT_FORMAT = 3;
const CFA_PHOTOMETRIC = 32803;
const RGB_PHOTOMETRIC = 2;

interface Entry {
  tag: number;
  type: number;
  count: number;
  data: Buffer;
}

const shorts = (tag: number, ...values: number[]): Entry => ({
  tag,
  type: SHORT,
  count: values.length,
  data: Buffer.from(Uint16Array.from(values).buffer),
});
const longs = (tag: number, ...values: number[]): Entry => ({
  tag,
  type: LONG,
  count: values.length,
  data: Buffer.from(Uint32Array.from(values).buffer),
});
const bytes = (tag: number, ...values: number[]): Entry => ({
  tag,
  type: BYTE,
  count: values.length,
  data: Buffer.from(values),
});
const ascii = (tag: number, text: string): Entry => ({
  tag,
  type: ASCII,
  count: text.length + 1,
  data: Buffer.from(`${text}\0`),
});
const rationals = (tag: number, type: number, ...pairs: Array<[number, number]>): Entry => ({
  tag,
  type,
  count: pairs.length,
  data: Buffer.from(Int32Array.from(pairs.flat()).buffer),
});

function ifdAt(entries: Entry[], at: number): Buffer {
  const sorted = [...entries].sort((a, b) => a.tag - b.tag);
  const directoryLength = 2 + 12 * sorted.length + 4;
  const directory = Buffer.alloc(directoryLength);
  directory.writeUInt16LE(sorted.length, 0);
  const overflow: Buffer[] = [];
  let overflowAt = at + directoryLength;
  sorted.forEach((entry, index) => {
    const base = 2 + 12 * index;
    directory.writeUInt16LE(entry.tag, base);
    directory.writeUInt16LE(entry.type, base + 2);
    directory.writeUInt32LE(entry.count, base + 4);
    if (entry.data.length <= 4) {
      entry.data.copy(directory, base + 8);
    } else {
      directory.writeUInt32LE(overflowAt, base + 8);
      const padded =
        entry.data.length % 2 ? Buffer.concat([entry.data, Buffer.alloc(1)]) : entry.data;
      overflow.push(padded);
      overflowAt += padded.length;
    }
  });
  return Buffer.concat([directory, ...overflow]);
}

const identity = Array.from({ length: 9 }, (_, i): [number, number] => [i % 4 === 0 ? 1 : 0, 1]);

interface Preview {
  width: number;
  height: number;
  bits: number;
  float?: boolean;
}

function dngWithPreview(preview: Preview): Buffer {
  const rawWidth = 16;
  const rawHeight = 8;
  const rawBytes = rawWidth * rawHeight * 2;
  const previewBytes = preview.width * preview.height * 3 * (preview.bits / 8);
  const ifd0 = (rawAt: number, subAt: number) =>
    [
      longs(254, 0),
      longs(256, rawWidth),
      longs(257, rawHeight),
      shorts(258, 16),
      shorts(259, 1),
      shorts(262, CFA_PHOTOMETRIC),
      longs(273, rawAt),
      shorts(277, 1),
      longs(278, rawHeight),
      longs(279, rawBytes),
      shorts(284, 1),
      longs(330, subAt),
      shorts(33421, 2, 2),
      bytes(33422, 0, 1, 1, 2),
      bytes(50706, 1, 4, 0, 0),
      bytes(50707, 1, 0, 0, 0),
      ascii(50708, 'Maple Synthetic'),
      shorts(50714, 0),
      shorts(50717, 65535),
      rationals(50721, SRATIONAL, ...identity),
      rationals(50723, SRATIONAL, ...identity),
      rationals(50727, RATIONAL, [1, 1], [1, 1], [1, 1]),
      rationals(50728, RATIONAL, [1, 2], [1, 1], [1, 2]),
      rationals(50730, SRATIONAL, [0, 1]),
      shorts(50778, 21),
    ] satisfies Entry[];
  const subIfd = (dataAt: number) => [
    longs(254, 1),
    longs(256, preview.width),
    longs(257, preview.height),
    shorts(258, preview.bits, preview.bits, preview.bits),
    shorts(259, 1),
    shorts(262, RGB_PHOTOMETRIC),
    longs(273, dataAt),
    shorts(277, 3),
    longs(278, preview.height),
    longs(279, previewBytes),
    ...(preview.float ? [shorts(339, FLOAT_FORMAT)] : []),
  ];
  const rawAt = 8 + ifdAt(ifd0(0, 0), 8).length;
  const subAt = rawAt + rawBytes;
  const dataAt = subAt + ifdAt(subIfd(0), subAt).length;
  return Buffer.concat([
    Buffer.from([0x49, 0x49, 0x2a, 0x00, 8, 0, 0, 0]),
    ifdAt(ifd0(rawAt, subAt), 8),
    Buffer.alloc(rawBytes),
    ifdAt(subIfd(dataAt), subAt),
    Buffer.alloc(previewBytes),
  ]);
}

const probe = tryGetRawFfi()?.embeddedPreviewProbe;
const dir = mkdtempSync(path.join(tmpdir(), 'maple-probe-'));
afterAll(() => rmSync(dir, { recursive: true, force: true }));

function written(name: string, preview: Preview): string {
  const file = path.join(dir, name);
  writeFileSync(file, dngWithPreview(preview));
  return file;
}

describe.skipIf(!nativeLibAvailable() || !probe)('maple_embedded_preview_probe binding', () => {
  it('returns the preview size first and the decode path second', () => {
    expect(probe!(written('a.dng', { width: 400, height: 300, bits: 8 }))).toEqual({
      pixels: 120_000,
      path: 'int8',
    });
  });

  it('tells the encodings apart', () => {
    expect(probe!(written('b.dng', { width: 500, height: 300, bits: 16 }))).toEqual({
      pixels: 150_000,
      path: 'int16',
    });
    expect(probe!(written('c.dng', { width: 600, height: 300, bits: 32, float: true }))).toEqual({
      pixels: 180_000,
      path: 'float',
    });
  });

  it('reports a file it cannot read as unknown', () => {
    expect(probe!(path.join(dir, 'missing.dng'))).toBeNull();
    const garbage = path.join(dir, 'garbage.dng');
    writeFileSync(garbage, 'not a raw file');
    expect(probe!(garbage)).toBeNull();
  });
});
