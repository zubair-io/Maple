package app.justmaple.aperture.ui

import app.justmaple.aperture.data.Photo

/**
 * Sizes in dp. [target] is the height a line aims for; [gutter] is zero where days are named above their
 * photos. [above] and [beside] are how tall a heading is in either place.
 */
internal data class BrowseMetrics(
    val width: Float,
    val margin: Float,
    val gutter: Float,
    val target: Float,
    val gap: Float,
    val above: Float,
    val beside: Float,
)

/** Where a section's heading lies, in dp from the top of the first section. */
internal data class GridHeading(
    val section: BrowseSection, val folded: Boolean, val beside: Boolean, val y: Float, val width: Float, val height: Float,
)

/** Where everything on the folder screen's grid lies. [rects] holds x, y, width and height of each photo in dp. */
internal class BrowseGridPlan(
    val photos: List<Photo>, val rects: FloatArray, val headings: List<GridHeading>, val height: Float,
) {
    companion object {
        val EMPTY = BrowseGridPlan(emptyList(), FloatArray(0), emptyList(), 0f)
    }
}

/**
 * Each section's heading and its photos on justified lines. With a gutter the heading stands beside the
 * section's first line.
 */
internal fun planBrowseGrid(
    sections: List<BrowseSection>, folded: Set<String>, metrics: BrowseMetrics, aspectOf: (Photo) -> Float,
): BrowseGridPlan {
    val photos = sections.filter { it.id !in folded }.flatMap { it.photos }
    val rects = FloatArray(photos.size * 4)
    val headings = mutableListOf<GridHeading>()
    var y = 0f
    var at = 0
    for (section in sections) {
        val named = section.name.isNotEmpty()
        val hidden = section.id in folded
        val beside = named && metrics.gutter > 0f
        if (beside) y += SECTION_SPACE
        if (named) {
            val height = if (beside) metrics.beside else metrics.above
            val width = if (beside && !hidden) metrics.gutter else metrics.width
            headings += GridHeading(section, hidden, beside, y, width, height)
            if (!beside || hidden) y += height + metrics.gap
        }
        if (hidden) continue
        val indent = if (beside) metrics.gutter else 0f
        val aspects = section.photos.map(aspectOf)
        justifiedLines(aspects, metrics.width - indent, metrics.target, metrics.gap).forEachIndexed { index, line ->
            var x = metrics.margin + indent
            for (photo in line.start until line.start + line.count) {
                val width = aspects[photo] * line.height
                rects[at++] = x
                rects[at++] = y
                rects[at++] = width
                rects[at++] = line.height
                x += width + metrics.gap
            }
            y += (if (beside && index == 0) maxOf(line.height, metrics.beside) else line.height) + metrics.gap
        }
    }
    return BrowseGridPlan(photos, rects, headings, (y - metrics.gap).coerceAtLeast(0f))
}

private const val SECTION_SPACE = 24f
