package dev.rustylink.android.service

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.os.Build
import androidx.core.app.NotificationCompat
import dev.rustylink.android.MainActivity

/**
 * Alarm-volume ringer for desktop-initiated Find My Phone requests.
 *
 * Uses the single-argument `MediaPlayer.setAudioAttributes` API and falls back
 * from the alarm sound to the ringtone sound when a device lacks an alarm URI.
 */
object FindMyPhoneRinger {
    private const val CHANNEL_ID = "rustylink_find_phone"
    private const val NOTIFICATION_ID = 44332

    private var mediaPlayer: MediaPlayer? = null
    private var ringing = false

    @Synchronized
    fun setRinging(context: Context, shouldRing: Boolean) {
        if (shouldRing) startLocked(context.applicationContext) else stopLocked(context.applicationContext)
    }

    @Synchronized
    fun stop(context: Context) {
        stopLocked(context.applicationContext)
    }

    private fun startLocked(context: Context) {
        if (ringing && mediaPlayer != null) return

        val attrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_ALARM)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()

        val player = createPlayer(context, attrs, RingtoneManager.TYPE_ALARM)
            ?: createPlayer(context, attrs, RingtoneManager.TYPE_RINGTONE)
            ?: return

        mediaPlayer = player
        ringing = true
        runCatching { player.start() }
        ensureChannel(context)
        runCatching {
            val nm = context.getSystemService(NotificationManager::class.java) ?: return@runCatching
            nm.notify(NOTIFICATION_ID, buildNotification(context))
        }
    }

    private fun createPlayer(
        context: Context,
        attrs: AudioAttributes,
        ringtoneType: Int,
    ): MediaPlayer? {
        val uri = runCatching { RingtoneManager.getDefaultUri(ringtoneType) }.getOrNull() ?: return null
        val player = MediaPlayer()
        return try {
            player.setAudioAttributes(attrs)
            player.isLooping = true
            player.setDataSource(context, uri)
            player.prepare()
            player
        } catch (_: Throwable) {
            runCatching { player.release() }
            null
        }
    }

    private fun stopLocked(context: Context) {
        ringing = false
        runCatching { mediaPlayer?.stop() }
        runCatching { mediaPlayer?.release() }
        mediaPlayer = null
        runCatching {
            val nm = context.getSystemService(NotificationManager::class.java)
            nm?.cancel(NOTIFICATION_ID)
        }
    }

    private fun ensureChannel(context: Context) {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "RustyLink Find My Phone",
            NotificationManager.IMPORTANCE_HIGH,
        ).apply {
            description = "Alarm-volume ringer when your paired desktop locates this phone."
            setShowBadge(false)
        }
        nm.createNotificationChannel(channel)
    }

    private fun buildNotification(context: Context): android.app.Notification {
        val openPending = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val stopPending = PendingIntent.getBroadcast(
            context,
            1,
            Intent(context, FindMyPhoneStopReceiver::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_notify_error)
            .setContentTitle("Find My Phone")
            .setContentText("Your phone is ringing from your paired desktop")
            .setContentIntent(openPending)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setCategory(NotificationCompat.CATEGORY_ALARM)
            .addAction(0, "Stop Ringing", stopPending)
            .build()
    }
}

/** Non-exported receiver backing the notification's Stop Ringing action. */
class FindMyPhoneStopReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        FindMyPhoneRinger.stop(context.applicationContext)
    }
}
