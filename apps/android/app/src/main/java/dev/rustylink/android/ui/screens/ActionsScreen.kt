package dev.rustylink.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.BrightnessHigh
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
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
import dev.rustylink.android.ui.theme.GlassCard
import dev.rustylink.android.ui.theme.RustyGlassTokens
import kotlin.math.roundToInt

private val BUILTIN_QUICK_ACTIONS = listOf(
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
        label = "Mute PC",
        icon = "mute",
        requiresConfirm = false,
    ),
)

@Composable
fun ActionsScreen(
    state: MainUiState,
    onSendQuickAction: (actionId: String, intValue: Int?) -> Unit,
    contentPadding: PaddingValues,
) {
    val connected = state.connectedPeer != null
    val haptic = LocalHapticFeedback.current
    var pendingConfirmAction by remember { mutableStateOf<QuickActionItemModel?>(null) }
    var brightness by remember { mutableFloatStateOf(75f) }

    val mergedTiles = remember(state.quickActions) {
        val byId = LinkedHashMap<String, QuickActionItemModel>()
        BUILTIN_QUICK_ACTIONS.forEach { byId[it.actionId] = it }
        state.quickActions
            .filter { it.actionId != "set_brightness" }
            .forEach { byId[it.actionId] = it }
        byId.values.toList()
    }
    val tileRows = remember(mergedTiles) { mergedTiles.chunked(2) }

    if (pendingConfirmAction != null) {
        val target = pendingConfirmAction!!
        AlertDialog(
            onDismissRequest = { pendingConfirmAction = null },
            containerColor = RustyGlassTokens.CardSurfaceSolid,
            titleContentColor = RustyGlassTokens.InkPrimary,
            textContentColor = RustyGlassTokens.InkSecondary,
            title = { Text("Confirm ${target.label}") },
            text = { Text("Run '${target.label}' on ${state.connectedPeer?.deviceName ?: "your PC"}?") },
            confirmButton = {
                Button(
                    onClick = {
                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                        onSendQuickAction(target.actionId, null)
                        pendingConfirmAction = null
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = RustyGlassTokens.AccentAmber),
                ) {
                    Text("Confirm", color = RustyGlassTokens.ShellBg)
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingConfirmAction = null }) {
                    Text("Cancel", color = RustyGlassTokens.InkSecondary)
                }
            },
        )
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "PC Quick Actions",
                    color = RustyGlassTokens.InkPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Allowlisted Win32 controls & custom desktop scripts",
                    color = RustyGlassTokens.InkSecondary,
                    fontSize = 12.sp,
                )
            }
        }

        // Status feedback banner from last QuickActionResult
        if (state.lastQuickActionResult != null) {
            val res = state.lastQuickActionResult
            item {
                GlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                    cornerRadius = 14.dp,
                    tintColor = if (res.ok) RustyGlassTokens.AccentEmerald else RustyGlassTokens.AccentRose,
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Icon(
                            imageVector = if (res.ok) Icons.Default.CheckCircle else Icons.Default.ErrorOutline,
                            contentDescription = null,
                            tint = if (res.ok) RustyGlassTokens.AccentEmerald else RustyGlassTokens.AccentRose,
                        )
                        Text(
                            text = res.message.ifBlank { if (res.ok) "Action completed" else "Action failed" },
                            color = RustyGlassTokens.InkPrimary,
                            fontSize = 13.sp,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }

        // Display Brightness Slider Card
        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Default.BrightnessHigh,
                                contentDescription = null,
                                tint = RustyGlassTokens.AccentAmber,
                            )
                            Text(
                                text = "PC Brightness",
                                color = RustyGlassTokens.InkPrimary,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        Text(
                            text = "${brightness.roundToInt()}%",
                            color = RustyGlassTokens.InkSecondary,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 13.sp,
                        )
                    }
                    Slider(
                        value = brightness,
                        onValueChange = { brightness = it },
                        onValueChangeFinished = {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onSendQuickAction("set_brightness", brightness.roundToInt())
                        },
                        valueRange = 0f..100f,
                        enabled = connected,
                        colors = SliderDefaults.colors(
                            thumbColor = RustyGlassTokens.AccentAmber,
                            activeTrackColor = RustyGlassTokens.AccentAmber,
                            inactiveTrackColor = RustyGlassTokens.SubtleBorder,
                        ),
                    )
                }
            }
        }

        // 2-Column Glass Tile Grid
        items(tileRows.size) { rowIndex ->
            val row = tileRows[rowIndex]
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                row.forEach { item ->
                    QuickActionTile(
                        item = item,
                        connected = connected,
                        reducedTransparency = state.reducedTransparency,
                        modifier = Modifier.weight(1f),
                        onClick = {
                            if (item.requiresConfirm || item.actionId == "sleep_pc") {
                                pendingConfirmAction = item
                            } else {
                                onSendQuickAction(item.actionId, null)
                            }
                        },
                    )
                }
                if (row.size == 1) {
                    Spacer(modifier = Modifier.weight(1f))
                }
            }
        }

        item { Spacer(Modifier.height(4.dp)) }
    }
}

@Composable
private fun QuickActionTile(
    item: QuickActionItemModel,
    connected: Boolean,
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val icon = iconForAction(item.icon, item.actionId)
    val accent = when (item.actionId) {
        "sleep_pc" -> RustyGlassTokens.AccentAmber
        "master_mute" -> RustyGlassTokens.AccentRose
        "lock_pc" -> RustyGlassTokens.AccentPrimary
        else -> RustyGlassTokens.AccentEmerald
    }

    GlassCard(
        reducedTransparency = reducedTransparency,
        modifier = modifier.height(112.dp),
        cornerRadius = 20.dp,
        onClick = onClick,
        enabled = connected,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(16.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = item.label,
                tint = if (connected) accent else RustyGlassTokens.InkMuted,
                modifier = Modifier.size(26.dp),
            )
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = item.label,
                    color = if (connected) RustyGlassTokens.InkPrimary else RustyGlassTokens.InkMuted,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = if (item.requiresConfirm || item.actionId == "sleep_pc") "Tap · Confirm" else "Tap to run",
                    color = RustyGlassTokens.InkMuted,
                    fontSize = 11.sp,
                )
            }
        }
    }
}

private fun iconForAction(icon: String, actionId: String): ImageVector = when {
    actionId == "lock_pc" || icon.equals("lock", ignoreCase = true) -> Icons.Default.Lock
    actionId == "sleep_pc" || icon.equals("sleep", ignoreCase = true) -> Icons.Default.Bedtime
    actionId == "master_mute" || icon.equals("mute", ignoreCase = true) -> Icons.AutoMirrored.Filled.VolumeOff
    icon.equals("script", ignoreCase = true) || icon.equals("terminal", ignoreCase = true) -> Icons.Default.Terminal
    else -> Icons.Default.Bolt
}
