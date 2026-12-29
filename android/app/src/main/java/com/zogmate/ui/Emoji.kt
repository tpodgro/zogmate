package com.zogmate.ui

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.zogmate.model.tr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.text.Normalizer

private class Emoji(val group: Int, val char: String, val words: String)

private var table: List<Emoji>? = null

private fun flat(t: String) = Normalizer.normalize(t.lowercase(), Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "")

private fun read(context: Context): List<Emoji> = table ?: run {
    // Un vieux téléphone n'affiche pas les émojis plus récents que lui.
    val paint = android.graphics.Paint()
    context.assets.open("emojis.txt").bufferedReader().useLines { lines ->
        lines.map { it.split('\t') }.filter { it.size == 3 && paint.hasGlyph(it[1]) }.map { Emoji(it[0].toInt(), it[1], it[2]) }.toList()
    }.also { table = it }
}

private val GROUPS = listOf(
    Icon.Mood to setOf(0, 1), Icon.Nature to setOf(2), Icon.Food to setOf(3), Icon.Sport to setOf(5),
    Icon.Travel to setOf(4), Icon.Objects to setOf(6), Icon.Symbols to setOf(7), Icon.Flags to setOf(8),
)

private fun groupName(i: Int) = listOf(
    tr("Émojis et personnes"), tr("Animaux et nature"), tr("Nourriture et boissons"), tr("Activités"),
    tr("Voyages et lieux"), tr("Objets"), tr("Symboles"), tr("Drapeaux"),
)[i]

@Composable
fun EmojiSheet(close: () -> Unit, gif: ((java.io.File) -> Unit)? = null, pick: (String) -> Unit) {
    var gifs by remember { mutableStateOf(false) }
    val store = LocalStore.current
    val context = LocalContext.current
    val all by produceState(emptyList<Emoji>()) { value = withContext(Dispatchers.IO) { read(context) } }
    var text by remember { mutableStateOf("") }
    val recent = remember { store.now.account.recentEmojis }
    var group by remember { mutableIntStateOf(if (recent.isEmpty()) 0 else -1) }
    val shown = remember(all, text, group) {
        when {
            text.isNotBlank() -> flat(text).trim().split(' ').let { w -> all.filter { e -> w.all { it in e.words } } }.map { it.char }.take(200)
            group < 0 -> recent
            else -> all.filter { it.group in GROUPS[group].second }.map { it.char }
        }
    }
    Sheet(close) {
        if (gif != null) Choice(listOf(false to tr("Émojis"), true to "GIF"), gifs, Modifier.padding(bottom = 10.dp)) { gifs = it }
        if (gifs && gif != null) {
            GifPage(gif)
            return@Sheet
        }
        Field(text, { text = it }, hint = tr("Chercher un émoji"), icon = Icon.Search)
        if (text.isBlank()) Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), Arrangement.SpaceBetween) {
            if (recent.isNotEmpty()) RoundButton(Icon.Recent, tr("Récents"), { group = -1 }, tint = if (group < 0) pal.strong else pal.dim, back = if (group < 0) pal.raised else pal.panel, size = 38.dp)
            GROUPS.forEachIndexed { i, (icon, _) ->
                RoundButton(icon, groupName(i), { group = i }, tint = if (group == i) pal.strong else pal.dim, back = if (group == i) pal.raised else pal.panel, size = 38.dp)
            }
        }
        LazyVerticalGrid(GridCells.Adaptive(48.dp), Modifier.fillMaxWidth().height(320.dp)) {
            items(shown) { e -> Box(Modifier.size(48.dp).clip(Pill).clickable { pick(e) }, Alignment.Center) { Txt(e, style = Type.body.copy(fontSize = 27.sp, lineHeight = 34.sp)) } }
        }
    }
}
