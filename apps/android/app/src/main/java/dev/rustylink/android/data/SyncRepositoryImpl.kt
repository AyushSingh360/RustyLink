package dev.rustylink.android.data

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import dev.rustylink.android.domain.ClipboardEntry
import dev.rustylink.android.domain.DeviceTelemetry
import dev.rustylink.android.domain.FileTransferRecord
import dev.rustylink.android.domain.NotificationReplyEvent
import dev.rustylink.android.domain.PairingQrPayload
import dev.rustylink.android.domain.PeerDevice
import dev.rustylink.android.domain.PhoneNotification
import dev.rustylink.android.domain.SyncRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import uniffi.sync_ffi.FfiClipboardPayload
import uniffi.sync_ffi.FfiDeviceStatus
import uniffi.sync_ffi.FfiNotification
import uniffi.sync_ffi.FfiNotificationReply
import uniffi.sync_ffi.FfiPeerInfo
import uniffi.sync_ffi.FfiReceivedFile
import uniffi.sync_ffi.SyncDaemon
import uniffi.sync_ffi.SyncEventCallback
import java.net.URLConnection
import java.security.MessageDigest
import java.util.UUID

class SyncRepositoryImpl(
    private val context: Context,
    private val trustedPeerStore: TrustedPeerStore,
) : SyncRepository {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val json = Json { ignoreUnknownKeys = true }
    private val daemon = SyncDaemon()

    private val localDeviceId: String = "android-${Build.MODEL.lowercase().replace(Regex("[^a-z0-9-]"), "-")}"
    private val localDeviceName: String = "${Build.MANUFACTURER} ${Build.MODEL}".trim()

    private val _daemonRunning = MutableStateFlow(false)
    override val daemonRunning: StateFlow<Boolean> = _daemonRunning.asStateFlow()

    private val _connectedPeer = MutableStateFlow<PeerDevice?>(null)
    override val connectedPeer: StateFlow<PeerDevice?> = _connectedPeer.asStateFlow()

    private val _trustedPeer = MutableStateFlow(trustedPeerStore.load())
    override val trustedPeer: StateFlow<PeerDevice?> = _trustedPeer.asStateFlow()

    private val _lastClipboard = MutableStateFlow<ClipboardEntry?>(null)
    override val lastClipboard: StateFlow<ClipboardEntry?> = _lastClipboard.asStateFlow()

    private val _transfers = MutableStateFlow<List<FileTransferRecord>>(emptyList())
    override val transfers: StateFlow<List<FileTransferRecord>> = _transfers.asStateFlow()

    private val _incomingReplies = MutableSharedFlow<NotificationReplyEvent>(extraBufferCapacity = 32)
    override val incomingReplies: SharedFlow<NotificationReplyEvent> = _incomingReplies.asSharedFlow()

    private val _errors = MutableSharedFlow<String>(extraBufferCapacity = 32)
    override val errors: SharedFlow<String> = _errors.asSharedFlow()

    private val callback = object : SyncEventCallback {
        override fun onPeerConnected(peer: FfiPeerInfo) {
            val device = PeerDevice(
                deviceId = peer.deviceId,
                deviceName = peer.deviceName,
                fingerprint = peer.fingerprint,
                connected = true,
            )
            trustedPeerStore.save(device)
            _trustedPeer.value = device
            _connectedPeer.value = device
        }

        override fun onNotification(peerId: String, notification: FfiNotification) {
            // Desktop-to-phone notification mirroring is optional in Milestone 1.
        }

        override fun onNotificationReply(peerId: String, reply: FfiNotificationReply) {
            scope.launch {
                _incomingReplies.emit(
                    NotificationReplyEvent(
                        peerId = peerId,
                        notificationId = reply.notificationId,
                        replyText = reply.replyText,
                    ),
                )
            }
        }

        override fun onClipboard(peerId: String, clipboard: FfiClipboardPayload) {
            val text = clipboard.data.toString(Charsets.UTF_8)
            _lastClipboard.value = ClipboardEntry(
                sourceDeviceId = clipboard.sourceDeviceId,
                sha256 = clipboard.sha256,
                mimeType = clipboard.mimeType,
                text = text,
                direction = ClipboardEntry.Direction.REMOTE,
            )
        }

        override fun onDeviceStatus(peerId: String, status: FfiDeviceStatus) {
            // Desktop battery/network status is not required on Android HUD in Milestone 1.
        }

        override fun onFileReceived(peerId: String, file: FfiReceivedFile) {
            val savedResult = saveToDownloads(file.fileName, file.data)
            val record = FileTransferRecord(
                transferId = file.transferId,
                fileName = file.fileName,
                totalBytes = file.data.size.toLong(),
                sha256 = file.sha256,
                direction = FileTransferRecord.Direction.RECEIVE,
                status = if (savedResult.isSuccess) FileTransferRecord.Status.COMPLETED else FileTransferRecord.Status.FAILED,
                savedLocation = savedResult.getOrNull(),
                errorMessage = savedResult.exceptionOrNull()?.message,
            )
            _transfers.update { listOf(record) + it }
        }

        override fun onError(reason: String) {
            scope.launch { _errors.emit(reason) }
        }
    }

    override suspend fun startDaemon(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            if (!daemon.isRunning()) {
                daemon.startDaemon(localDeviceId, localDeviceName, "0.0.0.0:0", callback)
            }
            _daemonRunning.value = daemon.isRunning()
        }
    }

    override suspend fun stopDaemon(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            daemon.stopDaemon()
            _daemonRunning.value = false
            _connectedPeer.value = null
        }
    }

    override suspend fun pairWithQr(qrJson: String): Result<PeerDevice> = withContext(Dispatchers.IO) {
        runCatching {
            // Validate schema before passing to UniFFI.
            json.decodeFromString(PairingQrPayload.serializer(), qrJson)
            if (!daemon.isRunning()) {
                daemon.startDaemon(localDeviceId, localDeviceName, "0.0.0.0:0", callback)
                _daemonRunning.value = true
            }
            val info = daemon.pairWithQr(qrJson)
            val peer = PeerDevice(
                deviceId = info.deviceId,
                deviceName = info.deviceName,
                fingerprint = info.fingerprint,
                connected = true,
            )
            trustedPeerStore.save(peer)
            _trustedPeer.value = peer
            _connectedPeer.value = peer
            peer
        }
    }

    override suspend fun disconnectPeer(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
            daemon.disconnectPeer(peerId)
            _connectedPeer.value = null
        }
    }

    override suspend fun sendDeviceStatus(telemetry: DeviceTelemetry): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
                daemon.sendDeviceStatus(
                    peerId,
                    FfiDeviceStatus(
                        batteryPercent = telemetry.batteryPercent.toUInt(),
                        isCharging = telemetry.isCharging,
                        networkType = telemetry.networkType,
                    ),
                )
            }
        }

    override suspend fun sendNotification(notification: PhoneNotification): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
                daemon.sendNotification(
                    peerId,
                    FfiNotification(
                        notificationId = notification.notificationId,
                        appPackage = notification.appPackage,
                        appName = notification.appName,
                        title = notification.title,
                        body = notification.body,
                        canReply = notification.canReply,
                        appIconPng = ByteArray(0),
                    ),
                )
            }
        }

    override suspend fun sendClipboardText(text: String): Result<Boolean> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                val bytes = text.toByteArray(Charsets.UTF_8)
                val sent = daemon.sendClipboard(peerId, bytes, "text/plain")
                if (sent) {
                    _lastClipboard.value = ClipboardEntry(
                        sourceDeviceId = localDeviceId,
                        sha256 = sha256Hex(bytes),
                        mimeType = "text/plain",
                        text = text,
                        direction = ClipboardEntry.Direction.LOCAL,
                    )
                }
                sent
            }
        }

    override suspend fun sendFileUri(uri: Uri): Result<FileTransferRecord> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                val resolved = FileUriReader.readChecked(context.contentResolver, uri).getOrThrow()
                val transferId = "android-tx-${UUID.randomUUID()}"
                val digest = sha256Hex(resolved.bytes)

                val pending = FileTransferRecord(
                    transferId = transferId,
                    fileName = resolved.fileName,
                    totalBytes = resolved.bytes.size.toLong(),
                    sha256 = digest,
                    direction = FileTransferRecord.Direction.SEND,
                    status = FileTransferRecord.Status.TRANSFERRING,
                )
                _transfers.update { listOf(pending) + it }

                val ack = runCatching {
                    daemon.sendFileBytes(peerId, transferId, resolved.fileName, resolved.bytes)
                }.getOrElse { err ->
                    val failed = pending.copy(
                        status = FileTransferRecord.Status.FAILED,
                        errorMessage = err.message ?: "Transfer failed",
                    )
                    _transfers.update { list -> list.map { if (it.transferId == transferId) failed else it } }
                    throw err
                }

                val completed = pending.copy(
                    status = if (ack.accepted) FileTransferRecord.Status.COMPLETED else FileTransferRecord.Status.FAILED,
                    errorMessage = ack.errorMessage.takeIf { !ack.accepted && it.isNotBlank() },
                )
                _transfers.update { list -> list.map { if (it.transferId == transferId) completed else it } }
                completed
            }
        }

    override fun forgetTrustedPeer() {
        trustedPeerStore.clear()
        _trustedPeer.value = null
    }

    private fun saveToDownloads(rawFileName: String, data: ByteArray): Result<String> = runCatching {
        val safeName = rawFileName
            .substringAfterLast('/')
            .substringAfterLast('\\')
            .takeIf { it.isNotBlank() && it != "." && it != ".." }
            ?: "received_file.bin"
        val mimeType = URLConnection.guessContentTypeFromName(safeName) ?: "application/octet-stream"
        val relativePath = "${Environment.DIRECTORY_DOWNLOADS}/RustyLink"

        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, safeName)
            put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
            put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }

        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            ?: error("Failed to create MediaStore Downloads entry for $safeName")

        try {
            resolver.openOutputStream(uri)?.use { out ->
                out.write(data)
            } ?: error("Failed to open output stream for $safeName")

            val done = ContentValues().apply {
                put(MediaStore.MediaColumns.IS_PENDING, 0)
            }
            resolver.update(uri, done, null, null)
            "Downloads/RustyLink/$safeName"
        } catch (err: Throwable) {
            runCatching { resolver.delete(uri, null, null) }
            throw err
        }
    }

    private fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return digest.joinToString("") { "%02x".format(it) }
    }
}
