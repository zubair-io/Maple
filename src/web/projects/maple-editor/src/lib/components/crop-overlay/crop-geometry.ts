// crop-geometry.ts — pure geometry for the interactive crop/straighten overlay
// (#638). No Angular, no DOM, no signals — every function is a plain map over
// explicit inputs so the handle-drag, aspect-lock, and straighten-preview math
// is unit-testable in isolation (see `crop-geometry.spec.ts`).
//
// Coordinate spaces:
//   • normalized — the `Crop` rect edges in [0, 1] against the display-oriented
//     image (post-EXIF). This is exactly what the pipeline / XMP consume.
//   • footprint  — the image's on-screen rect in CSS px at FIT zoom, centered in
//     the viewport (the crop tool forces fit + zero pan, so the displayed image
//     always maps 1:1 onto this rect).
//
// The straighten preview rotates the displayed IMAGE by `angle` while the crop
// rectangle stays axis-aligned — mirroring the renderer's "rotate the frame,
// then cut an axis-aligned rect" model (spec § 3.12). The preview applies no
// corner fill, matching the renderer, so a near-edge crop reveals the same
// corner in both preview and output.

import type { Crop } from '../../models/adjustment-model';
import type { EffectivePx } from '../image-canvas/image-canvas.draw2d';
import { photoRect, samePlace, type PhotoRect } from '../image-canvas/photo-rect';

/** Minimum crop rectangle size as a fraction of each image axis. Stops a drag
 *  from collapsing the rect to zero (and keeps both renderer + overlay sane). */
export const MIN_CROP_FRACTION = 0.05;

/** The image's on-screen rect (CSS px) at fit zoom, centered in the viewport. */
export type Footprint = PhotoRect;

/** A screen-space rectangle in CSS px. */
export interface PxRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Handles the user can grab: 4 corners, 4 edge midpoints, plus the interior
 *  (move) — `null` means "no hit". */
export type CropHandle = 'tl' | 'tr' | 'bl' | 'br' | 't' | 'b' | 'l' | 'r' | 'move';

/** Fit footprint: the largest centered rect of the image's aspect that fits the
 *  viewport — the same rule as the 2D canvas `computeEffectivePx('fit', …)` and
 *  the shared zoom model's fit (a small image fills the viewport, #5746), so the
 *  overlay aligns with the painted image. */
export function fitFootprint(
  wrapW: number,
  wrapH: number,
  imgW: number,
  imgH: number,
  dpr = 1,
): Footprint {
  const photo = { w: imgW > 0 ? imgW : 1, h: imgH > 0 ? imgH : 1 };
  return photoRect({ photo, frame: { w: wrapW, h: wrapH }, dpr, scale: 'fit' });
}

/** `own`, or the canvas's rect where the two differ by a rounding only: what is
 *  drawn over the photo then lies on the pixels the photo does. */
export function footprintOnCanvas(own: Footprint, canvas: EffectivePx | null, dpr: number) {
  if (!canvas) return own;
  const { left, top, canvasW: width, canvasH: height } = canvas;
  const shown: Footprint = { left, top, width, height };
  return samePlace(own, shown, dpr) ? shown : own;
}

/** Crop rect (normalized) → screen rect (CSS px) over the footprint. */
export function cropRectToPx(crop: Crop, fp: Footprint): PxRect {
  return {
    x: fp.left + crop.left * fp.width,
    y: fp.top + crop.top * fp.height,
    width: (crop.right - crop.left) * fp.width,
    height: (crop.bottom - crop.top) * fp.height,
  };
}

/** Screen point (CSS px, viewport-relative) → normalized image coords, clamped
 *  to [0, 1]. Inverse of the footprint map. */
export function pxToNormalized(px: number, py: number, fp: Footprint): { nx: number; ny: number } {
  const nx = fp.width > 0 ? (px - fp.left) / fp.width : 0;
  const ny = fp.height > 0 ? (py - fp.top) / fp.height : 0;
  return { nx: clamp01(nx), ny: clamp01(ny) };
}

/** Which handle (if any) the pointer hit. Corners win over edges; the interior
 *  is `move`. `tol` is the grab radius in CSS px. Returns `null` outside the
 *  rect + tolerance. */
export function hitTestHandle(
  px: number,
  py: number,
  rect: PxRect,
  tol: number,
): CropHandle | null {
  const left = rect.x;
  const right = rect.x + rect.width;
  const top = rect.y;
  const bottom = rect.y + rect.height;

  const nearL = Math.abs(px - left) <= tol;
  const nearR = Math.abs(px - right) <= tol;
  const nearT = Math.abs(py - top) <= tol;
  const nearB = Math.abs(py - bottom) <= tol;
  const withinX = px >= left - tol && px <= right + tol;
  const withinY = py >= top - tol && py <= bottom + tol;

  const vertical = nearEdge(nearT, 't', nearB, 'b');
  const horizontal = nearEdge(nearL, 'l', nearR, 'r');
  if (vertical && horizontal) return `${vertical}${horizontal}`;
  if (vertical && withinX) return vertical;
  if (horizontal && withinY) return horizontal;
  return withinX && withinY ? 'move' : null;
}

// The first edge wins when the pointer is near both, which is what makes a rect narrower than the
// grab radius resolve to its top-left handles.
function nearEdge<A extends CropHandle, B extends CropHandle>(
  nearFirst: boolean,
  first: A,
  nearSecond: boolean,
  second: B,
): A | B | null {
  if (nearFirst) return first;
  return nearSecond ? second : null;
}

const CURSOR_BY_HANDLE: Record<CropHandle, string> = {
  tl: 'nwse-resize',
  br: 'nwse-resize',
  tr: 'nesw-resize',
  bl: 'nesw-resize',
  t: 'ns-resize',
  b: 'ns-resize',
  l: 'ew-resize',
  r: 'ew-resize',
  move: 'move',
};

export function cursorFor(handle: CropHandle | null): string {
  return handle ? CURSOR_BY_HANDLE[handle] : 'default';
}

/** Resize options for a handle drag. `aspect` (width / height of the FINAL
 *  image-space rect) locks the proportions; `null` is a free crop. */
export interface ResizeOptions {
  /** Locked aspect as image-space width:height, or `null` for free. */
  aspect: number | null;
  /** Image pixel dimensions, needed to honor a pixel aspect against the
   *  normalized rect (which is relative to each axis independently). */
  imgW: number;
  imgH: number;
}

/**
 * Apply a handle drag to a crop rect. `nx`/`ny` are the dragged pointer in
 * normalized image coords. Edges are clamped so the rect keeps at least
 * `MIN_CROP_FRACTION` on each axis and never inverts; an aspect lock recomputes
 * the free edge from the dragged one about the opposite/anchor corner.
 */
export function resizeCrop(
  crop: Crop,
  handle: CropHandle,
  nx: number,
  ny: number,
  opts: ResizeOptions,
): Crop {
  const next: Crop = { ...crop };
  const movesLeft = handle === 'tl' || handle === 'bl' || handle === 'l';
  const movesRight = handle === 'tr' || handle === 'br' || handle === 'r';
  const movesTop = handle === 'tl' || handle === 'tr' || handle === 't';
  const movesBottom = handle === 'bl' || handle === 'br' || handle === 'b';

  if (movesLeft) next.left = Math.min(nx, crop.right - MIN_CROP_FRACTION);
  if (movesRight) next.right = Math.max(nx, crop.left + MIN_CROP_FRACTION);
  if (movesTop) next.top = Math.min(ny, crop.bottom - MIN_CROP_FRACTION);
  if (movesBottom) next.bottom = Math.max(ny, crop.top + MIN_CROP_FRACTION);

  next.left = clamp01(next.left);
  next.right = clamp01(next.right);
  next.top = clamp01(next.top);
  next.bottom = clamp01(next.bottom);

  if (opts.aspect != null && opts.aspect > 0) {
    applyAspect(next, crop, handle, opts);
  }
  return next;
}

/** Recompute the free axis so the rect's IMAGE-space proportions equal `aspect`
 *  (width:height in pixels), anchoring on the edge(s) the handle did NOT move. */
function applyAspect(next: Crop, prev: Crop, handle: CropHandle, opts: ResizeOptions): void {
  const { imgW, imgH, aspect } = opts;
  if (aspect == null) return;
  // Target normalized width / height ratio so that
  // (w_norm·imgW) / (h_norm·imgH) === aspect.
  const ratioNorm = aspect * (imgH / imgW); // w_norm / h_norm

  const [w, h] = aspectLockedSize(next, handle, ratioNorm);
  const anchor = anchorFor(handle);
  sizeFromAnchor(next, w, h, anchor);

  // If the aspect push ran a corner/edge off the image, scale back to fit
  // while preserving the ratio and the anchor.
  const overflow = overflowFraction(next, w, h);
  if (overflow > 0) {
    const scale = 1 - overflow;
    sizeFromAnchor(next, w * scale, h * scale, anchor);
  }

  next.left = clamp01(next.left);
  next.right = clamp01(next.right);
  next.top = clamp01(next.top);
  next.bottom = clamp01(next.bottom);
  void prev;
}

interface AspectAnchor {
  right: boolean;
  bottom: boolean;
}

// A top or bottom edge drives the height; every other handle drives the width.
function aspectLockedSize(next: Crop, handle: CropHandle, ratioNorm: number): [number, number] {
  const w = next.right - next.left;
  const h = next.bottom - next.top;
  return handle === 't' || handle === 'b' ? [h * ratioNorm, h] : [w, w / ratioNorm];
}

// Re-anchor: keep the corner opposite the moved handle fixed.
function anchorFor(handle: CropHandle): AspectAnchor {
  return {
    right: handle === 'tl' || handle === 'bl' || handle === 'l',
    bottom: handle === 'tl' || handle === 'tr' || handle === 't',
  };
}

function sizeFromAnchor(next: Crop, w: number, h: number, anchor: AspectAnchor): void {
  if (anchor.right) next.left = next.right - w;
  else next.right = next.left + w;
  if (anchor.bottom) next.top = next.bottom - h;
  else next.bottom = next.top + h;
}

function overflowFraction(next: Crop, w: number, h: number): number {
  const width = Math.max(w, 1e-6);
  const height = Math.max(h, 1e-6);
  return Math.max(
    pastEdge(-next.left, width),
    pastEdge(next.right - 1, width),
    pastEdge(-next.top, height),
    pastEdge(next.bottom - 1, height),
  );
}

function pastEdge(distance: number, extent: number): number {
  return distance > 0 ? distance / extent : 0;
}

/** Translate the whole crop rect by a normalized delta, clamped so it stays
 *  inside the image without resizing. */
export function moveCrop(crop: Crop, dnx: number, dny: number): Crop {
  const w = crop.right - crop.left;
  const h = crop.bottom - crop.top;
  let left = crop.left + dnx;
  let top = crop.top + dny;
  left = Math.max(0, Math.min(left, 1 - w));
  top = Math.max(0, Math.min(top, 1 - h));
  return { ...crop, left, top, right: left + w, bottom: top + h };
}

/** Build a centered crop rect of the given IMAGE-space aspect (width:height in
 *  pixels), as large as fits the frame. Used by the aspect-ratio presets. */
export function centeredCropForAspect(
  aspect: number,
  imgW: number,
  imgH: number,
  angle: number,
): Crop {
  if (aspect <= 0 || imgW <= 0 || imgH <= 0) {
    return { top: 0, left: 0, bottom: 1, right: 1, angle };
  }
  const imgAspect = imgW / imgH;
  let w: number;
  let h: number;
  if (aspect >= imgAspect) {
    // Crop is wider than the image — span full width, trim height.
    w = 1;
    h = imgAspect / aspect;
  } else {
    h = 1;
    w = aspect / imgAspect;
  }
  const left = (1 - w) / 2;
  const top = (1 - h) / 2;
  return { left, top, right: left + w, bottom: top + h, angle };
}

function clamp01(v: number): number {
  return Math.max(0, Math.min(1, v));
}
