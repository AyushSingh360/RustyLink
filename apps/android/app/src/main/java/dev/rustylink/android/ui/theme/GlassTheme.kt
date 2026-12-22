package dev.rustylink.android.ui.theme

import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

object RustyGlassTokens {
    val ShellBg = Color(0xFF0B0E14)
    val CardSurface = Color(0x7318181B)
    val CardSurfaceSolid = Color(0xF5181B23)
    val SpecularBorder = Color(0x33FFFFFF)
    val SubtleBorder = Color(0x1AFFFFFF)
    val AccentPrimary = Color(0xFF38BDF8)
    val AccentEmerald = Color(0xFF34D399)
    val AccentAmber = Color(0xFFFBBF24)
    val AccentRose = Color(0xFFFB7185)
    val InkPrimary = Color(0xFFF8FAFC)
    val InkSecondary = Color(0xCCCBD5E1)
    val InkMuted = Color(0xB894A3B8)
}

private val RustyColorScheme = darkColorScheme(
    primary = RustyGlassTokens.AccentPrimary,
    secondary = RustyGlassTokens.AccentEmerald,
    tertiary = RustyGlassTokens.AccentAmber,
    background = RustyGlassTokens.ShellBg,
    surface = RustyGlassTokens.CardSurfaceSolid,
    onPrimary = RustyGlassTokens.ShellBg,
    onBackground = RustyGlassTokens.InkPrimary,
    onSurface = RustyGlassTokens.InkPrimary,
)

@Composable
fun RustyLinkTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = RustyColorScheme,
        content = content,
    )
}

/**
 * Ambient dark-glass backdrop applying `RenderEffect.createBlurEffect` on Android 12+
 * when `reducedTransparency` is false, falling back cleanly on Android 10–11.
 */
@Composable
fun GlassBackdrop(
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val useBlur = !reducedTransparency && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(RustyGlassTokens.ShellBg),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .then(
                    if (useBlur) {
                        Modifier.graphicsLayer {
                            renderEffect = RenderEffect.createBlurEffect(
                                42f,
                                42f,
                                Shader.TileMode.CLAMP,
                            ).asComposeRenderEffect()
                        }
                    } else {
                        Modifier
                    },
                )
                .background(
                    Brush.radialGradient(
                        colors = listOf(
                            RustyGlassTokens.AccentPrimary.copy(alpha = if (reducedTransparency) 0.04f else 0.16f),
                            RustyGlassTokens.ShellBg,
                        ),
                    ),
                ),
        )
        content()
    }
}

@Composable
fun GlassCard(
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    cornerRadius: Dp = 16.dp,
    content: @Composable () -> Unit,
) {
    val containerColor = if (reducedTransparency || Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
        RustyGlassTokens.CardSurfaceSolid
    } else {
        RustyGlassTokens.CardSurface
    }
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(cornerRadius),
        color = containerColor,
        border = BorderStroke(1.dp, RustyGlassTokens.SpecularBorder),
        content = content,
    )
}
