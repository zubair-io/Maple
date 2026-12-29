import { computed, type Signal } from '@angular/core';
import type { ImageCanvasComponent } from './image-canvas.component';
import { ImageCanvasNativeDetail } from './image-canvas.native-detail';
import { isNonRawExtension } from '../../state/raw-extensions';
import { isIdentityCrop } from '../../models/adjustment-model';
import { resolveCanvasImageExtent } from './image-canvas.crop';
import { computeEffectivePx, type EffectivePx } from './image-canvas.draw2d';
import { sizeToFitBy } from './photo-rect';

type Extent = { w: number; h: number };

/** The extent the zoom model and the draw share (`resolveCanvasImageExtent`). */
export function canvasImageExtent(host: ImageCanvasComponent): Extent | null {
  const asset = host.state.focusedAsset();
  return resolveCanvasImageExtent({
    painted: host.canvasSvc.paintedAspect(),
    native: host.canvasSvc.nativeDimensions(),
    assetW: asset?.width,
    assetH: asset?.height,
    crop: asset ? host.state.adjustmentFor(asset.id)().crop : undefined,
    cropToolActive: host.cropSession.active(),
  });
}

/** The extent as a signal that only fires when the size really changes. */
export function createImageExtent(host: ImageCanvasComponent): Signal<Extent | null> {
  return computed(() => canvasImageExtent(host), {
    equal: (a, b) => a?.w === b?.w && a?.h === b?.h,
  });
}

interface ZoomView {
  cssZoom(): 'fit' | number;
  dpr(): number;
}

/** What the photo is sized by. At fit that is the viewer's size for it, but for a new shape. */
export function createShownExtent(
  host: ImageCanvasComponent,
  zoom: ZoomView,
): Signal<Extent | null> {
  return computed(() => {
    const extent = host.imageExtent();
    if (!extent || zoom.cssZoom() !== 'fit') return extent;
    const frame = { w: host.wrapW(), h: host.wrapH() };
    return sizeToFitBy(extent, host.frameHandoff.viewerExtent(), frame, zoom.dpr());
  });
}

/** Where the photo is drawn, for the canvases and everything over them. */
export function createEffectivePx(host: ImageCanvasComponent, zoom: ZoomView): Signal<EffectivePx> {
  return computed(() => {
    const { w, h } = host.shownExtent() ?? {};
    const at = { pan: host.canvasSvc.pan(), dpr: zoom.dpr() };
    return computeEffectivePx(zoom.cssZoom(), w, h, host.wrapW(), host.wrapH(), at);
  });
}

/** The component owns signals; the patch controller owns retained resources. */
export function createNativeDetail(
  host: ImageCanvasComponent,
  disabled: () => boolean,
): ImageCanvasNativeDetail {
  return new ImageCanvasNativeDetail({
    pipeline: host.pipeline,
    currentInput: () => {
      const asset = host.state.focusedAsset();
      return asset && asset.id === host.currentAssetId && host.currentBytes
        ? {
            assetId: asset.id,
            bytes: host.currentBytes,
            ext: host.currentExt,
            generation: host.renderGeneration,
            xmp: host.serializeForRender(host.state.adjustmentFor(asset.id)()),
          }
        : null;
    },
    detailView: () => {
      const asset = host.state.focusedAsset();
      const dims = host.canvasSvc.nativeDimensions();
      if (
        disabled() ||
        !asset ||
        !dims ||
        isNonRawExtension(host.currentExt) ||
        host.canvasSvc.beforeAfterSplitX() !== null ||
        host.canvasSvc.pixelScale() < 1
      )
        return null;
      if (!isIdentityCrop(host.state.adjustmentFor(asset.id)().crop)) return null;
      return {
        nativeW: dims.w,
        nativeH: dims.h,
        wrapW: host.wrapW(),
        wrapH: host.wrapH(),
        ...host.currentLayout(),
      };
    },
  });
}
