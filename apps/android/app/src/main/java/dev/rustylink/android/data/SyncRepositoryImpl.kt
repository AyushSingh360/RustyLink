package dev.rustylink.android.data

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import dev.rustylink.android.domain.AppVolumeInfo
import dev.rustylink.android.domain.ClipboardEntry
import dev.rustylink.android.domain.DeviceTelemetry
import dev.rustylink.android.domain.FileTransferRecord
import dev.rustylink.android.domain.FindMyPhoneEvent
import dev.rustylink.android.domain.LocalConnectionInfo
import dev.rustylink.android.domain.MediaActionType
import dev.rustylink.android.domain.MediaControlCommand
import dev.rustylink.android.domain.MediaPlaybackState
import dev.rustylink.android.domain.MirrorActionType
import dev.rustylink.android.domain.MirrorControlCommand
import dev.rustylink.android.domain.NotificationReplyEvent
import dev.rustylink.android.domain.PairingQrPayload
import dev.rustylink.android.domain.PeerDevice
import dev.rustylink.android.domain.PhoneNotification
import dev.rustylink.android.domain.QuickActionItemModel
import dev.rustylink.android.domain.QuickActionResultEvent
import dev.rustylink.android.domain.RemoteInputCommand
import dev.rustylink.android.domain.RemoteInputType
import dev.rustylink.android.domain.SyncRepository
import dev.rustylink.android.service.FindMyPhoneRinger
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
import uniffi.sync_ffi.FfiAppVolume
import uniffi.sync_ffi.FfiAudioCodec
import uniffi.sync_ffi.FfiClipboardPayload
import uniffi.sync_ffi.FfiDeviceStatus
import uniffi.sync_ffi.FfiFindMyPhone
import uniffi.sync_ffi.FfiMediaAction
import uniffi.sync_ffi.FfiMediaControl
import uniffi.sync_ffi.FfiMediaState
import uniffi.sync_ffi.FfiMirrorAction
import uniffi.sync_ffi.FfiMirrorControl
import uniffi.sync_ffi.FfiNotification
import uniffi.sync_ffi.FfiNotificationReply
import uniffi.sync_ffi.FfiOpenUrl
import uniffi.sync_ffi.FfiPeerInfo
import uniffi.sync_ffi.FfiQuickActionItem
import uniffi.sync_ffi.FfiQuickActionRequest
import uniffi.sync_ffi.FfiQuickActionResult
import uniffi.sync_ffi.FfiReceivedFile
import uniffi.sync_ffi.FfiRemoteInputEvent
import uniffi.sync_ffi.FfiRemoteInputKind
import uniffi.sync_ffi.FfiTransferDirection
import uniffi.sync_ffi.FfiTransferProgress
import uniffi.sync_ffi.FfiTransferStatus
import uniffi.sync_ffi.SyncDaemon
import uniffi.sync_ffi.SyncEventCallback
import java.io.File
import java.io.FileInputStream
import java.net.URLConnection
import java.security.MessageDigest
import java.util.UUID

class SyncRepositoryImpl(
    private val context: Context,
    private val trustedPeerStore: TrustedPeerStore,
) : SyncRepository {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val json = Json { ignoreUnknownKeys = true }
    private val incomingStagingDir: File = File(context.cacheDir, "incoming").apply { mkdirs() }
    private val daemon = SyncDaemon.withStagingDir(incomingStagingDir.absolutePath)
    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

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

    private val _pcMediaState = MutableStateFlow<MediaPlaybackState?>(null)
    override val pcMediaState: StateFlow<MediaPlaybackState?> = _pcMediaState.asStateFlow()

    private val _incomingMediaControls = MutableSharedFlow<MediaControlCommand>(extraBufferCapacity = 32)
    override val incomingMediaControls: SharedFlow<MediaControlCommand> = _incomingMediaControls.asSharedFlow()

    private val _quickActions = MutableStateFlow<List<QuickActionItemModel>>(emptyList())
    override val quickActions: StateFlow<List<QuickActionItemModel>> = _quickActions.asStateFlow()

    private val _quickActionResults = MutableSharedFlow<QuickActionResultEvent>(extraBufferCapacity = 32)
    override val quickActionResults: SharedFlow<QuickActionResultEvent> = _quickActionResults.asSharedFlow()

    private val _autoPauseOnCallEnabled = MutableStateFlow(
        prefs.getBoolean(KEY_AUTO_PAUSE_ON_CALL, false),
    )
    override val autoPauseOnCallEnabled: StateFlow<Boolean> = _autoPauseOnCallEnabled.asStateFlow()

    private val _mirroringActive = MutableStateFlow(false)
    override val mirroringActive: StateFlow<Boolean> = _mirroringActive.asStateFlow()

    private val _incomingMirrorControls = MutableSharedFlow<MirrorControlCommand>(extraBufferCapacity = 32)
    override val incomingMirrorControls: SharedFlow<MirrorControlCommand> = _incomingMirrorControls.asSharedFlow()

    private val _incomingRemoteInputs = MutableSharedFlow<RemoteInputCommand>(extraBufferCapacity = 128)
    override val incomingRemoteInputs: SharedFlow<RemoteInputCommand> = _incomingRemoteInputs.asSharedFlow()

    private val _incomingFindMyPhone = MutableSharedFlow<FindMyPhoneEvent>(extraBufferCapacity = 8)
    override val incomingFindMyPhone: SharedFlow<FindMyPhoneEvent> = _incomingFindMyPhone.asSharedFlow()

    private val _localConnectionInfo = MutableStateFlow(
        LocalConnectionInfo(deviceId = localDeviceId, deviceName = localDeviceName),
    )
    override val localConnectionInfo: StateFlow<LocalConnectionInfo> = _localConnectionInfo.asStateFlow()

    private val _lastPairingPin = MutableStateFlow<String?>(null)
    override val lastPairingPin: StateFlow<String?> = _lastPairingPin.asStateFlow()

    private val _errors = MutableSharedFlow<String>(extraBufferCapacity = 32)
    override val errors: SharedFlow<String> = _errors.asSharedFlow()

    private val callback = object : SyncEventCallback {
        override fun onPeerConnected(peer: FfiPeerInfo) {
            // Pairing is complete: clear the one-time pairing PIN immediately.
            _lastPairingPin.value = null
            val preserved = trustedPeerStore.load()?.takeIf { it.deviceId == peer.deviceId }
            val device = PeerDevice(
                deviceId = peer.deviceId,
                deviceName = peer.deviceName,
                fingerprint = peer.fingerprint,
                connected = true,
                lanIp = preserved?.lanIp,
                port = preserved?.port,
            )
            trustedPeerStore.save(device)
            _trustedPeer.value = device
            _connectedPeer.value = device
        }

        override fun onNotification(peerId: String, notification: FfiNotification) {
            // Desktop-to-phone notification mirroring is optional.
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
            // Desktop battery/network status is not required on Android HUD.
        }

        override fun onFileReceived(peerId: String, file: FfiReceivedFile) {
            val staged = File(file.filePath)
            val savedResult = saveToDownloadsFromPath(file.fileName, staged)
            val existing = _transfers.value.firstOrNull { it.transferId == file.transferId }
            val totalBytes = if (file.totalSize > 0UL) file.totalSize.toLong() else existing?.totalBytes ?: 0L
            val record = FileTransferRecord(
                transferId = file.transferId,
                fileName = file.fileName,
                totalBytes = totalBytes,
                bytesTransferred = totalBytes,
                sha256 = file.sha256,
                direction = FileTransferRecord.Direction.RECEIVE,
                status = if (savedResult.isSuccess) FileTransferRecord.Status.COMPLETED else FileTransferRecord.Status.FAILED,
                savedLocation = savedResult.getOrNull(),
                errorMessage = savedResult.exceptionOrNull()?.message,
            )
            upsertTransfer(record)
        }

        override fun onTransferProgress(peerId: String, progress: FfiTransferProgress) {
            val existing = _transfers.value.firstOrNull { it.transferId == progress.transferId }
            val totalBytes = progress.totalSize.toLong().takeIf { it > 0L }
                ?: existing?.totalBytes
                ?: 0L
            val bytes = progress.bytesTransferred.toLong().coerceAtLeast(0L)
            val direction = when (progress.direction) {
                FfiTransferDirection.SEND -> FileTransferRecord.Direction.SEND
                FfiTransferDirection.RECEIVE -> FileTransferRecord.Direction.RECEIVE
            }
            val status = when (progress.status) {
                FfiTransferStatus.TRANSFERRING -> FileTransferRecord.Status.TRANSFERRING
                FfiTransferStatus.COMPLETED -> FileTransferRecord.Status.COMPLETED
                FfiTransferStatus.FAILED -> FileTransferRecord.Status.FAILED
            }
            val record = FileTransferRecord(
                transferId = progress.transferId,
                fileName = progress.fileName.ifBlank { existing?.fileName ?: progress.transferId },
                totalBytes = totalBytes,
                bytesTransferred = bytes,
                sha256 = progress.sha256.ifBlank { existing?.sha256 ?: "" },
                direction = direction,
                status = status,
                savedLocation = existing?.savedLocation,
                errorMessage = existing?.errorMessage,
            )
            upsertTransfer(record)
        }

        override fun onMediaState(peerId: String, state: FfiMediaState) {
            _pcMediaState.value = state.toDomain()
        }

        override fun onMediaControl(peerId: String, control: FfiMediaControl) {
            scope.launch {
                _incomingMediaControls.emit(control.toDomain())
            }
        }

        override fun onQuickActionList(peerId: String, actions: List<FfiQuickActionItem>) {
            _quickActions.value = actions.map {
                QuickActionItemModel(
                    actionId = it.actionId,
                    label = it.label,
                    icon = it.icon,
                    requiresConfirm = it.requiresConfirm,
                )
            }
        }

        override fun onQuickActionResult(peerId: String, result: FfiQuickActionResult) {
            scope.launch {
                _quickActionResults.emit(
                    QuickActionResultEvent(
                        requestId = result.requestId,
                        ok = result.ok,
                        message = result.message,
                    ),
                )
            }
        }

        override fun onMirrorControl(peerId: String, control: FfiMirrorControl) {
            scope.launch {
                _incomingMirrorControls.emit(control.toDomain())
            }
        }

        override fun onRemoteInput(peerId: String, event: FfiRemoteInputEvent) {
            scope.launch {
                _incomingRemoteInputs.emit(event.toDomain())
            }
        }

        override fun onAudioFrame(peerId: String, frame: uniffi.sync_ffi.FfiAudioFrame) {
            // Android is the audio sender during mirroring; no local playback hook is required.
        }

        override fun onOpenUrl(peerId: String, request: FfiOpenUrl) {
            // OpenUrl is phone-to-desktop; ignore inbound requests on Android.
        }

        override fun onFindMyPhone(peerId: String, request: FfiFindMyPhone) {
            FindMyPhoneRinger.setRinging(context, !request.stop)
            scope.launch {
                _incomingFindMyPhone.emit(
                    FindMyPhoneEvent(requestId = request.requestId, stop = request.stop),
                )
            }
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
            refreshLocalConnectionInfo()
        }
    }

    private fun refreshLocalConnectionInfo() {
        val address = runCatching { daemon.localAddr() }.getOrDefault("")
        val fingerprint = runCatching { daemon.localFingerprint() }.getOrDefault("")
        _localConnectionInfo.value = LocalConnectionInfo(
            deviceId = localDeviceId,
            deviceName = localDeviceName,
            localAddress = address,
            fingerprint = fingerprint,
            discoveryId = "_rustylink._udp.local",
        )
    }

    override suspend fun stopDaemon(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            daemon.stopDaemon()
            _daemonRunning.value = false
            _connectedPeer.value = null
            _pcMediaState.value = null
            _quickActions.value = emptyList()
            _mirroringActive.value = false
        }
    }

    override suspend fun pairWithQr(qrJson: String): Result<PeerDevice> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = json.decodeFromString(PairingQrPayload.serializer(), qrJson)
            if (!daemon.isRunning()) {
                daemon.startDaemon(localDeviceId, localDeviceName, "0.0.0.0:0", callback)
                _daemonRunning.value = true
                refreshLocalConnectionInfo()
            }
            _lastPairingPin.value = payload.oneTimePin
            val info = daemon.pairWithQr(qrJson)
            val peer = PeerDevice(
                deviceId = info.deviceId,
                deviceName = info.deviceName,
                fingerprint = info.fingerprint,
                connected = true,
                lanIp = payload.lanIp,
                port = payload.port,
            )
            trustedPeerStore.save(peer)
            _trustedPeer.value = peer
            _connectedPeer.value = peer
            _lastPairingPin.value = null
            peer
        }
    }

    override suspend fun disconnectPeer(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
            daemon.disconnectPeer(peerId)
            _connectedPeer.value = null
            _pcMediaState.value = null
            _quickActions.value = emptyList()
            _mirroringActive.value = false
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
                val source = FileUriReader.resolve(context, uri).getOrThrow()
                val transferId = "android-tx-${UUID.randomUUID()}"

                val pending = FileTransferRecord(
                    transferId = transferId,
                    fileName = source.fileName,
                    totalBytes = source.totalBytes,
                    bytesTransferred = 0L,
                    sha256 = "",
                    direction = FileTransferRecord.Direction.SEND,
                    status = FileTransferRecord.Status.TRANSFERRING,
                )
                upsertTransfer(pending)

                try {
                    val ack = runCatching {
                        val fd = source.detachedFd
                        if (fd != null) {
                            daemon.sendFileFromFd(
                                peerDeviceId = peerId,
                                transferId = transferId,
                                fd = fd,
                                fileName = source.fileName,
                                mimeType = source.mimeType,
                                totalBytes = source.totalBytes.toULong(),
                            )
                        } else {
                            val stagedPath = source.stagedPath
                                ?: error("Unable to read '${source.fileName}' from provider")
                            daemon.sendFileFromPath(
                                peerDeviceId = peerId,
                                transferId = transferId,
                                filePath = stagedPath,
                                fileName = source.fileName,
                                mimeType = source.mimeType,
                            )
                        }
                    }.getOrElse { err ->
                        val current = _transfers.value.firstOrNull { it.transferId == transferId } ?: pending
                        upsertTransfer(
                            current.copy(
                                status = FileTransferRecord.Status.FAILED,
                                errorMessage = err.message ?: "Transfer failed",
                            ),
                        )
                        throw err
                    }

                    val current = _transfers.value.firstOrNull { it.transferId == transferId } ?: pending
                    val completed = current.copy(
                        status = if (ack.accepted) FileTransferRecord.Status.COMPLETED else FileTransferRecord.Status.FAILED,
                        bytesTransferred = if (ack.accepted) source.totalBytes else current.bytesTransferred,
                        errorMessage = ack.errorMessage.takeIf { !ack.accepted && it.isNotBlank() },
                    )
                    upsertTransfer(completed)
                    completed
                } finally {
                    source.stagedPath?.let { runCatching { File(it).delete() } }
                }
            }
        }

    override suspend fun sendMediaState(state: MediaPlaybackState): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
                daemon.sendMediaState(peerId, state.toFfi())
            }
        }

    override suspend fun sendMediaControl(control: MediaControlCommand): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                daemon.sendMediaControl(peerId, control.toFfi())
            }
        }

    override suspend fun sendQuickAction(actionId: String, intValue: Int?): Result<String> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                val requestId = "qa-${UUID.randomUUID()}"
                daemon.sendQuickActionRequest(
                    peerId,
                    FfiQuickActionRequest(
                        requestId = requestId,
                        actionId = actionId,
                        intValue = intValue?.coerceAtLeast(0)?.toUInt(),
                    ),
                )
                requestId
            }
        }

    override suspend fun sendMirrorControl(control: MirrorControlCommand): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                daemon.sendMirrorControl(peerId, control.toFfi())
            }
        }

    override suspend fun startVideoStream(): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                daemon.startVideoStream(peerId)
                _mirroringActive.value = true
            }
        }

    override fun pushVideoFrame(
        flags: UByte,
        width: UShort,
        height: UShort,
        rotationDeg: UShort,
        ptsUs: ULong,
        payload: ByteArray,
    ): Result<Unit> = runCatching {
        val peerId = _connectedPeer.value?.deviceId
            ?: error("No desktop peer connected")
        daemon.pushVideoFrame(
            peerDeviceId = peerId,
            flags = flags,
            width = width,
            height = height,
            rotationDeg = rotationDeg,
            ptsUs = ptsUs,
            payload = payload,
        )
    }

    override suspend fun stopVideoStream(): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                _mirroringActive.value = false
                val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
                daemon.stopVideoStream(peerId)
            }
        }

    override suspend fun startAudioStream(): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                daemon.startAudioStream(peerId)
            }
        }

    override fun pushAudioFrame(ptsUs: ULong, payload: ByteArray): Result<Unit> = runCatching {
        val peerId = _connectedPeer.value?.deviceId
            ?: error("No desktop peer connected")
        daemon.pushAudioFrame(
            peerDeviceId = peerId,
            codec = FfiAudioCodec.PCM_I16_LE,
            channels = 2u,
            sampleRate = 48_000u,
            ptsUs = ptsUs,
            payload = payload,
        )
    }

    override suspend fun stopAudioStream(): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId ?: return@runCatching
                daemon.stopAudioStream(peerId)
            }
        }

    override suspend fun sendOpenUrl(url: String): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val peerId = _connectedPeer.value?.deviceId
                    ?: error("No desktop peer connected")
                daemon.sendOpenUrl(
                    peerDeviceId = peerId,
                    request = FfiOpenUrl(
                        requestId = "open-${UUID.randomUUID()}",
                        url = url,
                    ),
                )
            }
        }

    override fun setMirroringActive(active: Boolean) {
        _mirroringActive.value = active
    }

    override fun setAutoPauseOnCallEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_AUTO_PAUSE_ON_CALL, enabled).apply()
        _autoPauseOnCallEnabled.value = enabled
    }

    override fun forgetTrustedPeer() {
        trustedPeerStore.clear()
        _trustedPeer.value = null
    }

    private fun upsertTransfer(record: FileTransferRecord) {
        _transfers.update { list ->
            val idx = list.indexOfFirst { it.transferId == record.transferId }
            if (idx >= 0) {
                list.toMutableList().also { it[idx] = record }
            } else {
                listOf(record) + list
            }
        }
    }

    private fun saveToDownloadsFromPath(rawFileName: String, staged: File): Result<String> =
        runCatching {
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
                val buf = ByteArray(64 * 1024)
                resolver.openOutputStream(uri)?.use { out ->
                    FileInputStream(staged).use { input ->
                        while (true) {
                            val read = input.read(buf)
                            if (read <= 0) break
                            out.write(buf, 0, read)
                        }
                    }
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
        }.also {
            runCatching { staged.delete() }
        }

    private fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return digest.joinToString("") { "%02x".format(it) }
    }

    private fun FfiMediaState.toDomain(): MediaPlaybackState = MediaPlaybackState(
        sourceApp = sourceApp,
        title = title,
        artist = artist,
        album = album,
        positionMs = positionMs.toLong().coerceAtLeast(0L),
        durationMs = durationMs.toLong().coerceAtLeast(0L),
        isPlaying = isPlaying,
        artworkJpeg = artworkJpeg,
        appVolumes = appVolumes.map {
            AppVolumeInfo(
                appId = it.appId,
                displayName = it.displayName,
                volume0To100 = it.volume0To100.toInt().coerceIn(0, 100),
                muted = it.muted,
            )
        },
    )

    private fun MediaPlaybackState.toFfi(): FfiMediaState = FfiMediaState(
        sourceApp = sourceApp,
        title = title,
        artist = artist,
        album = album,
        positionMs = positionMs.coerceAtLeast(0L).toULong(),
        durationMs = durationMs.coerceAtLeast(0L).toULong(),
        isPlaying = isPlaying,
        artworkJpeg = artworkJpeg,
        appVolumes = appVolumes.map {
            FfiAppVolume(
                appId = it.appId,
                displayName = it.displayName,
                volume0To100 = it.volume0To100.coerceIn(0, 100).toUInt(),
                muted = it.muted,
            )
        },
    )

    private fun FfiMediaControl.toDomain(): MediaControlCommand = MediaControlCommand(
        action = when (action) {
            FfiMediaAction.UNSPECIFIED -> MediaActionType.UNSPECIFIED
            FfiMediaAction.PLAY -> MediaActionType.PLAY
            FfiMediaAction.PAUSE -> MediaActionType.PAUSE
            FfiMediaAction.TOGGLE -> MediaActionType.TOGGLE
            FfiMediaAction.NEXT -> MediaActionType.NEXT
            FfiMediaAction.PREVIOUS -> MediaActionType.PREVIOUS
            FfiMediaAction.SEEK -> MediaActionType.SEEK
            FfiMediaAction.SET_APP_VOLUME -> MediaActionType.SET_APP_VOLUME
            FfiMediaAction.AUTO_PAUSE_CALL -> MediaActionType.AUTO_PAUSE_CALL
            FfiMediaAction.AUTO_RESUME_CALL -> MediaActionType.AUTO_RESUME_CALL
        },
        seekMs = seekMs.toLong().coerceAtLeast(0L),
        appId = appId,
        volume0To100 = volume0To100.toInt().coerceIn(0, 100),
        muted = muted,
    )

    private fun MediaControlCommand.toFfi(): FfiMediaControl = FfiMediaControl(
        action = when (action) {
            MediaActionType.UNSPECIFIED -> FfiMediaAction.UNSPECIFIED
            MediaActionType.PLAY -> FfiMediaAction.PLAY
            MediaActionType.PAUSE -> FfiMediaAction.PAUSE
            MediaActionType.TOGGLE -> FfiMediaAction.TOGGLE
            MediaActionType.NEXT -> FfiMediaAction.NEXT
            MediaActionType.PREVIOUS -> FfiMediaAction.PREVIOUS
            MediaActionType.SEEK -> FfiMediaAction.SEEK
            MediaActionType.SET_APP_VOLUME -> FfiMediaAction.SET_APP_VOLUME
            MediaActionType.AUTO_PAUSE_CALL -> FfiMediaAction.AUTO_PAUSE_CALL
            MediaActionType.AUTO_RESUME_CALL -> FfiMediaAction.AUTO_RESUME_CALL
        },
        seekMs = seekMs.coerceAtLeast(0L).toULong(),
        appId = appId,
        volume0To100 = volume0To100.coerceIn(0, 100).toUInt(),
        muted = muted,
    )

    private fun FfiMirrorControl.toDomain(): MirrorControlCommand = MirrorControlCommand(
        action = when (action) {
            FfiMirrorAction.UNSPECIFIED -> MirrorActionType.UNSPECIFIED
            FfiMirrorAction.START_MIRROR -> MirrorActionType.START_MIRROR
            FfiMirrorAction.STOP_MIRROR -> MirrorActionType.STOP_MIRROR
            FfiMirrorAction.REQUEST_KEYFRAME -> MirrorActionType.REQUEST_KEYFRAME
        },
        maxWidth = maxWidth.toInt().coerceAtLeast(0),
        targetFps = targetFps.toInt().coerceAtLeast(0),
        bitrateBps = bitrateBps.toInt().coerceAtLeast(0),
        includeAudio = includeAudio,
    )

    private fun MirrorControlCommand.toFfi(): FfiMirrorControl = FfiMirrorControl(
        action = when (action) {
            MirrorActionType.UNSPECIFIED -> FfiMirrorAction.UNSPECIFIED
            MirrorActionType.START_MIRROR -> FfiMirrorAction.START_MIRROR
            MirrorActionType.STOP_MIRROR -> FfiMirrorAction.STOP_MIRROR
            MirrorActionType.REQUEST_KEYFRAME -> FfiMirrorAction.REQUEST_KEYFRAME
        },
        maxWidth = maxWidth.coerceAtLeast(0).toUInt(),
        targetFps = targetFps.coerceAtLeast(0).toUInt(),
        bitrateBps = bitrateBps.coerceAtLeast(0).toUInt(),
        includeAudio = includeAudio,
    )

    private fun FfiRemoteInputEvent.toDomain(): RemoteInputCommand = RemoteInputCommand(
        kind = when (kind) {
            FfiRemoteInputKind.UNSPECIFIED -> RemoteInputType.UNSPECIFIED
            FfiRemoteInputKind.TOUCH_DOWN -> RemoteInputType.TOUCH_DOWN
            FfiRemoteInputKind.TOUCH_MOVE -> RemoteInputType.TOUCH_MOVE
            FfiRemoteInputKind.TOUCH_UP -> RemoteInputType.TOUCH_UP
            FfiRemoteInputKind.SCROLL -> RemoteInputType.SCROLL
            FfiRemoteInputKind.KEY_BACK -> RemoteInputType.KEY_BACK
            FfiRemoteInputKind.KEY_HOME -> RemoteInputType.KEY_HOME
            FfiRemoteInputKind.KEY_RECENTS -> RemoteInputType.KEY_RECENTS
            FfiRemoteInputKind.TEXT_COMMIT -> RemoteInputType.TEXT_COMMIT
        },
        x = x,
        y = y,
        scrollDy = scrollDy,
        pointerId = pointerId,
        text = text,
    )

    private companion object {
        const val PREFS_NAME = "rustylink_prefs"
        const val KEY_AUTO_PAUSE_ON_CALL = "auto_pause_on_call"
    }
}
