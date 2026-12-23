package dev.rustylink.android.service

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import android.telephony.PhoneStateListener
import android.telephony.TelephonyCallback
import android.telephony.TelephonyManager
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import dev.rustylink.android.MainActivity
import dev.rustylink.android.RustyLinkApp
import dev.rustylink.android.domain.DeviceTelemetry
import dev.rustylink.android.domain.MediaActionType
import dev.rustylink.android.domain.MediaControlCommand
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/**
 * Persistent `connectedDevice` ForegroundService keeping the Rust `SyncDaemon`
 * alive across Doze mode and screen-off states, and optionally monitoring call
 * state for Auto-Pause on Call.
 */
class RustyLinkForegroundService : Service() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private var telephonyCallback: Any? = null
    @Suppress("DEPRECATION")
    private var legacyPhoneStateListener: PhoneStateListener? = null
    private var isCallActive = false

    private val batteryReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            pushTelemetry()
        }
    }

    override fun onCreate() {
        super.onCreate()
        ensureChannel()
        startForegroundCompat()

        val repo = (application as RustyLinkApp).syncRepository
        scope.launch {
            repo.startDaemon()
        }
        scope.launch {
            repo.connectedPeer.collectLatest { peer ->
                updateNotification(
                    if (peer != null) "Connected to ${peer.deviceName}"
                    else "QUIC daemon listening · Ready to pair",
                )
                if (peer != null) {
                    pushTelemetry()
                }
            }
        }
        scope.launch {
            repo.autoPauseOnCallEnabled.collectLatest { enabled ->
                updateCallStateListener(enabled)
            }
        }
        scope.launch {
            while (true) {
                delay(30_000L)
                pushTelemetry()
            }
        }

        val filter = IntentFilter(Intent.ACTION_BATTERY_CHANGED)
        ContextCompat.registerReceiver(
            this,
            batteryReceiver,
            filter,
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                val repo = (application as RustyLinkApp).syncRepository
                scope.launch {
                    repo.stopDaemon()
                    stopForeground(STOP_FOREGROUND_REMOVE)
                    stopSelf()
                }
                return START_NOT_STICKY
            }

            ACTION_REFRESH_CALL_LISTENER -> {
                val repo = (application as RustyLinkApp).syncRepository
                updateCallStateListener(repo.autoPauseOnCallEnabled.value)
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        unregisterCallStateListener()
        runCatching { unregisterReceiver(batteryReceiver) }
        val repo = (application as RustyLinkApp).syncRepository
        scope.launch { repo.stopDaemon() }
        scope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun updateCallStateListener(enabled: Boolean) {
        unregisterCallStateListener()
        if (!enabled) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.READ_PHONE_STATE) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }

        val tm = getSystemService(TelephonyManager::class.java) ?: return
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val cb = CallStateCallbackImpl { state -> handleCallStateChanged(state) }
                tm.registerTelephonyCallback(mainExecutor, cb)
                telephonyCallback = cb
            } else {
                @Suppress("DEPRECATION")
                val listener = object : PhoneStateListener() {
                    @Deprecated("Deprecated in Java")
                    override fun onCallStateChanged(state: Int, phoneNumber: String?) {
                        handleCallStateChanged(state)
                    }
                }
                @Suppress("DEPRECATION")
                tm.listen(listener, PhoneStateListener.LISTEN_CALL_STATE)
                legacyPhoneStateListener = listener
            }
        }
    }

    private fun unregisterCallStateListener() {
        val tm = getSystemService(TelephonyManager::class.java) ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val cb = telephonyCallback as? TelephonyCallback
            if (cb != null) {
                runCatching { tm.unregisterTelephonyCallback(cb) }
                telephonyCallback = null
            }
        }
        @Suppress("DEPRECATION")
        val legacy = legacyPhoneStateListener
        if (legacy != null) {
            @Suppress("DEPRECATION")
            runCatching { tm.listen(legacy, PhoneStateListener.LISTEN_NONE) }
            legacyPhoneStateListener = null
        }
        isCallActive = false
    }

    private fun handleCallStateChanged(state: Int) {
        val repo = (application as RustyLinkApp).syncRepository
        if (!repo.autoPauseOnCallEnabled.value) return
        if (repo.connectedPeer.value == null) return

        when (state) {
            TelephonyManager.CALL_STATE_RINGING,
            TelephonyManager.CALL_STATE_OFFHOOK,
            -> {
                if (!isCallActive) {
                    isCallActive = true
                    scope.launch {
                        repo.sendMediaControl(
                            MediaControlCommand(action = MediaActionType.AUTO_PAUSE_CALL),
                        )
                    }
                }
            }

            TelephonyManager.CALL_STATE_IDLE -> {
                if (isCallActive) {
                    isCallActive = false
                    scope.launch {
                        repo.sendMediaControl(
                            MediaControlCommand(action = MediaActionType.AUTO_RESUME_CALL),
                        )
                    }
                }
            }
        }
    }

    @RequiresApi(Build.VERSION_CODES.S)
    private class CallStateCallbackImpl(
        private val onState: (Int) -> Unit,
    ) : TelephonyCallback(), TelephonyCallback.CallStateListener {
        override fun onCallStateChanged(state: Int) {
            onState(state)
        }
    }

    private fun startForegroundCompat() {
        val notification = buildNotification("Starting QUIC sync daemon...")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun pushTelemetry() {
        val repo = (application as RustyLinkApp).syncRepository
        if (repo.connectedPeer.value == null) return

        val bm = getSystemService(BatteryManager::class.java)
        val batteryPct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)?.coerceIn(0, 100) ?: 0
        val isCharging = bm?.isCharging ?: false
        val network = readNetworkType()

        scope.launch {
            repo.sendDeviceStatus(
                DeviceTelemetry(
                    batteryPercent = batteryPct,
                    isCharging = isCharging,
                    networkType = network,
                ),
            )
        }
    }

    private fun readNetworkType(): String {
        val cm = getSystemService(ConnectivityManager::class.java) ?: return "Offline"
        val active = cm.activeNetwork ?: return "Offline"
        val caps = cm.getNetworkCapabilities(active) ?: return "Offline"
        return when {
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "Wi-Fi"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "Cellular"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "Ethernet"
            else -> "Connected"
        }
    }

    private fun ensureChannel() {
        val nm = getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "RustyLink Background Sync",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Keeps the encrypted QUIC link active in the background."
            setShowBadge(false)
        }
        nm.createNotificationChannel(channel)
    }

    private fun updateNotification(text: String) {
        val nm = getSystemService(NotificationManager::class.java) ?: return
        nm.notify(NOTIFICATION_ID, buildNotification(text))
    }

    private fun buildNotification(contentText: String): Notification {
        val openIntent = Intent(this, MainActivity::class.java)
        val openPending = PendingIntent.getActivity(
            this,
            0,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        val stopIntent = Intent(this, RustyLinkForegroundService::class.java).apply {
            action = ACTION_STOP
        }
        val stopPending = PendingIntent.getService(
            this,
            1,
            stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .setContentTitle("RustyLink Sync Active")
            .setContentText(contentText)
            .setContentIntent(openPending)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .addAction(0, "Stop Sync", stopPending)
            .build()
    }

    companion object {
        const val CHANNEL_ID = "rustylink_sync_daemon"
        const val NOTIFICATION_ID = 44330
        const val ACTION_STOP = "dev.rustylink.android.ACTION_STOP_SERVICE"
        const val ACTION_REFRESH_CALL_LISTENER = "dev.rustylink.android.ACTION_REFRESH_CALL_LISTENER"

        fun start(context: Context) {
            val intent = Intent(context, RustyLinkForegroundService::class.java)
            ContextCompat.startForegroundService(context, intent)
        }

        fun refreshCallListener(context: Context) {
            val intent = Intent(context, RustyLinkForegroundService::class.java).apply {
                action = ACTION_REFRESH_CALL_LISTENER
            }
            runCatching { ContextCompat.startForegroundService(context, intent) }
        }

        fun stop(context: Context) {
            val intent = Intent(context, RustyLinkForegroundService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }
}
