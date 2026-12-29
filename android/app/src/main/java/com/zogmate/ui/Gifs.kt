package com.zogmate.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.staggeredgrid.LazyVerticalStaggeredGrid
import androidx.compose.foundation.lazy.staggeredgrid.StaggeredGridCells
import androidx.compose.foundation.lazy.staggeredgrid.items
import androidx.compose.foundation.lazy.staggeredgrid.rememberLazyStaggeredGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import com.zogmate.app.Store
import com.zogmate.core.json
import com.zogmate.model.Lang
import com.zogmate.model.tr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import java.io.File

@Serializable
private data class Gif(val id: String, val title: String = "", val preview: String = "", val full: String = "", val ratio: Float = 1f)

private const val MOST = 144
private const val MINE = -1

/** Ce qu'on cherche sans rien taper, en français et en anglais. */
private fun topics() = listOf(
    Triple(tr("Tendances"), "", ""), Triple(tr("Rire"), "mort de rire", "lol"), Triple(tr("Triste"), "triste", "sad"),
    Triple(tr("Amour"), "amour", "love"), Triple(tr("Bravo"), "bravo", "thumbs up"), Triple(tr("Sport"), "sport", "sports"),
    Triple(tr("Séries et films"), "série tv", "tv show"),
)

/** Mes GIF à moi, sur ce téléphone. */
object GifShelf {
    private fun dir(store: File) = File(store, "gifs").apply { mkdirs() }
    fun all(home: File): List<File> = dir(home).listFiles().orEmpty().sortedByDescending { it.lastModified() }

    fun add(home: File, from: File): Boolean = runCatching {
        val head = ByteArray(4)
        from.inputStream().use { it.read(head) }
        // Réduite, ce n'est plus un GIF.
        if (head.decodeToString() != "GIF8") return false
        val name = from.name.removeSuffix(".gif").take(60)
        from.copyTo(File(dir(home), "${from.parentFile?.name?.take(6) ?: ""}-$name.gif"), overwrite = true)
    }.isSuccess
}

private suspend fun fetch(store: Store, cache: File, url: String, name: String): File? = withContext(Dispatchers.IO) {
    val file = File(cache, "giphy/$name.gif")
    if (file.length() > 0) return@withContext file
    file.parentFile?.mkdirs()
    val draft = File(file.path + ".tmp")
    store.quietly("gif_fetch") { put("url", url); put("path", draft.path) }
    file.takeIf { draft.length() > 0 && draft.renameTo(file) }
}

/** Les GIF : une recherche, des thèmes, et ma collection. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun GifPage(pick: (File) -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val home = context.filesDir
    val cache = context.cacheDir
    var query by remember { mutableStateOf("") }
    var topic by remember { mutableIntStateOf(0) }
    var found by remember { mutableStateOf(emptyList<Gif>()) }
    var said by remember { mutableStateOf("") }
    var over by remember { mutableStateOf(false) }
    var keyless by remember { mutableStateOf(false) }
    var key by remember { mutableStateOf("") }
    var tries by remember { mutableIntStateOf(0) }
    var mine by remember { mutableStateOf(GifShelf.all(home)) }
    var drop by remember { mutableStateOf<File?>(null) }
    val list = rememberLazyStaggeredGridState()

    suspend fun more() {
        val (_, french, english) = topics()[topic.coerceAtLeast(0)]
        val words = query.trim().ifEmpty { if (Lang.english) english else french }
        val from = found.size
        when (val got = store.quietly("gifs") { put("query", words); put("english", Lang.english); put("offset", from) }) {
            null -> said = tr("GIPHY ne répond pas. Réessaie dans un instant.")
            is JsonArray -> {
                val new = json.decodeFromJsonElement<List<Gif>>(got)
                over = new.isEmpty() || from + new.size >= MOST
                found = (found + new).distinctBy { it.id }
                said = if (found.isEmpty()) tr("Aucun GIF trouvé.") else ""
            }
            else -> keyless = got is JsonNull
        }
    }
    LaunchedEffect(query, topic, tries) {
        found = emptyList()
        over = false
        said = ""
        if (topic == MINE && query.isBlank()) return@LaunchedEffect
        if (query.isNotBlank()) delay(400)
        said = tr("Recherche…")
        more()
        snapshotFlow { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 }.collect { last ->
            if (!over && said.isEmpty() && last >= found.size - 6) more()
        }
    }
    if (drop != null) return Column {
        SheetTitle(tr("Retirer ce GIF de ta collection ?"))
        Actions {
            Button(tr("Annuler"), { drop = null })
            Button(tr("Retirer"), { drop?.delete(); drop = null; mine = GifShelf.all(home) }, danger = true)
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (!keyless) Field(query, { query = it }, hint = tr("Rechercher des GIF via GIPHY"), icon = Icon.Search, limit = 50)
        if (query.isBlank()) LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            item { Button(tr("Mes GIF"), { topic = MINE }, icon = Icon.Star, main = topic == MINE) }
            if (!keyless) itemsIndexed(topics()) { i, t -> Button(t.first, { topic = i }, main = topic == i) }
        }
        if (topic == MINE && query.isBlank()) {
            if (mine.isEmpty()) Dim(tr("Touche longtemps un GIF reçu, puis « Ajouter à mes GIF »."), Modifier.padding(8.dp))
            LazyVerticalStaggeredGrid(StaggeredGridCells.Adaptive(110.dp), Modifier.fillMaxWidth().height(320.dp), verticalItemSpacing = 6.dp, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                items(mine) { f ->
                    AsyncImage(
                        f, f.nameWithoutExtension, contentScale = ContentScale.FillWidth,
                        modifier = Modifier.fillMaxWidth().clip(Round).background(pal.raised).combinedClickable(onLongClick = { drop = f }) { pick(f) },
                    )
                }
            }
            return@Column
        }
        if (keyless) {
            Dim(tr("La recherche de GIF passe par GIPHY et demande une clé, gratuite sur developers.giphy.com."), Modifier.padding(horizontal = 8.dp))
            Field(key, { key = it.trim() }, hint = tr("Clé GIPHY"), icon = Icon.Key, limit = 100)
            Actions {
                Button(tr("Créer une clé"), { hands.link("https://developers.giphy.com") }, icon = Icon.Open)
                Button(tr("Enregistrer"), { store.patch { put("giphy_key", key) }; scope.launch { delay(300); keyless = false; tries++ } }, main = true, enabled = key.length >= 16)
            }
            return@Column
        }
        Box(Modifier.fillMaxWidth().height(320.dp)) {
            LazyVerticalStaggeredGrid(StaggeredGridCells.Adaptive(110.dp), Modifier.fillMaxSize(), list, verticalItemSpacing = 6.dp, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                items(found, key = { it.id }) { g ->
                    val file by produceState<File?>(null, g.id) { value = fetch(store, cache, g.preview, "${g.id}-p") }
                    var busy by remember { mutableStateOf(false) }
                    Box(
                        Modifier.fillMaxWidth().aspectRatio(g.ratio.coerceIn(0.4f, 2.5f)).clip(Round).background(pal.raised).combinedClickable {
                            if (!busy) scope.launch {
                                busy = true
                                val full = fetch(store, cache, g.full, g.id)
                                busy = false
                                if (full != null) pick(full) else store.toast(tr("Ce GIF n'a pas pu être chargé."), error = true)
                            }
                        },
                        Alignment.Center,
                    ) {
                        file?.let { AsyncImage(it, g.title.ifEmpty { "GIF" }, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
                        if (busy) Box(Modifier.fillMaxSize().background(pal.panel.copy(alpha = 0.7f)), Alignment.Center) { Dim(tr("Chargement…"), style = Type.tiny) }
                    }
                }
            }
            if (said.isNotEmpty()) Dim(said, Modifier.align(Alignment.Center))
        }
        Dim("Powered by GIPHY", style = Type.tiny)
    }
}
