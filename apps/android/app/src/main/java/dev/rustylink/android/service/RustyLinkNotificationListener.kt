package dev.rustylink.android.service

import android.app.Notification
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import dev.rustylink.android.RustyLinkApp
import dev.rustylink.android.domain.PhoneNotification
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import java.util.concurrent.ConcurrentHashMap

/**
 * Mirrors phone notifications to the connected desktop, executes incoming
 * `NotificationReply` payloads via cached Android `RemoteInput` actions,
 * and hosts `PhoneMediaBridge` for two-way `MediaSessionManager` sync.
 */
class RustyLinkNotificationListener : NotificationListenerService() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val replyActions = ConcurrentHashMap<String, CachedReplyAction>()
    private var mediaBridge: PhoneMediaBridge? = null
    private var replyCollectJob: Job? = null
    private var mediaCollectJob: Job? = null

    private data class CachedReplyAction(
        val action: Notification.Action,
        val remoteInput: RemoteInput,
    )

    override fun onListenerConnected() {
        super.onListenerConnected()
        val repo = (application as RustyLinkApp).syncRepository

        replyCollectJob?.cancel()
        replyCollectJob = scope.launch {
            repo.incomingReplies.collect { reply ->
                executeRemoteReply(reply.notificationId, reply.replyText)
            }
        }

        mediaBridge?.stop()
        val bridge = PhoneMediaBridge(
            context = this,
            componentName = ComponentName(this, RustyLinkNotificationListener::class.java),
            repo = repo,
            scope = scope,
        )
        bridge.start()
        mediaBridge = bridge

        mediaCollectJob?.cancel()
        mediaCollectJob = scope.launch {
            repo.incomingMediaControls.collect { control ->
                bridge.handleIncomingControl(control)
            }
        }
    }

    override fun onListenerDisconnected() {
        replyCollectJob?.cancel()
        mediaCollectJob?.cancel()
        mediaBridge?.stop()
        mediaBridge = null
        super.onListenerDisconnected()
    }

    override fun onNotificationPosted(sbn: StatusBarNotification) {
        if (sbn.packageName == packageName || sbn.isOngoing) return

        val extras = sbn.notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()?.trim().orEmpty()
        val body = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString()?.trim().orEmpty()
        if (title.isEmpty() && body.isEmpty()) return

        val appLabel = runCatching {
            val appInfo = packageManager.getApplicationInfo(sbn.packageName, 0)
            packageManager.getApplicationLabel(appInfo).toString()
        }.getOrElse { sbn.packageName }

        val replyAction = findReplyAction(sbn.notification)
        if (replyAction != null) {
            if (replyActions.size > 128) {
                replyActions.clear()
            }
            replyActions[sbn.key] = replyAction
        }

        val repo = (application as RustyLinkApp).syncRepository
        scope.launch {
            repo.sendNotification(
                PhoneNotification(
                    notificationId = sbn.key,
                    appPackage = sbn.packageName,
                    appName = appLabel,
                    title = title.ifEmpty { appLabel },
                    body = body,
                    canReply = replyAction != null,
                ),
            )
        }
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification) {
        replyActions.remove(sbn.key)
    }

    override fun onDestroy() {
        replyActions.clear()
        mediaBridge?.stop()
        mediaBridge = null
        scope.cancel()
        super.onDestroy()
    }

    private fun findReplyAction(notification: Notification): CachedReplyAction? {
        val actions = notification.actions ?: return null
        for (action in actions) {
            val inputs = action.remoteInputs ?: continue
            val first = inputs.firstOrNull { it.allowFreeFormInput } ?: continue
            if (action.actionIntent != null) {
                return CachedReplyAction(action = action, remoteInput = first)
            }
        }
        return null
    }

    private fun executeRemoteReply(notificationId: String, replyText: String) {
        val cached = replyActions[notificationId] ?: return
        val results = Bundle().apply {
            putCharSequence(cached.remoteInput.resultKey, replyText)
        }
        val fillInIntent = Intent()
        RemoteInput.addResultsToIntent(arrayOf(cached.remoteInput), fillInIntent, results)
        runCatching {
            cached.action.actionIntent.send(this, 0, fillInIntent)
        }
    }
}
