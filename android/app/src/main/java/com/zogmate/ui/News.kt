package com.zogmate.ui

import android.content.res.AssetManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.zogmate.model.Lang
import com.zogmate.model.tr

// Les notes de version, celles de l'application Windows : ce qui change vaut partout.

const val RELEASES = "https://github.com/tpodgro/zogmate/releases"

/** Une version, son titre, et ses lignes telles qu'écrites. */
class Note(val version: String, val title: String, val lines: List<String>)

private val numbers = compareByDescending<List<Int>> { it.getOrElse(0) { 0 } }.thenByDescending { it.getOrElse(1) { 0 } }.thenByDescending { it.getOrElse(2) { 0 } }

/** De la plus récente à la plus ancienne. */
fun notes(assets: AssetManager, english: Boolean): List<Note> {
    val dir = if (english) "notes/en" else "notes"
    // Celles écrites dans les deux langues, comme sur PC.
    return assets.list("notes/en").orEmpty().filter { it.endsWith(".md") }.map { it.removeSuffix(".md") }
        .sortedWith(compareBy(numbers) { v -> v.split('.').map { it.toIntOrNull() ?: 0 } })
        .map { version ->
            val lines = assets.open("$dir/$version.md").bufferedReader().use { it.readLines() }.filter { it.isNotBlank() }
            val head = lines.firstOrNull().orEmpty().removePrefix("# ")
            Note(version, head.substringAfter(':', "").trim().replaceFirstChar { it.uppercase() }, lines.drop(1))
        }
}

/** Le texte, ce qui est entre deux étoiles en gras. */
private fun bold(text: String): AnnotatedString = buildAnnotatedString {
    text.split("**").forEachIndexed { i, part -> if (i % 2 == 0) append(part) else withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(part) } }
}

@Composable
fun ColumnScope.NewsPage() {
    val context = LocalContext.current
    val hands = LocalHands.current
    val all = remember(Lang.english) { notes(context.assets, Lang.english) }
    var open by rememberSaveable { mutableStateOf(all.firstOrNull()?.version) }
    Dim(tr("Ces notes parlent de toute l'application : le PC, le téléphone, le serveur et le site."), Modifier.padding(start = 12.dp, end = 12.dp, bottom = 10.dp))
    for (n in all) Section("") {
        val on = open == n.version
        Item("Zogmate ${n.version}", sub = n.title, onClick = { open = if (on) null else n.version }, after = { Glyph(if (on) Icon.Up else Icon.Next) })
        if (on) for (line in n.lines) {
            if (line.startsWith("**") && line.endsWith("**")) Txt(line.trim('*'), Modifier.padding(start = 12.dp, top = 10.dp, bottom = 2.dp).semantics { heading() }, Type.label, pal.strong)
            else Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
                if (line.startsWith("- ")) Txt("•", style = Type.body, color = pal.dim)
                androidx.compose.material3.Text(bold(line.removePrefix("- ")), Modifier.weight(1f), color = pal.text, style = Type.body)
            }
        }
    }
    Button(tr("Toutes les versions sur GitHub"), { hands.link(RELEASES) }, Modifier.fillMaxWidth(), icon = Icon.Open)
}
