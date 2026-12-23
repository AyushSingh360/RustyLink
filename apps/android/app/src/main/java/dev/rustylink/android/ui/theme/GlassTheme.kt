package dev.rustylink.android.ui.theme

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.chrisbanes.haze.HazeDefaults
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeEffect
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState

object RustyGlassTokens {
    val ShellBg = Color(0xFF070A10)
    val AuroraDeep = Color(0xFF0B1120)
    val AuroraIndigo = Color(0xFF1E1B4B)
    val CardSurface = Color(0x59141821)
    val CardSurfaceSolid = Color(0xF2141821)
    val NavPillSurface = Color(0x73101520)
    val NavPillSurfaceSolid = Color(0xF5121620)
    val SpecularTopLeft = Color(0x4DFFFFFF)
    val SpecularBottomRight = Color(0x0DFFFFFF)
    val InnerTopSheen = Color(0x26FFFFFF)
    val SubtleBorder = Color(0x1AFFFFFF)
    val AccentPrimary = Color(0xFF38BDF8)
    val AccentEmerald = Color(0xFF34D399)
    val AccentAmber = Color(0xFFFBBF24)
    val AccentRose = Color(0xFFFB7185)
    val AccentViolet = Color(0xFFA78BFA)
    val InkPrimary = Color(0xFFF8FAFC)
    val InkSecondary = Color(0xCCCBD5E1)
    val InkMuted = Color(0xB894A3B8)

    val DirectionalSpecularBrush: Brush = Brush.linearGradient(
        colors = listOf(SpecularTopLeft, SpecularBottomRight),
    )
}

val LocalHazeState = compositionLocalOf<HazeState?> { null }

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
 * Layered dark aurora gradient mesh backdrop that acts as the live `HazeState`
 * source for frosted glass cards and the floating pill navigation bar.
 */
@Composable
fun GlassBackdrop(
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val hazeState = rememberHazeState()
    val alphaScale = if (reducedTransparency) 0.35f else 1f

    CompositionLocalProvider(LocalHazeState provides if (reducedTransparency) null else hazeState) {
        Box(
            modifier = modifier
                .fillMaxSize()
                .background(RustyGlassTokens.ShellBg),
        ) {
            // Aurora mesh layer marked as Haze source
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .then(if (!reducedTransparency) Modifier.hazeSource(state = hazeState) else Modifier)
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(
                                RustyGlassTokens.AuroraDeep,
                                RustyGlassTokens.ShellBg,
                                RustyGlassTokens.AuroraIndigo.copy(alpha = 0.45f * alphaScale),
                            ),
                        ),
                    )
                    .drawWithContent {
                        drawContent()
                        // Top-left cyan aurora bloom
                        drawCircle(
                            brush = Brush.radialGradient(
                                colors = listOf(
                                    RustyGlassTokens.AccentPrimary.copy(alpha = 0.22f * alphaScale),
                                    Color.Transparent,
                                ),
                                center = Offset(size.width * 0.15f, size.height * 0.12f),
                                radius = size.maxDimension * 0.55f,
                            ),
                            radius = size.maxDimension * 0.55f,
                            center = Offset(size.width * 0.15f, size.height * 0.12f),
                        )
                        // Mid-right emerald aurora bloom
                        drawCircle(
                            brush = Brush.radialGradient(
                                colors = listOf(
                                    RustyGlassTokens.AccentEmerald.copy(alpha = 0.14f * alphaScale),
                                    Color.Transparent,
                                ),
                                center = Offset(size.width * 0.88f, size.height * 0.42f),
                                radius = size.maxDimension * 0.48f,
                            ),
                            radius = size.maxDimension * 0.48f,
                            center = Offset(size.width * 0.88f, size.height * 0.42f),
                        )
                        // Bottom-left violet aurora bloom
                        drawCircle(
                            brush = Brush.radialGradient(
                                colors = listOf(
                                    RustyGlassTokens.AccentViolet.copy(alpha = 0.16f * alphaScale),
                                    Color.Transparent,
                                ),
                                center = Offset(size.width * 0.22f, size.height * 0.86f),
                                radius = size.maxDimension * 0.5f,
                            ),
                            radius = size.maxDimension * 0.5f,
                            center = Offset(size.width * 0.22f, size.height * 0.86f),
                        )
                    },
            )
            content()
        }
    }
}

/**
 * Glassmorphic card with Haze 1.6.10 live backdrop blur (with solid fallback when
 * `reducedTransparency` is true), 1dp directional specular border (`#4DFFFFFF -> #0DFFFFFF`),
 * subtle inner top sheen, and optional tactile press scale + haptic feedback.
 */
@Composable
fun GlassCard(
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    cornerRadius: Dp = 20.dp,
    tintColor: Color? = null,
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    content: @Composable () -> Unit,
) {
    val hazeState = LocalHazeState.current
    val haptic = LocalHapticFeedback.current
    val interactionSource = remember { MutableInteractionSource() }
    val isPressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (onClick != null && enabled && isPressed) 0.97f else 1f,
        animationSpec = spring(stiffness = 600f, dampingRatio = 0.7f),
        label = "glassCardScale",
    )

    val shape = RoundedCornerShape(cornerRadius)
    val baseColor = if (reducedTransparency) {
        RustyGlassTokens.CardSurfaceSolid
    } else {
        tintColor?.copy(alpha = 0.22f) ?: RustyGlassTokens.CardSurface
    }

    val blurModifier = if (!reducedTransparency && hazeState != null) {
        Modifier.hazeEffect(
            state = hazeState,
            style = HazeDefaults.style(
                backgroundColor = baseColor,
                blurRadius = 24.dp,
            ),
        )
    } else {
        Modifier.background(baseColor, shape)
    }

    val clickableModifier = if (onClick != null) {
        Modifier.clickable(
            interactionSource = interactionSource,
            indication = null,
            enabled = enabled,
            onClick = {
                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onClick()
            },
        )
    } else {
        Modifier
    }

    Surface(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .then(blurModifier)
            .then(clickableModifier),
        shape = shape,
        color = Color.Transparent,
        border = BorderStroke(1.dp, RustyGlassTokens.DirectionalSpecularBrush),
    ) {
        Box(
            modifier = Modifier.drawWithContent {
                drawContent()
                // Subtle inner top sheen
                drawLine(
                    brush = Brush.horizontalGradient(
                        colors = listOf(
                            Color.Transparent,
                            RustyGlassTokens.InnerTopSheen,
                            Color.Transparent,
                        ),
                    ),
                    start = Offset(16f, 1.5f),
                    end = Offset(size.width - 16f, 1.5f),
                    strokeWidth = 2f,
                )
            },
        ) {
            content()
        }
    }
}

data class GlassNavItem<T>(
    val route: T,
    val label: String,
    val icon: ImageVector,
)

/**
 * Floating glass pill bottom navigation bar with live Haze backdrop blur,
 * 1dp directional specular border, and tactile press + haptic feedback.
 */
@Composable
fun <T> FloatingGlassNavBar(
    items: List<GlassNavItem<T>>,
    selected: T,
    reducedTransparency: Boolean,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    val hazeState = LocalHazeState.current
    val haptic = LocalHapticFeedback.current
    val pillShape = RoundedCornerShape(32.dp)
    val surfaceColor = if (reducedTransparency) {
        RustyGlassTokens.NavPillSurfaceSolid
    } else {
        RustyGlassTokens.NavPillSurface
    }

    val blurModifier = if (!reducedTransparency && hazeState != null) {
        Modifier.hazeEffect(
            state = hazeState,
            style = HazeDefaults.style(
                backgroundColor = surfaceColor,
                blurRadius = 28.dp,
            ),
        )
    } else {
        Modifier.background(surfaceColor, pillShape)
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 20.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(64.dp)
                .clip(pillShape)
                .then(blurModifier)
                .border(1.dp, RustyGlassTokens.DirectionalSpecularBrush, pillShape)
                .padding(horizontal = 8.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            items.forEach { item ->
                val isSelected = item.route == selected
                val interactionSource = remember { MutableInteractionSource() }
                val isPressed by interactionSource.collectIsPressedAsState()
                val scale by animateFloatAsState(
                    targetValue = if (isPressed) 0.92f else 1f,
                    animationSpec = spring(stiffness = 650f, dampingRatio = 0.7f),
                    label = "navItemScale",
                )

                val tint = if (isSelected) RustyGlassTokens.AccentPrimary else RustyGlassTokens.InkMuted

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .graphicsLayer {
                            scaleX = scale
                            scaleY = scale
                        }
                        .clip(RoundedCornerShape(24.dp))
                        .then(
                            if (isSelected) {
                                Modifier.background(
                                    RustyGlassTokens.AccentPrimary.copy(alpha = 0.14f),
                                    RoundedCornerShape(24.dp),
                                )
                            } else {
                                Modifier
                            },
                        )
                        .clickable(
                            interactionSource = interactionSource,
                            indication = null,
                        ) {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onSelect(item.route)
                        }
                        .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Icon(
                        imageVector = item.icon,
                        contentDescription = item.label,
                        tint = tint,
                        modifier = Modifier.size(22.dp),
                    )
                    Text(
                        text = item.label,
                        color = tint,
                        fontSize = 11.sp,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                    )
                }
            }
        }
    }
}
