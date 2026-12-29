// mask-overlay.component.ts — interactive local-adjustment mask overlay
// (#1541), the masking sibling of `CropOverlayComponent`.
//
// Renders over the live canvas while the Mask tool is armed. Draws the
// SELECTED layer only: a translucent red weight visualisation (a direct read
// of `w ∈ [0, 1]` through `evaluateMaskWeight`, the port of raw-core's
// evaluator, so the tint IS what the render applies) and the shape's drag
// handles — pin + axis for a linear gradient, center + two radius pins + a
// rotation pin for a radial mask. Every drag writes the layer through
// `MaskSessionService`, which re-renders the canvas live (the serialized
// sidecar carries the stack); one undo entry per gesture.
//
// Geometry: the footprint is the DISPLAYED image's fit rect (the mask tool
// forces fit on entry, so the painted image maps 1:1 onto it); the canvas
// map folds the applied crop/straighten in, so a mask on a cropped image is
// drawn where raw-core applies it. The pure math is `mask-geometry.ts`.
//
// A brush layer (#360) has no handles: pointer-down starts a stroke, and the
// tint is the dab series stamped through `rasterizeBrushDabs` (the port of
// raw-core's rasterizer, so again the tint IS what the render applies). One
// undo entry per stroke.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';

import { LibraryStateService } from '../../state/library-state.service';
import { ImageCanvasService } from '../image-canvas/image-canvas.service';
import { MaskSessionService } from './mask-session.service';
import {
  isGeometricMask,
  type BrushDab,
  type BrushMask,
  type LocalMask,
  type MaskPoint,
} from '../../models/local-adjustment';
import type { Footprint } from '../crop-overlay/crop-geometry';
import { OverlayDrag, OverlayPlacement } from '../crop-overlay/overlay-host';
import {
  MASK_HANDLE_NAME,
  type MaskCanvasMap,
  type MaskHandle,
  applyProjection,
  dragMaskHandle,
  ellipseOutline,
  evaluateMaskWeight,
  hitTestMaskHandle,
  maskFromScreen,
  maskHandles,
  maskToScreen,
  sampleRasterProjected,
} from './mask-geometry';
import {
  StrokeSmoother,
  appendedBrushDigest,
  applyPressure,
  interpolateDabs,
  mapDabsToCrop,
  stampBrushDabs,
} from './mask-brush';

/** Grab radius for the handles, in CSS px — matches the crop overlay. */
const HANDLE_TOLERANCE = 14;

/** Pressure only a pen measures: a mouse reports a fixed 0.5 while pressed,
 *  which must paint at full size like Apple's pointer does, not at half. */
const penPressure = (ev: PointerEvent): number => (ev.pointerType === 'pen' ? ev.pressure : 0);
/** Raster resolution of the weight tint along the footprint's long edge. */
const TINT_LONG_EDGE = 192;
/** Tint colour (`--pro-accent`, #C4493A) and peak opacity at `w = 1`. */
const TINT_RGB = [0xc4, 0x49, 0x3a] as const;
const TINT_PEAK_ALPHA = 0.55;

interface DragState {
  handle: MaskHandle;
  startMask: LocalMask;
  anchor: MaskPoint;
}

interface HandleView {
  handle: MaskHandle;
  x: number;
  y: number;
  r: number;
  name: string;
}

@Component({
  selector: 'editor-mask-overlay',
  standalone: true,
  templateUrl: './mask-overlay.component.html',
  styleUrl: './mask-overlay.component.scss',
  host: {
    class: 'absolute inset-0 z-[8] [touch-action:none]',
    // Always mounted by the canvas; hidden (and out of the pointer stream)
    // unless the Mask tool is armed.
    '[class.hidden]': '!session.active()',
  },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MaskOverlayComponent implements AfterViewInit, OnDestroy {
  private readonly host = inject(ElementRef<HTMLElement>);
  private readonly library = inject(LibraryStateService);
  private readonly canvasSvc = inject(ImageCanvasService);
  protected readonly session = inject(MaskSessionService);

  private readonly tintCanvas = viewChild<ElementRef<HTMLCanvasElement>>('tint');
  private readonly drag = new OverlayDrag<DragState>();
  private readonly stroke = new OverlayDrag<StrokeSmoother>();

  /** Host size, applied crop, fit footprint and the full-frame ↔ screen map
   *  — shared with every other canvas overlay (`overlay-host.ts`). */
  private readonly placement = new OverlayPlacement(
    () => this.host.nativeElement,
    this.library,
    this.canvasSvc,
    'source-frame',
  );
  protected readonly footprint = this.placement.footprint;
  protected readonly map = this.placement.map;

  protected readonly mask = this.session.selectedMask;

  /** SVG path for the shape: the gradient axis, or the ellipse outline plus
   *  its rotation lead. */
  protected readonly shapePath = computed<string>(() => {
    const mask = this.mask();
    // A bitmap or everywhere mask has no parametric outline to draw (#3300).
    if (!mask || !isGeometricMask(mask)) return '';
    const map = this.map();
    if (mask.kind === 'linear') {
      const s = maskToScreen(map, mask.start);
      const e = maskToScreen(map, mask.end);
      return `M${s.x} ${s.y}L${e.x} ${e.y}`;
    }
    const outline = ellipseOutline(mask.center, mask.radii, mask.angle).map((p) =>
      maskToScreen(map, p),
    );
    const ring = outline.map((p, i) => `${i === 0 ? 'M' : 'L'}${p.x} ${p.y}`).join('') + 'Z';
    const handles = maskHandles(mask);
    const rx = handles.find((h) => h.handle === 'radialRadiusX')?.point;
    const rot = handles.find((h) => h.handle === 'radialRotate')?.point;
    if (!rx || !rot) return ring;
    const a = maskToScreen(map, rx);
    const b = maskToScreen(map, rot);
    return `${ring}M${a.x} ${a.y}L${b.x} ${b.y}`;
  });

  protected readonly handles = computed<HandleView[]>(() => {
    const mask = this.mask();
    if (!mask) return [];
    const map = this.map();
    return maskHandles(mask).map(({ handle, point }) => {
      const s = maskToScreen(map, point);
      const big = handle === 'linearBody' || handle === 'radialCenter';
      return { handle, x: s.x, y: s.y, r: big ? 7 : 6, name: MASK_HANDLE_NAME[handle] };
    });
  });

  protected readonly description = computed<string>(() => {
    const mask = this.mask();
    if (!mask) return 'No mask selected';
    if (mask.kind === 'linear') return 'Linear gradient mask';
    if (mask.kind === 'bitmap') return 'Person skin mask';
    if (mask.kind === 'everywhere') return 'Whole-image mask';
    if (mask.kind === 'brush') return 'Brush mask';
    return mask.invert ? 'Inverted radial mask' : 'Radial mask';
  });

  /** One reusable raster buffer for the tint — re-sized only when the
   *  footprint aspect changes, so a drag frame allocates nothing. */
  private tintBuffer: ImageData | null = null;
  private readonly brushTintCache: BrushTintCache = {
    width: 0,
    height: 0,
    acc: new Float32Array(0),
    stampedCount: 0,
    mappingKey: '',
  };

  constructor() {
    // Mask editing is fit-zoom-only (M3): the footprint maps 1:1 onto the
    // painted image only at fit + zero pan, so arming the tool snaps there.
    effect(() => {
      const active = this.session.active();
      this.canvasSvc.setFitFootprintOverlay('mask', active);
      if (active) this.canvasSvc.zoomToFit();
    });
    // Redraw the weight tint whenever the selected mask or the geometry
    // moves — but only while the tool is armed. The overlay stays mounted and
    // the selection survives disarming, so without this gate a resize, a crop
    // edit or an undo would rasterise a tint nobody can see. `active()` is
    // read first, so re-arming re-runs the effect and repaints immediately.
    effect(() => {
      if (!this.session.active()) return;
      const mask = this.session.selected()?.mask ?? null;
      const map = this.map();
      const canvas = this.tintCanvas()?.nativeElement;
      if (!canvas) return;
      this.tintBuffer = drawWeightTint(canvas, mask, map, this.tintBuffer, this.brushTintCache);
    });
  }

  ngAfterViewInit(): void {
    this.placement.observe();
  }

  ngOnDestroy(): void {
    this.canvasSvc.setFitFootprintOverlay('mask', false);
    this.placement.destroy();
  }

  // ── Pointer interaction ────────────────────────────────────────────────

  protected onPointerDown(ev: PointerEvent): void {
    const mask = this.mask();
    if (!mask) return;
    const { px, py } = this.localPoint(ev);
    if (mask.kind === 'brush') {
      const at = maskFromScreen(this.map(), px, py);
      if (!at) return;
      // One undo entry per stroke — opened before the first dab lands.
      this.session.beginGesture();
      const smoother = new StrokeSmoother();
      smoother.reset(at);
      this.stroke.begin(ev, smoother);
      this.stampStrokeSegment(mask, at, at, penPressure(ev));
      return;
    }
    const handle = hitTestMaskHandle(px, py, mask, this.map(), HANDLE_TOLERANCE);
    if (!handle) return;
    const anchor = maskFromScreen(this.map(), px, py);
    if (!anchor) return;
    // One undo entry per gesture — opened before the first mutation lands.
    this.session.beginGesture();
    this.drag.begin(ev, {
      handle,
      startMask: mask,
      anchor,
    });
  }

  protected onPointerMove(ev: PointerEvent): void {
    const stroking = this.stroke.active;
    if (stroking) {
      const mask = this.mask();
      if (mask?.kind !== 'brush') return;
      const { px, py } = this.localPoint(ev);
      const segment = stroking.segment(maskFromScreen(this.map(), px, py));
      if (segment) {
        this.stampStrokeSegment(mask, segment.from, segment.to, penPressure(ev));
      }
      ev.preventDefault();
      return;
    }
    const drag = this.drag.active;
    if (!drag) return;
    const { px, py } = this.localPoint(ev);
    const point = maskFromScreen(this.map(), px, py);
    if (!point) return;
    this.session.setShape(dragMaskHandle(drag.startMask, drag.handle, point, drag.anchor));
    ev.preventDefault();
  }

  /** Lay the pointer segment's dabs onto the stroke (a tap stamps one). */
  private stampStrokeSegment(
    mask: BrushMask,
    from: MaskPoint,
    to: MaskPoint,
    pressure: number,
  ): void {
    const a = this.library.focusedAsset();
    const aspect = a?.width && a?.height ? a.width / a.height : 1;
    const { radius, weight } = applyPressure(
      this.session.brush.size(),
      this.session.brush.flow(),
      pressure,
    );
    const dabs = interpolateDabs(from, to, aspect, {
      radius,
      feather: this.session.brush.feather(),
      weight,
      erase: this.session.brush.erase(),
    });
    if (dabs.length === 0) return;
    this.session.setShape({
      ...mask,
      dabs: [...mask.dabs, ...dabs],
      digest: appendedBrushDigest(mask, dabs),
    });
  }

  protected onPointerUp(ev: PointerEvent): void {
    const stroking = this.stroke.active;
    const mask = this.mask();
    if (stroking && mask?.kind === 'brush') {
      // The smoother trails the pointer; land the stroke where it was released.
      const { px, py } = this.localPoint(ev);
      const segment = stroking.segment(maskFromScreen(this.map(), px, py), true);
      if (segment) {
        this.stampStrokeSegment(mask, segment.from, segment.to, penPressure(ev));
      }
    }
    this.stroke.end(ev, this.session);
    this.drag.end(ev, this.session);
  }

  protected readonly cursor = signal<string>('default');

  protected onHover(ev: PointerEvent): void {
    if (this.drag.active || this.stroke.active) return;
    const mask = this.mask();
    if (mask?.kind === 'brush') {
      this.cursor.set('crosshair');
      return;
    }
    const { px, py } = this.localPoint(ev);
    const handle = mask ? hitTestMaskHandle(px, py, mask, this.map(), HANDLE_TOLERANCE) : null;
    this.cursor.set(handle === null ? 'default' : handle === 'radialRotate' ? 'grab' : 'move');
  }

  private localPoint(ev: PointerEvent): { px: number; py: number } {
    return this.placement.localPoint(ev);
  }
}

/** Raster size along the footprint's aspect, `TINT_LONG_EDGE` on the long side. */
function tintRasterSize(fp: Footprint): { width: number; height: number } {
  const aspect = fp.width > 0 && fp.height > 0 ? fp.width / fp.height : 1.5;
  return aspect >= 1
    ? { width: TINT_LONG_EDGE, height: Math.max(1, Math.round(TINT_LONG_EDGE / aspect)) }
    : { width: Math.max(1, Math.round(TINT_LONG_EDGE * aspect)), height: TINT_LONG_EDGE };
}

interface BrushTintCache {
  width: number;
  height: number;
  acc: Float32Array;
  stampedCount: number;
  mappingKey: string;
}

/** Fill `image` with the tint: each raster pixel is a crop-normalized point,
 *  mapped to full-frame coordinates through the crop map and evaluated with
 *  the same math the render pipeline runs. A brush layer stamps its dab
 *  series instead — per-pixel evaluation would re-stamp the stroke per query
 *  point, so the weight comes from the rasterizer both here and in the
 *  render. */
function fillTint(
  image: ImageData,
  mask: LocalMask,
  map: MaskCanvasMap,
  brushCache?: BrushTintCache | null,
): void {
  if (mask.kind === 'brush') {
    fillBrushTint(image, mask.dabs, map, brushCache);
    return;
  }
  if (brushCache) brushCache.stampedCount = 0;
  const { width, height, data } = image;
  for (let j = 0; j < height; j++) {
    const v = (j + 0.5) / height;
    for (let i = 0; i < width; i++) {
      const p = applyProjection(map.presentedToFrame, { x: (i + 0.5) / width, y: v });
      const w =
        p.x >= 0 && p.x <= 1 && p.y >= 0 && p.y <= 1 ? evaluateMaskWeight(mask, p.x, p.y) : 0;
      setTintPixel(data, j * width + i, w);
    }
  }
}

function setTintPixel(data: Uint8ClampedArray, index: number, weight: number): void {
  const base = index * 4;
  data[base] = TINT_RGB[0];
  data[base + 1] = TINT_RGB[1];
  data[base + 2] = TINT_RGB[2];
  data[base + 3] = Math.round(Math.min(1, Math.max(0, weight)) * TINT_PEAK_ALPHA * 255);
}

function stampTintDabs(
  acc: Float32Array,
  dabs: readonly BrushDab[],
  width: number,
  height: number,
  map?: MaskCanvasMap,
): void {
  if (map) {
    const cropWidth = Math.hypot(map.cropToFull.a, map.cropToFull.b / map.imageAspect);
    const radiusScale = cropWidth > 1e-9 ? 1 / cropWidth : 1;
    dabs = mapDabsToCrop(dabs, map.fullToCrop, radiusScale);
  }
  stampBrushDabs(acc, dabs, width, height);
}

function brushTintRaster(
  dabs: readonly BrushDab[],
  width: number,
  height: number,
  mappingKey: string,
  cache?: BrushTintCache | null,
  map?: MaskCanvasMap,
): Float32Array {
  if (
    cache &&
    cache.width === width &&
    cache.height === height &&
    cache.mappingKey === mappingKey &&
    cache.stampedCount <= dabs.length
  ) {
    if (cache.stampedCount < dabs.length) {
      stampTintDabs(cache.acc, dabs.slice(cache.stampedCount), width, height, map);
      cache.stampedCount = dabs.length;
    }
    return cache.acc;
  }
  const acc = new Float32Array(width * height);
  stampTintDabs(acc, dabs, width, height, map);
  if (cache) {
    cache.width = width;
    cache.height = height;
    cache.acc = acc;
    cache.mappingKey = mappingKey;
    cache.stampedCount = dabs.length;
  }
  return acc;
}

/** Tint a brush layer: map the dab series into crop space and stamp it at
 *  tint resolution. Stamped incrementally (#4416) into `cache.acc` so a growing
 *  stroke does not re-rasterize its whole history on every pointermove. */
function fillBrushTint(
  image: ImageData,
  dabs: readonly BrushDab[],
  map: MaskCanvasMap,
  cache?: BrushTintCache | null,
): void {
  const { data, width, height } = image;
  if (map.hasGeometry) {
    const long = Math.max(width, height);
    const frameW = map.imageAspect >= 1 ? long : Math.max(1, Math.round(long * map.imageAspect));
    const frameH = map.imageAspect >= 1 ? Math.max(1, Math.round(long / map.imageAspect)) : long;
    const mappingKey = `frame:${map.presentedToFrame.matrix.join(',')},${map.imageAspect}`;
    const acc = brushTintRaster(dabs, frameW, frameH, mappingKey, cache);
    for (let j = 0; j < height; j++) {
      for (let i = 0; i < width; i++) {
        const w = sampleRasterProjected(
          acc,
          frameW,
          frameH,
          map,
          (i + 0.5) / width,
          (j + 0.5) / height,
        );
        setTintPixel(data, j * width + i, w);
      }
    }
    return;
  }
  const mappingKey = `${map.fullToCrop.a},${map.fullToCrop.b},${map.fullToCrop.c},${map.fullToCrop.d},${map.fullToCrop.tx},${map.fullToCrop.ty},${map.imageAspect}`;

  const acc = brushTintRaster(dabs, width, height, mappingKey, cache, map);

  for (let i = 0; i < acc.length; i++) {
    setTintPixel(data, i, acc[i]);
  }
}

/**
 * Rasterise the mask's weight into the tint canvas over the DISPLAYED
 * footprint, reusing `buffer` when it already has the raster's size (a drag
 * frame then allocates nothing) and resizing the canvas — which clears and
 * reallocates its backing store — only when the raster size changes.
 */
function drawWeightTint(
  canvas: HTMLCanvasElement,
  mask: LocalMask | null,
  map: MaskCanvasMap,
  buffer: ImageData | null = null,
  brushCache?: BrushTintCache | null,
): ImageData | null {
  const { width, height } = tintRasterSize(map.footprint);
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  const ctx = canvas.getContext('2d');
  if (!ctx) return buffer;
  if (!mask) {
    ctx.clearRect(0, 0, width, height);
    if (brushCache) brushCache.stampedCount = 0;
    return buffer;
  }
  const image =
    buffer && buffer.width === width && buffer.height === height
      ? buffer
      : ctx.createImageData(width, height);
  fillTint(image, mask, map, brushCache);
  ctx.putImageData(image, 0, 0);
  return image;
}
