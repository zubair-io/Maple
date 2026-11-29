/**
 * Dispatch-arm exhaustiveness for the FFI child (`handleFfiRequest`).
 *
 * The child's dispatch is a chain of independent `if` arms; the histogram arm
 * used to be the unlabeled fallback at the end, so a request of any
 * unrecognised type ran the histogram renderer against `"undefined"` paths.
 * These tests drive the handler with a fake native binding so the default
 * arm can be pinned without the dylib.
 */
import { describe, expect, it } from 'bun:test';
import { writeFileSync } from 'node:fs';
import { mkdtemp, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { solidJpeg } from '../test-support/synth-image.ts';
import { avifLongEdgePx } from '../thumbs/embedded-preview.ts';
import { handleFfiRequest } from './raw_ffi-dispatch.ts';
import type { FfiRequest } from './raw_ffi-protocol.ts';
import { nativeLibAvailable, type RawFfi } from './raw_ffi.ts';

function fakeFfi(calls: string[]): RawFfi {
  const record =
    (name: string) =>
    (..._args: unknown[]): never => {
      calls.push(name);
      throw new Error(`${name} must not be reached`);
    };
  return {
    renderThumbnailAvifToFile: record('renderThumbnailAvifToFile'),
    renderDevelopJpegToFile: record('renderDevelopJpegToFile'),
    computeHistogramBins: record('computeHistogramBins'),
    asShotWhiteBalance: record('asShotWhiteBalance'),
    exportRecipeToFile: record('exportRecipeToFile'),
  } as unknown as RawFfi;
}

describe('handleFfiRequest', () => {
  it('answers an unrecognised request type with an error, not a histogram', async () => {
    const calls: string[] = [];
    const req = { type: 'renderBitmapThumb', id: 41, rawPath: '/a.dng' } as unknown as FfiRequest;

    const res = await handleFfiRequest(fakeFfi(calls), req);

    expect(res.ok).toBe(false);
    expect(res.id).toBe(41);
    expect(res.type).toBe('renderBitmapThumb');
    // `error` is not on every reply variant (`validateAvif` carries `reason`),
    // so reach for it through the union.
    expect('error' in res ? res.error : undefined).toMatch(/unknown request type/i);
    expect(calls).toEqual([]);
  });

  it('answers the sidecar adjustment check, and treats every sidecar as authored on a dylib that predates it', async () => {
    const req: FfiRequest = { type: 'sidecarAdjustments', id: 9, xmp: '<x:xmpmeta/>' };
    const current = {
      ...fakeFfi([]),
      xmpHasRenderAdjustments: (xmp: string) => ({ authored: xmp === '<x:xmpmeta/>' }),
    } as RawFfi;
    expect(await handleFfiRequest(current, req)).toEqual({
      type: 'sidecarAdjustments',
      id: 9,
      ok: true,
      authored: true,
    });
    const unparsed = {
      ...fakeFfi([]),
      xmpHasRenderAdjustments: () => ({ error: 'xmp parse: unknown Profile' }),
    } as RawFfi;
    expect(await handleFfiRequest(unparsed, req)).toEqual({
      type: 'sidecarAdjustments',
      id: 9,
      ok: false,
      error: 'xmp parse: unknown Profile',
    });
    expect(await handleFfiRequest(fakeFfi([]), req)).toEqual({
      type: 'sidecarAdjustments',
      id: 9,
      ok: true,
      authored: true,
    });
  });

  it('answers the preview probe with the headers, or without a probe when they cannot say or the dylib predates it', async () => {
    const req: FfiRequest = { type: 'previewProbe', id: 12, rawPath: '/a.dng' };
    const probe = { pixels: 614_400, path: 'int8' as const };
    const asked: string[] = [];
    const current = {
      ...fakeFfi([]),
      embeddedPreviewProbe: (rawPath: string) => {
        asked.push(rawPath);
        return probe;
      },
    } as RawFfi;
    expect(await handleFfiRequest(current, req)).toEqual({
      type: 'previewProbe',
      id: 12,
      ok: true,
      probe,
    });
    expect(asked).toEqual(['/a.dng']);
    const cannotTell = { ...fakeFfi([]), embeddedPreviewProbe: () => null } as RawFfi;
    expect(await handleFfiRequest(cannotTell, req)).toEqual({
      type: 'previewProbe',
      id: 12,
      ok: true,
    });
    expect(await handleFfiRequest(fakeFfi([]), req)).toEqual({
      type: 'previewProbe',
      id: 12,
      ok: true,
    });
  });

  describe.skipIf(!nativeLibAvailable())('edited RAW derivatives (#6241)', () => {
    const derivative = (dir: string): FfiRequest => ({
      type: 'exportRecipe',
      id: 7,
      rawPath: '/photo.dng',
      xmp: '',
      recipeJson: JSON.stringify({ format: 'avif', quality: 55, maxLongEdge: 512 }),
      filmPath: null,
      outPath: join(dir, 'thumb.avif'),
      derivative: true,
    });

    it('encodes through the direct AVIF export when the dylib has it', async () => {
      const dir = await mkdtemp(join(tmpdir(), 'dispatch-derivative-'));
      const asked: unknown[][] = [];
      const ffi = {
        ...fakeFfi([]),
        exportDerivativeToFile: (...args: unknown[]) => (asked.push(args), null),
      } as RawFfi;
      const req = derivative(dir);
      expect(await handleFfiRequest(ffi, req)).toEqual({ type: 'exportRecipe', id: 7, ok: true });
      expect(asked).toEqual([
        [
          '/photo.dng',
          '',
          JSON.stringify({ format: 'avif', quality: 55, maxLongEdge: 512 }),
          null,
          join(dir, 'thumb.avif'),
        ],
      ]);
      await rm(dir, { recursive: true, force: true });
    });

    it('re-encodes the JPEG develop on a dylib that predates the direct export', async () => {
      const dir = await mkdtemp(join(tmpdir(), 'dispatch-derivative-'));
      const recipes: unknown[] = [];
      const ffi = {
        ...fakeFfi([]),
        exportRecipeToFile: (
          _raw: string,
          _xmp: string,
          recipe: string,
          _film: null,
          out: string,
        ) => {
          recipes.push(JSON.parse(recipe));
          writeFileSync(out, jpeg);
          return null;
        },
      } as unknown as RawFfi;
      const jpeg = await solidJpeg(800, 600, [200, 100, 50]);
      expect(await handleFfiRequest(ffi, derivative(dir))).toEqual({
        type: 'exportRecipe',
        id: 7,
        ok: true,
      });
      expect(recipes).toEqual([{ format: 'jpeg', quality: 90, maxLongEdge: 512 }]);
      expect(await avifLongEdgePx(join(dir, 'thumb.avif'))).toBe(512);
      expect(await readdir(dir)).toEqual(['thumb.avif']);
      await rm(dir, { recursive: true, force: true });
    });
  });

  it('reports a missing dylib without touching the binding', async () => {
    const req: FfiRequest = { type: 'histogram', id: 5, rawPath: '/a.dng', xmpPath: null };
    const res = await handleFfiRequest(null, req);
    expect(res).toEqual({
      type: 'histogram',
      id: 5,
      ok: false,
      error: 'raw-ffi dylib not loaded in child',
    });
  });
});
