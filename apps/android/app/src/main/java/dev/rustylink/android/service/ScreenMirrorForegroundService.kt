package dev.rustylink.android.service

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.DisplayMetrics
import android.view.Surface
import android.view.WindowManager
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import dev.rustylink.android.domain.SyncRepository
import dev.rustylink.android.MainActivity
import dev.rustylink.android.RustyLinkApp
import dev.rustylink.android.domain.MirrorActionType
import dev.rustylink.android.domain.MirrorControlCommand
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.roundToInt

/**
 * Dedicated `mediaProjection` ForegroundService that captures the device screen
 * via [VirtualDisplay], encodes hardware H.264 Annex-B frames with [MediaCodec],
 * and streams them over the active `0x03` QUIC video stream.
 */
class ScreenMirrorForegroundService : Service() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val mainHandler = Handler(Looper.getMainLooper())
    private val stopping = AtomicBoolean(false)

    private var mediaProjection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var mediaCodec: MediaCodec? = null
    private var inputSurface: Surface? = null
    private var drainJob: Job? = null
    private var audioJob: Job? = null
    private var controlJob: Job? = null
    private var peerWatchJob: Job? = null
    private var audioRecord: AudioRecord? = null

    private var streamWidth: Int = 1280
    private var streamHeight: Int = 720

    private val projectionCallback = object : MediaProjection.Callback() {
        override fun onStop() {
            stopMirroring(notifyPeer = true)
        }
    }

    override fun onCreate() {
        super.onCreate()
        ensureChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopMirroring(notifyPeer = true)
            return START_NOT_STICKY
        }

        val includeAudioRequested = intent?.getBooleanExtra(EXTRA_INCLUDE_AUDIO, false) ?: false
        val includeAudio = includeAudioRequested && hasRecordAudioPermission()

        // Must enter foreground with the requested types before getMediaProjection().
        startForegroundCompat(includeAudio)

        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, Activity.RESULT_CANCELED)
            ?: Activity.RESULT_CANCELED
        val resultData = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent?.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_RESULT_DATA)
        }

        if (resultCode != Activity.RESULT_OK || resultData == null) {
            stopMirroring(notifyPeer = false)
            return START_NOT_STICKY
        }

        val maxWidth = intent?.getIntExtra(EXTRA_MAX_WIDTH, DEFAULT_MAX_WIDTH) ?: DEFAULT_MAX_WIDTH
        val targetFps = intent?.getIntExtra(EXTRA_TARGET_FPS, DEFAULT_TARGET_FPS) ?: DEFAULT_TARGET_FPS
        val bitrateBps = intent?.getIntExtra(EXTRA_BITRATE_BPS, DEFAULT_BITRATE_BPS) ?: DEFAULT_BITRATE_BPS

        startMirroring(resultCode, resultData, maxWidth, targetFps, bitrateBps, includeAudio)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        stopMirroring(notifyPeer = false)
        scope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun startMirroring(
        resultCode: Int,
        resultData: Intent,
        maxWidth: Int,
        targetFps: Int,
        bitrateBps: Int,
        includeAudio: Boolean,
    ) {
        stopping.set(false)
        val repo = (application as RustyLinkApp).syncRepository
        if (repo.connectedPeer.value == null) {
            stopMirroring(notifyPeer = false)
            return
        }

        val mpm = getSystemService(MediaProjectionManager::class.java)
        if (mpm == null) {
            stopMirroring(notifyPeer = false)
            return
        }

        val projection = runCatching { mpm.getMediaProjection(resultCode, resultData) }.getOrNull()
        if (projection == null) {
            stopMirroring(notifyPeer = false)
            return
        }
        mediaProjection = projection
        projection.registerCallback(projectionCallback, mainHandler)

        val (rawW, rawH, densityDpi) = readDisplayMetrics()
        val (encW, encH) = computeScaledEvenSize(rawW, rawH, maxWidth)
        streamWidth = encW
        streamHeight = encH

        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, encW, encH).apply {
            setInteger(
                MediaFormat.KEY_COLOR_FORMAT,
                MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
            )
            setInteger(MediaFormat.KEY_BIT_RATE, bitrateBps.coerceIn(500_000, 20_000_000))
            setInteger(MediaFormat.KEY_FRAME_RATE, targetFps.coerceIn(15, 60))
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
            setInteger(
                MediaFormat.KEY_BITRATE_MODE,
                MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR,
            )
        }

        val codec = runCatching {
            MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC).apply {
                configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            }
        }.getOrElse {
            stopMirroring(notifyPeer = true)
            return
        }

        val surface = codec.createInputSurface()
        codec.start()

        mediaCodec = codec
        inputSurface = surface

        virtualDisplay = projection.createVirtualDisplay(
            "RustyLinkMirror",
            encW,
            encH,
            densityDpi,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            surface,
            null,
            mainHandler,
        )

        drainJob?.cancel()
        drainJob = scope.launch {
            repo.startVideoStream().onFailure {
                stopMirroring(notifyPeer = false)
                return@launch
            }
            observeMirrorControls()
            observePeerConnection()
            if (includeAudio) {
                audioJob?.cancel()
                audioJob = launch { captureAudio(repo) }
            }
            drainEncoder(codec)
        }
    }

    private fun hasRecordAudioPermission(): Boolean =
        ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED

    /**
     * Captures internal playback as fixed 20 ms stereo PCM frames (960 frames at
     * 48 kHz = 3,840 bytes) and queues them on stream `0x04`.
     *
     * PCM is emitted directly for reliable Realme/Android and WebView2 playback;
     * the core/FFI still supports Opus frames for future MediaCodec negotiation.
     */
    private suspend fun captureAudio(repo: SyncRepository) {
        val projection = mediaProjection ?: return
        val minBuffer = AudioRecord.getMinBufferSize(
            AUDIO_SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_STEREO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuffer <= 0) return

        val captureConfig = AudioPlaybackCaptureConfiguration.Builder(projection)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .build()
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(AUDIO_SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()

        val record = runCatching {
            AudioRecord.Builder()
                .setAudioFormat(format)
                .setBufferSizeInBytes(maxOf(minBuffer, AUDIO_FRAME_BYTES * 4))
                .setAudioPlaybackCaptureConfig(captureConfig)
                .build()
        }.getOrNull() ?: return

        if (record.state != AudioRecord.STATE_INITIALIZED) {
            runCatching { record.release() }
            return
        }

        audioRecord = record
        try {
            repo.startAudioStream().onFailure { return }
            record.startRecording()
            if (record.recordingState != AudioRecord.RECORDSTATE_RECORDING) return

            val frame = ByteArray(AUDIO_FRAME_BYTES)
            var filled = 0
            var ptsUs = 0uL
            while (scope.isActive && !stopping.get()) {
                val read = record.read(
                    frame,
                    filled,
                    AUDIO_FRAME_BYTES - filled,
                    AudioRecord.READ_BLOCKING,
                )
                if (read < 0) break
                if (read == 0) continue
                filled += read
                if (filled == AUDIO_FRAME_BYTES) {
                    repo.pushAudioFrame(ptsUs, frame.copyOf())
                    ptsUs += AUDIO_FRAME_INTERVAL_US
                    filled = 0
                }
            }
        } finally {
            if (audioRecord === record) {
                audioRecord = null
            }
            runCatching { record.stop() }
            runCatching { record.release() }
            repo.stopAudioStream()
        }
    }

    private fun observeMirrorControls() {
        val repo = (application as RustyLinkApp).syncRepository
        controlJob?.cancel()
        controlJob = scope.launch {
            repo.incomingMirrorControls.collect { control ->
                when (control.action) {
                    MirrorActionType.REQUEST_KEYFRAME -> {
                        val params = Bundle().apply {
                            putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0)
                        }
                        runCatching { mediaCodec?.setParameters(params) }
                    }

                    MirrorActionType.STOP_MIRROR -> {
                        stopMirroring(notifyPeer = false)
                    }

                    MirrorActionType.START_MIRROR,
                    MirrorActionType.UNSPECIFIED,
                    -> Unit
                }
            }
        }
    }

    private fun observePeerConnection() {
        val repo = (application as RustyLinkApp).syncRepository
        peerWatchJob?.cancel()
        peerWatchJob = scope.launch {
            repo.connectedPeer.collectLatest { peer ->
                if (peer == null) {
                    stopMirroring(notifyPeer = false)
                }
            }
        }
    }

    private suspend fun drainEncoder(codec: MediaCodec) {
        val repo = (application as RustyLinkApp).syncRepository
        val bufferInfo = MediaCodec.BufferInfo()
        val widthUShort = streamWidth.coerceIn(2, 65535).toUShort()
        val heightUShort = streamHeight.coerceIn(2, 65535).toUShort()

        while (scope.isActive && !stopping.get()) {
            val idx = try {
                codec.dequeueOutputBuffer(bufferInfo, 10_000L)
            } catch (_: IllegalStateException) {
                break
            }

            if (idx >= 0) {
                try {
                    val outBuf = codec.getOutputBuffer(idx)
                    if (outBuf != null && bufferInfo.size > 0) {
                        outBuf.position(bufferInfo.offset)
                        outBuf.limit(bufferInfo.offset + bufferInfo.size)
                        val payload = ByteArray(bufferInfo.size)
                        outBuf.get(payload)

                        var flags = 0
                        if ((bufferInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) {
                            flags = flags or FLAG_CODEC_CONFIG
                        }
                        if ((bufferInfo.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0) {
                            flags = flags or FLAG_KEY_FRAME
                        }

                        repo.pushVideoFrame(
                            flags = flags.toUByte(),
                            width = widthUShort,
                            height = heightUShort,
                            rotationDeg = 0u,
                            ptsUs = bufferInfo.presentationTimeUs.coerceAtLeast(0L).toULong(),
                            payload = payload,
                        )
                    }
                } finally {
                    runCatching { codec.releaseOutputBuffer(idx, false) }
                }

                if ((bufferInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) {
                    break
                }
            }
        }
    }

    private fun stopMirroring(notifyPeer: Boolean) {
        if (!stopping.compareAndSet(false, true)) return

        drainJob?.cancel()
        audioJob?.cancel()
        controlJob?.cancel()
        peerWatchJob?.cancel()
        runCatching { audioRecord?.stop() }

        runCatching { virtualDisplay?.release() }
        virtualDisplay = null

        runCatching { mediaCodec?.stop() }
        runCatching { mediaCodec?.release() }
        mediaCodec = null

        runCatching { inputSurface?.release() }
        inputSurface = null

        runCatching { mediaProjection?.unregisterCallback(projectionCallback) }
        runCatching { mediaProjection?.stop() }
        mediaProjection = null

        val repo = (application as RustyLinkApp).syncRepository
        scope.launch {
            repo.stopVideoStream()
            repo.stopAudioStream()
            if (notifyPeer && repo.connectedPeer.value != null) {
                repo.sendMirrorControl(MirrorControlCommand(action = MirrorActionType.STOP_MIRROR))
            }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        } else {
            @Suppress("DEPRECATION")
            runCatching { stopForeground(true) }
        }
        stopSelf()
    }

    private fun readDisplayMetrics(): Triple<Int, Int, Int> {
        val densityDpi = resources.displayMetrics.densityDpi.coerceAtLeast(160)
        val wm = getSystemService(WindowManager::class.java)
        if (wm != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds = wm.currentWindowMetrics.bounds
            return Triple(bounds.width().coerceAtLeast(2), bounds.height().coerceAtLeast(2), densityDpi)
        }
        val dm = DisplayMetrics()
        @Suppress("DEPRECATION")
        wm?.defaultDisplay?.getRealMetrics(dm)
        val w = dm.widthPixels.takeIf { it > 0 } ?: resources.displayMetrics.widthPixels
        val h = dm.heightPixels.takeIf { it > 0 } ?: resources.displayMetrics.heightPixels
        return Triple(w.coerceAtLeast(2), h.coerceAtLeast(2), densityDpi)
    }

    private fun computeScaledEvenSize(srcW: Int, srcH: Int, maxWidth: Int): Pair<Int, Int> {
        val targetMaxW = maxWidth.takeIf { it > 0 } ?: DEFAULT_MAX_WIDTH
        val scale = if (srcW > targetMaxW) targetMaxW.toFloat() / srcW.toFloat() else 1f
        val scaledW = ((srcW * scale).roundToInt() and 1.inv()).coerceAtLeast(2)
        val scaledH = ((srcH * scale).roundToInt() and 1.inv()).coerceAtLeast(2)
        return scaledW to scaledH
    }

    private fun startForegroundCompat(includeAudio: Boolean) {
        val notification = buildNotification(includeAudio)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            var types = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            if (
                includeAudio &&
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
                hasRecordAudioPermission()
            ) {
                types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            }
            startForeground(NOTIFICATION_ID, notification, types)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun ensureChannel() {
        val nm = getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "RustyLink Screen Mirroring",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Active while mirroring your screen to a paired PC."
            setShowBadge(false)
        }
        nm.createNotificationChannel(channel)
    }

    private fun buildNotification(includeAudio: Boolean): Notification {
        val openPending = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val stopPending = PendingIntent.getService(
            this,
            1,
            Intent(this, ScreenMirrorForegroundService::class.java).apply { action = ACTION_STOP },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.presence_video_online)
            .setContentTitle("Screen Mirroring Active")
            .setContentText(
                if (includeAudio) "Streaming screen + audio to paired PC over QUIC"
                else "Streaming screen to paired PC over QUIC",
            )
            .setContentIntent(openPending)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .addAction(0, "Stop Mirror", stopPending)
            .build()
    }

    companion object {
        private const val CHANNEL_ID = "rustylink_screen_mirror"
        private const val NOTIFICATION_ID = 44331
        private const val ACTION_STOP = "dev.rustylink.android.ACTION_STOP_SCREEN_MIRROR"

        private const val EXTRA_RESULT_CODE = "extra_result_code"
        private const val EXTRA_RESULT_DATA = "extra_result_data"
        private const val EXTRA_MAX_WIDTH = "extra_max_width"
        private const val EXTRA_TARGET_FPS = "extra_target_fps"
        private const val EXTRA_BITRATE_BPS = "extra_bitrate_bps"
        private const val EXTRA_INCLUDE_AUDIO = "extra_include_audio"

        private const val AUDIO_SAMPLE_RATE = 48_000
        private const val AUDIO_FRAME_BYTES = 3_840
        private const val AUDIO_FRAME_INTERVAL_US = 20_000uL

        private const val DEFAULT_MAX_WIDTH = 1280
        private const val DEFAULT_TARGET_FPS = 60
        private const val DEFAULT_BITRATE_BPS = 4_000_000

        private const val FLAG_CODEC_CONFIG = 0x01
        private const val FLAG_KEY_FRAME = 0x02

        fun start(
            context: Context,
            resultCode: Int,
            resultData: Intent,
            maxWidth: Int = DEFAULT_MAX_WIDTH,
            targetFps: Int = DEFAULT_TARGET_FPS,
            bitrateBps: Int = DEFAULT_BITRATE_BPS,
            includeAudio: Boolean = true,
        ) {
            val intent = Intent(context, ScreenMirrorForegroundService::class.java).apply {
                putExtra(EXTRA_RESULT_CODE, resultCode)
                putExtra(EXTRA_RESULT_DATA, resultData)
                putExtra(EXTRA_MAX_WIDTH, maxWidth)
                putExtra(EXTRA_TARGET_FPS, targetFps)
                putExtra(EXTRA_BITRATE_BPS, bitrateBps)
                putExtra(EXTRA_INCLUDE_AUDIO, includeAudio)
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, ScreenMirrorForegroundService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }
}
