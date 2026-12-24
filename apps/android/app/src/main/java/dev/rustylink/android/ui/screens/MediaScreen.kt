package dev.rustylink.android.ui.screens

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.rustylink.android.domain.AppVolumeInfo
import dev.rustylink.android.domain.MediaActionType
import dev.rustylink.android.domain.MediaControlCommand
import dev.rustylink.android.ui.MainUiState
import dev.rustylink.android.ui.components.LiquidSectionHeader
import dev.rustylink.android.ui.theme.LiquidGlassCard
import dev.rustylink.android.ui.theme.liquidGlassTokens
import kotlin.math.roundToInt

@Composable
fun MediaScreen(
    state: MainUiState,
    onSendMediaControl: (MediaControlCommand) -> Unit,
    contentPadding: PaddingValues,
) {
    val tokens = liquidGlassTokens()
    val haptic = LocalHapticFeedback.current
    val media = state.pcMediaState
    val connected = state.connectedPeer != null

    val artworkBitmap = remember(media?.artworkJpeg) {
        val bytes = media?.artworkJpeg
        if (bytes != null && bytes.isNotEmpty()) {
            runCatching { BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap() }.getOrNull()
        } else {
            null
        }
    }

    val appVolumes = media?.appVolumes.orEmpty()

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "Media Remote",
                    color = tokens.inkPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = if (connected) "Two-way SMTC & Android MediaSession sync"
                    else "Connect to your PC to control playback",
                    color = tokens.inkSecondary,
                    fontSize = 12.sp,
                )
            }
        }

        // Now Playing
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Now Playing",
                    badge = if (media?.isPlaying == true) "Playing" else "Idle",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(76.dp)
                                    .clip(RoundedCornerShape(18.dp))
                                    .background(tokens.inputFill),
                                contentAlignment = Alignment.Center,
                            ) {
                                if (artworkBitmap != null) {
                                    Image(
                                        bitmap = artworkBitmap,
                                        contentDescription = "Album art",
                                        contentScale = ContentScale.Crop,
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                } else {
                                    Icon(
                                        imageVector = Icons.Default.MusicNote,
                                        contentDescription = null,
                                        tint = tokens.accent,
                                        modifier = Modifier.size(32.dp),
                                    )
                                }
                            }

                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(3.dp),
                            ) {
                                Text(
                                    text = media?.sourceApp?.ifBlank { "PC Media" } ?: "PC Media",
                                    color = tokens.accent,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = media?.title?.ifBlank { "Nothing Playing" } ?: "Nothing Playing",
                                    color = tokens.inkPrimary,
                                    fontSize = 17.sp,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = listOfNotNull(
                                        media?.artist?.takeIf { it.isNotBlank() },
                                        media?.album?.takeIf { it.isNotBlank() },
                                    ).joinToString(" · ").ifBlank {
                                        if (connected) "Start media on your PC" else "Pair a desktop first"
                                    },
                                    color = tokens.inkSecondary,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }

                        val duration = (media?.durationMs ?: 0L).coerceAtLeast(0L)
                        val position = (media?.positionMs ?: 0L).coerceIn(0L, maxOf(duration, 1L))
                        var isScrubbing by remember { mutableStateOf(false) }
                        var scrubFraction by remember(position, duration) {
                            mutableFloatStateOf(
                                if (duration > 0L) position.toFloat() / duration.toFloat() else 0f,
                            )
                        }

                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Slider(
                                value = scrubFraction,
                                onValueChange = {
                                    isScrubbing = true
                                    scrubFraction = it
                                },
                                onValueChangeFinished = {
                                    isScrubbing = false
                                    if (duration > 0L) {
                                        val targetMs = (scrubFraction * duration).toLong()
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onSendMediaControl(
                                            MediaControlCommand(
                                                action = MediaActionType.SEEK,
                                                seekMs = targetMs,
                                            ),
                                        )
                                    }
                                },
                                enabled = connected && duration > 0L,
                                colors = SliderDefaults.colors(
                                    thumbColor = tokens.accent,
                                    activeTrackColor = tokens.accent,
                                    inactiveTrackColor = tokens.trackInactive,
                                ),
                            )
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                val shownMs = if (isScrubbing) (scrubFraction * duration).toLong() else position
                                Text(
                                    text = formatDurationMs(shownMs),
                                    color = tokens.inkMuted,
                                    fontSize = 11.sp,
                                    fontFamily = FontFamily.Monospace,
                                )
                                Text(
                                    text = formatDurationMs(duration),
                                    color = tokens.inkMuted,
                                    fontSize = 11.sp,
                                    fontFamily = FontFamily.Monospace,
                                )
                            }
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceEvenly,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            IconButton(
                                onClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onSendMediaControl(MediaControlCommand(action = MediaActionType.PREVIOUS))
                                },
                                enabled = connected,
                            ) {
                                Icon(
                                    imageVector = Icons.Default.SkipPrevious,
                                    contentDescription = "Previous",
                                    tint = if (connected) tokens.inkPrimary else tokens.inkMuted,
                                    modifier = Modifier.size(30.dp),
                                )
                            }

                            Box(
                                modifier = Modifier
                                    .size(56.dp)
                                    .clip(CircleShape)
                                    .background(tokens.accent.copy(alpha = if (connected) 1f else 0.35f)),
                                contentAlignment = Alignment.Center,
                            ) {
                                IconButton(
                                    onClick = {
                                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                        onSendMediaControl(MediaControlCommand(action = MediaActionType.TOGGLE))
                                    },
                                    enabled = connected,
                                ) {
                                    Icon(
                                        imageVector = if (media?.isPlaying == true) Icons.Default.Pause else Icons.Default.PlayArrow,
                                        contentDescription = if (media?.isPlaying == true) "Pause" else "Play",
                                        tint = tokens.onAccent,
                                        modifier = Modifier.size(30.dp),
                                    )
                                }
                            }

                            IconButton(
                                onClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onSendMediaControl(MediaControlCommand(action = MediaActionType.NEXT))
                                },
                                enabled = connected,
                            ) {
                                Icon(
                                    imageVector = Icons.Default.SkipNext,
                                    contentDescription = "Next",
                                    tint = if (connected) tokens.inkPrimary else tokens.inkMuted,
                                    modifier = Modifier.size(30.dp),
                                )
                            }
                        }
                    }
                }
            }
        }

        // PC Volume Mixer
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "PC Volume Mixer",
                    badge = "${appVolumes.size} apps",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        if (appVolumes.isEmpty()) {
                            Text(
                                text = if (connected) "No active PC audio sessions reported yet."
                                else "Connect to your PC to adjust per-app WASAPI volumes.",
                                color = tokens.inkMuted,
                                fontSize = 12.sp,
                                modifier = Modifier.padding(16.dp),
                            )
                        } else {
                            appVolumes.forEachIndexed { index, appVol ->
                                AppVolumeRow(
                                    appVol = appVol,
                                    connected = connected,
                                    reducedTransparency = state.reducedTransparency,
                                    onSendMediaControl = onSendMediaControl,
                                )
                                if (index < appVolumes.lastIndex) {
                                    HorizontalDivider(color = tokens.hairline)
                                }
                            }
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(4.dp)) }
    }
}

@Composable
private fun AppVolumeRow(
    appVol: AppVolumeInfo,
    connected: Boolean,
    reducedTransparency: Boolean,
    onSendMediaControl: (MediaControlCommand) -> Unit,
) {
    val tokens = liquidGlassTokens()
    val haptic = LocalHapticFeedback.current
    var sliderVol by remember(appVol.appId, appVol.volume0To100) {
        mutableFloatStateOf(appVol.volume0To100.toFloat())
    }
    val badgeShape = RoundedCornerShape(10.dp)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(badgeShape)
                    .background(tokens.accent.copy(alpha = 0.14f)),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = appVol.displayName.trim().take(1).uppercase().ifBlank { "A" },
                    color = tokens.accent,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
            Text(
                text = appVol.displayName,
                color = tokens.inkPrimary,
                fontSize = 14.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(tokens.inputFill)
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            ) {
                Text(
                    text = "${sliderVol.roundToInt()}%",
                    color = tokens.inkSecondary,
                    fontSize = 11.sp,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 1,
                )
            }
            IconButton(
                onClick = {
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onSendMediaControl(
                        MediaControlCommand(
                            action = MediaActionType.SET_APP_VOLUME,
                            appId = appVol.appId,
                            volume0To100 = sliderVol.roundToInt(),
                            muted = !appVol.muted,
                        ),
                    )
                },
                enabled = connected,
                modifier = Modifier.size(36.dp),
            ) {
                Icon(
                    imageVector = if (appVol.muted) Icons.AutoMirrored.Filled.VolumeOff else Icons.AutoMirrored.Filled.VolumeUp,
                    contentDescription = if (appVol.muted) "Unmute" else "Mute",
                    tint = if (appVol.muted) tokens.accentRose else tokens.accent,
                    modifier = Modifier.size(20.dp),
                )
            }
        }
        Slider(
            value = sliderVol,
            onValueChange = { sliderVol = it },
            onValueChangeFinished = {
                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onSendMediaControl(
                    MediaControlCommand(
                        action = MediaActionType.SET_APP_VOLUME,
                        appId = appVol.appId,
                        volume0To100 = sliderVol.roundToInt(),
                        muted = appVol.muted,
                    ),
                )
            },
            valueRange = 0f..100f,
            enabled = connected,
            modifier = Modifier.fillMaxWidth(),
            colors = SliderDefaults.colors(
                thumbColor = tokens.accent,
                activeTrackColor = tokens.accent,
                inactiveTrackColor = tokens.trackInactive,
            ),
        )
    }
}

private fun formatDurationMs(ms: Long): String {
    val totalSec = (ms / 1000L).coerceAtLeast(0L)
    val mins = totalSec / 60L
    val secs = totalSec % 60L
    return "%d:%02d".format(mins, secs)
}
