package dev.rustylink.android

import android.app.Application
import dev.rustylink.android.data.SyncRepositoryImpl
import dev.rustylink.android.data.TrustedPeerStore
import dev.rustylink.android.domain.SyncRepository

class RustyLinkApp : Application() {
    lateinit var syncRepository: SyncRepository
        private set

    override fun onCreate() {
        super.onCreate()
        val peerStore = TrustedPeerStore(this)
        syncRepository = SyncRepositoryImpl(this, peerStore)
    }
}
