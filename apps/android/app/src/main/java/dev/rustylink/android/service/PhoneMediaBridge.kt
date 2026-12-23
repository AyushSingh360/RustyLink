package dev.rustylink.android.service

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper
import dev.rustylink.android.domain.MediaActionType
import dev.rustylink.android.domain.MediaControlCommand
import dev.rustylink.android.domain.MediaPlaybackState
import dev.rustylink.android.domain.SyncRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import java.io.ByteArrayOutputStream

/**
 * Bridges Android's `MediaSessionManager` (via `RustyLinkNotificationListener`) with
 * `SyncRepository` for two-way media state publishing and remote transport control.
 */
class PhoneMediaBridge(
    private val context: Context,
    private val componentName: ComponentName,
    private val repo: SyncRepository,
    private val scope: CoroutineScope,
) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val sessionManager = context.getSystemService(MediaSessionManager::class.java)

    private var activeController: MediaController? = null
    private var pausedByRemoteCall = false

    private val controllerCallback = object : MediaController.Callback() {
        override fun onMetadataChanged(metadata: MediaMetadata?) {
            publishCurrentState()
        }

        override fun onPlaybackStateChanged(state: PlaybackState?) {
            publishCurrentState()
        }

        override fun onSessionDestroyed() {
            detachController()
        }
    }

    private val sessionsListener = MediaSessionManager.OnActiveSessionsChangedListener { controllers ->
        bindPrimaryController(controllers.orEmpty())
    }

    fun start() {
        val manager = sessionManager ?: return
        runCatching {
            manager.addOnActiveSessionsChangedListener(sessionsListener, componentName, mainHandler)
            bindPrimaryController(manager.getActiveSessions(componentName))
        }
    }

    fun stop() {
        runCatching {
            sessionManager?.removeOnActiveSessionsChangedListener(sessionsListener)
        }
        detachController()
    }

    fun handleIncomingControl(command: MediaControlCommand) {
        val controller = activeController ?: run {
            val sessions = runCatching { sessionManager?.getActiveSessions(componentName) }.getOrNull().orEmpty()
            bindPrimaryController(sessions)
            activeController
        } ?: return

        val controls = controller.transportControls
        val isPlaying = controller.playbackState?.state == PlaybackState.STATE_PLAYING

        when (command.action) {
            MediaActionType.PLAY -> controls.play()
            MediaActionType.PAUSE -> controls.pause()
            MediaActionType.TOGGLE -> if (isPlaying) controls.pause() else controls.play()
            MediaActionType.NEXT -> controls.skipToNext()
            MediaActionType.PREVIOUS -> controls.skipToPrevious()
            MediaActionType.SEEK -> controls.seekTo(command.seekMs)
            MediaActionType.AUTO_PAUSE_CALL -> {
                if (isPlaying) {
                    pausedByRemoteCall = true
                    controls.pause()
                }
            }
            MediaActionType.AUTO_RESUME_CALL -> {
                if (pausedByRemoteCall) {
                    pausedByRemoteCall = false
                    controls.play()
                }
            }
            MediaActionType.SET_APP_VOLUME,
            MediaActionType.UNSPECIFIED,
            -> Unit
        }
    }

    private fun bindPrimaryController(controllers: List<MediaController>) {
        val primary = controllers.firstOrNull { it.packageName != context.packageName }
        if (primary?.sessionToken == activeController?.sessionToken) {
            publishCurrentState()
            return
        }

        detachController()
        activeController = primary
        primary?.registerCallback(controllerCallback, mainHandler)
        publishCurrentState()
    }

    private fun detachController() {
        activeController?.let { controller ->
            runCatching { controller.unregisterCallback(controllerCallback) }
        }
        activeController = null
    }

    private fun publishCurrentState() {
        val controller = activeController ?: return
        val metadata = controller.metadata
        val playbackState = controller.playbackState

        val title = metadata?.getString(MediaMetadata.METADATA_KEY_TITLE)
            ?: metadata?.getString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE)
            ?: ""
        val artist = metadata?.getString(MediaMetadata.METADATA_KEY_ARTIST)
            ?: metadata?.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST)
            ?: ""
        val album = metadata?.getString(MediaMetadata.METADATA_KEY_ALBUM) ?: ""
        val durationMs = (metadata?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0L).coerceAtLeast(0L)
        val positionMs = (playbackState?.position ?: 0L).coerceAtLeast(0L)
        val isPlaying = playbackState?.state == PlaybackState.STATE_PLAYING

        val sourceApp = runCatching {
            val info = context.packageManager.getApplicationInfo(controller.packageName, 0)
            context.packageManager.getApplicationLabel(info).toString()
        }.getOrElse { controller.packageName }

        val artwork = metadata?.let { extractCappedJpeg(it) } ?: ByteArray(0)

        val state = MediaPlaybackState(
            sourceApp = sourceApp,
            title = title,
            artist = artist,
            album = album,
            positionMs = positionMs,
            durationMs = durationMs,
            isPlaying = isPlaying,
            artworkJpeg = artwork,
        )

        scope.launch {
            repo.sendMediaState(state)
        }
    }

    private fun extractCappedJpeg(metadata: MediaMetadata): ByteArray {
        val bitmap = metadata.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART)
            ?: metadata.getBitmap(MediaMetadata.METADATA_KEY_ART)
            ?: return ByteArray(0)

        val maxDim = 320
        val scaled = if (bitmap.width > maxDim || bitmap.height > maxDim) {
            val ratio = minOf(maxDim.toFloat() / bitmap.width, maxDim.toFloat() / bitmap.height)
            Bitmap.createScaledBitmap(
                bitmap,
                (bitmap.width * ratio).toInt().coerceAtLeast(1),
                (bitmap.height * ratio).toInt().coerceAtLeast(1),
                true,
            )
        } else {
            bitmap
        }

        val out = ByteArrayOutputStream()
        for (quality in listOf(80, 60, 40)) {
            out.reset()
            scaled.compress(Bitmap.CompressFormat.JPEG, quality, out)
            if (out.size() <= MAX_ARTWORK_BYTES) {
                return out.toByteArray()
            }
        }
        return ByteArray(0)
    }

    private companion object {
        const val MAX_ARTWORK_BYTES = 128 * 1024
    }
}
