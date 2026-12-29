// ImageCanvasComponent — center column; zoom + pan + before/after divider.
// Uses real decoded pixels via RawPipelineService for imported assets.
// Falls back to gradient placeholders for mock assets.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  Injector,
  OnDestroy,
  ViewChild,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
} from '@angular/core';
import { LibraryStateService } from '../../state/library-state.service';
import { WorkflowVariantSelectionService } from '../../xmp/workflow-variant-selection.service';
import { ImageCanvasAdjustmentEffect } from './image-canvas.adjustment-effect';
import { ImageCanvasComparison } from './image-canvas.comparison';
import { LibraryStore } from '../../state/library-store.service';
import { MuiButtonComponent } from '@maple-ui';
import { XmpAdjustmentRestoreService } from '../../xmp/xmp-adjustment-restore.service';
import { RawPipelineService } from '../../raw-pipeline/raw-pipeline.service';
import { ImageCanvasService } from './image-canvas.service';
import { AssetId } from '../../models/asset';
import { XmpSerializerService } from '../../xmp/xmp-serializer.service';
import {
  ImageCanvasGpuPresent,
  wireGpuKillSwitchEffect,
  wireScopeSampleEffect,
  type GpuPresentHost,
  type GpuKillSwitchHost,
} from './image-canvas.gpu-present';
import {
  computeEffectivePx,
  computeRefineTargetLongEdge,
  computeViewportTargetLongEdge,
  drawCanvas2d,
  clearCanvas2d,
} from './image-canvas.draw2d';
import { TwoPhaseRenderScheduler, type RenderSizing } from './image-canvas.two-phase';
import { CropOverlayComponent } from '../crop-overlay/crop-overlay.component';
import { MaskOverlayComponent } from '../mask-overlay/mask-overlay.component';
import { RetouchOverlayComponent } from '../retouch-overlay/retouch-overlay.component';
import { CropSessionService } from '../crop-overlay/crop-session.service';
import { GuidedGeometryOverlayComponent } from '../guided-geometry/guided-geometry-overlay.component';
import { GuidedGeometrySessionService } from '../guided-geometry/guided-geometry-session.service';
import { type AdjustmentModel } from '../../models/adjustment-model';
import { cropStraightenTransform, renderModelForCrop } from './image-canvas.crop';
import { CanvasPickOverlayComponent } from './canvas-pick-overlay.component';
import { runRender2d, type Render2dHost } from './image-canvas.render2d';
import { canUseLiveFastPath, buildLiveParams } from './image-canvas.live-params';
import { settleFailedAutoFit } from './image-canvas.fit-failure';
import { retryFailedByteLoad } from './image-canvas.byteload';
import { canvasDownloadProgress, canvasDeepDenoiseProgress } from './image-canvas.progress';
import { fetchAndLoadBytes, type ByteLoadError, type ByteLoadHost } from './image-canvas.byteload';
import { GpuFallbackNoticeService } from '../gpu-fallback-notice/gpu-fallback-notice.service';
import { EmbeddedPreviewService } from '../../raw-pipeline/embedded-preview.service';
import { ImageCanvasRawOpen } from './image-canvas.raw-open';
import { ImageCanvasFilmSync } from './image-canvas.film';
import { FilmLutService } from '../../film/film-lut.service';
import { ImageCanvasZoomHost } from './image-canvas.zoom-host';
import { createImageExtent, createNativeDetail } from './image-canvas.native-detail-host';
import { ImageCanvasFrameHandoff, shownFrameOf } from './image-canvas.frame-handoff';
import { PhotoFrameHandoffService } from './photo-frame-handoff.service';
import { ImageCanvasNativeDetail } from './image-canvas.native-detail';
import { HOST_CLASS, beforeAfterBtnClass as beforeAfterBtnClassFn } from './image-canvas.classes';

@Component({
  selector: 'editor-image-canvas',
  standalone: true,
  imports: [
    MuiButtonComponent,
    CropOverlayComponent,
    GuidedGeometryOverlayComponent,
    MaskOverlayComponent,
    RetouchOverlayComponent,
    CanvasPickOverlayComponent,
  ],
  templateUrl: './image-canvas.component.html',
  styleUrl: './image-canvas.component.scss',
  host: { class: HOST_CLASS },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ImageCanvasComponent
  implements AfterViewInit, OnDestroy, GpuPresentHost, Render2dHost, GpuKillSwitchHost, ByteLoadHost
{
  @ViewChild('canvas') canvasRef!: ElementRef<HTMLCanvasElement>;
  @ViewChild('wrap') wrapRef!: ElementRef<HTMLElement>;

  protected beforeAfterBtnClass = (active: boolean) => beforeAfterBtnClassFn(active); // image-canvas.classes.ts
  /** Hide the legacy zoom/before-after toolbar — the canvas-first Pro editor
   * (#1535) supplies both itself, so this would duplicate it. Defaults false
   * so the classic 3-column editor keeps its toolbar. */
  readonly hideToolbar = input<boolean>(false);
  /** Leaves out the file name in the corner, for a host that shows only the photo. */
  readonly hideName = input<boolean>(false);

  state = inject(LibraryStateService);
  canvasSvc = inject(ImageCanvasService);
  pipeline = inject(RawPipelineService);
  // Public for `GpuPresentHost` (serializes the model; 2D-fallback reporting, #2415).
  readonly xmpSerializer = inject(XmpSerializerService);
  readonly gpuFallback = inject(GpuFallbackNoticeService);
  private readonly embeddedPreview = inject(EmbeddedPreviewService);
  private readonly injector = inject(Injector);
  readonly cropSession = inject(CropSessionService);
  protected readonly guidedGeometry = inject(GuidedGeometrySessionService);
  readonly filmLut = inject(FilmLutService); // #2683, read by ImageCanvasFilmSync

  readonly loading = signal(false);
  readonly imageBitmap = signal<ImageBitmap | null>(null);
  readonly byteLoadError = signal<ByteLoadError | null>(null);

  // GPU live-render path (epic #925, P4b-web / #1038) — full scope/invariant
  // notes in `ImageCanvasGpuPresent`. Flag OFF keeps the 2D path the only route.
  readonly gpuPresent = new ImageCanvasGpuPresent(this);
  private readonly adjustmentEffect = new ImageCanvasAdjustmentEffect(
    this,
    inject(WorkflowVariantSelectionService),
  );
  readonly comparison = new ImageCanvasComparison(
    this,
    inject(LibraryStore),
    inject(XmpAdjustmentRestoreService),
    inject(WorkflowVariantSelectionService),
  );
  private cleanupComparison?: () => void;
  /** Opens on the viewer's picture and view, and leaves them its own on close. */
  readonly frameHandoff = new ImageCanvasFrameHandoff(this, inject(PhotoFrameHandoffService));
  readonly ownFrameShown = computed(() => this.gpuPresent.active() || this.imageBitmap() !== null);
  private cleanupFrameHandoff?: () => void;
  readonly filmSync = new ImageCanvasFilmSync(this, () => this.forceRerenderForFilm()); // #2683, public for Render2dHost (#3171)

  private ro?: ResizeObserver;
  // Non-private: read by `ImageCanvasZoomHost` (`ZoomHostHost`).
  wrapW = signal<number>(800);
  wrapH = signal<number>(600);
  private detachGestures?: () => void;
  private cleanupDecodeEffect?: () => void;
  private cleanupRerenderEffect?: () => void;
  private cleanupDrawEffect?: () => void;
  private cleanupRefineViewEffect?: () => void;
  private cleanupGpuKillSwitchEffect?: () => void; // #2340
  private cleanupEffectivePxEffect?: () => void;
  // Public for `GpuPresentHost` (the helper's stale guards read it); component-mutated.
  currentAssetId: AssetId | null = null;

  // ── Two-phase live render (#846 → #1101) ──────────────────────────────────
  // Fast/refine scheduling lives in `image-canvas.two-phase.ts`.
  readonly nativeDetail: ImageCanvasNativeDetail = createNativeDetail(
    this,
    () => this.gpuPresent.active() || this.cropSession.active(),
  );
  private readonly twoPhase = new TwoPhaseRenderScheduler({
    currentGeneration: () => this.renderGeneration,
    fastTargetPx: () => this.fastTargetPx(),
    refineTargetPx: () => this.refineTargetPx(),
    gpuActive: () => this.gpuPresent.active(),
    tryNativeDetail: (xmp, generation) => this.nativeDetail.render(xmp, generation),
    runRender: (xmp, generation, sizing) => this.runRender(xmp, generation, sizing),
  });
  // Retained focused-asset input; worker decode transfers a copy. Public for
  // `GpuKillSwitchHost` (#2340) — the kill-switch reopen reuses these
  // directly rather than re-reading/re-converting the source bytes.
  currentBytes: Uint8Array | null = null;
  currentExt = '';
  private readonly rawOpen = new ImageCanvasRawOpen(this, {
    embeddedPreview: this.embeddedPreview,
    byteLoadError: this.byteLoadError,
    imageBitmap: this.imageBitmap,
    currentAssetId: () => this.currentAssetId,
    coldOpenDone: () => this.coldOpenDone,
    gpuEnabled: () => this.gpuPresent.enabled,
    openGpu: (assetId, bytes, ext) => this.gpuPresent.open(assetId, bytes, ext),
    setCurrentInput: (bytes, ext) => {
      this.currentBytes = bytes;
      this.currentExt = ext;
    },
    recordPaintedDims: (width, height) => this.recordPaintedDims(width, height),
    hasHandedPicture: () => this.frameHandoff.picture() !== null,
  });
  // Public for `GpuPresentHost` (the helper drops stale session renders on it); component-bumped.
  renderGeneration = 0;
  byteLoadGeneration = 0;
  // Long edge of the bitmap currently painted; refine runs only when sharper.
  private paintedLongEdge = 0;
  // Cold open seeds As-Shot WB before the adjustment effect may render.
  // Otherwise the synchronous-byte path can queue a pre-seed 6500K decode.
  private readonly coldOpenReady = signal(false);
  get coldOpenDone(): boolean {
    return this.coldOpenReady();
  }
  set coldOpenDone(done: boolean) {
    this.coldOpenReady.set(done);
  }
  // Cold open records its seeded model to deduplicate the WB-seed effect.
  // Genuine edits change this key. Shared with the GPU cold-open host.
  lastRenderedXmp: string | null = null;

  // Zoom + gesture wiring (#1100) — extracted to `image-canvas.zoom-host.ts`
  // to keep this file under the file-size budget; `gestures`/`zoomLabel`
  // delegate straight through so the template bindings are unchanged.
  private readonly zoomHost = new ImageCanvasZoomHost(this);
  protected readonly gestures = this.zoomHost.gestures;
  readonly zoomLabel = this.zoomHost.zoomLabel;
  readonly zoomBadgeAction = this.zoomHost.zoomBadgeAction;

  readonly downloadProgress = computed(() =>
    canvasDownloadProgress(this.state.openDownloadProgress(), this.state.focusedAsset()),
  );
  readonly deepDenoiseProgress = computed(() => canvasDeepDenoiseProgress(this.pipeline));

  /** One extent for the zoom model and the draw, so neither jumps (#5746). */
  readonly imageExtent = createImageExtent(this);
  private effectivePx = computed(() => {
    const { w, h } = this.imageExtent() ?? {};
    return computeEffectivePx(this.zoomHost.cssZoom(), w, h, this.wrapW(), this.wrapH());
  });

  // Crop shows the full frame + live straighten under its interactive rect.
  /** CSS transform for the live straighten preview (rotate only). */
  protected readonly cropCanvasTransform = computed<string>(() => {
    const a = this.state.focusedAsset();
    const angle = a ? this.state.adjustmentFor(a.id)().crop.angle : 0;
    return cropStraightenTransform(this.cropSession.active(), angle);
  });

  /** Crop-stripped render model, shared by GPU and CPU cold-open dedup. */
  serializeForRender(model: AdjustmentModel): string {
    return this.xmpSerializer.serialize(renderModelForCrop(model, this.cropSession.active()));
  }

  captureRenderSerializer(): (model: AdjustmentModel) => string {
    const cropActive = this.cropSession.active();
    return (model) => this.xmpSerializer.serialize(renderModelForCrop(model, cropActive));
  }

  ngAfterViewInit(): void {
    this.ro = new ResizeObserver((entries) => {
      for (const e of entries) {
        this.wrapW.set(e.contentRect.width);
        this.wrapH.set(e.contentRect.height);
      }
    });
    this.ro.observe(this.wrapRef.nativeElement);
    this.wrapW.set(this.wrapRef.nativeElement.clientWidth || 800);
    this.wrapH.set(this.wrapRef.nativeElement.clientHeight || 600);

    // Zoom/pan gestures (#1100) — attached imperatively (non-passive wheel).
    this.detachGestures = this.gestures.attach(this.wrapRef.nativeElement);

    // #3397: publish the worker's out-of-band scope samples. See the helper.
    wireScopeSampleEffect(this, this.injector);

    // Watch focused asset — decode if it has bytes.
    const decodeEff = effect(
      () => {
        const a = this.state.focusedAsset();
        if (!a) {
          this.byteLoadGeneration++;
          this.nativeDetail.reset();
          this.currentAssetId = null;
          this.renderGeneration++;
          this.clearRerenderTimers();
          this.imageBitmap.set(null);
          this.canvasSvc.currentPixels.set(null);
          return;
        }
        if (a.id === this.currentAssetId) return; // same asset, skip
        this.currentAssetId = a.id;
        this.byteLoadGeneration++;
        this.state.resetAutoFit(a.id);
        this.adjustmentEffect.reset();
        // New asset → invalidate any in-flight adjustment re-render and drop
        // the retained bytes. `lastRenderedXmp` is reset so the first edit on
        // the new asset always renders; the cold-open decode records the
        // post-seed XMP below so the seed-driven effect fire dedups out.
        this.renderGeneration++;
        this.clearRerenderTimers();
        // Tear down any GPU live session from the previous asset (its surface is
        // bound to that image's dims; a new asset opens a fresh session + canvas).
        this.gpuPresent.teardown();
        this.filmSync.reset();
        this.nativeDetail.reset();
        this.currentBytes = null;
        this.currentExt = '';
        this.rawOpen.reset();
        this.lastRenderedXmp = null;
        this.coldOpenDone = false;
        this.canvasSvc.nativeDimensions.set(null);
        this.paintedLongEdge = 0;
        this.canvasSvc.paintedAspect.set(null);
        this.frameHandoff.open(a.id);
        this.byteLoadError.set(null);

        const bytes = this.state.bytesFor(a.id);
        if (bytes) {
          void this.loadReal(a.id, a.filename, bytes);
          return;
        }

        // Fetch backend bytes with a stale-asset guard. Both legacy absPath
        // and MapleAddress `slug:relPath` identify resolvable assets (#1325);
        // mock ids and UUID imports have neither.
        if (a.absPath || a.id.includes(':')) {
          fetchAndLoadBytes(this, a.id, a.filename);
          return;
        }

        settleFailedAutoFit(this, a.id, this.renderGeneration, this.state.autoFitRevisionFor(a.id));
        // Asset without a source — clear real bitmap, fall back to gradient.
        this.imageBitmap.set(null);
        this.canvasSvc.currentPixels.set(null);
      },
      { injector: this.injector },
    );
    this.cleanupDecodeEffect = () => decodeEff.destroy();
    this.cleanupFrameHandoff = this.frameHandoff.wire(this.injector);

    // Re-render the live canvas whenever the focused asset's adjustment model
    // changes (#846). Reading `adjustmentFor(id)()` registers a dependency on
    // the model signal, so a Profile toggle or slider move re-fires this
    // effect; the asset-switch case is handled by the decode effect above (and
    // skipped here via the `lastRenderedXmp` dedup).
    this.cleanupRerenderEffect = this.adjustmentEffect.wire(this.injector);
    this.cleanupComparison = this.comparison.wire(this.injector);

    // Re-render whenever view or decode state changes.
    const drawEff = effect(
      () => {
        void this.state.focusedAsset();
        void this.canvasSvc.pixelScale();
        void this.canvasSvc.pan();
        void this.canvasSvc.beforeAfterSplitX();
        void this.wrapW();
        void this.wrapH();
        void this.imageBitmap();
        if (this.gpuPresent.active()) this.gpuPresent.applyView();
        const covered = this.gpuPresent.active() && !this.frameHandoff.picture();
        if (covered && this.canvasSvc.beforeAfterSplitX() === null) {
          if (this.canvasRef?.nativeElement) clearCanvas2d(this.canvasRef.nativeElement);
        } else this.draw();
      },
      { injector: this.injector },
    );
    this.cleanupDrawEffect = () => drawEff.destroy();

    // Zooming in (or growing the viewport) raises the refine target above what
    // the canvas currently shows — schedule a refine pass for the CURRENT
    // model so the zoomed view sharpens up to `native × min(scale, 1)` without
    // requiring an edit (#1101). Debounced like the edit refine so a zoom burst
    // coalesces. GPU live path: no refine (viewport-sized #1080; CSS-upscales).
    const refineViewEff = effect(
      () => {
        void this.canvasSvc.pixelScale();
        void this.wrapW();
        void this.wrapH();
        void this.canvasSvc.pan();
        void this.canvasSvc.beforeAfterSplitX();
        if (!this.coldOpenDone || !this.currentBytes || this.gpuPresent.active()) return;
        const a = this.state.focusedAsset();
        if (!a || a.id !== this.currentAssetId) return;
        // Untracked: the rerender effect owns model-driven renders; this
        // effect only reacts to view geometry.
        const xmp = untracked(() => this.serializeForRender(this.state.adjustmentFor(a.id)()));
        this.twoPhase.scheduleRefine(xmp, this.renderGeneration);
      },
      { injector: this.injector },
    );
    this.cleanupRefineViewEffect = () => refineViewEff.destroy();

    // Kill switch (#2340): tear down + reopen through 2D when the operator
    // flips GpuLiveRenderGate off mid-session. See wireGpuKillSwitchEffect's
    // doc comment for why this can't just wait for the next asset open.
    this.cleanupGpuKillSwitchEffect = wireGpuKillSwitchEffect(this, this.gpuPresent, this.injector);

    const effectivePxEff = effect(() => this.canvasSvc.effectivePx.set(this.effectivePx()), {
      injector: this.injector,
    });
    this.cleanupEffectivePxEffect = () => effectivePxEff.destroy();
  }

  ngOnDestroy(): void {
    const shown = shownFrameOf(this);
    if (shown) this.frameHandoff.close(shown);
    this.cleanupFrameHandoff?.();
    this.nativeDetail.reset();
    this.ro?.disconnect();
    this.detachGestures?.();
    this.cleanupDecodeEffect?.();
    this.cleanupRerenderEffect?.();
    this.cleanupDrawEffect?.();
    this.cleanupComparison?.();
    this.cleanupRefineViewEffect?.();
    this.cleanupGpuKillSwitchEffect?.();
    this.cleanupEffectivePxEffect?.();
    this.canvasSvc.effectivePx.set(null);
    this.clearRerenderTimers();
    // Invalidate any in-flight re-render so a late decode can't touch a
    // destroyed component's signals.
    this.renderGeneration++;
    // Tear down the GPU live session (frees the worker-side GPU handle + removes
    // the GPU canvas element); no-op on the flag-off path.
    this.gpuPresent.teardown();
    this.imageBitmap()?.close();
  }

  // ── Render-target math (#1101, docs/zoom.md): pure formulas live in
  // `image-canvas.draw2d.ts`; these wrappers wire the signals into them.
  // Fast-phase target: the viewport long edge, floored at 1 (degenerate wrap).
  // Public for `Render2dHost`.
  fastTargetPx(): number {
    return this.viewportTargetLongEdge() ?? 1;
  }

  /** Refine-phase target — see `computeRefineTargetLongEdge`. */
  private refineTargetPx(): number | null {
    const native = this.canvasSvc.nativeDimensions();
    if (!native) return null;
    return computeRefineTargetLongEdge({
      zoom: this.zoomHost.cssZoom(),
      nativeW: native.w,
      nativeH: native.h,
      wrapW: this.wrapW(),
      wrapH: this.wrapH(),
      dpr: this.zoomHost.dpr(),
      fastTarget: this.fastTargetPx(),
      paintedLongEdge: this.paintedLongEdge,
    });
  }

  async loadReal(assetId: AssetId, filename: string, bytes: Uint8Array): Promise<void> {
    await this.rawOpen.load(assetId, filename, bytes);
  }

  /** Record the painted bitmap's long edge + aspect (`Render2dHost`). */
  recordPaintedDims(w: number, h: number): void {
    this.paintedLongEdge = Math.max(w, h);
    this.canvasSvc.paintedAspect.set({ w, h });
  }

  /** Schedule a refine pass (`Render2dHost`). */
  scheduleRefine(xmp: string, generation: number): void {
    this.twoPhase.scheduleRefine(xmp, generation);
  }

  /** `ByteLoadHost`: re-attempt the fetch behind `byteLoadError` (Retry button). */
  retryByteLoad(): void {
    retryFailedByteLoad(this);
  }

  // ── GpuPresentHost ───────────────────────────────────────────────────────
  // The helper reaches the public signals/services above directly; the gate,
  // CSS layout, develop target (#1080) + native-dims record need methods here.
  /** Open the adjustment-effect gate once the GPU cold-open has presented. */
  markColdOpenDone(): void {
    this.coldOpenDone = true;
  }
  /** Whether the failed full decode still has a valid camera preview to show. */
  hasProvisionalPreview(assetId: AssetId): boolean {
    return this.rawOpen.hasProvisionalPreview(assetId);
  }
  /** The 2D decoder replaced the provisional camera preview with final pixels. */
  clearProvisionalPreview(assetId: AssetId): void {
    this.rawOpen.clearProvisionalPreview(assetId);
  }

  /** The GPU canvas's CSS layout, mirrored from the 2D canvas. */
  currentLayout(): { canvasW: number; canvasH: number; pan: { x: number; y: number } } {
    const { canvasW, canvasH } = this.effectivePx();
    return { canvasW, canvasH, pan: this.canvasSvc.pan() };
  }
  /** GPU develop target (#1080): viewport long edge in real px; `undefined` → WASM's 2048 cap. */
  viewportTargetLongEdge(): number | undefined {
    return computeViewportTargetLongEdge(this.wrapW(), this.wrapH());
  }

  /** Record the session reply's native dims (#1080) for the refine/zoom math. */
  recordNativeDims(w: number, h: number): void {
    if (w && h) this.canvasSvc.nativeDimensions.set({ w, h });
  }

  /**
   * Schedule the two-phase render for the current adjustment model. Called
   * from the adjustment effect on every model tick; the scheduler fires the
   * fast phase immediately (coalesced latest-wins) and the refine phase
   * behind the trailing debounce.
   */
  scheduleRerender(xmp: string): void {
    // Bump the generation so any render already in flight (from an earlier
    // edit) drops its result instead of painting stale pixels.
    this.renderGeneration++;
    this.nativeDetail.reset();
    this.twoPhase.schedule(xmp, this.renderGeneration);
  }

  clearRerenderTimers(): void {
    this.twoPhase.clear();
  }

  private forceRerenderForFilm(): void {
    this.adjustmentEffect.reset();
    const a = this.state.focusedAsset();
    if (!a || a.id !== this.currentAssetId) return;
    this.lastRenderedXmp = null;
    this.scheduleRerender(this.serializeForRender(this.state.adjustmentFor(a.id)()));
  }

  /**
   * Re-render the retained RAW bytes with the given XMP at `sizing`'s target
   * and publish the result — only if `generation` is still current when the
   * render returns (renders run to completion behind a serialization gate; a
   * stale result is dropped, never painted). On the GPU live path (#1038)
   * this delegates to `gpuPresent.render()` (`sizing` is ignored there).
   */
  private async runRender(xmp: string, generation: number, sizing: RenderSizing): Promise<void> {
    const bytes = this.currentBytes;
    if (!bytes) return;

    if (this.gpuPresent.active()) {
      const a = this.state.focusedAsset();
      let params: Float32Array | undefined = undefined;
      if (a) {
        const model = this.state.adjustmentFor(a.id)();
        // #1914: only take the scalar fast path when it can faithfully render
        // the model. HSL / tone / split-tone / sharpen / NR / profile edits it
        // can't carry leave `params` undefined, so `gpuPresent.render` routes
        // through the full render(xmp) path instead of silently dropping them.
        if (canUseLiveFastPath(model, this.gpuPresent.prefixModel)) params = buildLiveParams(model);
      }
      // The helper presents to the OffscreenCanvas + stale-guards on `generation`,
      // returning whether to record the result (see its `render()` doc).
      const accepted = await this.gpuPresent.render(xmp, generation, params);
      if (accepted) this.lastRenderedXmp = xmp;
      return;
    }

    // WASM-CPU re-render + paint (image-canvas.render2d.ts).
    await runRender2d(this, xmp, generation, sizing, bytes, this.currentExt);
  }

  /**
   * Draw into the viewport-sized backing store (#1101) — the paint path lives
   * in `image-canvas.draw2d.ts` (`drawCanvas2d`); this gathers the signal
   * inputs. The signal reads stay inside the draw effect's synchronous call,
   * so its dependency set is unchanged by the extraction.
   */
  private draw(): void {
    const canvas = this.canvasRef?.nativeElement;
    if (!canvas) return;
    const { canvasW, canvasH } = this.effectivePx();
    drawCanvas2d(canvas, {
      wrapW: this.wrapW(),
      wrapH: this.wrapH(),
      canvasW,
      canvasH,
      pan: this.canvasSvc.pan(),
      bitmap: this.imageBitmap() ?? this.frameHandoff.picture(),
      before: this.comparison.bitmap(),
      overlayOnly: this.gpuPresent.active() && !this.frameHandoff.picture(),
      detail: this.nativeDetail.visibleOverlay(),
      split: this.canvasSvc.beforeAfterSplitX(),
      gradientUrl: this.state.focusedAsset()?.thumbnailGradient,
    });
  }

  // ── Gestures (#1100, spec §5.0/§5.2) — routing lives in CanvasZoomGestures ─
  /** Cmd/Ctrl+0 → fit, Cmd/Ctrl+1 → 100% (bare 0/1 stay S5 tool/rating keys). */
  @HostListener('document:keydown', ['$event'])
  onKeydown(e: KeyboardEvent): void {
    this.zoomHost.onKeydown(e);
  }

  onDividerDrag(e: PointerEvent): void {
    this.zoomHost.onDividerDrag(e);
  }
}
