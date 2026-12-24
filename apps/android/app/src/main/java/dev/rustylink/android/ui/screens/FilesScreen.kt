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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.UploadFile
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.rustylink.android.domain.FileTransferRecord
import dev.rustylink.android.ui.MainUiState
import dev.rustylink.android.ui.components.LiquidButton
import dev.rustylink.android.ui.components.LiquidButtonStyle
import dev.rustylink.android.ui.components.LiquidSectionHeader
import dev.rustylink.android.ui.components.LiquidStatusChip
import dev.rustylink.android.ui.theme.LiquidGlassCard
import dev.rustylink.android.ui.theme.liquidGlassTokens
import java.util.Locale

@Composable
fun FilesScreen(
    state: MainUiState,
    onPickFile: () -> Unit,
    contentPadding: PaddingValues,
) {
    val tokens = liquidGlassTokens()
    val connected = state.connectedPeer != null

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
                    text = "Files",
                    color = tokens.inkPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Encrypted QUIC Stream 0x02 · 64 KB chunks · SHA-256 verified",
                    color = tokens.inkSecondary,
                    fontSize = 12.sp,
                )
            }
        }

        // Send to PC
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(title = "Send to PC", badge = if (connected) "Ready" else "Offline")
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = "Send files to desktop",
                            color = tokens.inkPrimary,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = "Android Share Sheet supported · Files are encrypted in transit.",
                            color = tokens.inkSecondary,
                            fontSize = 12.sp,
                        )
                        LiquidButton(
                            text = "Select & Send Files",
                            icon = Icons.Default.UploadFile,
                            style = LiquidButtonStyle.Primary,
                            enabled = connected,
                            onClick = onPickFile,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Text(
                            text = "Disk-backed streaming · Any file size · Verified with SHA-256",
                            color = tokens.inkMuted,
                            fontSize = 11.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        // Recent Transfers
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LiquidSectionHeader(
                    title = "Recent Transfers",
                    badge = "${state.transfers.size}",
                )
                LiquidGlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        if (state.transfers.isEmpty()) {
                            Text(
                                text = "No file transfers yet. Received files are saved to Downloads/RustyLink.",
                                color = tokens.inkMuted,
                                fontSize = 12.sp,
                                modifier = Modifier.padding(16.dp),
                            )
                        } else {
                            state.transfers.forEachIndexed { index, tx ->
                                TransferRow(record = tx)
                                if (index < state.transfers.lastIndex) {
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
private fun TransferRow(record: FileTransferRecord) {
    val tokens = liquidGlassTokens()
    val statusColor = when (record.status) {
        FileTransferRecord.Status.COMPLETED -> tokens.accentSecondary
        FileTransferRecord.Status.FAILED -> tokens.accentRose
        FileTransferRecord.Status.TRANSFERRING -> tokens.accent
    }
    val total = record.totalBytes.coerceAtLeast(0L)
    val transferred = when {
        record.status == FileTransferRecord.Status.COMPLETED && total > 0L -> total
        else -> record.bytesTransferred.coerceAtLeast(0L).let { if (total > 0L) it.coerceAtMost(total) else it }
    }
    val percent = when {
        total > 0L -> ((transferred.coerceAtMost(total) * 100L) / total).toInt().coerceIn(0, 100)
        record.status == FileTransferRecord.Status.COMPLETED -> 100
        else -> 0
    }
    val progressFraction = percent / 100f

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = record.fileName,
                color = tokens.inkPrimary,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            LiquidStatusChip(
                text = when (record.status) {
                    FileTransferRecord.Status.COMPLETED -> "Done"
                    FileTransferRecord.Status.FAILED -> "Failed"
                    FileTransferRecord.Status.TRANSFERRING ->
                        if (record.direction == FileTransferRecord.Direction.SEND) "Sending" else "Receiving"
                },
                color = statusColor,
            )
        }
        LinearProgressIndicator(
            progress = { progressFraction },
            modifier = Modifier
                .fillMaxWidth()
                .height(4.dp),
            color = statusColor,
            trackColor = tokens.trackInactive,
        )
        val detail = when {
            record.status == FileTransferRecord.Status.TRANSFERRING ->
                "${formatBytes(transferred)} / ${formatBytes(total)} · $percent%"
            record.savedLocation != null ->
                "${formatBytes(total)} · 100% · Saved to ${record.savedLocation}"
            record.status == FileTransferRecord.Status.FAILED ->
                "${formatBytes(transferred)} / ${formatBytes(total)} · $percent%"
            else ->
                "${formatBytes(total)} · sha256:${record.sha256.take(12)}..."
        }
        Text(
            text = detail,
            color = tokens.inkMuted,
            fontSize = 11.sp,
            fontFamily = FontFamily.Monospace,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (record.errorMessage != null) {
            Text(
                text = record.errorMessage,
                color = tokens.accentRose,
                fontSize = 11.sp,
            )
        }
    }
}

private fun formatBytes(bytes: Long): String {
    val safe = bytes.coerceAtLeast(0L)
    if (safe < 1024L) return "$safe B"
    val kb = safe / 1024.0
    if (kb < 1024.0) return String.format(Locale.US, "%.1f KB", kb)
    val mb = kb / 1024.0
    if (mb < 1024.0) return String.format(Locale.US, "%.1f MB", mb)
    val gb = mb / 1024.0
    return String.format(Locale.US, "%.2f GB", gb)
}
