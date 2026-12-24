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
    val pcMediaState: StateFlow<MediaPlaybackState?>
    val incomingMediaControls: SharedFlow<MediaControlCommand>
    val quickActions: StateFlow<List<QuickActionItemModel>>
    val quickActionResults: SharedFlow<QuickActionResultEvent>
    val autoPauseOnCallEnabled: StateFlow<Boolean>
    val mirroringActive: StateFlow<Boolean>
    val incomingMirrorControls: SharedFlow<MirrorControlCommand>
    val incomingRemoteInputs: SharedFlow<RemoteInputCommand>
    val incomingFindMyPhone: SharedFlow<FindMyPhoneEvent>
    val localConnectionInfo: StateFlow<LocalConnectionInfo>
    val lastPairingPin: StateFlow<String?>
    val errors: SharedFlow<String>

    suspend fun startDaemon(): Result<Unit>
    suspend fun stopDaemon(): Result<Unit>
    suspend fun pairWithQr(qrJson: String): Result<PeerDevice>
    suspend fun disconnectPeer(): Result<Unit>
    suspend fun sendDeviceStatus(telemetry: DeviceTelemetry): Result<Unit>
    suspend fun sendNotification(notification: PhoneNotification): Result<Unit>
    suspend fun sendClipboardText(text: String): Result<Boolean>
    suspend fun sendFileUri(uri: Uri): Result<FileTransferRecord>
    suspend fun sendMediaState(state: MediaPlaybackState): Result<Unit>
    suspend fun sendMediaControl(control: MediaControlCommand): Result<Unit>
    suspend fun sendQuickAction(actionId: String, intValue: Int? = null): Result<String>
    suspend fun sendMirrorControl(control: MirrorControlCommand): Result<Unit>
    suspend fun startVideoStream(): Result<Unit>
    fun pushVideoFrame(
        flags: UByte,
        width: UShort,
        height: UShort,
        rotationDeg: UShort,
        ptsUs: ULong,
        payload: ByteArray,
    ): Result<Unit>
    suspend fun stopVideoStream(): Result<Unit>
    suspend fun startAudioStream(): Result<Unit>
    fun pushAudioFrame(ptsUs: ULong, payload: ByteArray): Result<Unit>
    suspend fun stopAudioStream(): Result<Unit>
    suspend fun sendOpenUrl(url: String): Result<Unit>
    fun setMirroringActive(active: Boolean)
    fun setAutoPauseOnCallEnabled(enabled: Boolean)
    fun forgetTrustedPeer()
}
