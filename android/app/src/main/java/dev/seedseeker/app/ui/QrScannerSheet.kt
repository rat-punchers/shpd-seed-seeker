// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.graphics.ImageFormat
import android.graphics.Matrix
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.media.Image
import android.util.Size
import android.view.Surface
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.border
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.abs
import kotlin.math.max

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun QrScannerSheet(onScanned: (String) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var hasPermission by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var scanError by remember { mutableStateOf<String?>(null) }

    fun handleDecoded(raw: String?) {
        val text = raw?.trim().orEmpty()
        when {
            text.isEmpty() -> scanError = "No QR code found in that image."
            parseJoinLink(text) == null -> scanError = "That QR code isn't a valid Seed Seeker helper link."
            else -> {
                scanError = null
                onScanned(text)
            }
        }
    }

    val permissionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { hasPermission = it }
    val pickImageLauncher = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val decoded = withContext(Dispatchers.IO) {
                runCatching {
                    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                    context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
                    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return@runCatching null
                    val opts = BitmapFactory.Options().apply {
                        inSampleSize = computeInSampleSize(bounds.outWidth, bounds.outHeight)
                    }
                    context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) }?.let { bmp ->
                        try { decodeQrFromBitmap(bmp) } finally { bmp.recycle() }
                    }
                }.getOrNull()
            }
            handleDecoded(decoded)
        }
    }


    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(
            Modifier.fillMaxWidth().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Scan helper QR code", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                IconButton(onClick = onDismiss, shapes = IconButtonDefaults.shapes()) {
                    Icon(Icons.Filled.Close, contentDescription = "Close")
                }
            }
            Text(
                if (hasPermission) "Center the code in the frame. You’ll review the host before connecting."
                else "Scan a code or pick an image without camera access. You’ll review the host before connecting.",
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (hasPermission) {
                Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.extraLarge),
                    contentAlignment = Alignment.Center) {
                    CameraQrPreview(
                        modifier = Modifier.matchParentSize(),
                        onDecoded = ::handleDecoded,
                        onCameraError = { scanError = it },
                    )
                    Box(Modifier.fillMaxSize(.72f).border(2.dp, MaterialTheme.colorScheme.secondary, MaterialTheme.shapes.large))
                }
            } else {
                Button(
                    onClick = { permissionLauncher.launch(Manifest.permission.CAMERA) },
                    shapes = ButtonDefaults.shapes(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) { Text("Allow camera") }
            }
            scanError?.let { msg ->
                Text(msg, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            }
            FilledTonalButton(
                onClick = { pickImageLauncher.launch("image/*") },
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Pick image from gallery") }
        }
    }
}

internal fun computePreviewTransform(
    viewWidth: Int,
    viewHeight: Int,
    bufferWidth: Int,
    bufferHeight: Int,
    sensorOrientation: Int,
    displayRotation: Int,
): Matrix {
    val matrix = Matrix()
    if (viewWidth <= 0 || viewHeight <= 0 || bufferWidth <= 0 || bufferHeight <= 0) return matrix
    val vw = viewWidth.toFloat(); val vh = viewHeight.toFloat()
    val cx = vw / 2f; val cy = vh / 2f
    val swapNatural = sensorOrientation % 180 == 90
    val uprightW = (if (swapNatural) bufferHeight else bufferWidth).toFloat()
    val uprightH = (if (swapNatural) bufferWidth else bufferHeight).toFloat()
    val landscape = displayRotation == Surface.ROTATION_90 || displayRotation == Surface.ROTATION_270
    val targetW = if (landscape) uprightH else uprightW
    val targetH = if (landscape) uprightW else uprightH
    val scale = max(vw / targetW, vh / targetH)
    val sx = (if (landscape) targetH * scale else targetW * scale) / vw
    val sy = (if (landscape) targetW * scale else targetH * scale) / vh
    matrix.setScale(sx, sy, cx, cy)
    val degrees = when (displayRotation) {
        Surface.ROTATION_90 -> 270f
        Surface.ROTATION_180 -> 180f
        Surface.ROTATION_270 -> 90f
        else -> 0f
    }
    if (degrees != 0f) matrix.postRotate(degrees, cx, cy)
    return matrix
}

internal fun selectCameraId(manager: CameraManager): String? =
    manager.cameraIdList.firstOrNull {
        manager.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK
    } ?: manager.cameraIdList.firstOrNull()

internal fun selectSize(manager: CameraManager, cameraId: String): Size {
    val sizes = manager.getCameraCharacteristics(cameraId)
        .get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
        ?.getOutputSizes(ImageFormat.YUV_420_888).orEmpty()
    return sizes.filter { it.width in 480..1280 && it.height in 360..960 }
        .minByOrNull { abs(it.width * it.height - 960 * 720) } ?: sizes.firstOrNull() ?: Size(640, 480)
}

internal fun extractYPlane(image: Image): ByteArray {
    val plane = image.planes[0]
    val width = image.width; val height = image.height; val stride = plane.rowStride; val buffer = plane.buffer
    val out = ByteArray(width * height)
    if (stride == width) buffer.get(out, 0, out.size)
    else for (row in 0 until height) { buffer.position(row * stride); buffer.get(out, row * width, width) }
    return out
}
