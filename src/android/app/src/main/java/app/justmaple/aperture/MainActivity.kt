package app.justmaple.aperture

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.CompositionLocalProvider
import app.justmaple.aperture.ui.LocalPhotoKeyTargets
import app.justmaple.aperture.ui.MapleShell
import app.justmaple.aperture.ui.MapleTheme
import app.justmaple.aperture.ui.PhotoKeyTargets
import app.justmaple.aperture.ui.UiStallMonitor
import app.justmaple.aperture.ui.handlePhotoKey

class MainActivity : ComponentActivity() {
    private val model: MapleViewModel by viewModels()
    private val keyTargets = PhotoKeyTargets()
    private val stallMonitor by lazy { UiStallMonitor() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        setContent {
            CompositionLocalProvider(LocalPhotoKeyTargets provides keyTargets) {
                MapleTheme { MapleShell(model) }
            }
        }
        // A retained model already handled this intent; a restored process has
        // a fresh model even when Android supplies saved activity state.
        val firstIntent = !model.initialIntentHandled
        model.initialIntentHandled = true
        if (firstIntent || intent.data?.scheme == "maple-app") openIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        openIntent(intent)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean =
        model.handlePhotoKey(event, keyTargets) || super.onKeyDown(keyCode, event)

    override fun onKeyShortcut(keyCode: Int, event: KeyEvent): Boolean =
        model.handlePhotoKey(event, keyTargets) || super.onKeyShortcut(keyCode, event)

    private fun openIntent(intent: Intent) {
        val uri =
            when (intent.action) {
                Intent.ACTION_VIEW -> intent.data
                Intent.ACTION_SEND ->
                    if (android.os.Build.VERSION.SDK_INT >= 33)
                        intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                    else @Suppress("DEPRECATION") intent.getParcelableExtra(Intent.EXTRA_STREAM)
                else -> null
            }
        if (uri != null && uri.scheme in setOf("content", "file")) model.openSingle(uri)
    }

    override fun onResume() {
        super.onResume()
        stallMonitor.attach(window)
    }

    override fun onPause() {
        stallMonitor.detach(window)
        super.onPause()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        model.library.tiles.cache.onTrimMemory(level)
    }

    override fun onStop() {
        model.saveOnStop()
        super.onStop()
    }
}
