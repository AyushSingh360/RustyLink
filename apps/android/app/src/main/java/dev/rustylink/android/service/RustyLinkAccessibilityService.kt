package dev.rustylink.android.service

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.Intent
import android.graphics.Path
import android.os.Build
import android.os.Bundle
import android.util.DisplayMetrics
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import dev.rustylink.android.RustyLinkApp
import dev.rustylink.android.domain.RemoteInputCommand
import dev.rustylink.android.domain.RemoteInputType
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.sign

/**
 * Opt-in AccessibilityService that translates incoming [RemoteInputCommand] events
 * from the paired PC into Android touch gestures, scroll swipes, global navigation
 * actions, and text commits.
 */
class RustyLinkAccessibilityService : AccessibilityService() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var collectorJob: Job? = null

    private var activeStroke: GestureDescription.StrokeDescription? = null
    private var lastTouchX: Float = 0f
    private var lastTouchY: Float = 0f

    override fun onServiceConnected() {
        super.onServiceConnected()
        val repo = (application as RustyLinkApp).syncRepository
        collectorJob?.cancel()
        collectorJob = scope.launch {
            repo.incomingRemoteInputs.collect { event ->
                handleRemoteInput(event)
            }
        }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        // No-op: gestures are driven by incoming QUIC RemoteInputCommand events.
    }

    override fun onInterrupt() {
        activeStroke = null
    }

    override fun onUnbind(intent: Intent?): Boolean {
        collectorJob?.cancel()
        activeStroke = null
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        collectorJob?.cancel()
        scope.cancel()
        super.onDestroy()
    }

    private fun handleRemoteInput(event: RemoteInputCommand) {
        when (event.kind) {
            RemoteInputType.TOUCH_DOWN -> dispatchTouchDown(event.x, event.y)
            RemoteInputType.TOUCH_MOVE -> dispatchTouchMove(event.x, event.y)
            RemoteInputType.TOUCH_UP -> dispatchTouchUp(event.x, event.y)
            RemoteInputType.SCROLL -> dispatchScroll(event.x, event.y, event.scrollDy)
            RemoteInputType.KEY_BACK -> performGlobalAction(GLOBAL_ACTION_BACK)
            RemoteInputType.KEY_HOME -> performGlobalAction(GLOBAL_ACTION_HOME)
            RemoteInputType.KEY_RECENTS -> performGlobalAction(GLOBAL_ACTION_RECENTS)
            RemoteInputType.TEXT_COMMIT -> commitText(event.text)
            RemoteInputType.UNSPECIFIED -> Unit
        }
    }

    private fun dispatchTouchDown(normX: Float, normY: Float) {
        val (px, py) = toScreenCoords(normX, normY)
        val path = Path().apply { moveTo(px, py) }
        val stroke = GestureDescription.StrokeDescription(path, 0L, 1L, true)
        activeStroke = stroke
        lastTouchX = px
        lastTouchY = py
        dispatchStroke(stroke)
    }

    private fun dispatchTouchMove(normX: Float, normY: Float) {
        val (px, py) = toScreenCoords(normX, normY)
        val current = activeStroke
        if (current == null) {
            dispatchTouchDown(normX, normY)
            return
        }
        val path = Path().apply {
            moveTo(lastTouchX, lastTouchY)
            lineTo(px, py)
        }
        val continued = runCatching {
            current.continueStroke(path, 0L, 16L, true)
        }.getOrNull()
        if (continued != null) {
            activeStroke = continued
            lastTouchX = px
            lastTouchY = py
            dispatchStroke(continued)
        }
    }

    private fun dispatchTouchUp(normX: Float, normY: Float) {
        val (px, py) = toScreenCoords(normX, normY)
        val current = activeStroke
        activeStroke = null
        if (current == null) {
            val tapPath = Path().apply { moveTo(px, py) }
            dispatchStroke(GestureDescription.StrokeDescription(tapPath, 0L, 10L, false))
            return
        }
        val path = Path().apply {
            moveTo(lastTouchX, lastTouchY)
            lineTo(px, py)
        }
        val ended = runCatching {
            current.continueStroke(path, 0L, 16L, false)
        }.getOrNull()
        if (ended != null) {
            dispatchStroke(ended)
        }
    }

    private fun dispatchScroll(normX: Float, normY: Float, scrollDy: Float) {
        val (screenW, screenH) = readScreenSize()
        val cx = if (normX in 0.001f..1f) (normX * screenW).coerceIn(0f, screenW - 1f) else screenW / 2f
        val cy = if (normY in 0.001f..1f) (normY * screenH).coerceIn(0f, screenH - 1f) else screenH / 2f

        val rawDelta = scrollDy.coerceIn(-1f, 1f) * (screenH * 0.25f)
        val deltaY = if (abs(rawDelta) < 24f) {
            (if (scrollDy == 0f) 1f else sign(scrollDy)) * 120f
        } else {
            rawDelta
        }
        val endY = (cy + deltaY).coerceIn(0f, screenH - 1f)

        val path = Path().apply {
            moveTo(cx, cy)
            lineTo(cx, endY)
        }
        dispatchStroke(GestureDescription.StrokeDescription(path, 0L, 180L, false))
    }

    private fun commitText(text: String) {
        val root = rootInActiveWindow ?: return
        val focused = root.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
            ?: root.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY)
            ?: return
        val args = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        focused.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
    }

    private fun dispatchStroke(stroke: GestureDescription.StrokeDescription) {
        val gesture = GestureDescription.Builder()
            .addStroke(stroke)
            .build()
        dispatchGesture(gesture, null, null)
    }

    private fun toScreenCoords(normX: Float, normY: Float): Pair<Float, Float> {
        val (w, h) = readScreenSize()
        val px = (normX.coerceIn(0f, 1f) * (w - 1)).coerceIn(0f, (w - 1).toFloat())
        val py = (normY.coerceIn(0f, 1f) * (h - 1)).coerceIn(0f, (h - 1).toFloat())
        return px to py
    }

    private fun readScreenSize(): Pair<Int, Int> {
        val wm = getSystemService(WindowManager::class.java)
        if (wm != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds = wm.currentWindowMetrics.bounds
            return bounds.width().coerceAtLeast(2) to bounds.height().coerceAtLeast(2)
        }
        val dm = DisplayMetrics()
        @Suppress("DEPRECATION")
        wm?.defaultDisplay?.getRealMetrics(dm)
        val w = dm.widthPixels.takeIf { it > 0 } ?: 1080
        val h = dm.heightPixels.takeIf { it > 0 } ?: 1920
        return w to h
    }
}
