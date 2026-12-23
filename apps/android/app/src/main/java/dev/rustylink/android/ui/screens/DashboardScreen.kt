package dev.rustylink.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.BatteryChargingFull
import androidx.compose.material.icons.filled.BatteryStd
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.UploadFile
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.rustylink.android.domain.FileTransferRecord
import dev.rustylink.android.ui.MainUiState
import dev.rustylink.android.ui.theme.GlassCard
import dev.rustylink.android.ui.theme.RustyGlassTokens

@Composable
fun DashboardScreen(
    state: MainUiState,
    onOpenScanner: () -> Unit,
    onStartDaemon: () -> Unit,
    onStopDaemon: () -> Unit,
    onDisconnect: () -> Unit,
    onToggleReducedTransparency: () -> Unit,
    onRequestBatteryExemption: () -> Unit,
    onOpenNotificationSettings: () -> Unit,
    onSendClipboardText: (String) -> Unit,
    onCopyCurrentSystemClipboard: () -> Unit,
    onApplyRemoteClipboard: (String) -> Unit,
    onPickFile: () -> Unit,
) {
    var clipboardDraft by remember { mutableStateOf("") }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Header & Reduced Transparency Toggle
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column {
                    Text(
                        text = "RustyLink",
                        color = RustyGlassTokens.InkPrimary,
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = if (state.daemonRunning) "ForegroundService Active" else "Daemon Stopped",
                        color = if (state.daemonRunning) RustyGlassTokens.AccentEmerald else RustyGlassTokens.AccentAmber,
                        fontSize = 12.sp,
                    )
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
                        onCheckedChange = { onToggleReducedTransparency() },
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
                            onClick = onOpenScanner,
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
                                text = "Enable Notification Mirroring & Replies",
                                color = RustyGlassTokens.InkPrimary,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        Text(
                            text = "Grant Notification Access to forward alerts and handle desktop RemoteInput replies.",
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

        // File Transfer & Share Sheet Card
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
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column {
                            Text(
                                text = "File Transfer (Stream 0x02)",
                                color = RustyGlassTokens.InkPrimary,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "64 KB chunks · 100 MB limit · Share Sheet supported",
                                color = RustyGlassTokens.InkMuted,
                                fontSize = 11.sp,
                            )
                        }
                        Button(
                            onClick = onPickFile,
                            enabled = state.connectedPeer != null,
                        ) {
                            Icon(Icons.Default.UploadFile, contentDescription = null)
                            Spacer(Modifier.padding(start = 6.dp))
                            Text("Send File")
                        }
                    }
                }
            }
        }

        items(state.transfers, key = { it.transferId }) { tx ->
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
                cornerRadius = 12.dp,
            ) {
                Column(
                    modifier = Modifier.padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = tx.fileName,
                            color = RustyGlassTokens.InkPrimary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                        )
                        Text(
                            text = tx.status.name,
                            color = when (tx.status) {
                                FileTransferRecord.Status.COMPLETED -> RustyGlassTokens.AccentEmerald
                                FileTransferRecord.Status.FAILED -> RustyGlassTokens.AccentRose
                                FileTransferRecord.Status.TRANSFERRING -> RustyGlassTokens.AccentPrimary
                            },
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                        )
                    }
                    Text(
                        text = if (tx.savedLocation != null) {
                            "${tx.totalBytes / 1024} KB · Saved to ${tx.savedLocation}"
                        } else {
                            "${tx.totalBytes / 1024} KB · sha256:${tx.sha256.take(12)}..."
                        },
                        color = RustyGlassTokens.InkMuted,
                        fontSize = 11.sp,
                        fontFamily = FontFamily.Monospace,
                    )
                    if (tx.errorMessage != null) {
                        Text(
                            text = tx.errorMessage,
                            color = RustyGlassTokens.AccentRose,
                            fontSize = 11.sp,
                        )
                    }
                }
            }
        }

        item { Spacer(Modifier.height(24.dp)) }
    }
}
