package app.justmaple.aperture.ui

import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.R
import app.justmaple.aperture.generated.TransitTokens
import app.justmaple.aperture.generated.UiTokens

object MapleColors {
    private val rgba = Regex("""rgba\(\s*(\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\s*\)""")

    private fun color(value: String): Color =
        rgba.matchEntire(value.trim())?.destructured?.let { (r, g, b, a) ->
            Color(r.toInt(), g.toInt(), b.toInt(), (a.toFloat() * 255).toInt())
        } ?: Color(android.graphics.Color.parseColor(value))

    val background = color(UiTokens.bg)
    val surface = color(UiTokens.surface)
    val raised = color(UiTokens.surface_alt)
    val canvas = color(UiTokens.image_canvas)
    val sidebar = color(UiTokens.sidebar)
    val text = color(UiTokens.text_main)
    val muted = color(UiTokens.text_muted)
    val border = color(UiTokens.border)
    val borderHi = color(UiTokens.border_hi)
    val primary = color(UiTokens.primary)
    val primaryDim = color(UiTokens.primary_dim)
    val star = color(UiTokens.star)
    val error = color(UiTokens.error_text)

    val base = color(TransitTokens.base)
    val tile = color(TransitTokens.raised)
    val plate = tile.copy(alpha = .92f)
    val ink = color(TransitTokens.ink)
    val active = color(TransitTokens.active)
    val changed = color(TransitTokens.changed)

    // Point-curve channel strokes; mirror Apple ProTokens.curve* and web --pro-curve-{r,g,b}.
    val curveRed = Color(0xFFD1584A)
    val curveGreen = Color(0xFF5AA361)
    val curveBlue = Color(0xFF4F7FC4)
}

internal val Lato =
    FontFamily(
        Font(R.font.lato_light, FontWeight.Light),
        Font(R.font.lato_regular), 
        Font(R.font.lato_bold, FontWeight.Bold),
    )

internal val Mono = FontFamily(Font(R.font.jetbrains_mono))

@Composable
fun MapleTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme =
            darkColorScheme(
                primary = MapleColors.primary,
                onPrimary = MapleColors.text,
                primaryContainer = MapleColors.primaryDim,
                onPrimaryContainer = MapleColors.text,
                secondary = MapleColors.primary,
                onSecondary = MapleColors.text,
                secondaryContainer = MapleColors.primaryDim,
                onSecondaryContainer = MapleColors.text,
                tertiary = MapleColors.primary,
                onTertiary = MapleColors.text,
                tertiaryContainer = MapleColors.primaryDim,
                onTertiaryContainer = MapleColors.text,
                background = MapleColors.background,
                onBackground = MapleColors.text,
                surface = MapleColors.surface,
                onSurface = MapleColors.text,
                surfaceVariant = MapleColors.raised,
                onSurfaceVariant = MapleColors.muted,
                outline = MapleColors.border,
                outlineVariant = MapleColors.border,
                surfaceTint = MapleColors.primary,
                surfaceContainer = MapleColors.surface,
                surfaceContainerHigh = MapleColors.raised,
                surfaceContainerHighest = MapleColors.raised,
                surfaceContainerLow = MapleColors.surface,
                surfaceContainerLowest = MapleColors.background,
                error = MapleColors.error,
            ),
        typography =
            Typography(
                bodyMedium =
                    TextStyle(
                        fontFamily = FontFamily.SansSerif,
                        fontSize = 13.sp,
                        lineHeight = 19.sp,
                    ),
                labelMedium = TextStyle(fontFamily = FontFamily.SansSerif, fontSize = 12.sp),
                titleMedium = TextStyle(fontFamily = FontFamily.SansSerif, fontSize = 17.sp),
                labelSmall = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 10.sp),
            ),
    ) {
        Surface(color = MapleColors.background, contentColor = MapleColors.text, content = content)
    }
}
