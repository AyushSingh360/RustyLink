package dev.rustylink.android.ui.screens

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
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.BatteryChargingFull
import androidx.compose.material.icons.filled.BatteryStd
import androidx.compose.material.icons.filled.Cast
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.LightMode
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.PhoneInTalk
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.rustylink.android.R
import dev.rustylink.android.ui.MainUiState
import dev.rustylink.android.ui.components.LiquidButton
import dev.rustylink.android.ui.components.LiquidButtonStyle
import dev.rustylink.android.ui.components.LiquidSectionHeader
import dev.rustylink.android.ui.components.LiquidSegmentedControl
import dev.rustylink.android.ui.components.LiquidSettingRow
import dev.rustylink.android.ui.components.LiquidStatPill
import dev.rustylink.android.ui.components.LiquidStatusChip
import dev.rustylink.android.ui.components.LiquidTextField
import dev.rustylink.android.ui.theme.AppThemeMode
import dev.rustylink.android.ui.theme.LiquidGlassCard
import dev.rustylink.android.ui.theme.liquidGlassTokens

@Composable
fun DashboardScreen(
    state: MainUiState,
    contentPadding: PaddingValues,
    onOpenScanner: () -> Unit,
    onStartDaemon: () -> Unit,
    onStopDaemon: () -> Unit,
    onDisconnect: () -> Unit,
    onToggleReducedTransparency: () -> Unit,
    onRequestBatteryExemption: () -> Unit,
    onOpenNotificationSettings: () -> Unit,
    onStartMirror: () -> Unit,
    onStopMirror: () -> Unit,
    onOpenAccessibilitySettings: () -> Unit,
    onToggleAutoPauseOnCall: (Boolean) -> Unit,
    onSendClipboardText: (String) -> Unit,
    onCopyCurrentSystemClipboard: () -> Unit,
    onApplyRemoteClipboard: (String) -> Unit,
    onSetThemeMode: (AppThemeMode) -> Unit,
    onToggleTheme: () -> Unit,
) {
    val tokens = liquidGlassTokens()
    val haptic = LocalHapticFeedback.current
    var clipboardDraft by remember { mutableStateOf("") }
    var detailsExpanded by remember { mutableStateOf(false) }
    var revealDetails by remember { mutableStateOf(false) }

    val activePeer = state.connectedPeer ?: state.trustedPeer
    val connected = state.connectedPeer != null
    val discoveryId = activePeer?.deviceId?.takeIf { it.isNotBlank() }
        ?: state.localConnection.deviceId
    val mdnsEndpoint = activePeer?.let { peer ->
        peer.lanIp?.let { ip ->
            if (peer.port != null) "$ip:${peer.port}" else ip
        }
    } ?: state.localConnection.localAddress
    val tofuFingerprint = activePeer?.fingerprint?.takeIf { it.isNotBlank() }
        ?: state.localConnection.fingerprint

    val activePerms = listOf(
        state.accessibilityServiceEnabled,
        state.notificationListenerEnabled,
        state.autoPauseOnCallEnabled && state.phoneStatePermissionGranted,
        state.batteryOptimizationIgnored,
    ).count { it }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        // 1. Top App Bar
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(RoundedCornerShape(11.dp))
                        .background(Color.White.copy(alpha = 0.94f))
                        .padding(4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Image(
                        painter = painterResource(id = R.drawable.ic_rustylink_logo),
                        contentDescription = "RustyLink Logo",
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.Fit,
                    )
                }
                Column(modifier = Modifier.weight(1f)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "RustyLink",
                            color = tokens.inkPrimary,
                            fontSize = 24.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(
                                    when {
                                        connected -> tokens.accentSecondary
                                        state.daemonRunning -> tokens.accent
                                        else -> tokens.inkMuted
                                    },
                                ),
                        )
                    }
                    Text(
                        text = if (state.daemonRunning) "ForegroundService Active" else "Daemon Stopped",
                        color = if (state.daemonRunning) tokens.accentSecondary else tokens.accentAmber,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.size(44.dp),
                    cornerRadius = 22.dp,
                    onClick = onToggleTheme,
                ) {
                    Box(
                        modifier = Modifier.fillMaxSize(),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = if (tokens.isDark) Icons.Default.LightMode else Icons.Default.DarkMode,
                            contentDescription = if (tokens.isDark) "Switch to light mode" else "Switch to dark mode",
                            tint = tokens.inkPrimary,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
            }
        }

        // 2. Device & Connection (Hero Card)
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Device & Connection",
                    badge = if (connected) "Online" else "Offline",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(
                                    text = state.connectedPeer?.deviceName
                                        ?: state.trustedPeer?.deviceName
                                        ?: "No Desktop Paired",
                                    color = tokens.inkPrimary,
                                    fontSize = 18.sp,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                LiquidStatusChip(
                                    text = when {
                                        connected -> "Encrypted · Connected"
                                        state.trustedPeer != null -> "Paired · Reconnect"
                                        else -> "Disconnected"
                                    },
                                    color = when {
                                        connected -> tokens.accentSecondary
                                        state.trustedPeer != null -> tokens.accent
                                        else -> tokens.accentAmber
                                    },
                                )
                            }
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            LiquidStatPill(
                                icon = if (state.isCharging) Icons.Default.BatteryChargingFull else Icons.Default.BatteryStd,
                                label = "${state.batteryPercent}%",
                                tint = if (state.isCharging) tokens.accentSecondary else tokens.accent,
                                modifier = Modifier.weight(1f),
                            )
                            LiquidStatPill(
                                icon = Icons.Default.Wifi,
                                label = "Wi-Fi",
                                tint = tokens.accent,
                                modifier = Modifier.weight(1f),
                            )
                            LiquidStatPill(
                                icon = Icons.AutoMirrored.Filled.VolumeUp,
                                label = if (state.mirroringActive) "Audio On" else "Audio Off",
                                tint = if (state.mirroringActive) tokens.accentSecondary else tokens.inkMuted,
                                modifier = Modifier.weight(1f),
                            )
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            if (connected) {
                                LiquidButton(
                                    text = "Disconnect",
                                    icon = Icons.Default.Shield,
                                    style = LiquidButtonStyle.Glass,
                                    onClick = onDisconnect,
                                    modifier = Modifier.weight(1f),
                                )
                            } else {
                                LiquidButton(
                                    text = "Pair QR",
                                    icon = Icons.Default.QrCodeScanner,
                                    style = LiquidButtonStyle.Primary,
                                    onClick = onOpenScanner,
                                    modifier = Modifier.weight(1f),
                                )
                            }
                            LiquidButton(
                                text = if (state.mirroringActive) "Stop Mirror" else "Mirror Screen",
                                icon = Icons.Default.Cast,
                                style = if (state.mirroringActive) LiquidButtonStyle.Tonal else LiquidButtonStyle.Primary,
                                enabled = connected,
                                onClick = {
                                    if (state.mirroringActive) onStopMirror() else onStartMirror()
                                },
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }

        // 3. Quick Controls
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(title = "Quick Controls", badge = "4 tools")
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    QuickControlTile(
                        icon = Icons.Default.Cast,
                        title = "Screen Mirror",
                        subtitle = when {
                            state.mirroringActive -> "Streaming"
                            connected -> "Ready"
                            else -> "Connect first"
                        },
                        accent = if (state.mirroringActive) tokens.accentSecondary else tokens.accent,
                        enabled = connected,
                        reducedTransparency = state.reducedTransparency,
                        modifier = Modifier.weight(1f),
                        onClick = {
                            if (state.mirroringActive) onStopMirror() else onStartMirror()
                        },
                    )
                    QuickControlTile(
                        icon = Icons.Default.Sync,
                        title = "Sync Status",
                        subtitle = when {
                            connected -> "Linked"
                            state.daemonRunning -> "Listening"
                            else -> "Stopped"
                        },
                        accent = if (connected) tokens.accentSecondary else tokens.accentAmber,
                        enabled = true,
                        reducedTransparency = state.reducedTransparency,
                        modifier = Modifier.weight(1f),
                        onClick = {
                            if (state.daemonRunning) onStopDaemon() else onStartDaemon()
                        },
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    QuickControlTile(
                        icon = Icons.Default.PhoneInTalk,
                        title = "Auto-Pause",
                        subtitle = if (state.autoPauseOnCallEnabled) "On" else "Off",
                        accent = if (state.autoPauseOnCallEnabled) tokens.accentSecondary else tokens.accentViolet,
                        enabled = true,
                        reducedTransparency = state.reducedTransparency,
                        modifier = Modifier.weight(1f),
                        onClick = {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onToggleAutoPauseOnCall(!state.autoPauseOnCallEnabled)
                        },
                    )
                    QuickControlTile(
                        icon = Icons.Default.QrCodeScanner,
                        title = "Scan QR",
                        subtitle = "Pair desktop",
                        accent = tokens.accent,
                        enabled = true,
                        reducedTransparency = state.reducedTransparency,
                        modifier = Modifier.weight(1f),
                        onClick = onOpenScanner,
                    )
                }
            }
        }

        // 4. Clipboard
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Clipboard",
                    badge = "SHA-256 loop guard",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            LiquidTextField(
                                value = clipboardDraft,
                                onValueChange = { clipboardDraft = it },
                                placeholder = "Text to send to desktop",
                                leadingIcon = Icons.Default.ContentPaste,
                                modifier = Modifier.weight(1f),
                            )
                            LiquidButton(
                                text = "Send",
                                icon = Icons.AutoMirrored.Filled.Send,
                                style = LiquidButtonStyle.Primary,
                                enabled = connected && clipboardDraft.isNotBlank(),
                                modifier = Modifier.height(52.dp),
                                onClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onSendClipboardText(clipboardDraft)
                                    clipboardDraft = ""
                                },
                            )
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            LiquidButton(
                                text = "System Clipboard",
                                icon = Icons.Default.ContentPaste,
                                style = LiquidButtonStyle.Glass,
                                enabled = connected,
                                modifier = Modifier.weight(1f),
                                onClick = onCopyCurrentSystemClipboard,
                            )
                        }

                        if (state.lastClipboard != null) {
                            val preview = state.lastClipboard
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(tokens.inputFill)
                                    .padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                Column(
                                    modifier = Modifier.weight(1f),
                                    verticalArrangement = Arrangement.spacedBy(3.dp),
                                ) {
                                    Text(
                                        text = preview.text,
                                        color = tokens.inkSecondary,
                                        fontFamily = FontFamily.Monospace,
                                        fontSize = 12.sp,
                                        maxLines = 3,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = "sha256:${preview.sha256.take(16)}...",
                                        color = tokens.inkMuted,
                                        fontFamily = FontFamily.Monospace,
                                        fontSize = 10.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                LiquidButton(
                                    text = "Copy",
                                    icon = Icons.Default.ContentCopy,
                                    style = LiquidButtonStyle.Tonal,
                                    onClick = { onApplyRemoteClipboard(preview.text) },
                                )
                            }
                        } else {
                            Text(
                                text = "Android restricts background clipboard reads; use Send Clipboard while app is open.",
                                color = tokens.inkMuted,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }
            }
        }

        // 5. Permissions & Setup
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Permissions & Setup",
                    badge = "$activePerms/4 ready",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        LiquidSettingRow(
                            icon = Icons.Default.TouchApp,
                            title = "Accessibility Remote Control",
                            subtitle = if (state.accessibilityServiceEnabled) {
                                "Enabled · Paired PC can send touch and text input"
                            } else {
                                "Disabled · Enable in Accessibility Settings for PC input"
                            },
                            iconTint = if (state.accessibilityServiceEnabled) tokens.accentSecondary else tokens.accent,
                            onClick = onOpenAccessibilitySettings,
                            trailing = {
                                LiquidStatusChip(
                                    text = if (state.accessibilityServiceEnabled) "On" else "Setup",
                                    color = if (state.accessibilityServiceEnabled) tokens.accentSecondary else tokens.accentAmber,
                                )
                            },
                        )
                        HorizontalDivider(color = tokens.hairline)
                        LiquidSettingRow(
                            icon = Icons.Default.Notifications,
                            title = "Notification Access",
                            subtitle = if (state.notificationListenerEnabled) {
                                "Enabled · Alerts and media sessions mirrored"
                            } else {
                                "Disabled · Grant to mirror alerts and media"
                            },
                            iconTint = if (state.notificationListenerEnabled) tokens.accentSecondary else tokens.accent,
                            onClick = onOpenNotificationSettings,
                            trailing = {
                                LiquidStatusChip(
                                    text = if (state.notificationListenerEnabled) "On" else "Setup",
                                    color = if (state.notificationListenerEnabled) tokens.accentSecondary else tokens.accentAmber,
                                )
                            },
                        )
                        HorizontalDivider(color = tokens.hairline)
                        LiquidSettingRow(
                            icon = Icons.Default.PhoneInTalk,
                            title = "Call Auto-Pause",
                            subtitle = if (!state.phoneStatePermissionGranted) {
                                "Opt-in · Grants READ_PHONE_STATE to pause PC media"
                            } else if (state.autoPauseOnCallEnabled) {
                                "Active · Pauses PC playback during calls"
                            } else {
                                "Disabled · Toggle on to pause PC media on calls"
                            },
                            iconTint = if (state.autoPauseOnCallEnabled && state.phoneStatePermissionGranted) {
                                tokens.accentSecondary
                            } else {
                                tokens.accentViolet
                            },
                            trailing = {
                                Switch(
                                    checked = state.autoPauseOnCallEnabled && state.phoneStatePermissionGranted,
                                    onCheckedChange = { checked ->
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onToggleAutoPauseOnCall(checked)
                                    },
                                )
                            },
                        )
                        HorizontalDivider(color = tokens.hairline)
                        LiquidSettingRow(
                            icon = Icons.Default.Shield,
                            title = "Battery Optimization",
                            subtitle = if (state.batteryOptimizationIgnored) {
                                "Unrestricted · Sync stays alive in background"
                            } else {
                                "Optimized · Doze mode may pause the QUIC socket"
                            },
                            iconTint = if (state.batteryOptimizationIgnored) tokens.accentSecondary else tokens.accentAmber,
                            onClick = onRequestBatteryExemption,
                            trailing = {
                                LiquidStatusChip(
                                    text = if (state.batteryOptimizationIgnored) "OK" else "Fix",
                                    color = if (state.batteryOptimizationIgnored) tokens.accentSecondary else tokens.accentAmber,
                                )
                            },
                        )
                    }
                }
            }
        }

        // 6. Appearance & Privacy
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Appearance & Privacy",
                    badge = when (state.themeMode) {
                        AppThemeMode.SYSTEM -> "Auto"
                        AppThemeMode.LIGHT -> "Light"
                        AppThemeMode.DARK -> "Dark"
                    },
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        Column(
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = "Theme",
                                color = tokens.inkPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            LiquidSegmentedControl(
                                options = listOf(
                                    AppThemeMode.LIGHT to "Light",
                                    AppThemeMode.DARK to "Dark",
                                    AppThemeMode.SYSTEM to "Auto",
                                ),
                                selected = state.themeMode,
                                onSelect = onSetThemeMode,
                            )
                        }
                        HorizontalDivider(color = tokens.hairline)
                        LiquidSettingRow(
                            icon = Icons.Default.Shield,
                            title = "Reduced Transparency",
                            subtitle = "Replace live blur with solid high-contrast glass",
                            iconTint = tokens.accentViolet,
                            trailing = {
                                Switch(
                                    checked = state.reducedTransparency,
                                    onCheckedChange = {
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onToggleReducedTransparency()
                                    },
                                )
                            },
                        )
                        HorizontalDivider(color = tokens.hairline)
                        LiquidSettingRow(
                            icon = if (detailsExpanded) Icons.Default.VisibilityOff else Icons.Default.Visibility,
                            title = "Connection Details",
                            subtitle = when {
                                !detailsExpanded -> "Collapsed · Tap to expand"
                                revealDetails -> "Visible · Tap eye to hide identifiers"
                                else -> "Masked · Tap eye to reveal"
                            },
                            iconTint = tokens.accent,
                            onClick = {
                                detailsExpanded = !detailsExpanded
                                if (!detailsExpanded) revealDetails = false
                            },
                            trailing = {
                                Icon(
                                    imageVector = if (detailsExpanded) Icons.Default.ExpandLess else Icons.Default.ExpandMore,
                                    contentDescription = if (detailsExpanded) "Collapse details" else "Expand details",
                                    tint = tokens.inkSecondary,
                                    modifier = Modifier.size(22.dp),
                                )
                            },
                        )
                        if (detailsExpanded) {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(start = 16.dp, end = 16.dp, bottom = 14.dp),
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.End,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = if (revealDetails) "Hide identifiers" else "Reveal identifiers",
                                        color = tokens.inkMuted,
                                        fontSize = 11.sp,
                                    )
                                    IconButton(onClick = { revealDetails = !revealDetails }) {
                                        Icon(
                                            imageVector = if (revealDetails) {
                                                Icons.Default.VisibilityOff
                                            } else {
                                                Icons.Default.Visibility
                                            },
                                            contentDescription = if (revealDetails) "Hide details" else "Reveal details",
                                            tint = tokens.accent,
                                        )
                                    }
                                }
                                DetailRow("Discovery ID", discoveryId, revealDetails)
                                DetailRow("mDNS / IP:port", mdnsEndpoint, revealDetails)
                                DetailRow("Ed25519 TOFU Fingerprint", tofuFingerprint, revealDetails)
                                DetailRow("Pairing PIN", state.lastPairingPin, revealDetails)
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
private fun QuickControlTile(
    icon: ImageVector,
    title: String,
    subtitle: String,
    accent: Color,
    enabled: Boolean,
    reducedTransparency: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val tokens = liquidGlassTokens()
    LiquidGlassCard(
        reducedTransparency = reducedTransparency,
        modifier = modifier.height(92.dp),
        cornerRadius = 20.dp,
        onClick = onClick,
        enabled = enabled,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(14.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = title,
                tint = accent,
                modifier = Modifier.size(22.dp),
            )
            Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(
                    text = title,
                    color = tokens.inkPrimary,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    color = tokens.inkMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun DetailRow(label: String, value: String?, revealed: Boolean) {
    val tokens = liquidGlassTokens()
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            text = label,
            color = tokens.inkMuted,
            fontSize = 10.sp,
            fontWeight = FontWeight.Medium,
        )
        Text(
            text = when {
                value.isNullOrBlank() -> "Not available"
                revealed -> value
                else -> "\u2022".repeat(8)
            },
            color = tokens.inkSecondary,
            fontFamily = if (revealed) FontFamily.Monospace else FontFamily.Default,
            fontSize = 12.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
