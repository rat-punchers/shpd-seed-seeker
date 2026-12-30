// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.graphics.SurfaceTexture
import android.hardware.camera2.*
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Size
import android.view.Surface
import android.view.TextureView
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

private const val QR_DECODE_INTERVAL_MS = 200L

@Composable
internal fun CameraQrPreview(modifier: Modifier, onDecoded: (String) -> Unit, onCameraError: (String) -> Unit) {
    val context = LocalContext.current
    val latestDecoded by rememberUpdatedState(onDecoded)
    val latestError by rememberUpdatedState(onCameraError)
    val session = remember { CameraQrController(context, { latestDecoded(it) }, { latestError(it) }) }
    DisposableEffect(session) { onDispose { session.dispose() } }
    AndroidView(
        modifier = modifier,
        factory = { ctx ->
            TextureView(ctx).apply {
                surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                    override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) =
                        session.start(this@apply, st, width, height)
                    override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, width: Int, height: Int) =
                        session.updateTransform(this@apply, width, height)
                    override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean {
                        session.pause()
                        return true
                    }
                    override fun onSurfaceTextureUpdated(st: SurfaceTexture) = Unit
                }
            }
        },
    )
}

private class CameraQrController(
    private val context: Context,
    private val onDecoded: (String) -> Unit,
    private val onError: (String) -> Unit,
) {
    private val lock = Any()
    @Volatile private var disposed = false
    @Volatile private var active = false
    private var generation = 0
    private var openingCount = 0
    private var pendingQuit = false
    private var thread: HandlerThread? = null
    private var handler: Handler? = null
    private var camera: CameraDevice? = null
    private var captureSession: CameraCaptureSession? = null
    private var reader: ImageReader? = null
    private var previewSurface: Surface? = null
    @Volatile private var previewSize: Size? = null
    @Volatile private var sensorOrientation = 90
    private var lastDecodeMs = 0L

    private fun isCurrent(gen: Int): Boolean = synchronized(lock) { !disposed && active && generation == gen }

    @SuppressLint("MissingPermission")
    fun start(view: TextureView, texture: SurfaceTexture, width: Int, height: Int) {
        val gen: Int; val bgHandler: Handler
        synchronized(lock) {
            if (disposed) return
            gen = ++generation; active = true; pendingQuit = false
            val existing = handler
            if (existing != null && thread?.isAlive == true) {
                bgHandler = existing
            } else {
                val bg = HandlerThread("qr-camera").apply { start() }
                bgHandler = Handler(bg.looper)
                thread = bg; handler = bgHandler
            }
        }
        bgHandler.post { openOnBg(gen, view, texture, width, height, bgHandler) }
    }

    fun updateTransform(view: TextureView, width: Int, height: Int) {
        val size = previewSize ?: return
        if (width <= 0 || height <= 0) return
        val rotation = view.display?.rotation ?: Surface.ROTATION_0
        view.setTransform(computePreviewTransform(width, height, size.width, size.height, sensorOrientation, rotation))
    }

    fun pause() {
        val bgHandler: Handler?; val bgThread: HandlerThread?
        synchronized(lock) {
            active = false; ++generation
            bgHandler = handler; bgThread = thread
        }
        if (bgHandler == null || bgThread == null) return
        if (Thread.currentThread() === bgThread) { releaseOnBg(); return }
        val latch = CountDownLatch(1)
        if (bgHandler.post { releaseOnBg(); latch.countDown() }) {
            runCatching { latch.await(250, TimeUnit.MILLISECONDS) }
        }
    }

    fun dispose() {
        val bgHandler: Handler?; val bgThread: HandlerThread?
        synchronized(lock) {
            if (disposed) return
            disposed = true; active = false; ++generation
            bgHandler = handler; bgThread = thread
        }
        if (bgThread == null) return
        if (Thread.currentThread() === bgThread) { releaseOnBg(); finishDisposeOnBg(bgThread); return }
        if (bgHandler?.post { releaseOnBg(); finishDisposeOnBg(bgThread) } != true) {
            releaseOnBg()
            synchronized(lock) { if (thread === bgThread) { handler = null; thread = null } }
            runCatching { bgThread.quitSafely() }
        }
    }

    private fun finishDisposeOnBg(bgThread: HandlerThread) {
        val quitNow = synchronized(lock) {
            if (openingCount > 0) { pendingQuit = true; false }
            else { if (thread === bgThread) { handler = null; thread = null }; true }
        }
        if (quitNow) runCatching { bgThread.quitSafely() }
    }

    private fun onOpenFinished() {
        val bgThread = synchronized(lock) {
            if (openingCount > 0) openingCount--
            if (!pendingQuit || openingCount > 0) return
            pendingQuit = false
            val t = thread; handler = null; thread = null; t
        }
        runCatching { bgThread?.quitSafely() }
    }

    @SuppressLint("MissingPermission")
    private fun openOnBg(gen: Int, view: TextureView, texture: SurfaceTexture, width: Int, height: Int, bgHandler: Handler) {
        releaseOnBg()
        if (!isCurrent(gen)) return
        val setup = runCatching {
            val manager = context.getSystemService(CameraManager::class.java) ?: error("Camera unavailable.")
            val cameraId = selectCameraId(manager) ?: error("No camera found on this device.")
            sensorOrientation = manager.getCameraCharacteristics(cameraId).get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 90
            val size = selectSize(manager, cameraId).also { previewSize = it }
            texture.setDefaultBufferSize(size.width, size.height)
            val imgReader = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2).also {
                it.setOnImageAvailableListener(::processFrame, bgHandler)
            }
            Triple(manager, cameraId, Pair(imgReader, Surface(texture)))
        }
        val (manager, cameraId, surfaces) = setup.getOrElse {
            releaseOnBg(); reportErrorIfCurrent(gen, "Camera could not be opened."); return
        }
        val (imgReader, surface) = surfaces
        reader = imgReader; previewSurface = surface
        ContextCompat.getMainExecutor(context).execute { if (isCurrent(gen)) updateTransform(view, width, height) }
        synchronized(lock) {
            if (disposed || !active || generation != gen) { releaseIfOwned(imgReader, surface); return }
            openingCount++
        }
        runCatching {
            manager.openCamera(
                cameraId,
                object : CameraDevice.StateCallback() {
                    override fun onOpened(device: CameraDevice) {
                        val stale = synchronized(lock) {
                            if (disposed || !active || generation != gen) true
                            else { camera = device; false }
                        }
                        if (stale) {
                            runCatching { device.close() }
                            releaseIfOwned(imgReader, surface)
                            onOpenFinished()
                            return
                        }
                        onOpenFinished()
                        openPreview(gen, device, surface, imgReader.surface, bgHandler)
                    }
                    override fun onDisconnected(device: CameraDevice) {
                        runCatching { device.close() }
                        if (camera === device) camera = null
                        releaseIfOwned(imgReader, surface)
                        onOpenFinished()
                    }
                    override fun onError(device: CameraDevice, error: Int) {
                        runCatching { device.close() }
                        if (camera === device) camera = null
                        releaseIfOwned(imgReader, surface)
                        onOpenFinished()
                        reportErrorIfCurrent(gen, "Camera could not be opened.")
                    }
                },
                bgHandler,
            )
        }.onFailure {
            releaseIfOwned(imgReader, surface)
            onOpenFinished()
            reportErrorIfCurrent(gen, "Camera could not be opened.")
        }
    }

    private fun openPreview(gen: Int, device: CameraDevice, preview: Surface, analysis: Surface, bgHandler: Handler) {
        if (!isCurrent(gen)) { releaseOnBg(); return }
        runCatching {
            val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                addTarget(preview); addTarget(analysis)
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
            }
            @Suppress("DEPRECATION")
            device.createCaptureSession(
                listOf(preview, analysis),
                object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(session: CameraCaptureSession) {
                        if (!isCurrent(gen)) { runCatching { session.close() }; return }
                        captureSession = session
                        runCatching { session.setRepeatingRequest(request.build(), null, bgHandler) }
                            .onFailure { releaseOnBg(); reportErrorIfCurrent(gen, "Camera preview failed.") }
                    }
                    override fun onConfigureFailed(session: CameraCaptureSession) {
                        releaseOnBg(); reportErrorIfCurrent(gen, "Camera preview failed.")
                    }
                },
                bgHandler,
            )
        }.onFailure { releaseOnBg(); reportErrorIfCurrent(gen, "Camera preview failed.") }
    }

    private fun processFrame(imgReader: ImageReader) {
        val image = runCatching { imgReader.acquireLatestImage() }.getOrNull() ?: return
        try {
            val now = SystemClock.elapsedRealtime()
            if (disposed || !active || now - lastDecodeMs < QR_DECODE_INTERVAL_MS) return
            lastDecodeMs = now
            val text = decodeQrFromYuv(extractYPlane(image), image.width, image.height) ?: return
            ContextCompat.getMainExecutor(context).execute { if (!disposed && active) onDecoded(text) }
        } finally { runCatching { image.close() } }
    }

    private fun releaseIfOwned(imgReader: ImageReader, surface: Surface) {
        if (reader === imgReader) { runCatching { imgReader.close() }; reader = null }
        if (previewSurface === surface) { runCatching { surface.release() }; previewSurface = null }
    }

    private fun releaseOnBg() {
        runCatching { captureSession?.close() }; captureSession = null
        runCatching { camera?.close() }; camera = null
        runCatching { reader?.close() }; reader = null
        runCatching { previewSurface?.release() }; previewSurface = null
    }

    private fun reportErrorIfCurrent(gen: Int, message: String) {
        if (!isCurrent(gen)) return
        ContextCompat.getMainExecutor(context).execute { if (!disposed) onError(message) }
    }
}
