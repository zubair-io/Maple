package app.justmaple.aperture.data

/**
 * Least-recently-used values under a byte budget that never evicts a pinned key (#6466). The grid pins
 * the tiles on screen plus a page around them; with only pinned values left the cache stays over budget
 * rather than blank a tile that is showing, and comes back under as the pins move on. Thread-safe.
 */
internal class PinnedByteLru<K : Any, V : Any, P : Any>(
    val maxBytes: Long,
    private val sizeOf: (V) -> Int,
    private val pinKey: (K) -> P,
) {
    private val entries = LinkedHashMap<K, V>(64, 0.75f, true)
    private var pinned: Set<P> = emptySet()
    private var used = 0L

    val bytes: Long
        @Synchronized get() = used

    @Synchronized operator fun get(key: K): V? = entries[key]

    @Synchronized
    fun put(key: K, value: V) {
        entries.put(key, value)?.let { used -= sizeOf(it) }
        used += sizeOf(value)
        evictTo(maxBytes)
    }

    @Synchronized
    fun setPinned(keys: Set<P>) {
        pinned = keys
        evictTo(maxBytes)
    }

    @Synchronized
    fun removeWhere(predicate: (K) -> Boolean) {
        val doomed = entries.keys.filter(predicate)
        doomed.forEach { key -> entries.remove(key)?.let { used -= sizeOf(it) } }
    }

    @Synchronized fun trimUnpinned() = evictTo(0)

    private fun evictTo(limit: Long) {
        if (used <= limit) return
        val iterator = entries.entries.iterator()
        while (used > limit && iterator.hasNext()) {
            val entry = iterator.next()
            if (pinKey(entry.key) in pinned) continue
            used -= sizeOf(entry.value)
            iterator.remove()
        }
    }
}
