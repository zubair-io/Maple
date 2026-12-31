package app.justmaple.aperture.ui

/** [count] photos from [start], drawn [height] tall. */
internal data class JustifiedLine(val start: Int, val count: Int, val height: Float)

/**
 * Splits photos into lines that fill [width]. A line ends where its height comes nearest to [target]; the
 * photos left at the end keep [target] rather than stretch. Mirrors Apple's `JustifiedLines`.
 */
internal fun justifiedLines(aspects: List<Float>, width: Float, target: Float, gap: Float): List<JustifiedLine> {
    fun height(sum: Float, count: Int) = (width - gap * (count - 1)) / sum
    return buildList {
        var start = 0
        while (start < aspects.size) {
            var end = start + 1
            var sum = aspects[start]
            while (end < aspects.size && height(sum, end - start) > target) sum += aspects[end++]
            val count = end - start
            val full = height(sum, count)
            if (full > target) {
                add(JustifiedLine(start, count, target))
                return@buildList
            }
            val shorter = if (count > 1) height(sum - aspects[end - 1], count - 1) else Float.POSITIVE_INFINITY
            val line =
                if (shorter - target < target - full) JustifiedLine(start, count - 1, shorter)
                else JustifiedLine(start, count, full)
            add(line)
            start += line.count
        }
    }
}
