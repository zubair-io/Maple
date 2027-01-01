package app.justmaple.aperture.ui

import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.justmaple.aperture.data.NATIVE_BRIDGE
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.data.XmpDocument
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(instrumentedPackages = [NATIVE_BRIDGE])
class BrowsePhotoCellTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun theAmberDotMeansEditedNotPicked() {
        val photo = Photo(Uri.parse("file:///photos/a.dng"), "a.dng", 1, 1, null)
        val library = PhotoLibrary(RuntimeEnvironment.getApplication())
        var marks by mutableStateOf(PhotoCulling(pick = 1))
        compose.setContent { BrowsePhotoCell(photo, library, marks, null, null, {}, {}) }
        compose.onNodeWithContentDescription("Edited").assertDoesNotExist()
        marks = PhotoCulling(edited = true)
        compose.onNodeWithContentDescription("Edited").assertExists()
    }

    @Test
    fun aPhotoIsEditedOnceSomethingIsWrittenForIt() {
        assertFalse(cullingOf(XmpDocument()).edited)
        assertTrue(cullingOf(XmpDocument().withAttribute("crs:Exposure2012", "0.5")).edited)
    }
}
