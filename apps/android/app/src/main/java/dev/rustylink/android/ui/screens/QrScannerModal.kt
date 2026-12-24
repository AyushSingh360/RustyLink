package dev.rustylink.android.ui.screens

import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import dev.rustylink.android.ui.components.LiquidButton
import dev.rustylink.android.ui.components.LiquidButtonStyle
import dev.rustylink.android.ui.components.LiquidSectionHeader
import dev.rustylink.android.ui.components.LiquidTextField
import dev.rustylink.android.ui.theme.LiquidGlassCard
import dev.rustylink.android.ui.theme.liquidGlassTokens
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

@Composable
fun QrScannerModal(
    hasCameraPermission: Boolean,
    reducedTransparency: Boolean,
    onRequestCameraPermission: () -> Unit,
    onQrScanned: (String) -> Unit,
    onClose: () -> Unit,
) {
    val tokens = liquidGlassTokens()
    var manualJson by remember { mutableStateOf("") }
    val scannedOnce = remember { AtomicBoolean(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(
                imageVector = Icons.Default.QrCodeScanner,
                contentDescription = null,
                tint = tokens.accent,
                modifier = Modifier.size(24.dp),
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "Scan Desktop TOFU QR",
                    color = tokens.inkPrimary,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                )
                Text(
                    text = "Point the camera at the desktop QR code",
                    color = tokens.inkSecondary,
                    fontSize = 12.sp,
                    maxLines = 1,
                )
            }
            LiquidGlassCard(
                reducedTransparency = reducedTransparency,
                modifier = Modifier.size(44.dp),
                cornerRadius = 22.dp,
                onClick = onClose,
            ) {
                Box(
                    modifier = Modifier.fillMaxSize(),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Default.Close,
                        contentDescription = "Close scanner",
                        tint = tokens.inkPrimary,
                        modifier = Modifier.size(20.dp),
                    )
                }
            }
        }

        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            LiquidSectionHeader(title = "Camera Scan", badge = if (hasCameraPermission) "Live" else "Permission")
            LiquidGlassCard(
                reducedTransparency = reducedTransparency,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
            ) {
                if (hasCameraPermission) {
                    CameraQrPreview(
                        onDecoded = { payload ->
                            if (scannedOnce.compareAndSet(false, true)) {
                                onQrScanned(payload)
                            }
                        },
                    )
                } else {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(24.dp),
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text(
                            text = "Camera permission is required to scan the RustyLink TOFU QR code.",
                            color = tokens.inkSecondary,
                            fontSize = 13.sp,
                        )
                        Spacer(Modifier.height(12.dp))
                        LiquidButton(
                            text = "Grant Camera Permission",
                            style = LiquidButtonStyle.Primary,
                            onClick = onRequestCameraPermission,
                        )
                    }
                }
            }
        }

        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            LiquidSectionHeader(title = "Manual Pairing", badge = "JSON")
            LiquidGlassCard(
                reducedTransparency = reducedTransparency,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = "Or paste TofuQrPayload JSON",
                        color = tokens.inkSecondary,
                        fontSize = 12.sp,
                    )
                    LiquidTextField(
                        value = manualJson,
                        onValueChange = { manualJson = it },
                        placeholder = "{\"v\":1,\"device_id\":...}",
                        singleLine = false,
                        minLines = 2,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    LiquidButton(
                        text = "Pair with JSON",
                        style = LiquidButtonStyle.Primary,
                        enabled = manualJson.isNotBlank(),
                        onClick = { if (manualJson.isNotBlank()) onQrScanned(manualJson.trim()) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}

@Composable
private fun CameraQrPreview(
    onDecoded: (String) -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val reader = remember {
        MultiFormatReader().apply {
            setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE)))
        }
    }

    DisposableEffect(Unit) {
        onDispose { executor.shutdown() }
    }

    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            val previewView = PreviewView(ctx)
            val cameraProviderFuture = ProcessCameraProvider.getInstance(ctx)
            cameraProviderFuture.addListener(
                {
                    val cameraProvider = cameraProviderFuture.get()
                    val preview = Preview.Builder().build().also {
                        it.surfaceProvider = previewView.surfaceProvider
                    }
                    val analysis = ImageAnalysis.Builder()
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                        .also { imageAnalysis ->
                            imageAnalysis.setAnalyzer(executor) { imageProxy ->
                                try {
                                    val plane = imageProxy.planes.firstOrNull()
                                    if (plane != null) {
                                        val buffer = plane.buffer
                                        val bytes = ByteArray(buffer.remaining())
                                        buffer.get(bytes)
                                        val source = PlanarYUVLuminanceSource(
                                            bytes,
                                            imageProxy.width,
                                            imageProxy.height,
                                            0,
                                            0,
                                            imageProxy.width,
                                            imageProxy.height,
                                            false,
                                        )
                                        val bitmap = BinaryBitmap(HybridBinarizer(source))
                                        val result = runCatching { reader.decodeWithState(bitmap) }.getOrNull()
                                        if (result != null && result.text.isNotBlank()) {
                                            ContextCompat.getMainExecutor(ctx).execute {
                                                onDecoded(result.text)
                                            }
                                        }
                                    }
                                } finally {
                                    reader.reset()
                                    imageProxy.close()
                                }
                            }
                        }

                    runCatching {
                        cameraProvider.unbindAll()
                        cameraProvider.bindToLifecycle(
                            lifecycleOwner,
                            CameraSelector.DEFAULT_BACK_CAMERA,
                            preview,
                            analysis,
                        )
                    }
                },
                ContextCompat.getMainExecutor(ctx),
            )
            previewView
        },
    )
}
