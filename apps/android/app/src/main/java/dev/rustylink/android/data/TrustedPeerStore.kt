package dev.rustylink.android.data

import android.content.Context
import dev.rustylink.android.domain.PeerDevice

/**
 * Persists the paired desktop peer's metadata and pinned TLS certificate fingerprint.
 */
class TrustedPeerStore(context: Context) {
    private val prefs = context.getSharedPreferences("rustylink_trusted_peers", Context.MODE_PRIVATE)

    fun load(): PeerDevice? {
        val id = prefs.getString(KEY_DEVICE_ID, null) ?: return null
        val name = prefs.getString(KEY_DEVICE_NAME, null) ?: return null
        val fp = prefs.getString(KEY_FINGERPRINT, null) ?: return null
        return PeerDevice(
            deviceId = id,
            deviceName = name,
            fingerprint = fp,
            connected = false,
            lanIp = prefs.getString(KEY_LAN_IP, null),
            port = prefs.getInt(KEY_PORT, 0).takeIf { it > 0 },
        )
    }

    fun save(peer: PeerDevice) {
        prefs.edit()
            .putString(KEY_DEVICE_ID, peer.deviceId)
            .putString(KEY_DEVICE_NAME, peer.deviceName)
            .putString(KEY_FINGERPRINT, peer.fingerprint)
            .putString(KEY_LAN_IP, peer.lanIp)
            .putInt(KEY_PORT, peer.port ?: 0)
            .apply()
    }

    fun clear() {
        prefs.edit().clear().apply()
    }

    private companion object {
        const val KEY_DEVICE_ID = "peer_device_id"
        const val KEY_DEVICE_NAME = "peer_device_name"
        const val KEY_FINGERPRINT = "peer_fingerprint"
        const val KEY_LAN_IP = "peer_lan_ip"
        const val KEY_PORT = "peer_port"
    }
}
