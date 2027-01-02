package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zogmate.app.Note
import com.zogmate.app.State
import com.zogmate.model.tr

/** La cloche : orange, avec son nombre, quand quelque chose m'attend. */
@Composable
fun BellButton(state: State) {
    val store = LocalStore.current
    val n = state.notes.count { !it.seen }
    Box {
        RoundButton(
            Icon.Bell, if (n > 0) tr("Notifications ({})", n) else tr("Notifications"), { store.bell.show(true) },
            tint = if (n > 0) pal.accentText else Color.Unspecified, size = 44.dp,
        )
        Box(Modifier.align(Alignment.TopEnd)) { Count(n) }
    }
}

private fun Note.icon() = when {
    gains.isNotEmpty() -> Icon.Bolt
    game -> Icon.Gamepad
    else -> when (kind) {
        "join", "leave", "request", "accepted" -> Icon.Person
        "share", "shareend" -> Icon.Screen
        "live" -> Icon.Live
        "message", "mention" -> Icon.Forum
        "private" -> Icon.Mail
        "poke" -> Icon.Poke
        "micblocked", "micfreed" -> Icon.Mic
        "missed" -> Icon.Call
        "gift" -> Icon.Diamond
        else -> Icon.Info
    }
}

@Composable
fun BellSheet(state: State) {
    val store = LocalStore.current
    val bell = store.bell
    // De la liste à l'historique, la feuille reste ouverte : les nouveautés y restent marquées.
    var history by rememberSaveable { mutableStateOf(false) }
    @Composable
    fun Rows(notes: List<Note>, cross: (Note) -> Unit) {
        for (n in notes) key(n.id) { NoteRow(n, bell.way(n)?.let { to -> { store.go(to) } }) { cross(n) } }
    }
    Sheet({ bell.show(false) }) {
        if (history) {
            BackHandler { history = false }
            Row(Modifier.fillMaxWidth().padding(bottom = 4.dp).heightIn(min = 48.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                RoundButton(Icon.Back, tr("Retour"), { history = false })
                Txt(tr("Historique des notifications"), Modifier.weight(1f).semantics { heading() }, Type.head, pal.strong)
            }
            Dim(tr("Les 100 dernières, tant que Zogmate est ouvert. Les plus anciennes déjà vues s'effacent d'abord."), Modifier.padding(horizontal = 6.dp, vertical = 4.dp))
            val (new, old) = state.notes.partition { it.fresh || !it.seen }
            if (state.notes.isEmpty()) Nothing()
            for ((title, notes) in listOf(tr("Nouvelles") to new, tr("Déjà vues") to old)) if (notes.isNotEmpty()) {
                Txt("$title (${notes.size})", Modifier.padding(start = 6.dp, top = 14.dp, bottom = 2.dp).semantics { heading() }, Type.label, pal.dim)
                Rows(notes) { bell.forget(it.id) }
            }
            if (state.notes.isNotEmpty()) Button(tr("Vider l'historique"), bell::clear, Modifier.padding(top = 10.dp).align(Alignment.CenterHorizontally))
        } else {
            val notes = state.notes.filter { !it.away }
            Row(Modifier.fillMaxWidth().padding(start = 6.dp, bottom = 8.dp).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                Txt(tr("Notifications"), Modifier.weight(1f).semantics { heading() }, Type.head, pal.strong)
                if (notes.isNotEmpty()) Button(tr("Vider la liste"), { bell.putAway() })
            }
            if (notes.isEmpty()) Nothing()
            Rows(notes) { n -> bell.putAway { it.id == n.id } }
            if (state.notes.isNotEmpty()) Button(tr("Voir l'historique"), { history = true }, Modifier.padding(top = 8.dp).align(Alignment.CenterHorizontally))
        }
        Spacer(Modifier.height(4.dp))
    }
}

/** Une liste vide. */
@Composable
private fun Nothing() = Column(Modifier.fillMaxWidth().padding(vertical = 28.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
    Glyph(Icon.Bell, size = 38.dp, tint = pal.dim)
    Txt(tr("Rien de neuf"), style = Type.label, color = pal.strong)
    Dim(tr("Ce que tu manques t'attend ici."))
}

@Composable
private fun NoteRow(n: Note, go: (() -> Unit)?, cross: () -> Unit) = Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { Row(
    Modifier.weight(1f).clip(Round).then(if (go != null) Modifier.clickable(role = Role.Button, onClick = go) else Modifier).semantics(true) {}
        .heightIn(min = 56.dp).padding(horizontal = 6.dp, vertical = 9.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Box(Modifier.size(38.dp).clip(Pill).background(pal.raised), Alignment.Center) {
        Glyph(n.icon(), size = 20.dp, tint = if (n.error) pal.red else if (n.fresh) pal.accentText else pal.dim)
    }
    Column(Modifier.weight(1f)) {
        Txt(n.text, style = Type.small, color = if (n.fresh) pal.strong else pal.text, lines = 5)
        Dim(listOfNotNull(moment(n.at), n.place?.takeIf { !it.first.startsWith("appel:") }?.second, "×${n.times}".takeIf { n.times > 1 }).joinToString(" · "), style = Type.tiny)
    }
    if (n.fresh) Box(Modifier.size(9.dp).clip(Pill).background(pal.accent))
}
    // À côté de la ligne et non dedans : enlever n'ouvre jamais.
    RoundButton(Icon.Close, tr("Enlever la notification"), cross, tint = pal.dim)
}
