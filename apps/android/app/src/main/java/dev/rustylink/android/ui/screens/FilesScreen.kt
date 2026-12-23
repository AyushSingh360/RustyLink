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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.UploadFile
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
fun FilesScreen(
    state: MainUiState,
    onPickFile: () -> Unit,
    contentPadding: PaddingValues,
) {
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "Files",
                    color = RustyGlassTokens.InkPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Encrypted QUIC Stream 0x02 · 64 KB chunks · SHA-256 verified",
                    color = RustyGlassTokens.InkSecondary,
                    fontSize = 12.sp,
                )
            }
        }

        item {
            GlassCard(
                reducedTransparency = state.reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Send File to Desktop",
                            color = RustyGlassTokens.InkPrimary,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = "100 MB limit · Android Share Sheet supported",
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
                        Text("Send")
                    }
                }
            }
        }

        if (state.transfers.isEmpty()) {
            item {
                GlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "No file transfers yet. Received files are saved to Downloads/RustyLink.",
                        color = RustyGlassTokens.InkMuted,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(16.dp),
                    )
                }
            }
        } else {
            items(state.transfers, key = { it.transferId }) { tx ->
                GlassCard(
                    reducedTransparency = state.reducedTransparency,
                    modifier = Modifier.fillMaxWidth(),
                    cornerRadius = 14.dp,
                ) {
                    Column(
                        modifier = Modifier.padding(14.dp),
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
        }

        item { Spacer(Modifier.height(4.dp)) }
    }
}
