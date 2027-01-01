package app.justmaple.aperture.ui

import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.Photo
import kotlin.math.roundToInt

/** Grid cells across a line. Fine enough that a photo's own width lands within a pixel or two. */
internal const val LINE_CELLS = 720

/** Sizes in dp. [target] is the height a line aims for; [gutter] is zero where days are named above their photos. */
internal data class BrowseMetrics(val width: Float, val gutter: Float, val target: Float, val gap: Float) {
    val photoWidth
        get() = width - gutter
}

internal sealed interface BrowseCell {
    val key: String
    val span: Int

    data class Folders(val row: List<Folder>) : BrowseCell {
        override val key = "folders:${row.first().uri}"
        override val span = LINE_CELLS
    }

    data class Space(override val key: String, override val span: Int, val height: Float = 0f) : BrowseCell

    data class Heading(val section: BrowseSection, override val span: Int) : BrowseCell {
        override val key = "section:${section.id}"
    }

    /** [gap] is the room kept after the photo; the last of a full line has none. */
    data class Tile(val photo: Photo, override val span: Int, val height: Float, val gap: Float) : BrowseCell {
        override val key = "photo:${photo.uri}"
    }
}

/**
 * The folder screen as cells of a lazy grid: folder tiles, then each section's heading and its photos on
 * justified lines. With a gutter the heading is the first cell of the section's first line.
 */
internal fun browseCells(
    folderRows: List<List<Folder>>,
    sections: List<BrowseSection>,
    folded: Set<String>,
    metrics: BrowseMetrics,
    aspectOf: (Photo) -> Float,
): List<BrowseCell> = buildList {
    folderRows.forEach { add(BrowseCell.Folders(it)) }
    val gutterCells = (metrics.gutter / metrics.width * LINE_CELLS).roundToInt()
    sections.forEach { section ->
        val named = section.name.isNotEmpty()
        val hidden = section.id in folded
        val beside = named && gutterCells > 0
        if (beside) add(BrowseCell.Space("above:${section.id}", LINE_CELLS, SECTION_SPACE))
        if (named) add(BrowseCell.Heading(section, if (beside && !hidden) gutterCells else LINE_CELLS))
        if (hidden) return@forEach
        val indent = if (beside) gutterCells else 0
        val room = if (beside) metrics.photoWidth else metrics.width
        justifiedLines(section.photos.map(aspectOf), room, metrics.target, metrics.gap).forEachIndexed { index, line ->
            if (indent > 0 && index > 0) add(BrowseCell.Space("gutter:${section.id}:$index", indent))
            addLine(section.photos.subList(line.start, line.start + line.count), line.height, room, metrics.gap,
                LINE_CELLS - indent, "rest:${section.id}", aspectOf)
        }
    }
}

private fun MutableList<BrowseCell>.addLine(
    photos: List<Photo>, height: Float, room: Float, gap: Float, cells: Int, rest: String, aspectOf: (Photo) -> Float,
) {
    var right = 0f
    var used = 0
    photos.forEachIndexed { index, photo ->
        right += aspectOf(photo) * height + if (index < photos.lastIndex) gap else 0f
        val left = photos.lastIndex - index
        val edge = (right / room * cells).roundToInt().coerceIn(used + 1, cells - left)
        add(BrowseCell.Tile(photo, edge - used, height, if (index < photos.lastIndex) gap else 0f))
        used = edge
    }
    if (used < cells) add(BrowseCell.Space(rest, cells - used))
}

private const val SECTION_SPACE = 24f
