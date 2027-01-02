package app.justmaple.aperture.data

import android.graphics.Bitmap
import android.view.Surface

object NativeBridge {
    init {
        System.loadLibrary("maple_jni")
    }

    external fun createRenderer(): Long

    external fun closeRenderer(renderer: Long)

    external fun open(path: String, xml: String, edge: Int, renderer: Long): Long

    external fun openAt(fd: Int, extension: String, xml: String, edge: Int, renderer: Long): Long

    external fun close(handle: Long)

    external fun values(handle: Long): String

    external fun parametricCurve(xml: String): String

    /** Points the shared crop overlay surface extends past the viewport on every side (#5715). */
    external fun cropOverlayOverscan(): Double

    /** Rasterizes the shared crop overlay into an RGBA_8888 [bitmap]; see `crop_overlay.rs`. */
    external fun cropOverlay(bitmap: Bitmap, params: DoubleArray, active: Int)

    external fun cropHandleCenters(params: DoubleArray): DoubleArray

    /** Outputs at `x = i / samples` for interleaved `[x, y]` knots, from raw-core's evaluator. */
    external fun pointCurve(knots: FloatArray, samples: Int): FloatArray

    external fun openNativeDetail(path: String): Long
    external fun copyNativeDetail(handle: Long): Long
    external fun closeNativeDetail(source: Long)
    external fun outputPrimaries(handle: Long): Int
    external fun platformNativeDetailFits(width: Int, height: Int, sourceBytes: Long): Boolean
    external fun nativeDimensions(path: String, extension: String): Long

    external fun nativeDimensionsAt(fd: Int, extension: String): Long

    external fun presentationDimensions(width: Int, height: Int, top: Float, left: Float,
        bottom: Float, right: Float, angle: Float): Long

    /** Applies a shared canvas zoom transition to [state] in place; see `canvas_zoom.rs`. */
    external fun canvasZoom(state: DoubleArray, op: Int, a: Double, b: Double, c: Double,
        d: Double, viewportWidth: Double, viewportHeight: Double, imageWidth: Double,
        imageHeight: Double): Int

    external fun canvasZoomQuery(state: DoubleArray, query: Int, viewportWidth: Double,
        viewportHeight: Double, imageWidth: Double, imageHeight: Double): Double

    /** Writes the shared settle's frame `seconds` in to [out]; false once it has arrived. */
    external fun canvasSettleFrame(out: DoubleArray, fromScale: Double, fromX: Double,
        fromY: Double, toScale: Double, toX: Double, toY: Double, seconds: Double): Boolean
    external fun renderNativeDetail(source: Long, xml: String, x: Int, y: Int, width: Int,
        height: Int, target: Int, flag: Long): Bitmap

    external fun scopePixels(pixels: IntArray, width: Int, height: Int): String

    external fun createAutoWhiteBalance(handle: Long, xml: String): Long
    external fun runAutoWhiteBalance(work: Long): String
    external fun closeAutoWhiteBalance(work: Long)
    external fun createImportedAutoWhiteBalance(handle: Long): Long
    external fun runImportedAutoWhiteBalance(work: Long, cancellation: Long): Boolean
    external fun adoptImportedAutoWhiteBalance(handle: Long, work: Long)
    external fun closeImportedAutoWhiteBalance(work: Long)

    /** `{"layers": [...]}` of the mask containers described by [input] (see `mask_document.rs`). */
    external fun masksRead(input: String): String

    /** Replacement mask containers for [input]'s containers and layers (see `mask_write.rs`). */
    external fun masksWrite(input: String): String

    /** `{"spots": [...]}` of the repair containers described by [input] (see `retouch_document.rs`). */
    external fun retouchRead(input: String): String

    /** Replacement repair containers for [input]'s containers and `spots` (see `retouch_document.rs`). */
    external fun retouchWrite(input: String): String

    /** `width × height` weights (`0…255`) of a JSON layer's mask over the full frame. */
    external fun maskWeights(layer: String, width: Int, height: Int): ByteArray

    /**
     * Two row-major 3×3 maps: presented → full frame, then presented → intermediate crop
     * frame. The second preserves the crop's bounds before the seven sliders in [geometry].
     */
    external fun maskFrame(width: Int, height: Int, top: Float, left: Float, bottom: Float,
        right: Float, angle: Float, geometry: FloatArray): DoubleArray

    external fun createMaskRange(handle: Long, xml: String): Long
    external fun runMaskRange(work: Long, x: Float, y: Float): String
    external fun closeMaskRange(work: Long)

    external fun setField(handle: Long, index: Int, value: Float)

    external fun setModel(handle: Long, xml: String)

    external fun rasterCompatible(xml: String): Boolean

    external fun attach(
        handle: Long,
        surface: Surface?,
        width: Int,
        height: Int,
        wideColor: Boolean,
    )

    external fun createCancellation(): Long

    external fun setCancellation(flag: Long, value: Boolean)

    external fun closeCancellation(flag: Long)

    external fun render(handle: Long, flag: Long): Boolean

    external fun createPreparation(handle: Long): Long

    external fun runPreparation(work: Long, flag: Long): Boolean

    external fun applyPreparation(handle: Long, work: Long, flag: Long): Boolean

    external fun closePreparation(work: Long)

    external fun thumbnail(path: String, destination: String, xml: String, edge: Int)

    external fun sharedDerivative(path: String, destination: String, xml: String, preview: Boolean)

    /** The camera's own preview of an unedited RAW, upright sRGB; null when the photo must be developed. */
    external fun embeddedPreview(fd: Int, extension: String, xml: String, edge: Int): Bitmap?

    external fun encodeDerivative(bitmap: Bitmap, destination: String, preview: Boolean)

    external fun cacheValid(fd: Int, edge: Int, format: String): Boolean

    external fun decodeAvif(fd: Int, edge: Int): Bitmap

    external fun export(path: String, xml: String, destination: String)

    external fun exportConfigured(path: String, xml: String, destination: String,
        format: String, quality: Int, maxEdge: Int, displayP3: Boolean)

    external fun stageBitmap(bitmap: Bitmap, destination: String, profile: FloatArray)

    /** The Rust browse grid; sizes are in dp. See `grid_abi.rs` and `grid_photos.rs`. */
    external fun gridOpen(renderer: Long, screenWidth: Float, screenHeight: Float): Long
    external fun gridClose(grid: Long)
    external fun gridDetach(grid: Long)
    external fun gridAttach(grid: Long, surface: Surface)
    external fun gridResize(grid: Long, width: Float, height: Float, density: Float)
    /**
     * [rects] holds x, y, width and height for each photo. [previous] is null for the same photos in other
     * places, or else holds each photo's index before, or -1; all -1 starts over at the top.
     */
    external fun gridArrange(grid: Long, rects: FloatArray, height: Float, previous: IntArray?): Boolean
    /** Room above the photos for what the host scrolls with them. */
    external fun gridSetHead(grid: Long, head: Float)
    external fun gridSetBottomInset(grid: Long, inset: Float)
    external fun gridSetSpacing(grid: Long, columns: Int, gap: Float, padding: Float, radius: Float)
    external fun gridContentHeight(grid: Long): Float
    /** Sets the scroll offset in dp; returns it after clamping. */
    external fun gridSetScroll(grid: Long, scroll: Float): Float
    /** Where the grid's content is drawn: the scroll offset with any pull or zoom in it. */
    external fun gridVisualScroll(grid: Long): Float
    /** A finger's travel in dp past the top (negative) or bottom (positive) edge; the tiles follow, resisting. */
    external fun gridSetPull(grid: Long, pull: Float)
    /** The photo index under a point in dp, or -1. */
    external fun gridHit(grid: Long, x: Float, y: Float): Int
    /** Writes x, y, width and height of a photo, in dp from the top of the content, to [rect]. */
    external fun gridRect(grid: Long, id: Int, rect: FloatArray): Boolean
    /** The photos on screen: the first in the upper half, the one after the last in the lower. */
    external fun gridShown(grid: Long): Long
    /** Photos on screen that are still without their picture. */
    external fun gridMissing(grid: Long): Int
    /** Whether the photos rest where [gridArrange] put them. */
    external fun gridIsPlaced(grid: Long): Boolean
    /** [looks] are six bits for each corner's mark, one for the outline and seven for the opacity. */
    external fun gridSetLooks(grid: Long, ids: IntArray, looks: IntArray)
    /** How far a checked photo draws back from its outline. */
    external fun gridSetFrameInset(grid: Long, inset: Float)
    /** The picture of mark [number], from 1; [pixels] is a direct buffer of premultiplied RGBA. */
    external fun gridSetMark(
        grid: Long, number: Int, width: Int, height: Int, pixels: java.nio.ByteBuffer): Boolean
    /**
     * The day names and folder tiles from the top down, which scroll with the photos. [rects] holds x, y, width
     * and height for each; labels with the same key share their picture.
     */
    external fun gridSetLabels(grid: Long, keys: LongArray, rects: FloatArray): Boolean
    /** The next label whose picture is missing, or -1; not only [onScreen] looks half a screen further too. */
    external fun gridNextLabel(grid: Long, onScreen: Boolean): Int
    /** [pixels] is a direct buffer of premultiplied RGBA. Returns false when the label can't be shown. */
    external fun gridSetLabel(
        grid: Long, id: Int, width: Int, height: Int, pixels: java.nio.ByteBuffer): Boolean
    /** The next photo index to load, or -1. */
    external fun gridNextRequest(grid: Long): Int
    /** A photo index whose load can stop, or -1. */
    external fun gridNextDropped(grid: Long): Int
    /** [pixels] is a direct buffer of RGBA, at most 480 by 320 either way up; not [sharp] is a stand-in. */
    external fun gridDeliver(
        grid: Long, id: Int, width: Int, height: Int, pixels: java.nio.ByteBuffer, sharp: Boolean): Boolean
    external fun gridFail(grid: Long, id: Int)
    external fun gridReload(grid: Long, id: Int)
    /** Every photo is asked for again and keeps its picture until the new one is here. */
    external fun gridRecheck(grid: Long)
    /** Whether it drew into the surface. */
    external fun gridRender(grid: Long): Boolean
    /** Width in pixels in the upper half, height in the lower. */
    external fun gridSize(grid: Long): Long
    /** What the surface would show, into a direct buffer of RGBA at [gridSize]. */
    external fun gridDrawInto(grid: Long, pixels: java.nio.ByteBuffer)

    /** Pinch to zoom on the grid (#6876): points in dp, times in seconds. See `grid_zoom.rs`. */
    external fun gridPinchBegin(grid: Long, x: Float, y: Float): Boolean
    external fun gridPinchMove(grid: Long, x: Float, y: Float, scale: Float, time: Double)
    external fun gridPinchEnd(grid: Long, time: Double)
    /** Moves the zoom on, once a frame; returns whether it is still moving. */
    external fun gridAdvance(grid: Long, seconds: Float): Boolean
    external fun gridScroll(grid: Long): Float
    external fun gridSetCalm(grid: Long, calm: Boolean)
    /** 0 for whole photos, negative for the host's own columns, or else the columns across. */
    external fun gridZoom(grid: Long): Float
    external fun gridSetZoom(grid: Long, zoom: Float)
    external fun gridSetAspect(grid: Long, id: Int, aspect: Float)
    /** The longest edge in pixels of what [gridDeliverWhole] takes. */
    external fun gridWholeSide(grid: Long): Int
    external fun gridNextWholeRequest(grid: Long): Int
    external fun gridNextWholeDropped(grid: Long): Int
    external fun gridWaitWhole(grid: Long, id: Int)
    external fun gridDeliverWhole(
        grid: Long, id: Int, width: Int, height: Int, pixels: java.nio.ByteBuffer, sharp: Boolean): Boolean
    external fun gridFailWhole(grid: Long, id: Int)
}
