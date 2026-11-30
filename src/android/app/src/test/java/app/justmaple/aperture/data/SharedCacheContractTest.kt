package app.justmaple.aperture.data

import org.junit.Assert.*
import org.junit.Test

class SharedCacheContractTest {
    @Test
    fun bothTiersUseThePlainBasename() {
        assertEquals("IMG_1234.CR2.avif", SharedCacheTier.Thumbnail.filename("IMG_1234.CR2"))
        assertEquals("Photo 📷.DNG.avif", SharedCacheTier.Thumbnail.filename("Photo 📷.DNG"))
        assertEquals("Photo 📷.DNG.avif", SharedCacheTier.Preview.filename("Photo 📷.DNG"))
        assertNotEquals(
            SharedCacheTier.Thumbnail.filename("Photo.dng"),
            SharedCacheTier.Thumbnail.filename("photo.dng"),
        )
        assertThrows(IllegalArgumentException::class.java) {
            SharedCacheTier.Preview.filename("../photo.dng")
        }
        assertThrows(IllegalArgumentException::class.java) {
            SharedCacheTier.Thumbnail.filename("a/b.dng")
        }
    }

    @Test
    fun legacyNamesAreTheFrozenV25SiblingsWithHashedThumbs() {
        assertEquals(
            "8fd710b39cdc1a26.v25.avif",
            SharedCacheTier.Thumbnail.legacyFilename("IMG_0001.ARW"),
        )
        assertEquals(
            "88bab9b0d022c93c.v25.avif",
            SharedCacheTier.Thumbnail.legacyFilename("panorama-test.png"),
        )
        assertEquals("Photo 📷.DNG.v25.avif", SharedCacheTier.Preview.legacyFilename("Photo 📷.DNG"))
        assertThrows(IllegalArgumentException::class.java) {
            SharedCacheTier.Thumbnail.legacyFilename("a/b.dng")
        }
    }

    @Test
    // The Just Maple server writes the same shared tiers: 512 px at AVIF quality 55
    // for thumbnails and 1280 px at quality 70 for previews.
    fun sharedTiersAreIndependentOfRequestedDisplaySizeAndMatchTheServer() {
        assertEquals(512, SharedCacheTier.Thumbnail.edge)
        assertEquals(55, SharedCacheTier.Thumbnail.quality)
        assertEquals(1280, SharedCacheTier.Preview.edge)
        assertEquals(70, SharedCacheTier.Preview.quality)
        assertEquals(SharedCacheTier.Thumbnail, SharedCacheTier.forEdge(128))
        assertEquals(SharedCacheTier.Thumbnail, SharedCacheTier.forEdge(512))
        assertEquals(SharedCacheTier.Preview, SharedCacheTier.forEdge(2048))
    }
}
