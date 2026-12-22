package dev.rustylink.android.domain

import android.net.Uri
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow

interface SyncRepository {
    val daemonRunning: StateFlow<Boolean>
    val connectedPeer: StateFlow<PeerDevice?>
    val trustedPeer: StateFlow<PeerDevice?>
    val lastClipboard: StateFlow<ClipboardEntry?>
    val transfers: StateFlow<List<FileTransferRecord>>
    val incomingReplies: SharedFlow<NotificationReplyEvent>
    val errors: SharedFlow<String>

    suspend fun startDaemon(): Result<Unit>
    suspend fun stopDaemon(): Result<Unit>
    suspend fun pairWithQr(qrJson: String): Result<PeerDevice>
    suspend fun disconnectPeer(): Result<Unit>
    suspend fun sendDeviceStatus(telemetry: DeviceTelemetry): Result<Unit>
    suspend fun sendNotification(notification: PhoneNotification): Result<Unit>
    suspend fun sendClipboardText(text: String): Result<Boolean>
    suspend fun sendFileUri(uri: Uri): Result<FileTransferRecord>
    fun forgetTrustedPeer()
}
