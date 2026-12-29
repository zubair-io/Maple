// photo-rect.ts — where a photo lies in the frame it is shown in: the one rule
// the editor's canvases, everything drawn over them and a host's own viewer
// share, so going from one to another moves nothing.

/** CSS px, from the frame's top-left corner. */
export interface PhotoRect {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
}

export interface PhotoSize {
  readonly w: number;
  readonly h: number;
}

export interface PhotoPlacement {
  /** The photo's size. Only its shape counts at fit. */
  readonly photo: PhotoSize;
  /** The frame's size in CSS px; its corner lies on a whole device pixel. */
  readonly frame: PhotoSize;
  readonly dpr: number;
  /** CSS px per photo pixel. */
  readonly scale: 'fit' | number;
  /** CSS px from the centred position. */
  readonly pan?: { readonly x: number; readonly y: number };
}

/** The scale at which the photo just fits. A small one fills the frame too (#5746). */
export function fitScale(photo: PhotoSize, frame: PhotoSize): number {
  return Math.min(frame.w / photo.w, frame.h / photo.h);
}

/**
 * The two ends of one axis on whole device pixels: each goes to its nearest,
 * as browsers place an image and `PixelSnap` a still on Apple. A size that is
 * whole already stays exact wherever it lies, so 100% stays 1:1.
 */
function wholePixels(start: number, size: number): [start: number, size: number] {
  const at = Math.round(start);
  const whole = Math.round(size);
  const exact = Math.abs(size - whole) < 1e-6;
  return [at, Math.max(1, exact ? whole : Math.round(start + size) - at)];
}

/** Where the photo is drawn: every edge on a whole device pixel. */
export function photoRect({ photo, frame, dpr, scale, pan }: PhotoPlacement): PhotoRect {
  const toDevice = dpr * (scale === 'fit' ? fitScale(photo, frame) : scale);
  const along = (size: number, room: number, offset: number): [number, number] => {
    const device = size * toDevice;
    return wholePixels((room * dpr - device) / 2 + offset * dpr, device);
  };
  const [left, width] = along(photo.w, frame.w, pan?.x ?? 0);
  const [top, height] = along(photo.h, frame.h, pan?.y ?? 0);
  return { left: left / dpr, top: top / dpr, width: width / dpr, height: height / dpr };
}

/** Whether two rectangles are one but for rounding: no edge over a device pixel apart. */
export function samePlace(a: PhotoRect, b: PhotoRect, dpr: number): boolean {
  const close = (x: number, y: number): boolean => Math.abs(x - y) * dpr < 1.01;
  return (
    close(a.left, b.left) &&
    close(a.top, b.top) &&
    close(a.left + a.width, b.left + b.width) &&
    close(a.top + a.height, b.top + b.height)
  );
}

/**
 * The size to fit the photo by. `held` is the one it was fitted by on the
 * screen before. A preview's shape is off by its own rounding, enough to move
 * an edge by a pixel when a better size lands: `held` stays unless the photo
 * really has another shape.
 */
export function sizeToFitBy(
  photo: PhotoSize,
  held: PhotoSize | null | undefined,
  frame: PhotoSize,
  dpr: number,
): PhotoSize {
  if (!held) return photo;
  const at = (size: PhotoSize): PhotoRect => photoRect({ photo: size, frame, dpr, scale: 'fit' });
  return samePlace(at(photo), at(held), dpr) ? held : photo;
}
