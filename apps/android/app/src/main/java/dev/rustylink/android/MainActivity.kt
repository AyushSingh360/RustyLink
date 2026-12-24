package dev.rustylink.android

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color as AndroidColor
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.rustylink.android.domain.MirrorActionType
import dev.rustylink.android.domain.MirrorControlCommand
import dev.rustylink.android.ui.MainViewModel
import dev.rustylink.android.ui.RustyTab
import dev.rustylink.android.ui.screens.ActionsScreen
import dev.rustylink.android.ui.screens.DashboardScreen
import dev.rustylink.android.ui.screens.FilesScreen
import dev.rustylink.android.ui.screens.MediaScreen
import dev.rustylink.android.ui.screens.QrScannerModal
import dev.rustylink.android.ui.theme.AppThemeMode
import dev.rustylink.android.ui.theme.FloatingGlassNavBar
import dev.rustylink.android.ui.theme.GlassNavItem
import dev.rustylink.android.ui.theme.LiquidGlassBackdrop
import dev.rustylink.android.ui.theme.RustyLinkTheme
import dev.rustylink.android.ui.theme.sampleArtworkAccentTint

class MainActivity : ComponentActivity() {
    private val viewModel: MainViewModel by viewModels()

    private var hasCameraPermission by mutableStateOf(false)
    private var pendingMirrorCommand: MirrorControlCommand? = null

    private val mediaProjectionLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        val command = pendingMirrorCommand
            ?: MirrorControlCommand(action = MirrorActionType.START_MIRROR)
        pendingMirrorCommand = null
        val data = result.data
        if (result.resultCode == Activity.RESULT_OK && data != null) {
            viewModel.onMirrorConsentGranted(result.resultCode, data, command)
        } else {
            viewModel.onMirrorConsentDenied()
        }
    }

    private val recordAudioPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        val command = pendingMirrorCommand
        if (command != null) {
            // If microphone permission is denied, continue cleanly with video-only capture.
            launchMediaProjectionConsent(command.copy(includeAudio = command.includeAudio && granted))
        }
    }

    private val cameraPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        hasCameraPermission = granted
    }

    private val phoneStatePermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        viewModel.refreshSystemPermissions()
        viewModel.setAutoPauseOnCall(granted)
    }

    private val filePickerLauncher = registerForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris ->
        if (uris.isNotEmpty()) {
            viewModel.sendFileUris(uris)
        }
    }

    private val notificationPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { _ ->
        viewModel.startForegroundDaemon()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        hasCameraPermission = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.CAMERA,
        ) == PackageManager.PERMISSION_GRANTED

        requestPostNotificationsAndStartService()
        handleShareIntent(intent)

        setContent {
            val state by viewModel.uiState.collectAsStateWithLifecycle()
            val snackbarHostState = remember { SnackbarHostState() }

            LaunchedEffect(Unit) {
                viewModel.effects.collect { message ->
                    snackbarHostState.showSnackbar(message)
                }
            }

            LaunchedEffect(Unit) {
                viewModel.mirrorConsentRequests.collect { command ->
                    if (pendingMirrorCommand == null) {
                        if (command.includeAudio && !hasRecordAudioPermission()) {
                            pendingMirrorCommand = command
                            recordAudioPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
                        } else {
                            launchMediaProjectionConsent(command)
                        }
                    }
                }
            }

            val navItems = remember {
                listOf(
                    GlassNavItem(RustyTab.HOME, "Home", Icons.Default.Home),
                    GlassNavItem(RustyTab.MEDIA, "Media", Icons.Default.MusicNote),
                    GlassNavItem(RustyTab.ACTIONS, "Actions", Icons.Default.Bolt),
                    GlassNavItem(RustyTab.FILES, "Files", Icons.Default.Folder),
                )
            }

            val statusTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
            val navBottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
            val screenPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = 12.dp,
                bottom = 112.dp,
            )

            val systemDark = isSystemInDarkTheme()
            val isDark = when (state.themeMode) {
                AppThemeMode.LIGHT -> false
                AppThemeMode.DARK -> true
                AppThemeMode.SYSTEM -> systemDark
            }
            val view = LocalView.current
            LaunchedEffect(isDark) {
                enableEdgeToEdge(
                    statusBarStyle = if (isDark) {
                        SystemBarStyle.dark(AndroidColor.TRANSPARENT)
                    } else {
                        SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                    },
                    navigationBarStyle = if (isDark) {
                        SystemBarStyle.dark(AndroidColor.TRANSPARENT)
                    } else {
                        SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                    },
                )
                WindowInsetsControllerCompat(window, view).apply {
                    isAppearanceLightStatusBars = !isDark
                    isAppearanceLightNavigationBars = !isDark
                }
            }

            val mediaArtworkTint = remember(state.pcMediaState?.title, state.pcMediaState?.artist) {
                sampleArtworkAccentTint(state.pcMediaState?.artworkJpeg)
            }

            RustyLinkTheme(isDark = isDark) {
                LiquidGlassBackdrop(
                    isDark = isDark,
                    reducedTransparency = state.reducedTransparency,
                    accentTint = mediaArtworkTint,
                ) {
                    Scaffold(
                        containerColor = Color.Transparent,
                        contentWindowInsets = WindowInsets(0, 0, 0, 0),
                        snackbarHost = {
                            SnackbarHost(
                                hostState = snackbarHostState,
                                modifier = Modifier.padding(bottom = navBottom + 84.dp),
                            )
                        },
                    ) { _ ->
                        Box(modifier = Modifier.fillMaxSize()) {
                            if (state.scannerOpen) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxSize()
                                        .padding(top = statusTop, bottom = navBottom),
                                ) {
                                    QrScannerModal(
                                        hasCameraPermission = hasCameraPermission,
                                        reducedTransparency = state.reducedTransparency,
                                        onRequestCameraPermission = {
                                            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
                                        },
                                        onQrScanned = viewModel::pairWithQrJson,
                                        onClose = viewModel::closeScanner,
                                    )
                                }
                            } else {
                                AnimatedContent(
                                    targetState = state.selectedTab,
                                    transitionSpec = {
                                        fadeIn(tween(220)) togetherWith fadeOut(tween(160))
                                    },
                                    label = "tabTransition",
                                ) { tab ->
                                    when (tab) {
                                    RustyTab.HOME -> DashboardScreen(
                                        state = state,
                                        contentPadding = screenPadding,
                                        onOpenScanner = viewModel::openScanner,
                                        onStartDaemon = viewModel::startForegroundDaemon,
                                        onStopDaemon = viewModel::stopForegroundDaemon,
                                        onDisconnect = viewModel::disconnectPeer,
                                        onToggleReducedTransparency = viewModel::toggleReducedTransparency,
                                        onRequestBatteryExemption = { openBatteryOptimizationSettings() },
                                        onOpenNotificationSettings = {
                                            startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                                        },
                                        onStartMirror = viewModel::requestStartMirror,
                                        onStopMirror = viewModel::stopScreenMirror,
                                        onOpenAccessibilitySettings = {
                                            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
                                        },
                                        onToggleAutoPauseOnCall = { enabled ->
                                            if (enabled &&
                                                ContextCompat.checkSelfPermission(
                                                    this@MainActivity,
                                                    Manifest.permission.READ_PHONE_STATE,
                                                ) != PackageManager.PERMISSION_GRANTED
                                            ) {
                                                phoneStatePermissionLauncher.launch(Manifest.permission.READ_PHONE_STATE)
                                            } else {
                                                viewModel.setAutoPauseOnCall(enabled)
                                            }
                                        },
                                        onSendClipboardText = viewModel::sendClipboardText,
                                        onCopyCurrentSystemClipboard = { sendCurrentSystemClipboard() },
                                        onApplyRemoteClipboard = { copyToSystemClipboard(it) },
                                        onSetThemeMode = viewModel::setThemeMode,
                                        onToggleTheme = {
                                            viewModel.setThemeMode(
                                                if (isDark) AppThemeMode.LIGHT else AppThemeMode.DARK,
                                            )
                                        },
                                    )

                                    RustyTab.MEDIA -> MediaScreen(
                                        state = state,
                                        onSendMediaControl = viewModel::sendMediaControl,
                                        contentPadding = screenPadding,
                                    )

                                    RustyTab.ACTIONS -> ActionsScreen(
                                        state = state,
                                        onSendQuickAction = viewModel::sendQuickAction,
                                        contentPadding = screenPadding,
                                    )

                                    RustyTab.FILES -> FilesScreen(
                                        state = state,
                                        onPickFile = { filePickerLauncher.launch(arrayOf("*/*")) },
                                        contentPadding = screenPadding,
                                    )
                                    }
                                }

                                FloatingGlassNavBar(
                                    items = navItems,
                                    selected = state.selectedTab,
                                    reducedTransparency = state.reducedTransparency,
                                    onSelect = viewModel::selectTab,
                                    modifier = Modifier.align(Alignment.BottomCenter),
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        viewModel.refreshSystemPermissions()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleShareIntent(intent)
    }

    private fun hasRecordAudioPermission(): Boolean =
        ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED

    private fun launchMediaProjectionConsent(command: MirrorControlCommand) {
        pendingMirrorCommand = command
        val mpm = getSystemService(MediaProjectionManager::class.java)
        if (mpm != null) {
            mediaProjectionLauncher.launch(mpm.createScreenCaptureIntent())
        } else {
            pendingMirrorCommand = null
            viewModel.onMirrorConsentDenied()
        }
    }

    private fun requestPostNotificationsAndStartService() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            viewModel.startForegroundDaemon()
        }
    }

    @SuppressLint("BatteryLife")
    private fun openBatteryOptimizationSettings() {
        val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
            data = Uri.parse("package:$packageName")
        }
        runCatching { startActivity(intent) }.onFailure {
            startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }
    }

    private fun sendCurrentSystemClipboard() {
        val cm = getSystemService(ClipboardManager::class.java) ?: return
        val text = cm.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
        if (text.isNotBlank()) {
            viewModel.sendClipboardText(text)
        }
    }

    private fun copyToSystemClipboard(text: String) {
        val cm = getSystemService(ClipboardManager::class.java) ?: return
        cm.setPrimaryClip(ClipData.newPlainText("RustyLink", text))
    }

    private fun handleShareIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                } ?: intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri

                if (uri != null) {
                    viewModel.sendFileUris(listOf(uri))
                    viewModel.selectTab(RustyTab.FILES)
                } else {
                    val sharedText = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
                    if (!sharedText.isNullOrBlank()) {
                        viewModel.shareText(sharedText)
                        viewModel.selectTab(RustyTab.HOME)
                    }
                }
            }

            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                } ?: buildList {
                    val clip = intent.clipData
                    if (clip != null) {
                        for (i in 0 until clip.itemCount) {
                            clip.getItemAt(i).uri?.let { add(it) }
                        }
                    }
                }
                if (uris.isNotEmpty()) {
                    viewModel.sendFileUris(uris)
                    viewModel.selectTab(RustyTab.FILES)
                } else {
                    val sharedText = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
                    if (!sharedText.isNullOrBlank()) {
                        viewModel.shareText(sharedText)
                        viewModel.selectTab(RustyTab.HOME)
                    }
                }
            }
        }
    }
}
