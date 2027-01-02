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
import android.util.Range
import android.view.Display
import android.view.Surface
import com.zogmate.app.Local
import com.zogmate.core.Native

/** Les images que le téléphone montre aux autres, jusqu'à [close]. */
abstract class Capture : AutoCloseable {
    protected val handler = images
    protected var closed = false
        private set

    /** Sur le fil des images, pour qu'aucune ne soit en cours. */
    override fun close() {
        handler.post {
            if (!closed) {
                closed = true
                runCatching(::release).onFailure { Log.w("Zogmate", "capture", it) }
                Native.blank()
            }
        }
    }

    /** La qualité a changé. */
    fun refit() {
        handler.post {
            if (!closed) runCatching(::resize).onFailure { Log.w("Zogmate", "qualité du partage", it) }
        }
    }

    protected abstract fun release()
    protected abstract fun resize()

    /** Le temps entre deux images ; un peu moins que promis, pour ne pas en sauter une sur deux. */
    protected val gap get() = 900L / Local.prefs.value.pace

    private companion object {
        /**
         * Un seul fil, qui ne finit jamais. L'ancienne image est fermée avant que la suivante
         * s'ouvre, et une caméra peut encore répondre après sa fermeture sans tomber sur un fil mort.
         */
        val images by lazy { Handler(HandlerThread("zog-images").apply { start() }.looper) }
    }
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
            if (id == Display.DEFAULT_DISPLAY && !closed) runCatching(::fit).onFailure { Log.w("Zogmate", "rotation", it) }
        }

        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit
    }

    private val drain = Runnable { take() }

    init {
        projection.registerCallback(object : MediaProjection.Callback() {
            /** Arrêté depuis le système, ou l'écran s'est verrouillé (Android 15). */
            override fun onStop() {
                if (!closed) lost()
            }
        }, handler)
        handler.post {
            if (!closed) runCatching(::fit).onFailure {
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
        // La qualité choisie est celle du petit côté. Des nombres pairs pour la vidéo.
        val scale = minOf(1f, Local.prefs.value.sharp.toFloat() / minOf(real.widthPixels, real.heightPixels))
        val now = ((real.widthPixels * scale).toInt() and 1.inv()) to ((real.heightPixels * scale).toInt() and 1.inv())
        if (now == size) return
        size = now
        val old = reader
        val new = ImageReader.newInstance(now.first, now.second, PixelFormat.RGBA_8888, 3)
        new.setOnImageAvailableListener({
            // Pas plus d'images que demandé, sans jamais perdre la dernière.
            handler.removeCallbacks(drain)
            handler.postDelayed(drain, (last + gap - SystemClock.uptimeMillis()).coerceAtLeast(0))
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

    override fun resize() = fit()

    override fun release() {
        displays.unregisterDisplayListener(turning)
        handler.removeCallbacks(drain)
        screen?.release()
        reader?.close()
        projection.stop()
    }
}

/** Une caméra du téléphone. L'image est redressée ; personne ne la voit en miroir. */
class CameraCapture(private val context: Context, private val front: Boolean, private val lost: () -> Unit) : Capture() {
    private val cameras = context.getSystemService(CameraManager::class.java)
    private var device: CameraDevice? = null
    private var reader: ImageReader? = null
    private var shot: CameraCaptureSession? = null

    /** Les images par seconde à demander, au-delà des trente habituelles. */
    private var quick: Range<Int>? = null

    /** Combien de fois elle a refusé de s'ouvrir, sans une seule image entre-temps. */
    private var refusals = 0

    /** Change à chaque ouverture : ce qu'une caméra d'avant répond encore ne compte plus. */
    private var turn = 0

    init {
        handler.post(::start)
    }

    private fun start() {
        if (closed) return
        val mine = ++turn
        runCatching { open(front, mine) }.onFailure {
            Log.w("Zogmate", "caméra", it)
            again(mine)
        }
    }

    /** Beaucoup de téléphones refusent une caméra juste après avoir fermé l'autre : on insiste un peu. */
    private fun again(mine: Int) {
        if (closed || mine != turn) return
        shut()
        if (++refusals > 5) lost() else handler.postDelayed(::start, 400)
    }

    // La permission est demandée avant d'arriver ici ; sans elle, `open` échoue proprement.
    @SuppressLint("MissingPermission")
    private fun open(front: Boolean, mine: Int) {
        val wanted = if (front) CameraCharacteristics.LENS_FACING_FRONT else CameraCharacteristics.LENS_FACING_BACK
        fun about(id: String) = cameras.getCameraCharacteristics(id)
        val id = cameras.cameraIdList.let { all -> all.find { about(it).get(CameraCharacteristics.LENS_FACING) == wanted } ?: all.first() }
        val about = about(id)
        val facing = about.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_FRONT
        val sensor = about.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
        val sizes = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
        // Au-delà, une caméra donne des photos, trop lourdes pour se suivre.
        val sharp = Local.prefs.value.sharp.coerceAtMost(1440)
        // Sans le demander, beaucoup de caméras s'arrêtent à trente images.
        val pace = Local.prefs.value.pace
        quick = if (pace <= 30) null else about.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)
            ?.filter { it.upper in 31..pace }?.maxWithOrNull(compareBy({ it.upper }, { -it.lower }))
        val size = sizes.filter { minOf(it.width, it.height) <= sharp && maxOf(it.width, it.height) <= sharp * 16 / 9 + 1 }
            .maxByOrNull { it.width * it.height } ?: sizes.minBy { it.width * it.height }
        val images = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2)
        reader = images
        var last = 0L
        images.setOnImageAvailableListener({ r ->
            val image = runCatching { r.acquireLatestImage() }.getOrNull() ?: return@setOnImageAvailableListener
            image.use {
                val now = SystemClock.uptimeMillis()
                if (closed || now - last < gap) return@use
                last = now
                refusals = 0
                val held = when (context.display().rotation) {
                    Surface.ROTATION_90 -> 90
                    Surface.ROTATION_180 -> 180
                    Surface.ROTATION_270 -> 270
                    else -> 0
                }
                val quarter = (if (facing) sensor + held else sensor - held + 360) % 360 / 90
                val (y, u, v) = it.planes
                Native.camera(y.buffer, u.buffer, v.buffer, intArrayOf(y.rowStride, u.rowStride, u.pixelStride), it.width, it.height, quarter)
            }
        }, handler)
        cameras.openCamera(id, object : CameraDevice.StateCallback() {
            override fun onOpened(camera: CameraDevice) {
                if (closed || mine != turn) return camera.close()
                device = camera
                runCatching { film(camera, images, mine) }.onFailure {
                    Log.w("Zogmate", "caméra", it)
                    again(mine)
                }
            }

            /** Une autre app l'a prise. */
            override fun onDisconnected(camera: CameraDevice) = drop(camera)

            override fun onError(camera: CameraDevice, error: Int) {
                Log.w("Zogmate", "caméra : erreur $error")
                drop(camera)
            }

            private fun drop(camera: CameraDevice) {
                camera.close()
                again(mine)
            }
        }, handler)
    }

    private fun film(camera: CameraDevice, images: ImageReader, mine: Int) {
        val asked = camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply {
            addTarget(images.surface)
            set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
            quick?.let { set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, it) }
        }
        @Suppress("DEPRECATION")
        camera.createCaptureSession(listOf(images.surface), object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                if (closed || mine != turn) return
                shot = session
                runCatching { session.setRepeatingRequest(asked.build(), null, handler) }.onFailure { again(mine) }
            }

            override fun onConfigureFailed(session: CameraCaptureSession) = again(mine)
        }, handler)
    }

    override fun resize() {
        refusals = 0
        shut()
        start()
    }

    private fun shut() {
        // Plus d'image en route avant de fermer sa toile.
        shot?.let { runCatching(it::stopRepeating) }
        shot = null
        device?.close()
        device = null
        reader?.close()
        reader = null
    }

    override fun release() = shut()
}
