package com.zogmate.service

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.graphics.PixelFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.DisplayMetrics
import android.util.Log
import android.view.Display
import android.view.Surface
import com.zogmate.core.Native

/** Les images que le téléphone montre aux autres, jusqu'à [close]. */
abstract class Capture : AutoCloseable {
    private val thread = HandlerThread("zog-images").apply { start() }
    protected val handler = Handler(thread.looper)
    private var closed = false

    /** Sur le fil des images, pour qu'aucune ne soit en cours. */
    override fun close() {
        handler.post {
            if (!closed) {
                closed = true
                runCatching(::release).onFailure { Log.w("Zogmate", "capture", it) }
                Native.blank()
            }
            thread.quitSafely()
        }
    }

    protected abstract fun release()
}

private fun Context.display(): Display = getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY)

/** L'écran entier du téléphone. Il suit sa rotation. */
class ScreenCapture(private val context: Context, private val projection: MediaProjection, private val lost: () -> Unit) : Capture() {
    private var reader: ImageReader? = null
    private var screen: VirtualDisplay? = null
    private var size = 0 to 0
    private var last = 0L
    private val displays = context.getSystemService(DisplayManager::class.java)

    private val turning = object : DisplayManager.DisplayListener {
        override fun onDisplayChanged(id: Int) {
            if (id == Display.DEFAULT_DISPLAY) fit()
        }

        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit
    }

    private val drain = Runnable { take() }

    init {
        projection.registerCallback(object : MediaProjection.Callback() {
            /** Arrêté depuis le système, ou l'écran s'est verrouillé (Android 15). */
            override fun onStop() = lost()
        }, handler)
        handler.post {
            runCatching(::fit).onFailure {
                Log.w("Zogmate", "partage de l'écran", it)
                lost()
            }
        }
        displays.registerDisplayListener(turning, handler)
    }

    private fun fit() {
        val real = DisplayMetrics()
        @Suppress("DEPRECATION")
        context.display().getRealMetrics(real)
        // Le petit côté à 720 : lisible, et n'importe quel téléphone suit. Des nombres pairs pour la vidéo.
        val scale = minOf(1f, 720f / minOf(real.widthPixels, real.heightPixels))
        val now = ((real.widthPixels * scale).toInt() and 1.inv()) to ((real.heightPixels * scale).toInt() and 1.inv())
        if (now == size) return
        size = now
        val old = reader
        val new = ImageReader.newInstance(now.first, now.second, PixelFormat.RGBA_8888, 3)
        new.setOnImageAvailableListener({
            // Une vingtaine d'images par seconde suffit, sans jamais perdre la dernière.
            handler.removeCallbacks(drain)
            handler.postDelayed(drain, (last + 45 - SystemClock.uptimeMillis()).coerceAtLeast(0))
        }, handler)
        reader = new
        val shown = screen
        if (shown == null) {
            screen = projection.createVirtualDisplay(
                "Zogmate", now.first, now.second, real.densityDpi, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, new.surface, null, handler,
            )
        } else {
            // Une projection ne sert qu'une fois : on garde l'écran, on change sa toile.
            shown.resize(now.first, now.second, real.densityDpi)
            shown.surface = new.surface
        }
        old?.close()
    }

    private fun take() {
        last = SystemClock.uptimeMillis()
        val image = runCatching { reader?.acquireLatestImage() }.getOrNull() ?: return
        image.use { it.planes[0].run { Native.screen(buffer, it.width, it.height, rowStride) } }
    }

    override fun release() {
        displays.unregisterDisplayListener(turning)
        handler.removeCallbacks(drain)
        screen?.release()
        reader?.close()
        projection.stop()
    }
}

/** Une caméra du téléphone. L'image est redressée ; personne ne la voit en miroir. */
class CameraCapture(private val context: Context, front: Boolean, private val lost: () -> Unit) : Capture() {
    private val cameras = context.getSystemService(CameraManager::class.java)
    private var device: CameraDevice? = null
    private var reader: ImageReader? = null
    private var gone = false

    init {
        handler.post {
            runCatching { open(front) }.onFailure {
                Log.w("Zogmate", "caméra", it)
                lost()
            }
        }
    }

    // La permission est demandée avant d'arriver ici ; sans elle, `open` échoue proprement.
    @SuppressLint("MissingPermission")
    private fun open(front: Boolean) {
        val wanted = if (front) CameraCharacteristics.LENS_FACING_FRONT else CameraCharacteristics.LENS_FACING_BACK
        fun about(id: String) = cameras.getCameraCharacteristics(id)
        val id = cameras.cameraIdList.let { all -> all.find { about(it).get(CameraCharacteristics.LENS_FACING) == wanted } ?: all.first() }
        val about = about(id)
        val facing = about.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_FRONT
        val sensor = about.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
        val sizes = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
        val size = sizes.filter { it.width <= 1280 && it.height <= 960 }.maxByOrNull { it.width * it.height } ?: sizes.minBy { it.width * it.height }
        val images = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2)
        reader = images
        var last = 0L
        images.setOnImageAvailableListener({ r ->
            val image = runCatching { r.acquireLatestImage() }.getOrNull() ?: return@setOnImageAvailableListener
            image.use {
                val now = SystemClock.uptimeMillis()
                if (now - last < 45) return@use
                last = now
                val held = when (context.display().rotation) {
                    Surface.ROTATION_90 -> 90
                    Surface.ROTATION_180 -> 180
                    Surface.ROTATION_270 -> 270
                    else -> 0
                }
                val turn = (if (facing) sensor + held else sensor - held + 360) % 360 / 90
                val (y, u, v) = it.planes
                Native.camera(y.buffer, u.buffer, v.buffer, intArrayOf(y.rowStride, u.rowStride, u.pixelStride), it.width, it.height, turn)
            }
        }, handler)
        cameras.openCamera(id, object : CameraDevice.StateCallback() {
            override fun onOpened(camera: CameraDevice) {
                if (gone) return camera.close()
                device = camera
                runCatching { film(camera, images) }.onFailure { fail(camera) }
            }

            /** Une autre app l'a prise. */
            override fun onDisconnected(camera: CameraDevice) = fail(camera)
            override fun onError(camera: CameraDevice, error: Int) = fail(camera)
        }, handler)
    }

    private fun fail(camera: CameraDevice) {
        camera.close()
        if (!gone) lost()
    }

    private fun film(camera: CameraDevice, images: ImageReader) {
        val asked = camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply {
            addTarget(images.surface)
            set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
        }
        @Suppress("DEPRECATION")
        camera.createCaptureSession(listOf(images.surface), object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                if (!gone) runCatching { session.setRepeatingRequest(asked.build(), null, handler) }.onFailure { fail(camera) }
            }

            override fun onConfigureFailed(session: CameraCaptureSession) = fail(camera)
        }, handler)
    }

    override fun release() {
        gone = true
        device?.close()
        reader?.close()
    }
}
