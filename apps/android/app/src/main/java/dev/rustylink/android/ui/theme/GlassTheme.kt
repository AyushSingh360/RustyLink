package dev.rustylink.android.ui.theme

import android.graphics.BitmapFactory
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.chrisbanes.haze.HazeDefaults
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeEffect
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import kotlin.math.roundToInt

/**
 * Resolved Liquid Glass design tokens for the current light/dark mode.
 */
data class LiquidGlassTokens(
    val isDark: Boolean,
) {
    // Backdrop canvas
    val backdropBase: Color = if (isDark) Color(0xFF060913) else Color(0xFFF2F6FC)
    val orbSky: Color = if (isDark) Color(0xFF0E7490) else Color(0xFFBAE6FD)
    val orbLavender: Color = if (isDark) Color(0xFF4338CA) else Color(0xFFDDD6FE)
    val orbAqua: Color = if (isDark) Color(0xFF1D4ED8) else Color(0xFFCCFBF1)

    // Glass surfaces
    val glassTint: Color = if (isDark) Color.White.copy(alpha = 0.075f) else Color.White.copy(alpha = 0.52f)
    val glassSolid: Color = if (isDark) Color(0xE60B1120) else Color(0xF2FFFFFF)
    val navTint: Color = if (isDark) Color.White.copy(alpha = 0.09f) else Color.White.copy(alpha = 0.55f)
    val navSolid: Color = if (isDark) Color(0xF20B1120) else Color(0xF2FFFFFF)
    val navIndicator: Color = if (isDark) Color.White.copy(alpha = 0.14f) else Color(0xE6FFFFFF)
    val sheenTop: Color = if (isDark) Color.White.copy(alpha = 0.14f) else Color.White.copy(alpha = 0.35f)

    // Typography ink
    val inkPrimary: Color = if (isDark) Color(0xFFF8FAFC) else Color(0xFF0F172A)
    val inkSecondary: Color = if (isDark) Color(0xFF94A3B8) else Color(0xFF475569)
    val inkMuted: Color = if (isDark) Color(0xFF7C8BA1) else Color(0xFF64748B)

    // Accents
    val accent: Color = if (isDark) Color(0xFF38BDF8) else Color(0xFF007AFF)
    val accentSecondary: Color = if (isDark) Color(0xFF34D399) else Color(0xFF059669)
    val accentAmber: Color = if (isDark) Color(0xFFFBBF24) else Color(0xFFD97706)
    val accentRose: Color = if (isDark) Color(0xFFFB7185) else Color(0xFFE11D48)
    val accentViolet: Color = if (isDark) Color(0xFFA78BFA) else Color(0xFF7C3AED)
    val destructive: Color = if (isDark) Color(0xFFFB7185) else Color(0xFFDC2626)
    val onAccent: Color = if (isDark) Color(0xFF04121C) else Color.White

    // Lines & recessed inputs
    val hairline: Color = if (isDark) Color.White.copy(alpha = 0.10f) else Color(0x140F172A)
    val inputFill: Color = if (isDark) Color.White.copy(alpha = 0.06f) else Color(0x8CFFFFFF)
    val inputBorder: Color = if (isDark) Color.White.copy(alpha = 0.14f) else Color(0x1F0F172A)
    val trackInactive: Color = if (isDark) Color.White.copy(alpha = 0.14f) else Color(0x1F0F172A)

    val specularRim: Brush
        get() = Brush.linearGradient(
            colors = if (isDark) {
                listOf(
                    Color.White.copy(alpha = 0.42f),
                    Color.White.copy(alpha = 0.08f),
                    accent.copy(alpha = 0.20f),
                )
            } else {
                listOf(
                    Color.White.copy(alpha = 0.98f),
                    Color.White.copy(alpha = 0.24f),
                    accent.copy(alpha = 0.24f),
                )
            },
        )

    val cardShadowAmbient: Color = Color(0x140F172A)
    val cardShadowSpot: Color = Color(0x1A0F172A)
}

val LocalLiquidGlassTokens = compositionLocalOf { LiquidGlassTokens(isDark = false) }

@Composable
fun liquidGlassTokens(): LiquidGlassTokens = LocalLiquidGlassTokens.current

val LocalHazeState = compositionLocalOf<HazeState?> { null }

/**
 * Samples an average accent color from active media artwork JPEG bytes.
 * Returns null when no artwork is available or decoding fails.
 */
fun sampleArtworkAccentTint(artworkJpeg: ByteArray?): Color? {
    if (artworkJpeg == null || artworkJpeg.isEmpty()) return null
    val bitmap = runCatching {
        BitmapFactory.decodeByteArray(artworkJpeg, 0, artworkJpeg.size)
    }.getOrNull() ?: return null
    return try {
        val width = bitmap.width.coerceAtLeast(1)
        val height = bitmap.height.coerceAtLeast(1)
        var r = 0.0
        var g = 0.0
        var b = 0.0
        var samples = 0
        val stepX = (width / 8).coerceAtLeast(1)
        val stepY = (height / 8).coerceAtLeast(1)
        var y = stepY / 2
        while (y < height) {
            var x = stepX / 2
            while (x < width) {
                val pixel = bitmap.getPixel(x, y)
                r += ((pixel shr 16) and 0xFF) / 255.0
                g += ((pixel shr 8) and 0xFF) / 255.0
                b += (pixel and 0xFF) / 255.0
                samples += 1
                x += stepX
            }
            y += stepY
        }
        if (samples == 0) null else Color(
            red = (r / samples).toFloat().coerceIn(0f, 1f),
            green = (g / samples).toFloat().coerceIn(0f, 1f),
            blue = (b / samples).toFloat().coerceIn(0f, 1f),
        )
    } catch (_: Throwable) {
        null
    } finally {
        runCatching { bitmap.recycle() }
    }
}

@Composable
fun RustyLinkTheme(
    isDark: Boolean,
    content: @Composable () -> Unit,
) {
    val tokens = remember(isDark) { LiquidGlassTokens(isDark) }
    val colorScheme = remember(isDark, tokens) {
        if (isDark) {
            darkColorScheme(
                primary = tokens.accent,
                secondary = tokens.accentSecondary,
                tertiary = tokens.accentAmber,
                background = tokens.backdropBase,
                surface = tokens.glassSolid,
                onPrimary = tokens.onAccent,
                onBackground = tokens.inkPrimary,
                onSurface = tokens.inkPrimary,
            )
        } else {
            lightColorScheme(
                primary = tokens.accent,
                secondary = tokens.accentSecondary,
                tertiary = tokens.accentAmber,
                background = tokens.backdropBase,
                surface = tokens.glassSolid,
                onPrimary = tokens.onAccent,
                onBackground = tokens.inkPrimary,
                onSurface = tokens.inkPrimary,
            )
        }
    }

    CompositionLocalProvider(LocalLiquidGlassTokens provides tokens) {
        MaterialTheme(
            colorScheme = colorScheme,
            content = content,
        )
    }
}

/**
 * Rich multi-orb ambient canvas used as the live Haze source so Liquid Glass
 * surfaces have real light and color to refract.
 */
@Composable
fun LiquidGlassBackdrop(
    isDark: Boolean,
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    accentTint: Color? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val tokens = LocalLiquidGlassTokens.current
    val hazeState = rememberHazeState()
    val alphaScale = if (reducedTransparency) 0.35f else 1f
    val ambient = rememberInfiniteTransition(label = "liquidAmbient")
    val drift by ambient.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 16_000, easing = LinearEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "liquidDrift",
    )
    val driftShift = (drift - 0.5f) * 0.07f

    CompositionLocalProvider(LocalHazeState provides if (reducedTransparency) null else hazeState) {
        Box(
            modifier = modifier
                .fillMaxSize()
                .background(tokens.backdropBase),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .hazeSource(state = hazeState)
                    .drawBehind {
                        val w = size.width
                        val h = size.height
                        val maxDim = size.maxDimension

                        fun drawOrb(
                            color: Color,
                            center: Offset,
                            radius: Float,
                            alpha: Float,
                        ) {
                            drawCircle(
                                brush = Brush.radialGradient(
                                    colors = listOf(color.copy(alpha = alpha * alphaScale), Color.Transparent),
                                    center = center,
                                    radius = radius,
                                ),
                                radius = radius,
                                center = center,
                            )
                        }

                        if (!isDark) {
                            // Airy porcelain base with pastel orbs
                            drawRect(
                                brush = Brush.verticalGradient(
                                    colors = listOf(
                                        Color(0xFFF8FBFF),
                                        tokens.backdropBase,
                                    ),
                                ),
                            )
                            drawOrb(
                                color = tokens.orbSky,
                                center = Offset(w * (0.16f + driftShift), h * 0.14f),
                                radius = maxDim * 0.56f,
                                alpha = 0.78f,
                            )
                            drawOrb(
                                color = tokens.orbLavender,
                                center = Offset(w * (0.90f - driftShift), h * 0.22f),
                                radius = maxDim * 0.48f,
                                alpha = 0.62f,
                            )
                            drawOrb(
                                color = tokens.orbAqua,
                                center = Offset(w * (0.78f + driftShift), h * (0.62f + driftShift)),
                                radius = maxDim * 0.52f,
                                alpha = 0.68f,
                            )
                            drawOrb(
                                color = tokens.orbSky,
                                center = Offset(w * (0.14f - driftShift), h * 0.88f),
                                radius = maxDim * 0.46f,
                                alpha = 0.52f,
                            )
                        } else {
                            // Deep obsidian base with rich sapphire/cyan/indigo orbs
                            drawRect(
                                brush = Brush.verticalGradient(
                                    colors = listOf(
                                        Color(0xFF08101F),
                                        tokens.backdropBase,
                                    ),
                                ),
                            )
                            drawOrb(
                                color = Color(0xFF1D4ED8),
                                center = Offset(w * (0.18f + driftShift), h * 0.16f),
                                radius = maxDim * 0.60f,
                                alpha = 0.55f,
                            )
                            drawOrb(
                                color = Color(0xFF0E7490),
                                center = Offset(w * (0.88f - driftShift), h * 0.34f),
                                radius = maxDim * 0.52f,
                                alpha = 0.48f,
                            )
                            drawOrb(
                                color = Color(0xFF4338CA),
                                center = Offset(w * (0.24f - driftShift), h * 0.86f),
                                radius = maxDim * 0.58f,
                                alpha = 0.52f,
                            )
                            drawOrb(
                                color = Color(0xFF0E7490),
                                center = Offset(w * (0.86f + driftShift), h * 0.92f),
                                radius = maxDim * 0.44f,
                                alpha = 0.42f,
                            )
                        }

                        if (accentTint != null) {
                            drawOrb(
                                color = accentTint,
                                center = Offset(w * (0.5f + driftShift * 0.5f), h * (0.30f - driftShift * 0.4f)),
                                radius = maxDim * 0.62f,
                                alpha = if (isDark) 0.34f else 0.24f,
                            )
                        }
                    },
            )
            content()
        }
    }
}

/**
 * Liquid Glass surface with live Haze refraction, top inner sheen, diagonal
 * specular rim border, and soft ambient elevation in Light Mode.
 */
@Composable
fun LiquidGlassCard(
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    cornerRadius: Dp = 24.dp,
    tintColor: Color? = null,
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    content: @Composable () -> Unit,
) {
    val tokens = LocalLiquidGlassTokens.current
    val hazeState = LocalHazeState.current
    val haptic = LocalHapticFeedback.current
    val interactionSource = remember { MutableInteractionSource() }
    val isPressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (onClick != null && enabled && isPressed) 0.97f else 1f,
        animationSpec = spring(stiffness = 600f, dampingRatio = 0.7f),
        label = "liquidCardScale",
    )

    val shape = RoundedCornerShape(cornerRadius)
    val baseColor = if (reducedTransparency) {
        tokens.glassSolid
    } else if (tintColor != null) {
        tintColor.copy(alpha = if (tokens.isDark) 0.14f else 0.22f)
    } else {
        tokens.glassTint
    }

    val blurModifier = if (!reducedTransparency && hazeState != null) {
        Modifier.hazeEffect(
            state = hazeState,
            style = HazeDefaults.style(
                backgroundColor = baseColor,
                blurRadius = 26.dp,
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

    Box(
        modifier = modifier
            .then(
                if (!tokens.isDark) {
                    Modifier.shadow(
                        elevation = 10.dp,
                        shape = shape,
                        clip = false,
                        ambientColor = tokens.cardShadowAmbient,
                        spotColor = tokens.cardShadowSpot,
                    )
                } else {
                    Modifier
                },
            )
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                alpha = if (enabled) 1f else 0.55f
            }
            .clip(shape)
            .then(blurModifier)
            .border(1.25.dp, tokens.specularRim, shape)
            .then(clickableModifier),
    ) {
        // Subtle top inner sheen across the top 28% of the card.
        Box(
            modifier = Modifier
                .matchParentSize()
                .drawBehind {
                    val sheenHeight = size.height * 0.28f
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(tokens.sheenTop, Color.Transparent),
                            startY = 0f,
                            endY = sheenHeight,
                        ),
                        size = Size(size.width, sheenHeight),
                    )
                },
        )
        content()
    }
}

data class GlassNavItem<T>(
    val route: T,
    val label: String,
    val icon: ImageVector,
)

/**
 * Floating Liquid Glass capsule dock with live Haze refraction, specular rim,
 * Light Mode elevation shadow, and an animated sliding pill highlight.
 */
@Composable
fun <T> FloatingGlassNavBar(
    items: List<GlassNavItem<T>>,
    selected: T,
    reducedTransparency: Boolean,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLiquidGlassTokens.current
    val hazeState = LocalHazeState.current
    val haptic = LocalHapticFeedback.current
    val pillShape = RoundedCornerShape(32.dp)
    val surfaceColor = if (reducedTransparency) tokens.navSolid else tokens.navTint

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

    val selectedIndex = items.indexOfFirst { it.route == selected }.coerceAtLeast(0)
    val animatedIndex by animateFloatAsState(
        targetValue = selectedIndex.toFloat(),
        animationSpec = spring(stiffness = 520f, dampingRatio = 0.82f),
        label = "navPillSlide",
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 20.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .height(64.dp)
                .then(
                    if (!tokens.isDark) {
                        Modifier.shadow(
                            elevation = 10.dp,
                            shape = pillShape,
                            clip = false,
                            ambientColor = tokens.cardShadowAmbient,
                            spotColor = tokens.cardShadowSpot,
                        )
                    } else {
                        Modifier
                    },
                )
                .clip(pillShape)
                .then(blurModifier)
                .border(1.25.dp, tokens.specularRim, pillShape)
                .padding(horizontal = 8.dp, vertical = 6.dp),
        ) {
            val itemCount = items.size.coerceAtLeast(1)
            val itemWidth = maxWidth / itemCount
            val itemWidthPx = with(LocalDensity.current) { itemWidth.toPx() }
            val pillItemShape = RoundedCornerShape(26.dp)

            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .offset { IntOffset((itemWidthPx * animatedIndex).roundToInt(), 0) }
                    .width(itemWidth)
                    .fillMaxHeight()
                    .clip(pillItemShape)
                    .background(tokens.navIndicator)
                    .border(1.dp, tokens.accent.copy(alpha = 0.22f), pillItemShape),
            )

            Row(
                modifier = Modifier.fillMaxSize(),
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
                    val tint = if (isSelected) tokens.accent else tokens.inkMuted

                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .graphicsLayer {
                                scaleX = scale
                                scaleY = scale
                            }
                            .clip(pillItemShape)
                            .clickable(
                                interactionSource = interactionSource,
                                indication = null,
                            ) {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onSelect(item.route)
                            },
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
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
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}
