package app.justmaple.aperture

import app.justmaple.aperture.data.*
import app.justmaple.aperture.generated.AdjustmentField
import app.justmaple.aperture.generated.AdjustmentFields

enum class PhotoMode {
    Browse,
    Preview,
    Edit,
}

data class MapleState(
    val sources: List<Folder> = emptyList(),
    /** Launch only: the saved sources are still being read, so "no folders" is not yet true. */
    val sourcesPending: Boolean = false,
    val folder: Folder? = null,
    val folderTrail: List<Folder> = emptyList(),
    val folders: List<Folder> = emptyList(),
    val photos: List<Photo> = emptyList(),
    val previewOrder: List<Photo>? = null,
    val selected: Photo? = null,
    /** What the editor saved since launch, by photo URI, so Browse draws those photos again. */
    val savedEdits: Map<String, String> = emptyMap(),
    val mode: PhotoMode = PhotoMode.Browse,
    val document: XmpDocument = XmpDocument(),
    val values: Map<String, Float> = emptyMap(),
    val loading: Boolean = false,
    val documentLoaded: Boolean = false,
    val rendering: Boolean = false,
    val saving: Boolean = false,
    val dirty: Boolean = false,
    val error: String? = null,
    val canResetRawOnlySliders: Boolean = false,
    val canUndo: Boolean = false,
    val canRedo: Boolean = false,
    val showFilmstrip: Boolean = true,
    val comparingBefore: Boolean = false,
    val nativeSourceSize: NativeImageSize? = null,
    val nativeImageSize: NativeImageSize? = null,
    val nativeDetail: NativeDetailFrame? = null,
    val nativeDetailBusy: Boolean = false,
    val nativeDimensionsLoading: Boolean = false,
    val nativeDetailError: String? = null,
    /** Bumped when native detail pixels go stale without a document change: a new display target,
     *  or the imported Auto pair landing (#4669). PhotoCanvas asks for a replacement patch. */
    val nativeDetailRevision: Int = 0,
    val cropToolActive: Boolean = false,
    val cropAspect: app.justmaple.aperture.ui.CropAspectId = app.justmaple.aperture.ui.CropAspectId.Free,
    val cropAspectSwapped: Boolean = false,
    val autoWhiteBalanceInFlight: Boolean = false,
    val userPresets: List<app.justmaple.aperture.ui.BuiltInPreset> = emptyList(),
    val copiedSettings: CopiedSettings? = null,
    /** The mask layer the panel and overlay address; selection adds no history. */
    val maskSelection: Int? = null,
    val maskComponent: Int = 0,
    /** The colour-range eyedropper is armed: the next canvas tap samples. */
    val maskPicking: Boolean = false,
    val maskSampling: Boolean = false,
    /** The mask panel's message line (a refused pick, an unreadable mask). */
    val maskMessage: String? = null,
    /** The repair spot the Heal panel and overlay address; selection adds no history. */
    val healSelection: Int? = null,
    /** The Heal brush: seeds the next spot and follows the selected one. */
    val healBrush: RepairBrush = RepairBrush(),
    /** The Heal panel's message line (an unreadable or unwritable repair list). */
    val healMessage: String? = null,
) {
    val navigationPhotos: List<Photo> get() = previewOrder ?: photos

    val canChangeMetadata: Boolean
        get() = selected != null && documentLoaded && !loading && !rendering

    val canEdit: Boolean
        get() = mode == PhotoMode.Edit && canChangeMetadata && values.isNotEmpty()

    /** Where a field's slider rests: a RAW's white balance rests at the shot's own values. */
    fun restingValue(field: AdjustmentField): Float =
        when (field.name) {
            "temperature" -> values["_shot_temperature"]
            "tint" -> values["_shot_tint"]
            else -> null
        } ?: field.initial

    fun isChanged(field: AdjustmentField): Boolean =
        values[field.name]?.let { kotlin.math.abs(it - restingValue(field)) > 1e-4f } == true

    val hasActiveEdits: Boolean
        get() =
            values.keys.any { AdjustmentFields.byName[it]?.let(::isChanged) == true } ||
                document.attribute("papp:Profile") == "Neutral" ||
                document.attribute("papp:Look") == "Neutral" ||
                document.attribute("crs:ConvertToGrayscale")?.let {
                    it == "1" || it.equals("True", ignoreCase = true)
                } == true ||
                !document.attribute("papp:FilmLook").isNullOrEmpty() ||
                document.attribute("crs:HasCrop")?.equals("True", ignoreCase = true) == true
}

/** Breadcrumbs come from actual provider listings; document IDs can be opaque. */
internal fun MapleState.trailTo(folder: Folder, ancestors: List<Folder>?): List<Folder> {
    val known = folderTrail.indexOfFirst { it.uri == folder.uri }
    if (ancestors == null && known >= 0) return folderTrail.take(known + 1)
    val parent = ancestors ?: if (folders.any { it.uri == folder.uri }) folderTrail else emptyList()
    return parent + folder
}

internal fun MapleState.withSources(sources: List<Folder>): MapleState =
    copy(sources = sources, sourcesPending = false)

internal fun MapleState.failed(failure: Throwable, operation: String): MapleState =
    copy(
        error = failure.operationMessage(operation),
        canResetRawOnlySliders = false,
        loading = false,
        rendering = false,
        saving = false,
    )

/** A background save that failed leaves the preview exactly as it was: only the save state changes. */
internal fun MapleState.saveFailed(failure: Throwable): MapleState =
    copy(error = failure.operationMessage("Could not save edits"), canResetRawOnlySliders = false, saving = false)
