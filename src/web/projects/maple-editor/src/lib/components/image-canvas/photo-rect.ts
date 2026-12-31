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
 * Where the photo is drawn: every edge on a whole device pixel. The size is
 * rounded first, as the renderer rounds a render's short side, and the place
 * after it. Rounding the two edges instead makes the box a row taller or
 * shorter than the render at some window sizes, which resamples all of it.
 */
export function photoRect({ photo, frame, dpr, scale, pan }: PhotoPlacement): PhotoRect {
  const room = { w: frame.w * dpr, h: frame.h * dpr };
  const toDevice = scale === 'fit' ? fitScale(photo, room) : scale * dpr;
  const along = (size: number, space: number, offset: number): [number, number] => {
    const whole = Math.max(1, Math.round(size * toDevice));
    return [Math.round((space - whole) / 2 + offset * dpr) / dpr, whole / dpr];
  };
  const [left, width] = along(photo.w, room.w, pan?.x ?? 0);
  const [top, height] = along(photo.h, room.h, pan?.y ?? 0);
  return { left, top, width, height };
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
