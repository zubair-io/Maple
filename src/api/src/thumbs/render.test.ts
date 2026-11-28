import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { readFile, mkdtemp, rm, stat, writeFile } from 'node:fs/promises';
import * as os from 'node:os';
import * as path from 'node:path';
import { maple } from 'maple';
import { writePsdBuffer } from 'ag-psd';
import { solidPng, solidRgb } from '../test-support/synth-image.ts';
import { renderImageThumbToFile, renderHeicThumbToFile } from './render.ts';

// `import.meta.dir` is src/api/src/thumbs; fixture lives under src/api/tests/fixtures.
const FIXTURE_HEIC = path.resolve(import.meta.dir, '..', '..', 'tests', 'fixtures', 'sample.heic');
const FIXTURE_HDR = path.resolve(import.meta.dir, '..', '..', 'tests', 'fixtures', 'sample.hdr');

/** Same synthetic-PSD builder as `psd-hdr-decode.test.ts` — duplicated rather
 * than imported since it's a 15-line test fixture helper, not shared
 * production code. */
function buildSyntheticPsd(width: number, height: number, rgba: [number, number, number, number]) {
  const data = new Uint8Array(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    data[i * 4 + 0] = rgba[0];
    data[i * 4 + 1] = rgba[1];
    data[i * 4 + 2] = rgba[2];
    data[i * 4 + 3] = rgba[3];
  }
  const psd = { width, height, imageData: { data, width, height }, children: [] };
  return new Uint8Array(writePsdBuffer(psd as never, { generateThumbnail: false }));
}

/** A synthetic uncompressed TIFF, built via Maple's own raw-pixel → TIFF
 * encode path rather than a disk fixture or the previous bitmap library's
 * synthetic-image helper. */
function solidTiff(width: number, height: number, rgb: [number, number, number]): Promise<Buffer> {
  return maple(solidRgb(width, height, rgb))
    .toFormat('tiff')
    .toBuffer();
}

async function fixturePresent(p: string): Promise<boolean> {
  try {
    await stat(p);
    return true;
  } catch {
    return false;
  }
}

describe('renderImageThumbToFile', () => {
  let dir: string;
  beforeEach(async () => {
    dir = await mkdtemp(path.join(os.tmpdir(), 'render-'));
  });
  afterEach(async () => {
    await rm(dir, { recursive: true, force: true });
  });

  it('quality parameter reaches the AVIF encoder — different quality → different bytes', async () => {
    // Guards that req.quality from the IPC message actually flows through to
    // the encoder; if it were silently ignored, both renders would be identical.
    const src = path.join(dir, 'q.png');
    const hi = path.join(dir, 'hi.avif');
    const lo = path.join(dir, 'lo.avif');
    await writeFile(src, await solidPng(64, 64, [100, 150, 200]));

    await renderImageThumbToFile(src, hi, 64, 'png', 95);
    await renderImageThumbToFile(src, lo, 64, 'png', 20);

    const hiBytes = await readFile(hi);
    const loBytes = await readFile(lo);
    // High quality → larger file; low quality → smaller. Different bytes.
    expect(hiBytes.length).toBeGreaterThan(loBytes.length);
    expect(hiBytes.equals(loBytes)).toBe(false);
  });

  it('encodes the 512 px thumbnail tier at effort 1 and larger renders at effort 4 (#6228)', async () => {
    const src = path.join(dir, 'speed.png');
    const width = 600;
    const height = 400;
    const data = Uint8Array.from({ length: width * height * 3 }, (_, i) => (i * 37) ^ (i >> 5));
    const png = await maple({ data, width, height, channels: 3 }).toFormat('png').toBuffer();
    await writeFile(src, png);
    const expected = (sizePx: number, effort: number) =>
      maple(src)
        .rotate()
        .resize({ width: sizePx, height: sizePx, fit: 'inside', withoutEnlargement: true })
        .toFormat('avif', { quality: 55, effort })
        .toBuffer();

    const thumb = path.join(dir, 'thumb.avif');
    const preview = path.join(dir, 'preview.avif');
    await renderImageThumbToFile(src, thumb, 512, 'png');
    await renderImageThumbToFile(src, preview, 1280, 'png');

    expect((await readFile(thumb)).equals(await expected(512, 1))).toBe(true);
    expect((await readFile(preview)).equals(await expected(1280, 4))).toBe(true);
    expect((await expected(512, 1)).equals(await expected(512, 4))).toBe(false);
  });

  it('crops a bitmap original to its sidecar crop when asked, and only then (#5608)', async () => {
    const src = path.join(dir, 'pano.png');
    const left = solidRgb(40, 20, [255, 0, 0]);
    const wide = new Uint8Array(40 * 20 * 3);
    for (let y = 0; y < 20; y++) {
      for (let x = 0; x < 40; x++) wide.set(x < 20 ? [255, 0, 0] : [0, 0, 255], (y * 40 + x) * 3);
    }
    expect(left.data.length).toBe(wide.length);
    await writeFile(
      src,
      await maple({ data: wide, width: 40, height: 20, channels: 3 }).toFormat('png').toBuffer(),
    );
    await writeFile(
      path.join(dir, 'pano.xmp'),
      '<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:HasCrop="True" crs:CropLeft="0.500000" crs:CropTop="0.000000" crs:CropRight="1.000000" crs:CropBottom="1.000000"/></rdf:RDF></x:xmpmeta>',
    );
    const whole = path.join(dir, 'whole.avif');
    const cropped = path.join(dir, 'cropped.avif');

    await renderImageThumbToFile(src, whole, 64, 'png');
    await renderImageThumbToFile(src, cropped, 64, 'png', 60, true);

    const wholeMeta = await maple(whole).metadata();
    const croppedMeta = await maple(cropped).metadata();
    expect([wholeMeta.width, wholeMeta.height]).toEqual([40, 20]);
    expect([croppedMeta.width, croppedMeta.height]).toEqual([20, 20]);
    const { data } = await maple(cropped).toRaw();
    expect(data[2]).toBeGreaterThan(200);
    expect(data[0]).toBeLessThan(60);
  });

  it('renders an uncompressed TIFF down to a bounded AVIF thumb', async () => {
    // Pipeline smoke test against the real Maple decoder: a TIFF in, a
    // size-bounded AVIF out. Guards the decode → rotate → resize → encode
    // chain itself (the options guard below can't catch a broken pipeline).
    const src = path.join(dir, 'x.tif');
    const out = path.join(dir, 'x_1280.avif');
    await writeFile(src, await solidTiff(2048, 1536, [120, 80, 40]));

    const ok = await renderImageThumbToFile(src, out, 1280, 'tif');
    expect(ok).toBe(true);

    const meta = await maple(out).metadata();
    expect(meta.format).toBe('heif');
    expect(Math.max(meta.width, meta.height)).toBeLessThanOrEqual(1280);
  });

  it('dispatches PSD through the ag-psd decode branch to a bounded AVIF thumb', async () => {
    const src = path.join(dir, 'x.psd');
    const out = path.join(dir, 'x_256.avif');
    await writeFile(src, buildSyntheticPsd(64, 48, [200, 60, 30, 255]));

    const ok = await renderImageThumbToFile(src, out, 256, 'psd');
    expect(ok).toBe(true);

    const meta = await maple(out).metadata();
    expect(meta.format).toBe('heif');
    expect(Math.max(meta.width, meta.height)).toBeLessThanOrEqual(256);
  });

  it('dispatches HDR through the tone-mapping decode branch to a bounded AVIF thumb (fixture-gated)', async () => {
    if (!(await fixturePresent(FIXTURE_HDR))) return; // fixture missing → soft pass
    const out = path.join(dir, 'hdr_256.avif');

    const ok = await renderImageThumbToFile(FIXTURE_HDR, out, 256, 'hdr');
    expect(ok).toBe(true);

    const meta = await maple(out).metadata();
    expect(meta.format).toBe('heif');
    expect(Math.max(meta.width, meta.height)).toBeLessThanOrEqual(256);
  });
});

describe('renderImageThumbToFile — HEIC parity', () => {
  let dir: string;
  beforeEach(async () => {
    dir = await mkdtemp(path.join(os.tmpdir(), 'render-heic-'));
  });
  afterEach(async () => {
    await rm(dir, { recursive: true, force: true });
  });

  // render.ts owns the HEIC chain directly (no Worker-thread indirection):
  // the generic `ext === 'heic'` dispatch through `renderImageThumbToFile`
  // must reach the exact same `renderHeicThumbToFile` chain a direct call
  // does. Guards the dispatch itself, not the codec — both calls go through
  // production code, so this is a smoke test on wiring, not a duplicate of
  // the codec-level "writes a valid AVIF" test below.
  it('dispatch through renderImageThumbToFile matches a direct renderHeicThumbToFile call (fixture-gated)', async () => {
    if (!(await fixturePresent(FIXTURE_HEIC))) return; // fixture missing → soft pass

    const viaDispatch = path.join(dir, 'via-dispatch.avif');
    const viaDirect = path.join(dir, 'via-direct.avif');

    const ok = await renderImageThumbToFile(FIXTURE_HEIC, viaDispatch, 48, 'heic');
    expect(ok).toBe(true);
    await renderHeicThumbToFile(FIXTURE_HEIC, viaDirect, 48);

    // Same input, same size, same (default) quality → both calls must land on
    // literally identical output bytes, not just matching dimensions. Byte
    // equality is the stronger guarantee that dispatch really reaches the
    // same chain, not a lookalike one that happens to produce the same size.
    const dispatchBytes = await readFile(viaDispatch);
    const directBytes = await readFile(viaDirect);
    const dispatchMeta = await maple(viaDispatch).metadata();
    expect(dispatchMeta.format).toBe('heif');
    expect(dispatchBytes.equals(directBytes)).toBe(true);
  });

  it('renderHeicThumbToFile writes a valid AVIF (fixture-gated)', async () => {
    if (!(await fixturePresent(FIXTURE_HEIC))) return;

    const out = path.join(dir, 'heic.avif');
    await renderHeicThumbToFile(FIXTURE_HEIC, out, 48);
    const meta = await maple(out).metadata();
    expect(meta.format).toBe('heif');
    expect(Math.max(meta.width, meta.height)).toBeLessThanOrEqual(48);
  });
});
