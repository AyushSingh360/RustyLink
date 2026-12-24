package dev.rustylink.android.service

import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import dev.rustylink.android.MainActivity
import dev.rustylink.android.RustyLinkApp

/**
 * Quick Settings tile that toggles the persistent RustyLink sync service.
 *
 * Shows connected device name, listening, or stopped state. When the device is
 * locked, taps are queued through `unlockAndRun` until the user unlocks.
 */
class RustyLinkTileService : TileService() {
    override fun onStartListening() {
        super.onStartListening()
        updateTile()
    }

    override fun onTileAdded() {
        super.onTileAdded()
        updateTile()
    }

    override fun onClick() {
        super.onClick()
        if (isLocked) {
            unlockAndRun { handleTileClick() }
        } else {
            handleTileClick()
        }
    }

    private fun handleTileClick() {
        val repo = (application as RustyLinkApp).syncRepository
        val connected = repo.connectedPeer.value != null
        if (connected) {
            // Connected: launch the app so the user can start mirroring or manage sync.
            openMainActivity()
        } else if (repo.daemonRunning.value) {
            RustyLinkForegroundService.stop(this)
        } else {
            RustyLinkForegroundService.start(this)
            if (repo.trustedPeer.value == null) {
                openMainActivity()
            }
        }
        updateTile()
    }

    private fun updateTile() {
        val tile = qsTile ?: return
        val repo = (application as RustyLinkApp).syncRepository
        val connectedPeer = repo.connectedPeer.value
        val running = repo.daemonRunning.value
        tile.state = if (running) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.label = "RustyLink"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            tile.subtitle = when {
                connectedPeer != null -> connectedPeer.deviceName
                running -> "Listening"
                else -> "Stopped"
            }
        }
        tile.updateTile()
    }

    private fun openMainActivity() {
        val intent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        if (Build.VERSION.SDK_INT >= 34) {
            val pending = PendingIntent.getActivity(
                this,
                0,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            startActivityAndCollapse(pending)
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }
}
