export interface GridPicture {
  readonly pixels: Uint8Array;
  readonly width: number;
  readonly height: number;
  /** The whole photo's width over its height. */
  readonly aspect: number;
}

async function draw(
  url: string,
  place: (bitmap: ImageBitmap) => {
    size: readonly [number, number];
    from: readonly [number, number, number, number];
  },
): Promise<GridPicture> {
  const blob = await (await fetch(url)).blob();
  const bitmap = await createImageBitmap(blob);
  try {
    const {
      size: [width, height],
      from,
    } = place(bitmap);
    const context = new OffscreenCanvas(width, height).getContext('2d', {
      willReadFrequently: true,
    });
    if (!context) throw new Error('no 2D context for the grid tile');
    context.imageSmoothingQuality = 'high';
    context.drawImage(bitmap, ...from, 0, 0, width, height);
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

/** A thumbnail's centre square at `cell` × `cell`, as RGBA bytes for the grid's atlas. */
export function tilePixels(url: string, cell: number): Promise<GridPicture> {
  return draw(url, ({ width, height }) => {
    const side = Math.min(width, height);
    return { size: [cell, cell], from: [(width - side) / 2, (height - side) / 2, side, side] };
  });
}

/** A whole photo as RGBA bytes, no longer than `side` on its long edge. */
export function wholePixels(url: string, side: number): Promise<GridPicture> {
  return draw(url, ({ width, height }) => {
    const scale = Math.min(1, side / Math.max(width, height));
    return {
      size: [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))],
      from: [0, 0, width, height],
    };
  });
}
