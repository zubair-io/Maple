import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { Elysia } from 'elysia';
import {
  copyFile,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  realpath,
  rm,
  stat,
  writeFile,
} from '../fs/mirrored.ts';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { maple } from 'maple';
import { DEFAULT_EXPORT_RECIPE } from '../generated/export-recipe.generated.ts';
import { ffiPool } from '../ffi/ffi-pool.ts';
import { cachePathFor, resolveThumbPath, xmpSidecarPath } from '../fs/xmp.ts';
import { legacyDerivativePath } from '../fs/legacy-derivative.ts';
import { thumbRoutes } from '../routes/library/thumb.ts';
import { previewRoutes } from '../routes/library/preview.ts';
import { registerLibrary, seedRouteAsset } from '../../tests/helpers/assets-route-fixtures.ts';
import { invalidateLibraryRoots } from './libraries.cache.ts';
import {
  createLiveTestDatabase,
  type LiveTestDatabase,
} from '../db/sqlite/test-sqlite.test-helpers.ts';
import { generatePreview } from './previewer.ts';
import { generateThumb } from './thumbnailer.ts';
import { deltaE2000Stats } from '../test-support/ciede2000.ts';

const fixture = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../../../test-fixtures/batch-transfer/source.dng',
);
const nativeAvailable = ffiPool().available();
const cameraFixture = resolve(dirname(fixture), '../raws/test_0017.dng');
const cameraAvailable = await stat(cameraFixture).then(
  () => true,
  () => false,
);
const editedXmp = `<?xml version="1.0"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="-2" crs:Highlights2012="-65"/>
</rdf:RDF></x:xmpmeta>`;

// Measured 1.51/2.58 (512 px) and 1.71/2.57 (1280 px): AVIF loss alone. A sidecar
// left unapplied, or a different develop, moves the mean by an order of magnitude.
const DEVELOP_PATH_BUDGET = { mean: 2.5, p95: 4 };

function withFilmLook(look: string): string {
  return editedXmp.replace(
    '<rdf:Description ',
    `<rdf:Description xmlns:papp="http://ns.justmaple.app/photo/1.0/" papp:FilmLook="${look}" papp:FilmStrength="100" `,
  );
}

describe('RAW derivatives preserve real XMP edits (#3971)', () => {
  let directory: string;
  let rawPath: string;
  let live: LiveTestDatabase;
  let libraryId: string;

  beforeEach(async () => {
    directory = await realpath(await mkdtemp(join(tmpdir(), 'maple-raw-sidecar-')));
    rawPath = join(directory, 'photo.dng');
    await copyFile(fixture, rawPath);
    live = await createLiveTestDatabase();
    libraryId = registerLibrary(live.db, directory, 'photos');
  });

  afterEach(async () => {
    invalidateLibraryRoots();
    live.close();
    await rm(directory, { recursive: true, force: true });
  });

  /** The lossless recipe render, AVIF-encoded by the bitmap encoder (#6241: no JPEG generation). */
  async function losslessOraclePixels(maxPx: number, quality: number, xml: string) {
    const oracle = await mkdtemp(join(tmpdir(), 'maple-raw-sidecar-oracle-'));
    const png = join(oracle, 'render.png');
    const avif = join(oracle, 'render.avif');
    const recipe = { ...DEFAULT_EXPORT_RECIPE, format: 'png', quality: null, maxLongEdge: maxPx };
    const filmLuts = resolve(dirname(fixture), '../../resources/film-luts');
    try {
      expect(
        await ffiPool().exportRecipeToFile(rawPath, xml, JSON.stringify(recipe), filmLuts, png),
      ).toBe(true);
      expect(await ffiPool().renderBitmapThumbToFile(png, avif, maxPx, quality, 'png')).toEqual({
        ok: true,
      });
      return (await maple(avif).toRaw()).data;
    } finally {
      await rm(oracle, { recursive: true, force: true });
    }
  }

  for (const tier of [
    { name: 'thumbnail', maxPx: 512, quality: 55, generate: generateThumb },
    { name: 'preview', maxPx: 1280, quality: 70, generate: generatePreview },
  ]) {
    it.skipIf(!nativeAvailable)(
      `${tier.name}: ignores foreign cache versions and regenerates the authored film`,
      async () => {
        const xml = withFilmLook('color_negative_kodak_portra_400');
        await writeFile(xmpSidecarPath(rawPath), xml);
        const original = await readFile(rawPath);
        const expected = await losslessOraclePixels(tier.maxPx, tier.quality, xml);
        const output =
          tier.name === 'thumbnail'
            ? resolveThumbPath(rawPath)
            : cachePathFor(rawPath, 'previews', 'avif');
        await mkdir(dirname(output), { recursive: true });
        const cameraJpeg = join(directory, 'foreign.jpg');
        const cameraAvif = join(directory, 'foreign.avif');
        expect(
          await ffiPool().renderDevelopJpegToFile(rawPath, null, cameraJpeg, tier.maxPx, 90),
        ).toBe(true);
        expect(
          await ffiPool().renderBitmapThumbToFile(
            cameraJpeg,
            cameraAvif,
            tier.maxPx,
            tier.quality,
            'jpg',
          ),
        ).toEqual({ ok: true });
        const foreign = await readFile(cameraAvif);
        const paths = [24, 26].map((version) =>
          legacyDerivativePath(output)!.replace('.v25.avif', `.v${version}.avif`),
        );
        for (const path of paths) await writeFile(path, foreign);
        await tier.generate(rawPath);
        expect((await maple(output).toRaw()).data).toEqual(expected);
        const first = await stat(output);
        await tier.generate(rawPath);
        expect((await stat(output)).mtimeMs).toBe(first.mtimeMs);
        for (const path of paths) expect(await readFile(path)).toEqual(foreign);
        expect(await readFile(rawPath)).toEqual(original);
        expect(await readFile(xmpSidecarPath(rawPath), 'utf8')).toBe(xml);
      },
      30000,
    );

    it.skipIf(!nativeAvailable)(
      `${tier.name}: cold film regeneration matches the actual LUT render`,
      async () => {
        const xml = withFilmLook('color_negative_kodak_portra_400');
        const xmp = xmpSidecarPath(rawPath);
        await writeFile(xmp, xml);
        const original = await readFile(rawPath);
        const expected = await losslessOraclePixels(tier.maxPx, tier.quality, xml);
        const withoutFilm = await losslessOraclePixels(tier.maxPx, tier.quality, editedXmp);
        expect(expected).not.toEqual(withoutFilm);
        const output = join(directory, `${tier.name}.avif`);
        await tier.generate(rawPath, output);
        expect((await maple(output).toRaw()).data).toEqual(expected);
        const first = await stat(output);
        await tier.generate(rawPath, output);
        expect((await stat(output)).mtimeMs).toBe(first.mtimeMs);
        await rm(output);
        await tier.generate(rawPath, output);
        expect((await maple(output).toRaw()).data).toEqual(expected);
        expect(await readFile(rawPath)).toEqual(original);
        expect(await readFile(xmp, 'utf8')).toBe(xml);
      },
      30000,
    );

    it.skipIf(!nativeAvailable)(
      `${tier.name}: an unresolved authored LUT fails without a cache or intermediates`,
      async () => {
        const xml = withFilmLook('maple_missing_test_lut');
        await writeFile(xmpSidecarPath(rawPath), xml);
        const output = join(directory, `${tier.name}.avif`);
        await expect(tier.generate(rawPath, output)).rejects.toThrow();
        await expect(stat(output)).rejects.toThrow();
        expect(
          (await readdir(directory)).filter(
            (name) => name.includes('.tmp.') || name.includes('.develop.'),
          ),
        ).toEqual([]);
        expect(await readFile(xmpSidecarPath(rawPath), 'utf8')).toBe(xml);
      },
      30000,
    );
  }

  for (const tier of [
    { name: 'thumbnail', maxPx: 512, quality: 55, generate: generateThumb },
    { name: 'preview', maxPx: 1280, quality: 70, generate: generatePreview },
  ]) {
    it.skipIf(!nativeAvailable)(
      `${tier.name}: cold regeneration matches developed XMP pixels and warm reuse preserves the file`,
      async () => {
        const original = await readFile(rawPath);
        const xmp = xmpSidecarPath(rawPath);
        await writeFile(xmp, editedXmp);
        const expected = await losslessOraclePixels(tier.maxPx, tier.quality, editedXmp);
        const unedited = await losslessOraclePixels(tier.maxPx, tier.quality, '');
        expect(expected).not.toEqual(unedited);
        const output = join(directory, `${tier.name}.avif`);
        await tier.generate(rawPath, output);
        expect((await maple(output).toRaw()).data).toEqual(expected);
        const first = await stat(output);
        await tier.generate(rawPath, output);
        expect((await stat(output)).mtimeMs).toBe(first.mtimeMs);
        await rm(output);
        await tier.generate(rawPath, output);
        expect((await maple(output).toRaw()).data).toEqual(expected);
        expect(await readFile(rawPath)).toEqual(original);
        expect(await readFile(xmp, 'utf8')).toBe(editedXmp);
        expect(
          (await readdir(directory)).filter(
            (name) => name.includes('.develop.') || name.includes('.tmp.'),
          ),
        ).toEqual([]);
      },
      30_000,
    );

    it.skipIf(!nativeAvailable)(
      `${tier.name}: the recipe derivative stays within AVIF loss of the sidecar develop path`,
      async () => {
        const xmp = xmpSidecarPath(rawPath);
        await writeFile(xmp, editedXmp);
        const output = join(directory, `${tier.name}.avif`);
        await tier.generate(rawPath, output);
        const jpeg = join(directory, `${tier.name}-develop.jpg`);
        expect(await ffiPool().renderDevelopJpegToFile(rawPath, xmp, jpeg, tier.maxPx, 100)).toBe(
          true,
        );
        const [derivative, reference] = await Promise.all(
          [output, jpeg].map(async (path) => maple(path).toRaw()),
        );
        expect([derivative.width, derivative.height]).toEqual([reference.width, reference.height]);
        const { mean, p95 } = deltaE2000Stats(derivative.data, reference.data, 3);
        expect(mean).toBeLessThan(DEVELOP_PATH_BUDGET.mean);
        expect(p95).toBeLessThan(DEVELOP_PATH_BUDGET.p95);
      },
      30_000,
    );

    for (const failure of ['malformed', 'unreadable'] as const) {
      it.skipIf(!nativeAvailable)(
        `${tier.name}: ${failure} XMP fails without publishing an unedited replacement`,
        async () => {
          const xmp = xmpSidecarPath(rawPath);
          if (failure === 'malformed') await writeFile(xmp, '<x:xmpmeta><rdf:RDF>');
          else await mkdir(xmp); // An actual unreadable sidecar, even when tests run as root.
          const output = join(directory, `${tier.name}.avif`);
          await expect(tier.generate(rawPath, output)).rejects.toThrow();
          await expect(stat(output)).rejects.toThrow();
          expect(
            (await readdir(directory)).filter(
              (name) => name.includes('.develop.') || name.includes('.tmp.'),
            ),
          ).toEqual([]);
        },
        30_000,
      );
    }
  }

  async function getThumb() {
    return new Elysia()
      .use(thumbRoutes)
      .handle(new Request('http://localhost/thumb/photos/photo.dng'));
  }

  it.skipIf(!nativeAvailable)(
    'unified route regenerates the authored edit and serves the same bytes on a warm hit',
    async () => {
      await writeFile(xmpSidecarPath(rawPath), editedXmp);
      const expected = await losslessOraclePixels(512, 55, editedXmp);
      const response = await getThumb();
      expect(response.status).toBe(200);
      const bytes = Buffer.from(await response.arrayBuffer());
      expect((await maple(bytes).toRaw()).data).toEqual(expected);
      const warm = await getThumb();
      expect(warm.status).toBe(200);
      expect(Buffer.from(await warm.arrayBuffer())).toEqual(bytes);
      expect(await readFile(resolveThumbPath(rawPath))).toEqual(bytes);
    },
    30_000,
  );

  it.skipIf(!nativeAvailable)(
    'unified route preserves the selected film look on cold, warm and regenerated reads',
    async () => {
      const xml = withFilmLook('color_negative_kodak_portra_400');
      await writeFile(xmpSidecarPath(rawPath), xml);
      const expected = await losslessOraclePixels(512, 55, xml);
      const response = await getThumb();
      expect(response.status).toBe(200);
      const bytes = Buffer.from(await response.arrayBuffer());
      expect((await maple(bytes).toRaw()).data).toEqual(expected);
      const warm = await getThumb();
      expect(Buffer.from(await warm.arrayBuffer())).toEqual(bytes);
      await rm(resolveThumbPath(rawPath));
      const regenerated = await getThumb();
      expect(regenerated.status).toBe(200);
      expect((await maple(Buffer.from(await regenerated.arrayBuffer())).toRaw()).data).toEqual(
        expected,
      );
      expect(await readFile(xmpSidecarPath(rawPath), 'utf8')).toBe(xml);
    },
    30000,
  );

  it.skipIf(!nativeAvailable)(
    'unified route rejects invalid XMP instead of extracting the camera preview',
    async () => {
      await writeFile(xmpSidecarPath(rawPath), '<x:xmpmeta><rdf:RDF>');
      expect((await getThumb()).status).toBe(500);
      await expect(stat(resolveThumbPath(rawPath))).rejects.toThrow();
    },
    30_000,
  );

  for (const tier of ['thumb', 'preview'] as const) {
    for (const indexed of tier === 'thumb' ? [false, true] : [true]) {
      it.skipIf(!nativeAvailable)(
        `${tier} ${indexed ? 'indexed' : 'pre-index'}: a changed real XMP invalidates a conditional read`,
        async () => {
          if (indexed)
            seedRouteAsset(live.db, {
              libraryId,
              path: '',
              filename: 'photo.dng',
              mapleId: 'original-id',
            });
          const app = new Elysia().use(thumbRoutes).use(previewRoutes);
          const url = `http://localhost/${tier}/photos/photo.dng`;
          await writeFile(xmpSidecarPath(rawPath), editedXmp);
          const first = await app.handle(new Request(url));
          expect(first.status).toBe(200);
          const firstBytes = Buffer.from(await first.arrayBuffer());
          const etag = first.headers.get('ETag')!;
          const revised = editedXmp.replace('Exposure2012="-2"', 'Exposure2012="1"');
          await writeFile(xmpSidecarPath(rawPath), revised);
          const next = await app.handle(new Request(url, { headers: { 'If-None-Match': etag } }));
          expect(next.status).toBe(200);
          expect(next.headers.get('ETag')).not.toBe(etag);
          const nextBytes = Buffer.from(await next.arrayBuffer());
          expect(nextBytes).not.toEqual(firstBytes);
          const expected = await losslessOraclePixels(
            tier === 'thumb' ? 512 : 1280,
            tier === 'thumb' ? 55 : 70,
            revised,
          );
          expect((await maple(nextBytes).toRaw()).data).toEqual(expected);
          const warm = await app.handle(
            new Request(url, {
              headers: { 'If-None-Match': next.headers.get('ETag')! },
            }),
          );
          expect(warm.status).toBe(304);
          expect(await readFile(xmpSidecarPath(rawPath), 'utf8')).toBe(revised);
          expect(await readFile(rawPath)).toEqual(await readFile(fixture));
        },
        30_000,
      );
    }
  }

  it.skipIf(!nativeAvailable)(
    'a failed RAW develop propagates without leaving a cache file or intermediate',
    async () => {
      await writeFile(xmpSidecarPath(rawPath), editedXmp);
      await writeFile(rawPath, 'corrupt RAW');
      const output = join(directory, 'thumb.avif');
      await expect(generateThumb(rawPath, output)).rejects.toThrow();
      await expect(stat(output)).rejects.toThrow();
      expect(
        (await readdir(directory)).filter(
          (name) => name.includes('.develop.') || name.includes('.tmp.'),
        ),
      ).toEqual([]);
    },
    30_000,
  );

  it.skipIf(!nativeAvailable || !cameraAvailable)(
    'sidecarless camera RAWs retain embedded-preview extraction at both cache tiers',
    async () => {
      await copyFile(cameraFixture, rawPath);
      for (const tier of [
        { maxPx: 512, quality: 55, generate: generateThumb },
        { maxPx: 1280, quality: 70, generate: generatePreview },
      ]) {
        const expected = join(directory, `embedded-${tier.maxPx}.avif`);
        expect(
          await ffiPool().renderThumbnailAvifToFile(rawPath, expected, tier.maxPx, tier.quality),
        ).toBe(true);
        const output = join(directory, `generated-${tier.maxPx}.avif`);
        await tier.generate(rawPath, output);
        expect((await maple(output).toRaw()).data).toEqual((await maple(expected).toRaw()).data);
      }
    },
    30_000,
  );
});
