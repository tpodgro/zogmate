package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import com.zogmate.app.Landing
import com.zogmate.app.Peek
import com.zogmate.app.State
import com.zogmate.app.sameServer
import com.zogmate.model.Channel
import com.zogmate.model.ChannelExtra
import com.zogmate.model.Glance
import com.zogmate.model.Server
import com.zogmate.model.count
import com.zogmate.model.text
import com.zogmate.model.tr

/** Ce qu'on voit d'un serveur, rangé comme si j'y étais. */
fun Glance.server(address: String) = Server(
    address, name = name, channels = channels.associateBy { it.id }, people = clients.associateBy { it.id },
    extras = textOnly.associateWith { ChannelExtra(it, textOnly = true) }, looks = looks.associateBy { it.identity },
    shapes = shapes.associate { (who, shape) -> (who.text() ?: "") to shape.count() },
)

/** Les canaux d'un autre serveur, sans y entrer : ma voix reste où elle est. */
@Composable
fun PeekPage(state: State, p: Peek) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var tries by remember { mutableIntStateOf(0) }
    /** Le canal que je viens de toucher. */
    var picked by remember { mutableStateOf<Channel?>(null) }
    var about by remember { mutableStateOf(false) }
    LifecycleStartEffect(p.address, tries) {
        store.peekOn(true)
        onStopOrDispose { store.peekOn(false) }
    }
    BackHandler { store.peekOver() }
    val seen = p.seen
    val s = remember(seen) { seen?.server(p.address) }
    val mine = state.server?.name?.ifEmpty { null } ?: state.address.substringBefore('#')
    val place = state.server?.let { it.channels[it.myChannel]?.name } ?: ""
    fun enter(c: Channel?) {
        store.plan(Landing(p.address, c?.id, c != null && seen?.textOnly?.contains(c.id) == true))
        hands.join(p.address)
    }
    val b = state.account.servers.find { sameServer(it.address, p.address) }
    Column {
        Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 8.dp, top = 10.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundButton(Icon.Back, tr("Revenir à {}", mine), store::peekOver)
            ServerIcon(p.name, null, 46.dp, kept = b?.icon)
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Txt(p.name, Modifier.semantics { heading() }, Type.head, pal.strong, lines = 1)
                val n = seen?.clients?.size
                Dim(if (n == null) tr("Coup d'œil") else if (n < 2) tr("{} personne", n) else tr("{} personnes", n))
            }
            if (b != null) RoundButton(Icon.More, tr("Options de {}", p.name), { about = true })
        }
        Dim(tr("Tu regardes ce serveur sans y être. Ta voix reste sur {} ({}).", mine, place), Modifier.padding(horizontal = 20.dp, vertical = 6.dp))
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(start = 10.dp, end = 10.dp, bottom = 16.dp)) {
            when {
                p.problem.isNotEmpty() -> item {
                    Section("") { Item(p.problem, icon = Icon.Info) }
                    Button(tr("Réessayer"), { tries++ }, Modifier.padding(6.dp), icon = Icon.Refresh)
                }
                s == null -> item { Dim(tr("On regarde ses canaux…"), Modifier.padding(12.dp)) }
                else -> items(leaves(s, emptySet()), key = { it.key }) { leaf ->
                    when (leaf) {
                        is Leaf.Room -> {
                            val c = leaf.c
                            val shut = c.id in seen!!.shut
                            val text = s.textOnly(c.id)
                            RoomRow(
                                c.name, if (text) Icon.Tag else Icon.Volume, leaf.depth, faded = shut, lock = if (shut) Icon.Locked else if (c.hasPassword) Icon.Lock else null,
                                extra = c.maxClients?.takeIf { it > 0 && !text }?.let { "${s.inside(c.id).size}/$it" } ?: "",
                                onClick = { if (shut) store.toast(tr("Ce canal est privé : tu n'as pas le droit d'y entrer."), error = true) else picked = c }, onLong = {},
                            )
                        }
                        is Leaf.Someone -> Row(
                            Modifier.fillMaxWidth().padding(start = (leaf.depth.coerceAtMost(7) * 14).dp).heightIn(min = 48.dp).padding(start = 8.dp, end = 14.dp).semantics(true) {},
                            Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
                        ) {
                            val who = leaf.p
                            PersonFlame(s, who, 40.dp)
                            Txt(who.nickname, Modifier.weight(1f).padding(start = 4.dp), Type.label, nameColor(s, who.identity, who.nickname), lines = 1)
                            if (who.sharing) Glyph(Icon.Screen, size = 19.dp, tint = pal.accentText, label = tr("Partage son écran"))
                            if (state.account.friends.any { it.identity == who.identity }) Glyph(Icon.Heart, size = 19.dp, tint = pal.red, label = tr("Ton ami"))
                            if (who.muted) Glyph(Icon.MicOff, size = 19.dp, tint = pal.red, label = tr("Micro coupé"))
                            if (who.deafened) Glyph(Icon.HeadsetOff, size = 19.dp, tint = pal.red, label = tr("Son coupé"))
                        }
                    }
                }
            }
        }
        Button(tr("Rejoindre"), { enter(null) }, Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), icon = Icon.Join, main = true)
    }
    picked?.let { c ->
        Sheet({ picked = null }) {
            SheetTitle(c.name, c.topic)
            Dim(tr("Y entrer te fait quitter {}.", mine), Modifier.padding(horizontal = 8.dp, vertical = 6.dp))
            Actions {
                Button(tr("Annuler"), { picked = null })
                Button(tr("Entrer dans le canal"), { picked = null; enter(c) }, icon = Icon.Join, main = true)
            }
        }
    }
    if (about && b != null) BookmarkSheet(state, b) { about = false }
}
