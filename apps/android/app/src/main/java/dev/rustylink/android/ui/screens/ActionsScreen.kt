package dev.rustylink.android.ui.screens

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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.BrightnessHigh
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.NotificationsActive
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.rustylink.android.domain.QuickActionItemModel
import dev.rustylink.android.ui.MainUiState
import dev.rustylink.android.ui.components.LiquidButton
import dev.rustylink.android.ui.components.LiquidButtonStyle
import dev.rustylink.android.ui.components.LiquidSectionHeader
import dev.rustylink.android.ui.components.LiquidSettingRow
import dev.rustylink.android.ui.components.LiquidStatusChip
import dev.rustylink.android.ui.theme.LiquidGlassCard
import dev.rustylink.android.ui.theme.liquidGlassTokens
import kotlin.math.roundToInt

private val BUILTIN_SYSTEM_ACTIONS = listOf(
    QuickActionItemModel(
        actionId = "lock_pc",
        label = "Lock PC",
        icon = "lock",
        requiresConfirm = false,
    ),
    QuickActionItemModel(
        actionId = "sleep_pc",
        label = "Sleep PC",
        icon = "sleep",
        requiresConfirm = true,
    ),
    QuickActionItemModel(
        actionId = "master_mute",
        label = "Mute Audio",
        icon = "mute",
        requiresConfirm = false,
    ),
    QuickActionItemModel(
        actionId = "ping_pc",
        label = "Ping PC",
        icon = "ring",
        requiresConfirm = false,
    ),
)

private val BUILTIN_ACTION_IDS = setOf("lock_pc", "sleep_pc", "master_mute", "ping_pc", "ring_phone")

@Composable
fun ActionsScreen(
    state: MainUiState,
    onSendQuickAction: (actionId: String, intValue: Int?) -> Unit,
    contentPadding: PaddingValues,
) {
    val tokens = liquidGlassTokens()
    val haptic = LocalHapticFeedback.current
    val connected = state.connectedPeer != null
    var pendingConfirmAction by remember { mutableStateOf<QuickActionItemModel?>(null) }
    var brightness by remember { mutableFloatStateOf(75f) }
    var masterVolume by remember { mutableFloatStateOf(75f) }

    val customScripts = remember(state.quickActions) {
        state.quickActions.filter { item ->
            item.actionId !in BUILTIN_ACTION_IDS &&
                item.actionId != "set_brightness" &&
                item.actionId != "set_volume"
        }
    }
    val tileRows = remember { BUILTIN_SYSTEM_ACTIONS.chunked(2) }

    if (pendingConfirmAction != null) {
        val target = pendingConfirmAction!!
        AlertDialog(
            onDismissRequest = { pendingConfirmAction = null },
            containerColor = tokens.glassSolid,
            titleContentColor = tokens.inkPrimary,
            textContentColor = tokens.inkSecondary,
            title = { Text("Confirm ${target.label}") },
            text = { Text("Run '${target.label}' on ${state.connectedPeer?.deviceName ?: "your PC"}?") },
            confirmButton = {
                LiquidButton(
                    text = "Confirm",
                    style = LiquidButtonStyle.Primary,
                    onClick = {
                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                        onSendQuickAction(target.actionId, null)
                        pendingConfirmAction = null
                    },
                )
            },
            dismissButton = {
                TextButton(onClick = { pendingConfirmAction = null }) {
                    Text("Cancel", color = tokens.inkSecondary)
                }
            },
        )
    }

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
                    text = "PC Quick Actions",
                    color = tokens.inkPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Allowlisted Win32 controls & custom desktop scripts",
                    color = tokens.inkSecondary,
                    fontSize = 12.sp,
                )
            }
        }

        if (state.lastQuickActionResult != null) {
            val res = state.lastQuickActionResult
            item {
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                    cornerRadius = 16.dp,
                    tintColor = if (res.ok) tokens.accentSecondary else tokens.accentRose,
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Icon(
                            imageVector = if (res.ok) Icons.Default.CheckCircle else Icons.Default.ErrorOutline,
                            contentDescription = null,
                            tint = if (res.ok) tokens.accentSecondary else tokens.accentRose,
                            modifier = Modifier.size(20.dp),
                        )
                        Text(
                            text = res.message.ifBlank { if (res.ok) "Action completed" else "Action failed" },
                            color = tokens.inkPrimary,
                            fontSize = 13.sp,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }

        // System Actions
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(title = "System Actions", badge = if (connected) "Ready" else "Offline")
                tileRows.forEach { row ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        row.forEach { action ->
                            SystemActionTile(
                                item = action,
                                connected = connected,
                                reducedTransparency = state.reducedTransparency,
                                modifier = Modifier.weight(1f),
                                onClick = {
                                    if (action.requiresConfirm) {
                                        pendingConfirmAction = action
                                    } else {
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onSendQuickAction(action.actionId, null)
                                    }
                                },
                            )
                        }
                        if (row.size == 1) {
                            Spacer(modifier = Modifier.weight(1f))
                        }
                    }
                }
            }
        }

        // Display & Volume
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(title = "Display & Volume", badge = "PC controls")
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        SliderControl(
                            icon = Icons.Default.BrightnessHigh,
                            title = "Brightness",
                            value = brightness,
                            tint = tokens.accentAmber,
                            enabled = connected,
                            onValueChange = { brightness = it },
                            onValueChangeFinished = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onSendQuickAction("set_brightness", brightness.roundToInt())
                            },
                        )
                        HorizontalDivider(color = tokens.hairline)
                        SliderControl(
                            icon = Icons.AutoMirrored.Filled.VolumeUp,
                            title = "Master Volume",
                            value = masterVolume,
                            tint = tokens.accent,
                            enabled = connected,
                            onValueChange = { masterVolume = it },
                            onValueChangeFinished = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onSendQuickAction("set_volume", masterVolume.roundToInt())
                            },
                        )
                    }
                }
            }
        }

        // Custom Scripts
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Custom Scripts",
                    badge = "${customScripts.size} available",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        if (customScripts.isEmpty()) {
                            Text(
                                text = "No custom scripts advertised by the desktop yet. Allowlisted scripts appear here when your PC is connected.",
                                color = tokens.inkMuted,
                                fontSize = 12.sp,
                                modifier = Modifier.padding(16.dp),
                            )
                        } else {
                            customScripts.forEachIndexed { index, script ->
                                LiquidSettingRow(
                                    icon = iconForAction(script.icon, script.actionId),
                                    title = script.label,
                                    subtitle = if (script.requiresConfirm) {
                                        "Allowlisted script · Requires confirmation"
                                    } else {
                                        "Allowlisted desktop script"
                                    },
                                    iconTint = tokens.accentViolet,
                                    trailing = {
                                        LiquidButton(
                                            text = "Run",
                                            style = LiquidButtonStyle.Tonal,
                                            enabled = connected,
                                            onClick = {
                                                if (script.requiresConfirm) {
                                                    pendingConfirmAction = script
                                                } else {
                                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    onSendQuickAction(script.actionId, null)
                                                }
                                            },
                                        )
                                    },
                                )
                                if (index < customScripts.lastIndex) {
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
private fun SliderControl(
    icon: ImageVector,
    title: String,
    value: Float,
    tint: androidx.compose.ui.graphics.Color,
    enabled: Boolean,
    onValueChange: (Float) -> Unit,
    onValueChangeFinished: () -> Unit,
) {
    val tokens = liquidGlassTokens()
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = tint,
                modifier = Modifier.size(20.dp),
            )
            Text(
                text = title,
                color = tokens.inkPrimary,
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(tokens.inputFill)
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            ) {
                Text(
                    text = "${value.roundToInt()}%",
                    color = tokens.inkSecondary,
                    fontSize = 11.sp,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 1,
                )
            }
        }
        Slider(
            value = value,
            onValueChange = onValueChange,
            onValueChangeFinished = onValueChangeFinished,
            valueRange = 0f..100f,
            enabled = enabled,
            modifier = Modifier.fillMaxWidth(),
            colors = SliderDefaults.colors(
                thumbColor = tint,
                activeTrackColor = tint,
                inactiveTrackColor = tokens.trackInactive,
            ),
        )
    }
}

@Composable
private fun SystemActionTile(
    item: QuickActionItemModel,
    connected: Boolean,
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val tokens = liquidGlassTokens()
    val icon = iconForAction(item.icon, item.actionId)
    val accent = when (item.actionId) {
        "sleep_pc" -> tokens.accentAmber
        "master_mute" -> tokens.accentRose
        "lock_pc" -> tokens.accent
        "ping_pc", "ring_phone" -> tokens.accentViolet
        else -> tokens.accentSecondary
    }

    LiquidGlassCard(
        reducedTransparency = reducedTransparency,
        modifier = modifier.height(104.dp),
        cornerRadius = 20.dp,
        onClick = onClick,
        enabled = connected,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(14.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = item.label,
                tint = if (connected) accent else tokens.inkMuted,
                modifier = Modifier.size(24.dp),
            )
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = item.label,
                    color = if (connected) tokens.inkPrimary else tokens.inkMuted,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = if (item.requiresConfirm) "Tap · Confirm" else "Tap to run",
                    color = tokens.inkMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

private fun iconForAction(icon: String, actionId: String): ImageVector = when {
    actionId == "lock_pc" || icon.equals("lock", ignoreCase = true) -> Icons.Default.Lock
    actionId == "sleep_pc" || icon.equals("sleep", ignoreCase = true) -> Icons.Default.Bedtime
    actionId == "master_mute" || icon.equals("mute", ignoreCase = true) -> Icons.AutoMirrored.Filled.VolumeOff
    actionId == "ping_pc" || actionId == "ring_phone" ||
        icon.equals("ring", ignoreCase = true) || icon.equals("ping", ignoreCase = true) ->
        Icons.Default.NotificationsActive
    icon.equals("script", ignoreCase = true) || icon.equals("terminal", ignoreCase = true) -> Icons.Default.Terminal
    else -> Icons.Default.Bolt
}
