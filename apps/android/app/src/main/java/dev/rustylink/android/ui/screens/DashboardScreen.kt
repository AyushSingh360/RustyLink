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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.BatteryChargingFull
import androidx.compose.material.icons.filled.BatteryStd
import androidx.compose.material.icons.filled.Cast
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.PhoneInTalk
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.rustylink.android.R
import dev.rustylink.android.ui.MainUiState
import dev.rustylink.android.ui.theme.GlassCard
import dev.rustylink.android.ui.theme.RustyGlassTokens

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
) {
    var clipboardDraft by remember { mutableStateOf("") }
    val haptic = LocalHapticFeedback.current

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Header & Reduced Transparency Toggle
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(Color.White.copy(alpha = 0.92f))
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
                    Column {
                        Text(
                            text = "RustyLink",
                            color = RustyGlassTokens.InkPrimary,
                            fontSize = 24.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = if (state.daemonRunning) "ForegroundService Active" else "Daemon Stopped",
                            color = if (state.daemonRunning) RustyGlassTokens.AccentEmerald else RustyGlassTokens.AccentAmber,
                            fontSize = 12.sp,
                        )
                    }
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = "Solid Glass",
                        color = RustyGlassTokens.InkMuted,
                        fontSize = 12.sp,
                    )
                    Switch(
                        checked = state.reducedTransparency,
                        onCheckedChange = {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onToggleReducedTransparency()
                        },
                    )
                }
            }
        }

        // Device & Connection HUD
        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = state.connectedPeer?.deviceName
                                    ?: state.trustedPeer?.deviceName
                                    ?: "No Desktop Paired",
                                color = RustyGlassTokens.InkPrimary,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = if (state.connectedPeer != null) {
                                    "QUIC mTLS Connected · ${state.connectedPeer.fingerprint.take(20)}..."
                                } else if (state.trustedPeer != null) {
                                    "Pinned · Ready to reconnect"
                                } else {
                                    "Scan desktop TOFU QR to pair"
                                },
                                color = RustyGlassTokens.InkSecondary,
                                fontSize = 12.sp,
                            )
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Icon(
                                imageVector = if (state.isCharging) Icons.Default.BatteryChargingFull else Icons.Default.BatteryStd,
                                contentDescription = null,
                                tint = if (state.isCharging) RustyGlassTokens.AccentEmerald else RustyGlassTokens.AccentPrimary,
                            )
                            Text(
                                text = "${state.batteryPercent}%",
                                color = RustyGlassTokens.InkPrimary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Button(
                            onClick = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onOpenScanner()
                            },
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(Icons.Default.QrCodeScanner, contentDescription = null)
                            Spacer(Modifier.padding(start = 6.dp))
                            Text("Scan QR")
                        }

                        if (state.connectedPeer != null) {
                            OutlinedButton(
                                onClick = onDisconnect,
                                modifier = Modifier.weight(1f),
                            ) {
                                Text("Disconnect")
                            }
                        } else if (!state.daemonRunning) {
                            OutlinedButton(
                                onClick = onStartDaemon,
                                modifier = Modifier.weight(1f),
                            ) {
                                Text("Start Service")
                            }
                        } else {
                            OutlinedButton(
                                onClick = onStopDaemon,
                                modifier = Modifier.weight(1f),
                            ) {
                                Text("Stop Service")
                            }
                        }
                    }
                }
            }
        }

        // Screen Mirroring Control
        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Default.Cast,
                        contentDescription = null,
                        tint = if (state.mirroringActive) {
                            RustyGlassTokens.AccentEmerald
                        } else {
                            RustyGlassTokens.AccentPrimary
                        },
                    )
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "Screen Mirroring",
                            color = RustyGlassTokens.InkPrimary,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                        )
                        Text(
                            text = when {
                                state.mirroringActive -> "Active · Streaming H.264 to PC"
                                state.connectedPeer != null -> "Ready · Cast screen to ${state.connectedPeer.deviceName}"
                                else -> "Connect to a desktop peer to mirror"
                            },
                            color = RustyGlassTokens.InkSecondary,
                            fontSize = 12.sp,
                        )
                    }
                    if (state.mirroringActive) {
                        OutlinedButton(
                            onClick = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onStopMirror()
                            },
                        ) {
                            Text("Stop Mirror")
                        }
                    } else {
                        Button(
                            onClick = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onStartMirror()
                            },
                            enabled = state.connectedPeer != null,
                        ) {
                            Text("Start Mirror")
                        }
                    }
                }
            }
        }

        // Onboarding: Accessibility Remote Control (Opt-in)
        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Default.TouchApp,
                            contentDescription = null,
                            tint = if (state.accessibilityServiceEnabled) {
                                RustyGlassTokens.AccentEmerald
                            } else {
                                RustyGlassTokens.AccentPrimary
                            },
                        )
                        Text(
                            text = "Remote Control (Accessibility)",
                            color = RustyGlassTokens.InkPrimary,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                        )
                    }
                    Text(
                        text = if (state.accessibilityServiceEnabled) {
                            "Enabled · Paired PC can send touch, scroll, navigation, and text input."
                        } else {
                            "Disabled by default · Enable RustyLink Remote Control in Accessibility Settings to allow PC touch & key input."
                        },
                        color = RustyGlassTokens.InkSecondary,
                        fontSize = 12.sp,
                    )
                    OutlinedButton(onClick = onOpenAccessibilitySettings) {
                        Text(if (state.accessibilityServiceEnabled) "Accessibility Settings" else "Enable Remote Control")
                    }
                }
            }
        }

        // Onboarding: Auto-Pause PC Media on Call (Opt-in)
        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Default.PhoneInTalk,
                        contentDescription = null,
                        tint = if (state.autoPauseOnCallEnabled && state.phoneStatePermissionGranted) {
                            RustyGlassTokens.AccentEmerald
                        } else {
                            RustyGlassTokens.AccentPrimary
                        },
                    )
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "Auto-Pause PC Media on Call",
                            color = RustyGlassTokens.InkPrimary,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                        )
                        Text(
                            text = if (!state.phoneStatePermissionGranted) {
                                "Opt-in: grants READ_PHONE_STATE to pause PC media when ringing."
                            } else if (state.autoPauseOnCallEnabled) {
                                "Active · Pauses PC playback during incoming or active calls."
                            } else {
                                "Disabled · Toggle on to pause PC media on phone calls."
                            },
                            color = RustyGlassTokens.InkSecondary,
                            fontSize = 12.sp,
                        )
                    }
                    Switch(
                        checked = state.autoPauseOnCallEnabled && state.phoneStatePermissionGranted,
                        onCheckedChange = { checked ->
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onToggleAutoPauseOnCall(checked)
                        },
                    )
                }
            }
        }

        // Onboarding: Battery Optimization
        if (!state.batteryOptimizationIgnored) {
            item {
                GlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Default.Shield,
                                contentDescription = null,
                                tint = RustyGlassTokens.AccentAmber,
                            )
                            Text(
                                text = "Keep Sync Alive in Background",
                                color = RustyGlassTokens.InkPrimary,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        Text(
                            text = "Disable battery optimization so Doze mode does not kill the QUIC socket.",
                            color = RustyGlassTokens.InkSecondary,
                            fontSize = 12.sp,
                        )
                        OutlinedButton(onClick = onRequestBatteryExemption) {
                            Text("Disable Battery Optimization")
                        }
                    }
                }
            }
        }

        // Onboarding: Notification Listener Access
        if (!state.notificationListenerEnabled) {
            item {
                GlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Default.Notifications,
                                contentDescription = null,
                                tint = RustyGlassTokens.AccentPrimary,
                            )
                            Text(
                                text = "Enable Notification & Media Access",
                                color = RustyGlassTokens.InkPrimary,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        Text(
                            text = "Grant Notification Access to mirror alerts, handle RemoteInput replies, and sync phone media sessions.",
                            color = RustyGlassTokens.InkSecondary,
                            fontSize = 12.sp,
                        )
                        OutlinedButton(onClick = onOpenNotificationSettings) {
                            Text("Open Notification Access")
                        }
                    }
                }
            }
        }

        // Explicit Clipboard Sync
        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = "Clipboard (SHA-256 Loop Guard)",
                        color = RustyGlassTokens.InkPrimary,
                        fontWeight = FontWeight.SemiBold,
                    )
                    if (state.lastClipboard != null) {
                        Text(
                            text = state.lastClipboard.text,
                            color = RustyGlassTokens.InkSecondary,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 12.sp,
                        )
                        Text(
                            text = "sha256:${state.lastClipboard.sha256.take(16)}...",
                            color = RustyGlassTokens.InkMuted,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 11.sp,
                        )
                    } else {
                        Text(
                            text = "Android restricts background clipboard reads; use Send Clipboard while app is open.",
                            color = RustyGlassTokens.InkMuted,
                            fontSize = 12.sp,
                        )
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = clipboardDraft,
                            onValueChange = { clipboardDraft = it },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            placeholder = { Text("Text to send to desktop") },
                        )
                        Button(
                            onClick = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onSendClipboardText(clipboardDraft)
                                clipboardDraft = ""
                            },
                            enabled = state.connectedPeer != null && clipboardDraft.isNotBlank(),
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Send")
                        }
                    }

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(
                            onClick = onCopyCurrentSystemClipboard,
                            enabled = state.connectedPeer != null,
                        ) {
                            Icon(Icons.Default.ContentPaste, contentDescription = null)
                            Spacer(Modifier.padding(start = 4.dp))
                            Text("Send System Clipboard")
                        }
                        if (state.lastClipboard != null) {
                            OutlinedButton(
                                onClick = { onApplyRemoteClipboard(state.lastClipboard.text) },
                            ) {
                                Icon(Icons.Default.ContentCopy, contentDescription = null)
                                Spacer(Modifier.padding(start = 4.dp))
                                Text("Copy")
                            }
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(4.dp)) }
    }
}
