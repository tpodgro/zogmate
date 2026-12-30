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
import androidx.compose.runtime.Composable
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
    Sheet({ store.bell.show(false) }) {
        Row(Modifier.fillMaxWidth().padding(start = 6.dp, bottom = 8.dp).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
            Txt(tr("Notifications"), Modifier.weight(1f).semantics { heading() }, Type.head, pal.strong)
            if (state.notes.isNotEmpty()) Button(tr("Vider la liste"), store.bell::clear)
        }
        if (state.notes.isEmpty()) Column(Modifier.fillMaxWidth().padding(vertical = 28.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
            Glyph(Icon.Bell, size = 38.dp, tint = pal.dim)
            Txt(tr("Rien de neuf"), style = Type.label, color = pal.strong)
            Dim(tr("Ce que tu manques t'attend ici."))
        }
        for (n in state.notes) NoteRow(n, store.bell.way(n)?.let { to -> { store.go(to) } })
        Spacer(Modifier.height(4.dp))
    }
}

@Composable
private fun NoteRow(n: Note, go: (() -> Unit)?) = Row(
    Modifier.fillMaxWidth().clip(Round).then(if (go != null) Modifier.clickable(role = Role.Button, onClick = go) else Modifier).semantics(true) {}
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
