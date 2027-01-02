import { PHOTO_LONG, PHOTO_SHORT } from '../../generated/grid-contract.generated';

export interface GridPicture {
  readonly pixels: Uint8Array;
  readonly width: number;
  readonly height: number;
  /** The whole photo's width over its height. */
  readonly aspect: number;
}

async function draw(
  url: string,
  fit: (width: number, height: number) => number,
): Promise<GridPicture> {
  const blob = await (await fetch(url)).blob();
  const bitmap = await createImageBitmap(blob);
  try {
    const scale = Math.min(1, fit(bitmap.width, bitmap.height));
    const width = Math.max(1, Math.round(bitmap.width * scale));
    const height = Math.max(1, Math.round(bitmap.height * scale));
    const context = new OffscreenCanvas(width, height).getContext('2d', {
      willReadFrequently: true,
    });
    if (!context) throw new Error('no 2D context for the grid tile');
    context.imageSmoothingQuality = 'high';
    context.drawImage(bitmap, 0, 0, width, height);
    return {
      pixels: new Uint8Array(context.getImageData(0, 0, width, height).data.buffer),
      width,
      height,
      aspect: bitmap.width / bitmap.height,
    };
  } finally {
    bitmap.close();
  }
}

/** A whole photo small enough for one of the grid's tiles, as RGBA bytes. */
export function tilePixels(url: string): Promise<GridPicture> {
  return draw(url, (width, height) =>
    Math.min(PHOTO_LONG / Math.max(width, height), PHOTO_SHORT / Math.min(width, height)),
  );
}

/** A whole photo as RGBA bytes, no longer than `side` on its long edge. */
export function wholePixels(url: string, side: number): Promise<GridPicture> {
  return draw(url, (width, height) => side / Math.max(width, height));
}
