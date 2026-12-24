package dev.rustylink.android.ui

import android.Manifest
import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.BatteryManager
import android.os.PowerManager
import android.provider.Settings
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.rustylink.android.RustyLinkApp
import dev.rustylink.android.domain.ClipboardEntry
import dev.rustylink.android.domain.DeviceTelemetry
import dev.rustylink.android.domain.FileTransferRecord
import dev.rustylink.android.domain.LocalConnectionInfo
import dev.rustylink.android.domain.MediaControlCommand
import dev.rustylink.android.domain.MediaPlaybackState
import dev.rustylink.android.domain.MirrorActionType
import dev.rustylink.android.domain.MirrorControlCommand
import dev.rustylink.android.domain.PeerDevice
import dev.rustylink.android.domain.QuickActionItemModel
import dev.rustylink.android.domain.QuickActionResultEvent
import dev.rustylink.android.service.FindMyPhoneRinger
import dev.rustylink.android.service.RustyLinkAccessibilityService
import dev.rustylink.android.service.RustyLinkForegroundService
import dev.rustylink.android.service.RustyLinkNotificationListener
import dev.rustylink.android.service.ScreenMirrorForegroundService
import dev.rustylink.android.ui.theme.AppThemeMode
import dev.rustylink.android.ui.theme.ThemePreferences
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

enum class RustyTab {
    HOME,
    MEDIA,
    ACTIONS,
    FILES,
}

data class MainUiState(
    val daemonRunning: Boolean = false,
    val connectedPeer: PeerDevice? = null,
    val trustedPeer: PeerDevice? = null,
    val lastClipboard: ClipboardEntry? = null,
    val transfers: List<FileTransferRecord> = emptyList(),
    val pcMediaState: MediaPlaybackState? = null,
    val quickActions: List<QuickActionItemModel> = emptyList(),
    val lastQuickActionResult: QuickActionResultEvent? = null,
    val autoPauseOnCallEnabled: Boolean = false,
    val phoneStatePermissionGranted: Boolean = false,
    val mirroringActive: Boolean = false,
    val accessibilityServiceEnabled: Boolean = false,
    val batteryPercent: Int = 0,
    val isCharging: Boolean = false,
    val batteryOptimizationIgnored: Boolean = false,
    val notificationListenerEnabled: Boolean = false,
    val reducedTransparency: Boolean = false,
    val scannerOpen: Boolean = false,
    val selectedTab: RustyTab = RustyTab.HOME,
    val localConnection: LocalConnectionInfo = LocalConnectionInfo(),
    val lastPairingPin: String? = null,
    val themeMode: AppThemeMode = AppThemeMode.SYSTEM,
)

class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application as RustyLinkApp
    private val repo = app.syncRepository
    private val themePreferences = ThemePreferences(app)

    private val _reducedTransparency = MutableStateFlow(themePreferences.reducedTransparency)
    private val _themeMode = MutableStateFlow(themePreferences.themeMode)
    private val _scannerOpen = MutableStateFlow(false)
    private val _selectedTab = MutableStateFlow(RustyTab.HOME)
    private val _batteryOptimizationIgnored = MutableStateFlow(checkBatteryOptimization())
    private val _notificationListenerEnabled = MutableStateFlow(checkNotificationListener())
    private val _phoneStatePermissionGranted = MutableStateFlow(checkPhoneStatePermission())
    private val _accessibilityServiceEnabled = MutableStateFlow(checkAccessibilityService())
    private val _lastQuickActionResult = MutableStateFlow<QuickActionResultEvent?>(null)

    private val _effects = MutableSharedFlow<String>(extraBufferCapacity = 16)
    val effects: SharedFlow<String> = _effects.asSharedFlow()

    private val _mirrorConsentRequests = MutableSharedFlow<MirrorControlCommand>(extraBufferCapacity = 8)
    val mirrorConsentRequests: SharedFlow<MirrorControlCommand> = _mirrorConsentRequests.asSharedFlow()

    private val systemStateFlow = combine(
        _reducedTransparency,
        _scannerOpen,
        _selectedTab,
        _batteryOptimizationIgnored,
        _notificationListenerEnabled,
        _phoneStatePermissionGranted,
        _accessibilityServiceEnabled,
        _lastQuickActionResult,
        _themeMode,
    ) { values ->
        SystemUiFlags(
            reducedTransparency = values[0] as Boolean,
            scannerOpen = values[1] as Boolean,
            selectedTab = values[2] as RustyTab,
            batteryOptimizationIgnored = values[3] as Boolean,
            notificationListenerEnabled = values[4] as Boolean,
            phoneStatePermissionGranted = values[5] as Boolean,
            accessibilityServiceEnabled = values[6] as Boolean,
            lastQuickActionResult = values[7] as QuickActionResultEvent?,
            themeMode = values[8] as AppThemeMode,
        )
    }

    val uiState: StateFlow<MainUiState> = combine(
        repo.daemonRunning,
        repo.connectedPeer,
        repo.trustedPeer,
        repo.lastClipboard,
        repo.transfers,
        repo.pcMediaState,
        repo.quickActions,
        repo.autoPauseOnCallEnabled,
        repo.mirroringActive,
        repo.localConnectionInfo,
        repo.lastPairingPin,
        systemStateFlow,
    ) { values ->
        val daemonRunning = values[0] as Boolean
        val connectedPeer = values[1] as PeerDevice?
        val trustedPeer = values[2] as PeerDevice?
        val lastClipboard = values[3] as ClipboardEntry?
        @Suppress("UNCHECKED_CAST")
        val transfers = values[4] as List<FileTransferRecord>
        val pcMediaState = values[5] as MediaPlaybackState?
        @Suppress("UNCHECKED_CAST")
        val quickActions = values[6] as List<QuickActionItemModel>
        val autoPauseOnCall = values[7] as Boolean
        val mirroringActive = values[8] as Boolean
        val localConnection = values[9] as LocalConnectionInfo
        val lastPairingPin = values[10] as String?
        val sys = values[11] as SystemUiFlags

        val bm = app.getSystemService(BatteryManager::class.java)
        val batteryPct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)?.coerceIn(0, 100) ?: 0
        val charging = bm?.isCharging ?: false

        MainUiState(
            daemonRunning = daemonRunning,
            connectedPeer = connectedPeer,
            trustedPeer = trustedPeer,
            lastClipboard = lastClipboard,
            transfers = transfers,
            pcMediaState = pcMediaState,
            quickActions = quickActions,
            lastQuickActionResult = sys.lastQuickActionResult,
            autoPauseOnCallEnabled = autoPauseOnCall,
            phoneStatePermissionGranted = sys.phoneStatePermissionGranted,
            mirroringActive = mirroringActive,
            accessibilityServiceEnabled = sys.accessibilityServiceEnabled,
            batteryPercent = batteryPct,
            isCharging = charging,
            batteryOptimizationIgnored = sys.batteryOptimizationIgnored,
            notificationListenerEnabled = sys.notificationListenerEnabled,
            reducedTransparency = sys.reducedTransparency,
            scannerOpen = sys.scannerOpen,
            selectedTab = sys.selectedTab,
            localConnection = localConnection,
            lastPairingPin = lastPairingPin,
            themeMode = sys.themeMode,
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
        viewModelScope.launch {
            repo.quickActionResults.collect { result ->
                _lastQuickActionResult.value = result
                val label = if (result.ok) {
                    result.message.ifBlank { "Quick action succeeded" }
                } else {
                    result.message.ifBlank { "Quick action failed" }
                }
                _effects.emit(label)
            }
        }
        viewModelScope.launch {
            repo.incomingMirrorControls.collect { control ->
                if (control.action == MirrorActionType.START_MIRROR && !repo.mirroringActive.value) {
                    _mirrorConsentRequests.emit(control)
                }
            }
        }
        viewModelScope.launch {
            repo.incomingFindMyPhone.collect { event ->
                _effects.emit(if (event.stop) "Ringer stopped" else "Phone is ringing from desktop")
            }
        }
    }

    fun refreshSystemPermissions() {
        _batteryOptimizationIgnored.value = checkBatteryOptimization()
        _notificationListenerEnabled.value = checkNotificationListener()
        _phoneStatePermissionGranted.value = checkPhoneStatePermission()
        _accessibilityServiceEnabled.value = checkAccessibilityService()
    }

    fun selectTab(tab: RustyTab) {
        _selectedTab.value = tab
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
        val next = !_reducedTransparency.value
        _reducedTransparency.value = next
        themePreferences.reducedTransparency = next
    }

    fun setThemeMode(mode: AppThemeMode) {
        _themeMode.value = mode
        themePreferences.themeMode = mode
    }

    fun setAutoPauseOnCall(enabled: Boolean) {
        repo.setAutoPauseOnCallEnabled(enabled)
        _phoneStatePermissionGranted.value = checkPhoneStatePermission()
        RustyLinkForegroundService.refreshCallListener(app)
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
            FindMyPhoneRinger.stop(app)
            repo.disconnectPeer().onFailure { _effects.emit(it.message ?: "Disconnect failed") }
        }
    }

    /**
     * Share Sheet routing: http(s) URLs open in the desktop browser via OpenUrl,
     * while ordinary text uses the SHA-256 guarded clipboard path.
     */
    fun shareText(text: String) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        val isUrl = trimmed.startsWith("https://", ignoreCase = true) ||
            trimmed.startsWith("http://", ignoreCase = true)
        if (isUrl) {
            viewModelScope.launch {
                repo.sendOpenUrl(trimmed).fold(
                    onSuccess = { _effects.emit("Opening link on desktop") },
                    onFailure = { err ->
                        _effects.emit(err.message ?: "Could not send link to desktop")
                    },
                )
            }
        } else {
            sendClipboardText(trimmed)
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

    fun sendMediaControl(control: MediaControlCommand) {
        viewModelScope.launch {
            repo.sendMediaControl(control).onFailure { err ->
                _effects.emit(err.message ?: "Media control failed")
            }
        }
    }

    fun sendQuickAction(actionId: String, intValue: Int? = null) {
        viewModelScope.launch {
            repo.sendQuickAction(actionId, intValue).onFailure { err ->
                _effects.emit(err.message ?: "Quick action failed")
            }
        }
    }

    fun requestStartMirror() {
        viewModelScope.launch {
            if (repo.connectedPeer.value == null) {
                _effects.emit("Connect to a desktop peer before mirroring")
                return@launch
            }
            if (repo.mirroringActive.value) return@launch
            _mirrorConsentRequests.emit(
                MirrorControlCommand(action = MirrorActionType.START_MIRROR),
            )
        }
    }

    fun stopScreenMirror() {
        ScreenMirrorForegroundService.stop(app)
    }

    fun onMirrorConsentGranted(resultCode: Int, data: Intent, command: MirrorControlCommand) {
        ScreenMirrorForegroundService.start(
            context = app,
            resultCode = resultCode,
            resultData = data,
            maxWidth = command.maxWidth.takeIf { it > 0 } ?: 1280,
            targetFps = command.targetFps.takeIf { it > 0 } ?: 60,
            bitrateBps = command.bitrateBps.takeIf { it > 0 } ?: 4_000_000,
            includeAudio = command.includeAudio,
        )
    }

    fun onMirrorConsentDenied() {
        viewModelScope.launch {
            _effects.emit("Screen capture permission denied")
            if (repo.connectedPeer.value != null) {
                repo.sendMirrorControl(MirrorControlCommand(action = MirrorActionType.STOP_MIRROR))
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

    private fun checkPhoneStatePermission(): Boolean =
        ContextCompat.checkSelfPermission(app, Manifest.permission.READ_PHONE_STATE) ==
            PackageManager.PERMISSION_GRANTED

    private fun checkAccessibilityService(): Boolean {
        val enabled = Settings.Secure.getInt(
            app.contentResolver,
            Settings.Secure.ACCESSIBILITY_ENABLED,
            0,
        ) == 1
        if (!enabled) return false
        val flat = Settings.Secure.getString(
            app.contentResolver,
            Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES,
        ) ?: return false
        val expected = ComponentName(app, RustyLinkAccessibilityService::class.java).flattenToString()
        return flat.split(':').any { it.equals(expected, ignoreCase = true) }
    }

    private data class SystemUiFlags(
        val reducedTransparency: Boolean,
        val scannerOpen: Boolean,
        val selectedTab: RustyTab,
        val batteryOptimizationIgnored: Boolean,
        val notificationListenerEnabled: Boolean,
        val phoneStatePermissionGranted: Boolean,
        val accessibilityServiceEnabled: Boolean,
        val lastQuickActionResult: QuickActionResultEvent?,
        val themeMode: AppThemeMode,
    )
}
