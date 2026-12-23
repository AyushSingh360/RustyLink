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
