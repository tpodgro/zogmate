package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import com.zogmate.app.State
import com.zogmate.app.tagOf
import com.zogmate.model.Banner
import com.zogmate.model.FileInfo
import com.zogmate.model.Server
import com.zogmate.model.Someone
import com.zogmate.model.linkOk
import com.zogmate.model.tr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

// Ce que les réglages d'un serveur et ceux d'un canal ont en commun.

/** Une rubrique. `page` : ce qu'elle montre. */
class DeskTab(val key: String, val icon: Icon, val title: String, val sub: String, val page: @Composable ColumnScope.() -> Unit)

/** Des rubriques, une page à la fois, et de quoi tout enregistrer d'un coup. */
@Composable
fun Desk(
    title: String, groups: List<Pair<String, List<DeskTab>>>, start: String, dirty: Boolean, ready: Boolean, save: () -> Unit, undo: () -> Unit,
    close: () -> Unit, opened: (String) -> Unit = {},
) {
    var at by rememberSaveable { mutableStateOf(start) }
    var leaving by remember { mutableStateOf(false) }
    val tab = groups.flatMap { it.second }.find { it.key == at }
    fun back() {
        if (tab != null && start.isEmpty()) at = "" else if (dirty) leaving = true else close()
    }
    BackHandler(onBack = ::back)
    Column(Modifier.imePadding()) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundButton(Icon.Back, tr("Revenir"), ::back)
            Column(Modifier.weight(1f).padding(start = 4.dp, end = 12.dp)) {
                Txt(tab?.title ?: title, Modifier.semantics { heading() }, Type.head, pal.strong, lines = 1)
                if (tab != null) Dim(title, lines = 1)
            }
        }
        // Chaque rubrique commence en haut.
        androidx.compose.runtime.key(at) {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 6.dp)) {
                if (tab != null) tab.page(this)
                else for ((name, tabs) in groups) if (tabs.isNotEmpty()) Section(name) {
                    for (t in tabs) Item(t.title, sub = t.sub, icon = t.icon, onClick = { at = t.key; opened(t.key) }, after = { Glyph(Icon.Next) })
                }
            }
        }
        AnimatedVisibility(dirty) {
            Row(
                Modifier.fillMaxWidth().background(pal.panel).padding(horizontal = 14.dp, vertical = 10.dp),
                Arrangement.spacedBy(10.dp, Alignment.End), Alignment.CenterVertically,
            ) {
                Button(tr("Annuler"), undo)
                Button(tr("Enregistrer"), save, main = true, enabled = ready)
            }
        }
    }
    if (leaving) Confirm(tr("Partir sans enregistrer ?"), tr("Tes changements seront perdus."), tr("Partir"), { leaving = false }, close)
}

@Composable
fun Remark(text: String) = Dim(text, Modifier.padding(start = 12.dp, end = 12.dp, bottom = 14.dp))

/** Un texte, avec son nom au-dessus. */
@Composable
fun Labeled(title: String, value: String, limit: Int, lines: Int = 1, sub: String = "", hint: String = "", secret: Boolean = false, change: (String) -> Unit) =
    Column(Modifier.padding(bottom = 14.dp)) {
        Txt(title, Modifier.padding(start = 12.dp), Type.label, pal.strong)
        if (sub.isNotEmpty()) Dim(sub, Modifier.padding(start = 12.dp, end = 12.dp))
        Field(value, change, Modifier.padding(top = 6.dp), hint = hint, limit = limit, lines = lines, secret = secret, back = pal.panel)
    }

/** Un nombre, avec son unité. `none` : ce que veut dire zéro. */
@Composable
fun Number(title: String, value: Long, range: LongRange, sub: String = "", unit: String = "", none: String = "", enabled: Boolean = true, change: (Long) -> Unit) {
    var text by remember(value) { mutableStateOf(if (value == 0L && none.isNotEmpty()) "" else "$value") }
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Txt(title, style = Type.label, color = pal.strong.copy(alpha = if (enabled) 1f else 0.5f))
            if (sub.isNotEmpty()) Dim(sub)
        }
        if (enabled) Field(
            text, { t ->
                text = t.filter(Char::isDigit)
                // Vide pendant qu'on écrit : rien ne change tant que le nombre n'est pas permis.
                (text.toLongOrNull() ?: if (none.isNotEmpty()) 0 else null)?.takeIf { it in range }?.let(change)
            }, Modifier.width(150.dp), hint = none, limit = range.last.toString().length,
            keyboard = KeyboardOptions(keyboardType = KeyboardType.Number), trailing = { if (unit.isNotEmpty() && text.isNotEmpty()) Dim(unit, Modifier.padding(start = 6.dp)) },
        ) else Dim("$value $unit")
    }
}

/** Une force, de 0 à 100. */
@Composable
fun Power(title: String, value: Int, sub: String = "", change: (Int) -> Unit) =
    Gauge(title, value.toFloat(), 0f..100f, "$value", sub) { change(Math.round(it)) }

/** Des pastilles à faire défiler : les rôles, chacun avec sa couleur. */
@Composable
fun RoleChips(all: List<Triple<Int, String, Int>>, chosen: Int, pick: (Int) -> Unit) {
    val at = all.indexOfFirst { it.first == chosen }.coerceAtLeast(0)
    val row = rememberLazyListState(at)
    LaunchedEffect(at) { if (row.layoutInfo.visibleItemsInfo.none { it.index == at && it.offset >= 0 && it.offset + it.size <= row.layoutInfo.viewportEndOffset }) row.animateScrollToItem(at) }
    LazyRow(Modifier.fillMaxWidth().padding(bottom = 12.dp), row, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(all, { it.first }) { (key, name, color) ->
            val on = key == chosen
            Row(
                Modifier.clip(Pill).background(if (on) pal.on else pal.panel).selectable(on, role = Role.RadioButton) { pick(key) }
                    .heightIn(min = 46.dp).padding(horizontal = 16.dp),
                Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
            ) {
                Box(Modifier.size(12.dp).clip(Pill).background(Color(0xff000000 or color.toLong())))
                Txt(name, style = Type.label, color = if (on) pal.onInk else pal.text, lines = 1)
            }
        }
    }
}

// --- Des personnes --------------------------------------------------------------------------------------------

/** Tous ceux que je peux nommer, inviter ou bannir : ceux qui sont là, l'équipe et mes amis. */
fun acquaintances(state: State, s: Server): List<Someone> {
    val all = LinkedHashMap<String, String>()
    s.people.values.forEach { if (!s.isBot(it)) all[it.identity] = it.nickname }
    s.staff?.forEach { all.putIfAbsent(it.person.identity, it.person.name) }
    state.account.friends.forEach { all.putIfAbsent(it.identity, it.name.ifEmpty { "?" }) }
    return all.filterKeys { it.isNotEmpty() && it != s.identity && it !in s.bots }.map { Someone(it.key, it.value) }.sortedBy { it.name.lowercase() }
}

fun whereIs(s: Server, identity: String) =
    "#${tagOf(identity)} · ${if (s.people.values.any { it.identity == identity }) tr("Connecté") else tr("Absent")}"

fun nameHere(s: Server, p: Someone) = s.people.values.find { it.identity == p.identity }?.nickname ?: p.name

/** Choisir quelqu'un, en cherchant s'il y a du monde. */
@Composable
fun PickSheet(s: Server, title: String, from: List<Someone>, close: () -> Unit, pick: (Someone) -> Unit) = Sheet(close) {
    var text by rememberSaveable { mutableStateOf("") }
    SheetTitle(title, if (from.isEmpty()) tr("Il n'y a personne d'autre pour l'instant.") else "")
    if (from.size > 8) Field(text, { text = it }, Modifier.padding(bottom = 8.dp), hint = tr("Chercher un nom"), icon = Icon.Search)
    for (p in from.filter { it.name.contains(text.trim(), true) }.take(80)) Item(
        p.name, sub = whereIs(s, p.identity), before = { NamedFlame(s, p.identity, p.name, 40.dp) }, onClick = { pick(p); close() },
    )
}

/** Une liste de personnes à compléter. */
@Composable
fun Persons(state: State, s: Server, title: String, list: List<Someone>, add: String, empty: String, change: (List<Someone>) -> Unit) {
    var picking by remember { mutableStateOf(false) }
    Section(title) {
        for (p in list) Item(
            nameHere(s, p), sub = whereIs(s, p.identity), before = { NamedFlame(s, p.identity, p.name, 40.dp) },
            after = { RoundButton(Icon.Close, tr("Retirer {}", p.name), { change(list - p) }) },
        )
        if (list.isEmpty()) Dim(empty, Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
        Item(add, icon = Icon.PersonAdd, onClick = { picking = true })
    }
    if (picking) PickSheet(s, add, acquaintances(state, s).filter { p -> list.none { it.identity == p.identity } }, { picking = false }) { change(list + it) }
}

// --- Des images -------------------------------------------------------------------------------------------------

private const val BANNER_BYTES = 4 * 1024 * 1024
private const val BANNER_WIDTH = 1600

/** Lit une image sans jamais la garder entière en mémoire si elle est énorme. */
internal fun small(file: File, side: Int): Bitmap {
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, size)
    if (size.outWidth <= 0) error(tr("Ce fichier n'est pas une image lisible."))
    var step = 1
    while (minOf(size.outWidth, size.outHeight) / (step * 2) >= side) step *= 2
    return BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = step }) ?: error(tr("Ce fichier n'est pas une image lisible."))
}

private fun File.write(b: Bitmap, format: Bitmap.CompressFormat, quality: Int) = apply { outputStream().use { b.compress(format, quality, it) } }

/** Un carré assez petit pour une liste de serveurs. */
fun squareIcon(file: File): File {
    val b = small(file, 256)
    val side = minOf(b.width, b.height)
    val square = Bitmap.createBitmap(b, (b.width - side) / 2, (b.height - side) / 2, side, side)
    return File(file.parentFile, "icone.png").write(if (side > 256) Bitmap.createScaledBitmap(square, 256, 256, true) else square, Bitmap.CompressFormat.PNG, 100)
}

/** Une image fixe trop grande est réduite ; un GIF part tel quel, pour rester animé. */
fun wideBanner(file: File, mime: String): File {
    if (mime == "image/gif") {
        if (file.length() > BANNER_BYTES) error(tr("Ce GIF est trop lourd : 4 Mo au plus."))
        return file
    }
    val b = small(file, 400)
    val fit = if (b.width > BANNER_WIDTH) Bitmap.createScaledBitmap(b, BANNER_WIDTH, maxOf(1, b.height * BANNER_WIDTH / b.width), true) else b
    if (fit.hasAlpha()) File(file.parentFile, "banniere.png").write(fit, Bitmap.CompressFormat.PNG, 100).takeIf { it.length() <= BANNER_BYTES }?.let { return it }
    return File(file.parentFile, "banniere.jpg").write(fit, Bitmap.CompressFormat.JPEG, 88)
}

/** Choisit une image du téléphone, la prépare et la dépose sur le serveur. */
@Composable
fun rememberImage(kind: String, done: (FileInfo) -> Unit): () -> Unit {
    val store = LocalStore.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) scope.launch {
            val ready = withContext(Dispatchers.IO) {
                runCatching { copyIn(context, uri).let { if (kind == "icon") squareIcon(it) else wideBanner(it, context.contentResolver.getType(uri) ?: "") } }
            }
            ready.onSuccess { store.upload(kind, it.path, done) }
                .onFailure { store.toast(it.message ?: tr("Ce fichier n'est pas une image lisible."), error = true) }
        }
    }
    return { launcher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
}

@Composable
fun BannerView(b: Banner, modifier: Modifier = Modifier) {
    val file = arrived(b.image)
    Box(modifier.fillMaxWidth().clip(Big).background(pal.raised).heightIn(min = 90.dp, max = 180.dp), Alignment.Center) {
        if (file != null) AsyncImage(file, tr("Bannière"), Modifier.fillMaxWidth(), contentScale = ContentScale.FillWidth)
    }
}

/** L'image d'une bannière et le lien qu'elle ouvre. */
@Composable
fun BannerEditor(b: Banner?, change: (Banner?) -> Unit) {
    val now by androidx.compose.runtime.rememberUpdatedState(b)
    val pick = rememberImage("banner") { change(Banner(it, now?.link ?: "")) }
    Column(Modifier.padding(6.dp), Arrangement.spacedBy(10.dp)) {
        if (b != null) BannerView(b)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(if (b != null) tr("Changer l'image") else tr("Choisir une image"), pick, icon = Icon.ImageAdd)
            if (b != null) Button(tr("Retirer"), { change(null) }, danger = true)
        }
        if (b != null) {
            Field(b.link, { change(b.copy(link = it)) }, hint = "https://…", icon = Icon.Link, limit = 500, keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri))
            Dim(if (linkOk(b)) tr("Le lien s'ouvre quand on touche l'image (facultatif).") else tr("Un lien commence par https://"), Modifier.padding(horizontal = 12.dp))
        } else Dim(tr("Une image large, par exemple 1200 × 300."), Modifier.padding(horizontal = 12.dp))
    }
}
