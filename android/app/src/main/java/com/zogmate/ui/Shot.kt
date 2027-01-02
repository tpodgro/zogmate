package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.zogmate.model.Rules
import com.zogmate.model.tr
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import kotlin.math.max

/** L'image d'un fichier, tournée comme l'appareil photo la tenait. */
private fun upright(file: File): Bitmap {
    val image = small(file, 1280)
    val turn = runCatching {
        when (ExifInterface(file.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> 0f
        }
    }.getOrDefault(0f)
    if (turn == 0f) return image
    return Bitmap.createBitmap(image, 0, 0, image.width, image.height, Matrix().apply { setRotate(turn) }, true)
}

/** Côté le plus long et qualité à essayer, jusqu'à tenir dans le poids permis. */
private val SIZES = listOf(2560 to 82, 1920 to 80, 1600 to 70, 1280 to 60, 960 to 45)

/** Réduit une capture au poids permis. Rien de ce que le fichier disait d'autre (lieu, appareil) ne reste. */
fun lightJpeg(image: Bitmap): ByteArray? {
    for ((side, quality) in SIZES) {
        val k = (side.toDouble() / max(image.width, image.height)).coerceAtMost(1.0)
        val w = max(1, (image.width * k).toInt())
        val h = max(1, (image.height * k).toInt())
        // Un fond noir : le JPEG n'a pas de transparence.
        val flat = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        Canvas(flat).apply {
            drawColor(Color.BLACK)
            drawBitmap(Bitmap.createScaledBitmap(image, w, h, true), 0f, 0f, null)
        }
        val out = ByteArrayOutputStream()
        flat.compress(Bitmap.CompressFormat.JPEG, quality, out)
        if (out.size() <= Rules.PICTURE_MAX) return out.toByteArray()
    }
    return null
}

/** Une capture à joindre : le JPEG qui part, et son aperçu. */
class Shot(private val scope: CoroutineScope) {
    var jpeg by mutableStateOf<ByteArray?>(null)
        private set
    var view by mutableStateOf<Bitmap?>(null)
        private set
    var busy by mutableStateOf(false)
        private set
    var choose: () -> Unit = {}

    fun drop() {
        jpeg = null
        view = null
    }

    fun take(open: () -> Bitmap, failed: () -> Unit) {
        busy = true
        scope.launch {
            val made = withContext(Dispatchers.IO) { runCatching { open().let { it to lightJpeg(it)!! } }.getOrNull() }
            busy = false
            if (made == null) return@launch failed()
            view = made.first
            jpeg = made.second
        }
    }
}

@Composable
fun rememberShot(): Shot {
    val store = LocalStore.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val shot = remember { Shot(scope) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) shot.take({ upright(copyIn(context, uri)) }) { store.toast(tr("Cette image ne s'ouvre pas."), error = true) }
    }
    shot.choose = { launcher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
    return shot
}

/** La capture jointe, ou de quoi en joindre une. */
@Composable
fun ShotPick(shot: Shot, ready: Boolean) = Column(Modifier.padding(top = 10.dp)) {
    val view = shot.view
    when {
        shot.busy -> Dim(tr("Je prépare l'image…"), Modifier.padding(12.dp))
        view != null -> {
            Image(remember(view) { view.asImageBitmap() }, tr("Capture jointe"), Modifier.heightIn(max = 220.dp).clip(Round))
            Dim(tr("Vérifie que la capture ne montre rien de privé, à toi ou à tes amis."), Modifier.padding(vertical = 8.dp))
            Button(tr("Retirer"), { shot.drop() }, icon = Icon.Close, enabled = ready)
        }
        else -> Button(tr("Joindre une capture"), { shot.choose() }, icon = Icon.Image, enabled = ready)
    }
}
