// Gathers what the 2D canvas shows from the component's signals. The reads run
// inside the draw effect's synchronous call, so they are its dependencies.

import type { ImageCanvasComponent } from './image-canvas.component';
import { drawCanvas2d, type EffectivePx } from './image-canvas.draw2d';

export function paintCanvas(host: ImageCanvasComponent, shown: EffectivePx): void {
  const canvas = host.canvasRef?.nativeElement;
  if (!canvas) return;
  const handed = host.frameHandoff.picture();
  drawCanvas2d(canvas, {
    wrapW: host.wrapW(),
    wrapH: host.wrapH(),
    left: shown.left,
    top: shown.top,
    canvasW: shown.canvasW,
    canvasH: shown.canvasH,
    bitmap: host.frameHandoff.ownBitmap() ?? handed ?? host.imageBitmap(),
    before: host.comparison.bitmap(),
    overlayOnly: host.gpuPresent.active() && !handed,
    detail: host.nativeDetail.visibleOverlay(),
    split: host.canvasSvc.beforeAfterSplitX(),
    gradientUrl: host.state.focusedAsset()?.thumbnailGradient,
  });
}
