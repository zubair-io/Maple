package app.justmaple.aperture.ui

import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.max

/** Where the editor's rail and panel sit; the rules match Apple's `RailEditorLayout`. */
internal enum class RailLayout {
    /** Wide windows: the panel beside a column of tools at the trailing edge. */
    Side,
    /** Upright tablets: the panel above a row of tools, floating over the photo. */
    Stacked,
    /** Phones: the ruler and tools lie over the photo's foot. */
    Ruler,
    /** Phones on their side: the ruler and tools in a trailing column. */
    Short;

    val usesRuler: Boolean
        get() = this == Ruler || this == Short

    val atBottom: Boolean
        get() = this == Ruler || this == Stacked

    fun panelWidth(width: Dp): Dp =
        when (this) {
            Side -> (width * .22f).coerceIn(264.dp, 298.dp)
            Stacked -> min(440.dp, width - 24.dp)
            Ruler -> width
            Short -> SHORT_COLUMN_WIDTH
        }

    fun panelMaxHeight(height: Dp): Dp =
        when (this) {
            Side -> min(560.dp, height - railSideTop(height) - PATH_LINE_HEIGHT - 8.dp)
            Stacked -> min(460.dp, height * .46f)
            Ruler -> min(340.dp, height * .42f)
            Short -> max(height - 56.dp - RAIL_ITEM_HEIGHT, 1.dp)
        }

    companion object {
        fun of(width: Dp, height: Dp): RailLayout =
            when {
                height <= 560.dp && width > height -> Short
                width < 760.dp -> Ruler
                height > width -> Stacked
                else -> Side
            }
    }
}

internal val RAIL_WIDTH = 72.dp
internal val RAIL_ITEM_HEIGHT = 58.dp
internal val RAIL_PADDING = 4.dp
internal val SHORT_COLUMN_WIDTH = 300.dp
internal val EDITOR_HEADER_CLEARANCE = 76.dp

internal fun railSideTop(height: Dp): Dp {
    val rail = RAIL_ITEM_HEIGHT * RailTool.entries.size + RAIL_PADDING * 2
    return max(EDITOR_HEADER_CLEARANCE, min(height / 2 - 149.dp, height - rail - PATH_LINE_HEIGHT - 8.dp))
}

/** What the editor shows. It outlives folding, rotation and a change of photo. */
@Stable
internal class RailEditorState(
    group: EditorGroup = EditorGroup.Light,
    subTool: String = BASIC,
    armed: String = "exposure",
    panelOpen: Boolean = true,
    showsHistogram: Boolean = false,
) {
    var group by mutableStateOf(group)
        private set

    var subTool by mutableStateOf(subTool)
        private set

    /** The field the ruler moves. */
    var armed by mutableStateOf(armed)

    var panelOpen by mutableStateOf(panelOpen)

    /** Keeps the histogram on narrow windows, where it otherwise shows only during a drag. */
    var showsHistogram by mutableStateOf(showsHistogram)

    /** The field being dragged; everything but its slider and the histogram fades meanwhile. */
    var dragged by mutableStateOf<String?>(null)
        private set

    val tool: RailTool
        get() = railToolFor(group, subTool)

    fun open(group: EditorGroup, subTool: String = BASIC) {
        this.group = group
        this.subTool = subTool
        panelOpen = true
    }

    /** Pressing the open tool folds its panel away. */
    fun pick(tool: RailTool) {
        if (tool == this.tool) panelOpen = !panelOpen
        else if (tool == RailTool.Crop) open(EditorGroup.Detail, CROP)
        else tool.group?.let { open(it) }
    }

    fun track(field: String, active: Boolean) {
        dragged = field.takeIf { active }
    }

    fun endDrag() {
        dragged = null
    }

    companion object {
        val Saver =
            listSaver<RailEditorState, Any>(
                save = { listOf(it.group.name, it.subTool, it.armed, it.panelOpen, it.showsHistogram) },
                restore = {
                    RailEditorState(
                        EditorGroup.valueOf(it[0] as String),
                        it[1] as String,
                        it[2] as String,
                        it[3] as Boolean,
                        it[4] as Boolean,
                    )
                },
            )
    }
}

@Composable
internal fun rememberRailEditorState(): RailEditorState =
    rememberSaveable(saver = RailEditorState.Saver) { RailEditorState() }
