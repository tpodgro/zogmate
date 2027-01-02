package com.zogmate.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import com.google.zxing.qrcode.encoder.Encoder
import com.zogmate.model.tr
import com.zogmate.service.granted
import java.util.concurrent.Executors

/** Ce que contient le QR code d'un appareil : une page du site, qui sait aussi ouvrir l'app. */
fun deviceLink(code: String) = "https://zogmate.com/appareil/#$code"

private val DEVICE = Regex("^(?:https://zogmate\\.com/appareil/?#|zogmate://appareil/)([0-9A-Za-z-]{20,24})/?$")

/** Le code d'un lien d'appareil, ou rien si ce n'en est pas un. */
fun deviceCode(link: String): String? = DEVICE.find(link.trim())?.groupValues?.get(1)?.let(::codeIn)?.takeIf { it.length == CODE_LENGTH }

private val PC = Regex("^https://zogmate\\.com/appareil/#PC-[0-9A-HJKMNP-TV-Z]{52}$")

/** Le QR code d'un PC qui attend un compte. Le cœur revérifie la clé qu'il porte. */
fun pcLink(text: String): String? = text.trim().takeIf(PC::matches)

/** Lit un QR code, clair sur sombre ou l'inverse. */
fun readQr(image: LuminanceSource): String? {
    val hints = mapOf(DecodeHintType.TRY_HARDER to true, DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE))
    for (source in listOf(image, image.invert())) try {
        return QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source)), hints).text
    } catch (_: ReaderException) {
        // Rien ici : l'image suivante arrive.
    }
    return null
}

/** Un QR code, toujours sombre sur blanc avec sa marge : c'est ce que lisent tous les téléphones. */
@Composable
fun QrCode(text: String, size: Dp, label: String) {
    val grid = remember(text) { Encoder.encode(text, ErrorCorrectionLevel.M).matrix }
    Canvas(Modifier.size(size).clip(Round).background(Color.White).semantics { contentDescription = label }) {
        // Des cases en pixels entiers : aucun trait clair ne passe entre deux.
        val cell = kotlin.math.floor(this.size.width / (grid.width + 8))
        val edge = kotlin.math.floor((this.size.width - cell * grid.width) / 2)
        for (y in 0 until grid.height) for (x in 0 until grid.width) if (grid.get(x, y).toInt() == 1) {
            drawRect(Color(0xff141518), Offset(edge + x * cell, edge + y * cell), Size(cell, cell))
        }
    }
}

/** Ce téléphone a de quoi scanner. */
@Composable
fun canScan(): Boolean {
    val context = LocalContext.current
    return remember { context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) }
}

/** L'appareil photo en grand, jusqu'à lire ce que `read` reconnaît. `typed` : on peut aussi taper un code. */
@Composable
fun Scanner(close: () -> Unit, read: (String) -> String? = { deviceCode(it) ?: rescueIn(it) }, aim: String = tr("Vise le QR code affiché sur ton autre appareil."), typed: Boolean = true, found: (String) -> Unit) {
    val context = LocalContext.current
    var allowed by remember { mutableStateOf(context.granted(Manifest.permission.CAMERA)) }
    var refused by remember { mutableStateOf(false) }
    val asking = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        allowed = ok
        refused = !ok
    }
    LaunchedEffect(Unit) { if (!allowed) asking.launch(Manifest.permission.CAMERA) }
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            var wrong by remember { mutableStateOf("") }
            // Deux images de suite peuvent lire le même code : la première suffit.
            var done by remember { mutableStateOf(false) }
            var broken by remember { mutableStateOf(false) }
            if (allowed) Eye({ broken = true }) { text ->
                val code = read(text)
                when {
                    done -> {}
                    code == null -> wrong = when {
                        pcLink(text) != null -> tr("Ce QR code sert à connecter un PC : va dans Toi, Mes appareils, « Connecter un PC ».")
                        deviceCode(text) != null || rescueIn(text) != null -> tr("Ce QR code sert à reprendre un compte sur ce téléphone. Sur ton PC, choisis « J'ai déjà Zogmate ».")
                        else -> tr("Ce QR code ne vient pas de Zogmate.")
                    }
                    else -> {
                        done = true
                        found(code)
                    }
                }
            }
            if (allowed && !broken) Canvas(Modifier.fillMaxSize().graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)) {
                val side = minOf(size.width, size.height) * 0.68f
                val at = Offset((size.width - side) / 2, (size.height - side) / 2)
                val round = CornerRadius(28.dp.toPx())
                drawRect(Color(0x99000000))
                drawRoundRect(Color.Black, at, Size(side, side), round, blendMode = BlendMode.Clear)
                drawRoundRect(Color.White, at, Size(side, side), round, style = Stroke(3.dp.toPx()))
            }
            Column(Modifier.fillMaxSize().safeDrawingPadding().padding(12.dp), Arrangement.SpaceBetween, Alignment.CenterHorizontally) {
                RoundButton(Icon.Close, tr("Fermer"), close, Modifier.align(Alignment.Start), Color(0xcc141518), Color.White)
                Column(
                    Modifier.widthIn(max = 420.dp).fillMaxWidth().padding(bottom = 24.dp).clip(Big).background(Color(0xe6141518)).padding(18.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally,
                ) {
                    Txt(
                        when {
                            refused -> if (typed) tr("Zogmate a besoin de l'appareil photo pour scanner. Tu peux aussi taper le code.") else tr("Zogmate a besoin de l'appareil photo pour scanner.")
                            broken -> if (typed) tr("L'appareil photo ne s'ouvre pas. Tape le code à la place.") else tr("L'appareil photo ne s'ouvre pas.")
                            wrong.isNotEmpty() -> wrong
                            else -> aim
                        },
                        color = Color.White, align = TextAlign.Center,
                    )
                    if (refused) Button(tr("Ouvrir les réglages"), {
                        close()
                        context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                    })
                }
            }
        }
    }
}

/** L'image de l'appareil photo ; `saw` reçoit chaque QR code lu. */
@Composable
private fun Eye(broken: () -> Unit, saw: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val tell by rememberUpdatedState(saw)
    val fail by rememberUpdatedState(broken)
    val controller = remember { LifecycleCameraController(context) }
    DisposableEffect(owner) {
        val worker = Executors.newSingleThreadExecutor()
        val main = ContextCompat.getMainExecutor(context)
        var on = true
        controller.setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
        controller.imageAnalysisBackpressureStrategy = ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST
        controller.setImageAnalysisAnalyzer(worker) { image ->
            val text = image.use(::look)
            if (text != null) main.execute { if (on) tell(text) }
        }
        controller.initializationFuture.addListener({
            runCatching {
                // Une tablette n'a parfois qu'une caméra devant.
                if (!controller.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) controller.cameraSelector = CameraSelector.DEFAULT_FRONT_CAMERA
                if (on) controller.bindToLifecycle(owner)
            }.onFailure {
                Log.w("Zogmate", "scan", it)
                fail()
            }
        }, main)
        onDispose {
            on = false
            controller.unbind()
            worker.shutdown()
        }
    }
    AndroidView({ PreviewView(it).apply { this.controller = controller } }, Modifier.fillMaxSize())
}

private fun look(image: ImageProxy): String? {
    val plane = image.planes[0]
    val bytes = ByteArray(plane.buffer.remaining()).also(plane.buffer::get)
    // La dernière ligne peut s'arrêter avant la fin de son pas.
    val full = if (bytes.size < plane.rowStride * image.height) bytes.copyOf(plane.rowStride * image.height) else bytes
    return readQr(PlanarYUVLuminanceSource(full, plane.rowStride, image.height, 0, 0, image.width, image.height, false))
}
