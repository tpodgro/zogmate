package com.zogmate.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.Typeface
import android.net.Uri
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import com.google.zxing.qrcode.encoder.Encoder
import com.zogmate.app.State
import com.zogmate.model.tr
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put

/** Une photo plus grande se réduit : le QR code s'y lit aussi bien. */
private const val PHOTO = 1600

/** Le code de secours d'une image enregistrée ou d'une photo, ou rien. */
fun rescueImage(bitmap: Bitmap): String? {
    val k = PHOTO.toFloat() / maxOf(bitmap.width, bitmap.height)
    val small = if (k < 1) Bitmap.createScaledBitmap(bitmap, (bitmap.width * k).toInt().coerceAtLeast(1), (bitmap.height * k).toInt().coerceAtLeast(1), true) else bitmap
    val pixels = IntArray(small.width * small.height)
    small.getPixels(pixels, 0, small.width, 0, 0, small.width, small.height)
    return readQr(RGBLuminanceSource(small.width, small.height, pixels))?.let(::rescueIn)
}

private fun readImage(context: Context, uri: Uri): Bitmap? = runCatching {
    fun <T> open(read: (java.io.InputStream) -> T) = context.contentResolver.openInputStream(uri)!!.use(read)
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    open { BitmapFactory.decodeStream(it, null, size) }
    // Une photo de téléphone entière ne tiendrait pas toujours en mémoire.
    val how = BitmapFactory.Options().apply { inSampleSize = (maxOf(size.outWidth, size.outHeight) / PHOTO).coerceAtLeast(1) }
    open { BitmapFactory.decodeStream(it, null, how) }
}.getOrNull()

/** Choisir l'image d'un code de secours ; `found` reçoit ce code. */
@Composable
fun openRescue(found: (String) -> Unit): () -> Unit {
    val context = LocalContext.current
    val store = LocalStore.current
    val scope = rememberCoroutineScope()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) scope.launch {
            val image = withContext(Dispatchers.IO) { readImage(context, uri) }
            val code = image?.let { withContext(Dispatchers.Default) { rescueImage(it) } }
            when {
                image == null -> store.toast(tr("Cette image est illisible."), error = true)
                code == null -> store.toast(tr("Pas de code de secours lisible sur cette image. Tape plutôt ses lettres."), error = true)
                else -> found(code)
            }
        }
    }
    return { pick.launch("image/*") }
}

/** L'image à garder : le code en lettres et son QR code, noir sur blanc pour s'imprimer et se relire. */
fun rescueSheet(name: String, code: String): Bitmap {
    val (w, h) = 1520 to 880
    val image = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val canvas = android.graphics.Canvas(image)
    canvas.drawColor(android.graphics.Color.WHITE)
    val grid = Encoder.encode(code, ErrorCorrectionLevel.M).matrix
    val cell = 560 / grid.width
    val side = cell * grid.width
    val (left, top) = (w - side - 70) to (h - side) / 2
    val ink = Paint().apply { color = android.graphics.Color.BLACK }
    for (y in 0 until grid.height) for (x in 0 until grid.width) if (grid.get(x, y).toInt() == 1) {
        canvas.drawRect((left + x * cell).toFloat(), (top + y * cell).toFloat(), (left + (x + 1) * cell).toFloat(), (top + (y + 1) * cell).toFloat(), ink)
    }
    var y = 64f
    fun write(text: String, size: Float, face: Typeface = Typeface.DEFAULT, after: Float = 24f) {
        val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.BLACK; textSize = size; typeface = face }
        @Suppress("DEPRECATION") // Le remplaçant demande Android 6, et celui-ci marche partout.
        val lines = StaticLayout(text, paint, left - 64 - 70, Layout.Alignment.ALIGN_NORMAL, 1.1f, 0f, false)
        canvas.save()
        canvas.translate(64f, y)
        lines.draw(canvas)
        canvas.restore()
        y += lines.height + after
    }
    write(tr("Code de secours Zogmate"), 50f, Typeface.DEFAULT_BOLD)
    write(name, 34f)
    // En deux lignes : il se recopie mieux.
    write(code.take(14), 60f, Typeface.MONOSPACE, 4f)
    write(code.drop(15), 60f, Typeface.MONOSPACE, 34f)
    write(tr("Pour retrouver ton compte : au premier lancement de Zogmate, choisis « J'ai déjà Zogmate », puis tape ce code ou ouvre cette image."), 29f)
    write(tr("Ce code donne accès à ton compte. Ne le donne à personne : Zogmate ne te le demandera jamais."), 29f)
    return image
}

/** Le code qui rend mon compte quand il ne me reste aucun appareil : le créer, le noter, le changer. */
@Composable
fun RescueSection(state: State) {
    val store = LocalStore.current
    val scope = rememberCoroutineScope()
    val a = state.account
    val replaced = a.rescue.isNotEmpty() && a.rescue == state.spoiled
    val has = a.rescue.isNotEmpty() && !replaced
    var busy by remember { mutableStateOf(false) }
    var shown by rememberSaveable { mutableStateOf(false) }
    /** À confirmer : changer le code, ou le supprimer. */
    var sure by rememberSaveable { mutableStateOf("") }
    fun make() {
        if (busy) return
        busy = true
        scope.launch {
            if (store.rescueNew()) shown = true
            busy = false
        }
    }
    Section(tr("Code de secours")) {
        Dim(
            tr("Il rend ton compte si tu perds ton PC et ton téléphone : ton tag, tes rôles, tes amis, tes favoris et tes Sparks. Zogmate en garde une copie chiffrée, que seul ce code peut ouvrir."),
            Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
        )
        val (text, ink) = when {
            replaced -> tr("Ce code a été changé ou supprimé depuis un autre de tes appareils.") to pal.red
            has && a.backedUp -> tr("Tu as un code de secours. Sa copie se met à jour toute seule.") to pal.greenText
            has -> tr("Ton code est créé, mais tu ne l'as pas encore noté. Affiche-le et garde-le ailleurs que sur ce téléphone.") to pal.red
            !a.backedUp -> tr("Pas encore sauvegardé. Si ton téléphone tombe en panne, personne ne peut te rendre ton tag, tes rôles, tes amis et tes Sparks.") to pal.red
            else -> "" to pal.dim
        }
        if (text.isNotEmpty()) Txt(text, Modifier.padding(horizontal = 12.dp, vertical = 4.dp), Type.small, ink)
        if (!has) Button(if (busy) tr("Un instant…") else tr("Créer mon code de secours"), ::make, Modifier.fillMaxWidth().padding(10.dp), icon = Icon.Key, main = true, enabled = !busy)
        else {
            Item(tr("Voir mon code"), icon = Icon.Eye, enabled = !busy, onClick = { shown = true })
            Item(tr("Le changer"), sub = tr("L'ancien ne marchera plus"), icon = Icon.Refresh, enabled = !busy, onClick = { sure = "new" })
            Item(tr("Le supprimer"), icon = Icon.Delete, danger = true, enabled = !busy, onClick = { sure = "drop" })
        }
    }
    if (shown && has) RescueCode(state, a.rescue) { shown = false }
    val no = tr("Ton code actuel ne marchera plus, même s'il est noté quelque part.")
    if (sure == "new") Confirm(tr("Changer ton code de secours ?"), no, tr("Changer le code"), { sure = "" }, ::make)
    if (sure == "drop") Confirm(tr("Supprimer ton code de secours ?"), no, tr("Supprimer le code"), { sure = "" }) {
        busy = true
        scope.launch {
            if (store.rescueDrop()) store.toast(tr("Code supprimé : il n'ouvre plus rien."))
            busy = false
        }
    }
}

/** Le code, et de quoi le garder ailleurs. */
@Composable
private fun RescueCode(state: State, code: String, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    Sheet(close) {
        SheetTitle(tr("Ton code de secours"), tr("Note-le, ou range son image ailleurs que sur ce téléphone : une clé USB, un autre appareil, une feuille de papier."))
        Box(Modifier.fillMaxWidth().padding(vertical = 8.dp), Alignment.Center) { QrCode(code, 208.dp, tr("QR code de ton code de secours")) }
        // En deux lignes : il se recopie mieux.
        Txt(code.take(14) + "\n" + code.drop(15), Modifier.fillMaxWidth(), Type.head, pal.strong, align = TextAlign.Center)
        Dim(tr("Ce code donne accès à ton compte. Ne le donne à personne : Zogmate ne te le demandera jamais."), Modifier.fillMaxWidth().padding(vertical = 10.dp), align = TextAlign.Center)
        Item(tr("Enregistrer l'image"), sub = tr("Dans tes téléchargements"), icon = Icon.Download, onClick = {
            store.scope.launch {
                val file = File(context.cacheDir, "secours.png")
                val name = "${state.account.nickname}#${state.me.tag}"
                val ok = withContext(Dispatchers.IO) { runCatching { file.outputStream().use { rescueSheet(name, code).compress(Bitmap.CompressFormat.PNG, 100, it) } }.isSuccess }
                if (!ok) return@launch store.toast(tr("L'image n'a pas pu être enregistrée."), error = true)
                hands.saveFile(file, tr("code-de-secours-zogmate.png"), "image/png")
                // Le temps qu'elle soit copiée : elle ne reste pas dans l'app.
                delay(15_000)
                file.delete()
            }
        })
        Item(tr("Copier"), icon = Icon.Copy, onClick = { clipboard.setText(AnnotatedString(code)); store.toast(tr("Copié.")) })
        Actions {
            Button(tr("Fermer"), close)
            Button(tr("C'est noté"), { store.patch { put("backed_up", true) }; close() }, icon = Icon.Check, main = true)
        }
    }
}
