package dev.rustylink.android.ui

import android.app.Application
import android.content.ComponentName
import android.net.Uri
import android.os.BatteryManager
import android.os.PowerManager
import android.provider.Settings
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.rustylink.android.RustyLinkApp
import dev.rustylink.android.domain.ClipboardEntry
import dev.rustylink.android.domain.DeviceTelemetry
import dev.rustylink.android.domain.FileTransferRecord
import dev.rustylink.android.domain.PeerDevice
import dev.rustylink.android.service.RustyLinkForegroundService
import dev.rustylink.android.service.RustyLinkNotificationListener
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class MainUiState(
    val daemonRunning: Boolean = false,
    val connectedPeer: PeerDevice? = null,
    val trustedPeer: PeerDevice? = null,
    val lastClipboard: ClipboardEntry? = null,
    val transfers: List<FileTransferRecord> = emptyList(),
    val batteryPercent: Int = 0,
    val isCharging: Boolean = false,
    val batteryOptimizationIgnored: Boolean = false,
    val notificationListenerEnabled: Boolean = false,
    val reducedTransparency: Boolean = false,
    val scannerOpen: Boolean = false,
)

class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application as RustyLinkApp
    private val repo = app.syncRepository

    private val _reducedTransparency = MutableStateFlow(false)
    private val _scannerOpen = MutableStateFlow(false)
    private val _batteryOptimizationIgnored = MutableStateFlow(checkBatteryOptimization())
    private val _notificationListenerEnabled = MutableStateFlow(checkNotificationListener())

    private val _effects = MutableSharedFlow<String>(extraBufferCapacity = 16)
    val effects: SharedFlow<String> = _effects.asSharedFlow()

    val uiState: StateFlow<MainUiState> = combine(
        repo.daemonRunning,
        repo.connectedPeer,
        repo.trustedPeer,
        repo.lastClipboard,
        repo.transfers,
        _reducedTransparency,
        _scannerOpen,
        _batteryOptimizationIgnored,
        _notificationListenerEnabled,
    ) { values ->
        @Suppress("UNCHECKED_CAST")
        val daemonRunning = values[0] as Boolean
        val connectedPeer = values[1] as PeerDevice?
        val trustedPeer = values[2] as PeerDevice?
        val lastClipboard = values[3] as ClipboardEntry?
        @Suppress("UNCHECKED_CAST")
        val transfers = values[4] as List<FileTransferRecord>
        val reducedTransparency = values[5] as Boolean
        val scannerOpen = values[6] as Boolean
        val batteryOpt = values[7] as Boolean
        val notifListener = values[8] as Boolean

        val bm = app.getSystemService(BatteryManager::class.java)
        val batteryPct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)?.coerceIn(0, 100) ?: 0
        val charging = bm?.isCharging ?: false

        MainUiState(
            daemonRunning = daemonRunning,
            connectedPeer = connectedPeer,
            trustedPeer = trustedPeer,
            lastClipboard = lastClipboard,
            transfers = transfers,
            batteryPercent = batteryPct,
            isCharging = charging,
            batteryOptimizationIgnored = batteryOpt,
            notificationListenerEnabled = notifListener,
            reducedTransparency = reducedTransparency,
            scannerOpen = scannerOpen,
        )
    }.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000),
        initialValue = MainUiState(),
    )

    init {
        viewModelScope.launch {
            repo.errors.collect { err -> _effects.emit(err) }
        }
    }

    fun refreshSystemPermissions() {
        _batteryOptimizationIgnored.value = checkBatteryOptimization()
        _notificationListenerEnabled.value = checkNotificationListener()
    }

    fun startForegroundDaemon() {
        RustyLinkForegroundService.start(app)
    }

    fun stopForegroundDaemon() {
        RustyLinkForegroundService.stop(app)
    }

    fun openScanner() {
        _scannerOpen.value = true
    }

    fun closeScanner() {
        _scannerOpen.value = false
    }

    fun toggleReducedTransparency() {
        _reducedTransparency.value = !_reducedTransparency.value
    }

    fun pairWithQrJson(qrJson: String) {
        viewModelScope.launch {
            repo.pairWithQr(qrJson).fold(
                onSuccess = { peer ->
                    _scannerOpen.value = false
                    RustyLinkForegroundService.start(app)
                    val bm = app.getSystemService(BatteryManager::class.java)
                    val pct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)?.coerceIn(0, 100) ?: 0
                    val charging = bm?.isCharging ?: false
                    repo.sendDeviceStatus(DeviceTelemetry(pct, charging, "Wi-Fi"))
                    _effects.emit("Paired with ${peer.deviceName}")
                },
                onFailure = { err ->
                    _effects.emit(err.message ?: "QR pairing failed")
                },
            )
        }
    }

    fun disconnectPeer() {
        viewModelScope.launch {
            repo.disconnectPeer().onFailure { _effects.emit(it.message ?: "Disconnect failed") }
        }
    }

    fun sendClipboardText(text: String) {
        if (text.isBlank()) return
        viewModelScope.launch {
            repo.sendClipboardText(text).fold(
                onSuccess = { sent ->
                    _effects.emit(
                        if (sent) "Clipboard sent to desktop"
                        else "Clipboard suppressed by SHA-256 loop guard",
                    )
                },
                onFailure = { err ->
                    _effects.emit(err.message ?: "Clipboard send failed")
                },
            )
        }
    }

    fun sendFileUris(uris: List<Uri>) {
        if (uris.isEmpty()) return
        viewModelScope.launch {
            for (uri in uris) {
                repo.sendFileUri(uri).fold(
                    onSuccess = { rec ->
                        _effects.emit("Sent ${rec.fileName} (${rec.status.name.lowercase()})")
                    },
                    onFailure = { err ->
                        _effects.emit(err.message ?: "File send failed")
                    },
                )
            }
        }
    }

    private fun checkBatteryOptimization(): Boolean {
        val pm = app.getSystemService(PowerManager::class.java) ?: return false
        return pm.isIgnoringBatteryOptimizations(app.packageName)
    }

    private fun checkNotificationListener(): Boolean {
        val flat = Settings.Secure.getString(app.contentResolver, "enabled_notification_listeners")
            ?: return false
        val expected = ComponentName(app, RustyLinkNotificationListener::class.java).flattenToString()
        return flat.split(':').any { it.equals(expected, ignoreCase = true) }
    }
}
