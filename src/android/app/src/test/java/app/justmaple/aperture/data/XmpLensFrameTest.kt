package app.justmaple.aperture.data

import app.justmaple.aperture.ui.forCropPreview
import java.io.File
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** `papp:LensFrameVersion` (#6836): which framing a lens-corrected picture has. */
@RunWith(RobolectricTestRunner::class)
class XmpLensFrameTest {
    private val papp = "xmlns:papp=\"http://ns.justmaple.app/photo/1.0/\""
    private val crop =
        "crs:HasCrop=\"True\" crs:CropTop=\"0.1\" crs:CropLeft=\"0.1\" crs:CropBottom=\"0.9\" crs:CropRight=\"0.9\""

    private fun read(attributes: String) =
        XmpDocument(
            """<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" $attributes/></rdf:RDF></x:xmpmeta>"""
        )

    private fun saved(document: XmpDocument) = XmpDocument(document.serialize())

    private fun stamp(document: XmpDocument) = saved(document).attribute(XmpLensFrame.KEY)

    @Test
    fun anOlderMapleCropKeepsItsFramingAlsoWhileTheCropToolIsOpen() {
        val document = read("$papp papp:Profile=\"Auto\" $crop")
        assertEquals("1", stamp(document))
        assertEquals("1", stamp(document.forCropPreview()))
        assertEquals("1", stamp(saved(document)))
    }

    @Test
    fun newStampedAndLightroomCropsGetTheCurrentFraming() {
        assertEquals("2", stamp(read(crop)))
        assertEquals("2", stamp(read("$papp papp:LensFrameVersion=\"2\" $crop")))
        assertEquals("2", stamp(read("$papp crs:Exposure2012=\"1\"").withAttribute("crs:CropAngle", "3")))
    }

    @Test
    fun nothingPlacedMeansNoStamp() {
        assertNull(stamp(read("$papp crs:Exposure2012=\"1\"")))
        assertNull(stamp(read("$papp papp:InpaintRemovals=\"[]\"")))
        assertNull(stamp(read(crop).forCropPreview()))
    }

    @Test
    fun spotsMasksAndRemovalsKeepTheOlderFramingToo() {
        val root =
            generateSequence(File(requireNotNull(System.getProperty("user.dir")))) { it.parentFile }
                .first { File(it, "AGENTS.md").isFile }
        val spots = File(root, "test-fixtures/retouch/lightroom-spots.xmp").readText()
        assertEquals("2", stamp(XmpDocument(spots)))
        val maple = spots.replaceFirst("<rdf:Description", "<rdf:Description $papp")
        assertEquals("1", stamp(XmpDocument(maple)))
        assertEquals("1", stamp(read("$papp papp:InpaintRemovals=\"[{}]\"")))
    }
}
