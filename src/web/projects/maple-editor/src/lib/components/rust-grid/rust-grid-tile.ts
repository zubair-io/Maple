/** A thumbnail's centre square at `cell` × `cell`, as RGBA bytes for the grid's atlas. */
export async function tilePixels(url: string, cell: number): Promise<Uint8Array> {
  const blob = await (await fetch(url)).blob();
  const bitmap = await createImageBitmap(blob);
  try {
    const side = Math.min(bitmap.width, bitmap.height);
    const canvas = new OffscreenCanvas(cell, cell);
    const context = canvas.getContext('2d');
    if (!context) throw new Error('no 2D context for the grid tile');
    context.drawImage(
      bitmap,
      (bitmap.width - side) / 2,
      (bitmap.height - side) / 2,
      side,
      side,
      0,
      0,
      cell,
      cell,
    );
    return new Uint8Array(context.getImageData(0, 0, cell, cell).data.buffer);
  } finally {
    bitmap.close();
  }
}
