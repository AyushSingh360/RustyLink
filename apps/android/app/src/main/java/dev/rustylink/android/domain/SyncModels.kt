package dev.rustylink.android.domain

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class PairingQrPayload(
    val v: Int = 1,
    @SerialName("device_id") val deviceId: String,
    @SerialName("device_name") val deviceName: String,
    @SerialName("lan_ip") val lanIp: String,
    val port: Int,
    @SerialName("cert_fingerprint") val certFingerprint: String,
    @SerialName("one_time_pin") val oneTimePin: String,
)

data class PeerDevice(
    val deviceId: String,
    val deviceName: String,
    val fingerprint: String,
    val connected: Boolean = true,
    val lanIp: String? = null,
    val port: Int? = null,
)

data class DeviceTelemetry(
    val batteryPercent: Int = 0,
    val isCharging: Boolean = false,
    val networkType: String = "Unknown",
)

data class PhoneNotification(
    val notificationId: String,
    val appPackage: String,
    val appName: String,
    val title: String,
    val body: String,
    val canReply: Boolean,
)

data class ClipboardEntry(
    val sourceDeviceId: String,
    val sha256: String,
    val mimeType: String,
    val text: String,
    val direction: Direction,
) {
    enum class Direction { LOCAL, REMOTE }
}

data class FileTransferRecord(
    val transferId: String,
    val fileName: String,
    val totalBytes: Long,
    val bytesTransferred: Long = 0L,
    val sha256: String,
    val direction: Direction,
    val status: Status,
    val savedLocation: String? = null,
    val errorMessage: String? = null,
) {
    enum class Direction { SEND, RECEIVE }
    enum class Status { TRANSFERRING, COMPLETED, FAILED }
}

data class NotificationReplyEvent(
    val peerId: String,
    val notificationId: String,
    val replyText: String,
)

data class AppVolumeInfo(
    val appId: String,
    val displayName: String,
    val volume0To100: Int,
    val muted: Boolean,
)

data class MediaPlaybackState(
    val sourceApp: String,
    val title: String,
    val artist: String,
    val album: String,
    val positionMs: Long,
    val durationMs: Long,
    val isPlaying: Boolean,
    val artworkJpeg: ByteArray = ByteArray(0),
    val appVolumes: List<AppVolumeInfo> = emptyList(),
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is MediaPlaybackState) return false
        return sourceApp == other.sourceApp &&
            title == other.title &&
            artist == other.artist &&
            album == other.album &&
            positionMs == other.positionMs &&
            durationMs == other.durationMs &&
            isPlaying == other.isPlaying &&
            artworkJpeg.contentEquals(other.artworkJpeg) &&
            appVolumes == other.appVolumes
    }

    override fun hashCode(): Int {
        var result = sourceApp.hashCode()
        result = 31 * result + title.hashCode()
        result = 31 * result + artist.hashCode()
        result = 31 * result + album.hashCode()
        result = 31 * result + positionMs.hashCode()
        result = 31 * result + durationMs.hashCode()
        result = 31 * result + isPlaying.hashCode()
        result = 31 * result + artworkJpeg.contentHashCode()
        result = 31 * result + appVolumes.hashCode()
        return result
    }
}

enum class MediaActionType {
    UNSPECIFIED,
    PLAY,
    PAUSE,
    TOGGLE,
    NEXT,
    PREVIOUS,
    SEEK,
    SET_APP_VOLUME,
    AUTO_PAUSE_CALL,
    AUTO_RESUME_CALL,
}

data class MediaControlCommand(
    val action: MediaActionType,
    val seekMs: Long = 0L,
    val appId: String = "",
    val volume0To100: Int = 0,
    val muted: Boolean = false,
)

data class QuickActionItemModel(
    val actionId: String,
    val label: String,
    val icon: String,
    val requiresConfirm: Boolean,
)

data class QuickActionResultEvent(
    val requestId: String,
    val ok: Boolean,
    val message: String,
)

enum class MirrorActionType {
    UNSPECIFIED,
    START_MIRROR,
    STOP_MIRROR,
    REQUEST_KEYFRAME,
}

data class MirrorControlCommand(
    val action: MirrorActionType,
    val maxWidth: Int = 1280,
    val targetFps: Int = 60,
    val bitrateBps: Int = 4_000_000,
    val includeAudio: Boolean = true,
)

data class FindMyPhoneEvent(
    val requestId: String,
    val stop: Boolean,
)

data class LocalConnectionInfo(
    val deviceId: String = "",
    val deviceName: String = "",
    val localAddress: String = "",
    val fingerprint: String = "",
    val discoveryId: String = "_rustylink._udp.local",
)

enum class RemoteInputType {
    UNSPECIFIED,
    TOUCH_DOWN,
    TOUCH_MOVE,
    TOUCH_UP,
    SCROLL,
    KEY_BACK,
    KEY_HOME,
    KEY_RECENTS,
    TEXT_COMMIT,
}

data class RemoteInputCommand(
    val kind: RemoteInputType,
    val x: Float = 0f,
    val y: Float = 0f,
    val scrollDy: Float = 0f,
    val pointerId: Int = 0,
    val text: String = "",
)
