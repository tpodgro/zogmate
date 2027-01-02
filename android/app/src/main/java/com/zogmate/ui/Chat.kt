package com.zogmate.ui

import androidx.compose.runtime.DisposableEffect
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.app.safeName
import com.zogmate.model.*
import com.zogmate.model.Target
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.io.File

private val LIFETIMES = listOf(0L, 60L, 3600L, 86400L, 604800L)
private const val LONGEST = 8000

@Composable
fun ChatScreen(state: State, voices: Voices, s: Server, key: String, wide: Boolean) {
    val store = LocalStore.current
    var person by rememberSaveable(key) { mutableStateOf<Long?>(null) }
    var picked by rememberSaveable(key) { mutableStateOf<Long?>(null) }
    var editing by rememberSaveable(key) { mutableStateOf<Long?>(null) }
    var answering by rememberSaveable(key) { mutableStateOf<Long?>(null) }
    var image by remember { mutableStateOf<FileInfo?>(null) }
    var page by remember(key) { mutableStateOf("") }
    val shut = state.account.shutOut
    val lines = s.chats[key].orEmpty().let { all -> if (shut.isEmpty()) all else all.filter { it.message?.fromIdentity !in shut } }
    fun message(id: Long?) = id?.let { i -> lines.find { it.message?.id == i }?.message }
    val names = remember(s.people) { s.people.values.map { it.nickname }.distinct().sorted() }
    Column(Modifier.fillMaxSize().statusBarsPadding().imePadding()) {
        ChatHead(state, voices, s, key, wide, { person = it }) { page = it }
        KeepOffer(s, key) { page = "keep" }
        Messages(
            state, s, key, lines, names, Modifier.weight(1f), { p -> person = p }, { picked = it }, { image = it },
            reply = { answering = it; editing = null },
        )
        Composer(state, s, key, names, message(editing), message(answering), { editing = null; answering = null })
    }
    person?.let { id -> s.people[id]?.let { PersonSheet(state, s, it) { person = null } } }
    message(picked)?.let { m ->
        MessageSheet(state, s, key, m, { picked = null }, edit = { editing = it; answering = null }, reply = { answering = it; editing = null })
    }
    image?.let { f -> Picture(f) { image = null } }
    when (page) {
        "pins" -> Pins(s, key, names) { page = "" }
        "find" -> FindSheet(state, s, key.takeIf { it.startsWith("c") }?.drop(1)?.toLong()) { page = "" }
        "poll" -> PollForm(s, key) { page = "" }
        "keep" -> s.dms.find { it.key == key }?.let { KeepSheet(s, it) { page = "" } } ?: run { page = "" }
    }
    DisposableEffect(key) { onDispose { Jukebox.stop() } }
}

@Composable
private fun ChatHead(state: State, voices: Voices, s: Server, key: String, wide: Boolean, person: (Long) -> Unit, open: (String) -> Unit) {
    val store = LocalStore.current
    var more by remember { mutableStateOf(false) }
    val channel = key.takeIf { it.startsWith("c") }?.let { s.channels[it.drop(1).toLong()] }
    val other = key.takeIf { it.startsWith("d") }?.let { s.people[it.drop(1).toLong()] }
    Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
        RoundButton(if (wide) Icon.Close else Icon.Back, if (wide) tr("Fermer la discussion") else tr("Revenir"), { store.openChat(null) })
        if (other != null) PersonFlame(s, other, 36.dp, Modifier.padding(end = 6.dp), other.id in voices.speaking)
        Column(
            Modifier.weight(1f).clip(Round).clickable(enabled = other != null) { other?.let { person(it.id) } }.padding(horizontal = 6.dp, vertical = 4.dp),
        ) {
            Txt(s.title(key), Modifier.semantics { heading() }, Type.head, pal.strong, lines = 1)
            val sub = when {
                other != null -> s.channels[other.channel]?.name?.let { tr("Dans {}", it) } ?: ""
                channel != null -> channel.topic.ifEmpty { if (key == s.here) tr("Tu es dans ce canal") else "" }
                key == "s" -> tr("Tout le serveur lit ici")
                else -> tr("Hors ligne")
            }
            if (sub.isNotEmpty()) Dim(sub, style = Type.tiny, lines = 1)
        }
        if (channel != null && !s.textOnly(channel.id) && key != s.here && !s.lockedOut(channel.id)) {
            RoundButton(Icon.Join, tr("Entrer dans le canal"), { store.join(channel.id) }, tint = pal.accentText)
        }
        if (!wide && state.online) RoundButton(
            if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"), { store.cutMic() },
            back = if (state.micCut) pal.redSolid else Color.Transparent, tint = if (state.micCut) pal.red else if (voices.me) pal.accentText else pal.text,
        )
        val dm = s.dms.find { it.key == key }
        if (dm == null) RoundButton(Icon.More, tr("Plus"), { more = true })
        else if (s.kept != null && dm.identity.isNotEmpty()) {
            val kept = (s.kept[dm.identity]?.days ?: 0) > 0
            RoundButton(Icon.Recent, tr("Sauvegarder nos messages"), { open("keep") }, tint = if (kept) pal.accentText else pal.text)
        }
    }
    if (more) Sheet({ more = false }) {
        SheetTitle(s.title(key))
        fun go(page: String) {
            more = false
            open(page)
        }
        val pins = s.pins[key].orEmpty().size
        Item(tr("Messages épinglés"), sub = if (pins == 0) tr("Aucun pour l'instant") else "", icon = Icon.Pin, onClick = { go("pins") }, after = { Count(pins, hot = false) })
        if (s.protocol >= 20) Item(tr("Chercher dans les messages"), icon = Icon.Search, onClick = { go("find") })
        if (s.protocol >= 14 && s.mayAt(key, Right.CARDS)) Item(tr("Lancer un sondage"), icon = Icon.Poll, onClick = { go("poll") })
    }
}

/** L'autre propose de garder nos messages, et je n'ai pas encore répondu. */
@Composable
private fun KeepOffer(s: Server, key: String, open: () -> Unit) {
    val dm = s.dms.find { it.key == key } ?: return
    val k = s.kept?.get(dm.identity) ?: return
    if (k.mine > 0 || k.theirs == 0) return
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp).clip(Big).background(pal.raised).padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(Icon.Recent, size = 20.dp, tint = pal.accentText)
        Txt(tr("{} propose de garder vos messages {}.", dm.name, days(k.theirs)), Modifier.weight(1f).padding(horizontal = 10.dp), Type.small)
        Button(tr("Répondre"), open)
    }
}

@Composable
private fun KeepSheet(s: Server, dm: Dm, close: () -> Unit) {
    val store = LocalStore.current
    val k = s.kept?.get(dm.identity) ?: Kept(0, 0)
    var sure by remember { mutableStateOf<Int?>(null) }
    sure?.let { n ->
        val lost = store.book.wouldErase(dm.identity, n)
        return Confirm(
            tr("Effacer ces messages ?"), tr("Messages effacés tout de suite, chez toi et chez {} : {}", dm.name, lost), tr("Effacer"), { sure = null },
        ) { store.chooseKept(dm, n) }
    }
    Sheet(close) {
        SheetTitle(
            tr("Sauvegarder nos messages"),
            when {
                k.mine == 0 && k.theirs == 0 -> tr("Pour l'instant, rien n'est gardé.")
                k.mine == 0 -> tr("{} propose {}.", dm.name, days(k.theirs))
                k.theirs == 0 -> tr("En attente de l'accord de {}.", dm.name)
                k.theirs > k.mine -> tr("Sauvegardés {}. {} propose {}", days(k.mine), dm.name, days(k.theirs))
                else -> tr("Vos messages sont gardés {}.", days(k.days))
            },
        )
        for (n in com.zogmate.app.KEEP_CHOICES) Item(
            if (n == 0) tr("Non") else days(n), icon = if (n == 0) Icon.Close else Icon.Recent,
            onClick = { if (n != k.mine) { if (store.book.wouldErase(dm.identity, n) > 0) sure = n else store.chooseKept(dm, n) } },
            after = { if (n == k.mine) Glyph(Icon.Check, tint = pal.accentText) },
        )
        Dim(
            tr("Il faut votre accord à tous les deux, et la durée la plus courte s'applique. Les messages restent sur vos appareils, jamais sur le serveur. Ils y sont chiffrés, images comprises ; après 30 jours, les images sont réduites."),
            Modifier.padding(horizontal = 8.dp, vertical = 10.dp), Type.small,
        )
    }
}

// --- La liste --------------------------------------------------------------------------------------------

@Composable
private fun Messages(
    state: State, s: Server, key: String, lines: List<Line>, names: List<String>, modifier: Modifier, person: (Long) -> Unit,
    pick: (Long) -> Unit, image: (FileInfo) -> Unit, reply: (Long) -> Unit,
) {
    val store = LocalStore.current
    val scope = rememberCoroutineScope()
    val list = rememberLazyListState()
    val shown = remember(lines) { lines.asReversed() }
    var flash by remember { mutableLongStateOf(0) }
    val goto by store.goto.collectAsState()
    // Le plus récent en bas : la liste est à l'envers, l'index 0 est le dernier message.
    val away by remember { derivedStateOf { list.firstVisibleItemIndex > 2 } }
    val newest = shown.firstOrNull()
    LaunchedEffect(key, newest?.uid) {
        if (!away || newest?.message?.from == s.me) list.scrollToItem(0)
    }
    LaunchedEffect(key) {
        snapshotFlow { (list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) to list.layoutInfo.totalItemsCount }
            .collect { (last, all) -> if (all > 0 && last >= all - 8) store.older(key) }
    }
    LaunchedEffect(goto, shown.size) {
        val id = goto ?: return@LaunchedEffect
        val at = shown.indexOfFirst { it.message?.id == id }
        if (at >= 0) {
            store.goto.value = null
            list.scrollToItem(at, -list.layoutInfo.viewportSize.height / 3)
            flash = id
            delay(1600)
            flash = 0
        } else if (s.older[key] != false) store.older(key)
        else {
            store.goto.value = null
            store.toast(tr("Ce message est trop ancien : il n'est plus dans la conversation."))
        }
    }
    // Un message éphémère disparaît à son heure.
    val soonest = remember(s.marks) { s.marks.values.filter { it.until > 0 }.minOfOrNull { it.until } }
    var clock by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(soonest) {
        while (soonest != null) {
            delay(1000)
            clock = System.currentTimeMillis()
            store.expire(clock)
        }
    }
    Box(modifier.fillMaxWidth()) {
        val banner = if (key == "s") s.banner else key.takeIf { it.startsWith("c") }?.let { s.extras[it.drop(1).toLong()]?.banner }
        if (shown.isEmpty()) Empty(
            tr("Rien ici pour l'instant"), if (s.closedWhy(key).isEmpty()) tr("Écris le premier message.") else "", Modifier.align(Alignment.Center),
        )
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(horizontal = 10.dp, vertical = 8.dp), reverseLayout = true) {
            itemsIndexed(shown, key = { _, l -> l.uid }, contentType = { _, l -> l.message == null }) { i, line ->
                val before = shown.getOrNull(i + 1)?.message
                val m = line.message
                if (m == null) {
                    Dim(line.note, Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp))
                    return@itemsIndexed
                }
                Column {
                    if (before == null || dayOf(before.time) != dayOf(m.time)) {
                        Dim(day(dayOf(m.time)), Modifier.fillMaxWidth().padding(vertical = 14.dp), Type.tinyBold, align = androidx.compose.ui.text.style.TextAlign.Center)
                    }
                    val follows = before != null && before.from == m.from && before.fromIdentity == m.fromIdentity && m.time - before.time < 300 && dayOf(before.time) == dayOf(m.time)
                    MessageRow(state, s, key, m, follows, flash == m.id, clock, names, person, { pick(m.id) }, image, { reply(m.id) })
                }
            }
            // Tout en haut du fil, au-dessus du plus vieux message.
            if (banner != null && s.older[key] != true) item(key = "bannière") { BannerLink(banner, Modifier.padding(bottom = 10.dp)) }
        }
        AnimatedVisibility(away, Modifier.align(Alignment.BottomEnd).padding(14.dp)) {
            RoundButton(Icon.Next, tr("Aller au dernier message"), { scope.launch { list.scrollToItem(0) } }, Modifier.rotate90(), back = pal.raised, tint = pal.strong)
        }
    }
}

private fun Modifier.rotate90() = graphicsLayer(rotationZ = 90f)

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageRow(
    state: State, s: Server, key: String, m: Message, follows: Boolean, lit: Boolean, clock: Long, names: List<String>,
    person: (Long) -> Unit, pick: () -> Unit, image: (FileInfo) -> Unit, reply: () -> Unit,
) {
    val blocks = if (m.text.isBlank()) emptyList() else blocksOf(m.text, names)
    val me = s.self?.nickname
    val tagged = me != null && blocks.any { b -> b.mentions.any { names.getOrNull(it.who) == me } }
    val back by animateColorAsState(if (lit) pal.hover else if (tagged) pal.mention else Color.Transparent, tween(400), label = "message")
    val mark = s.marks[m.id]
    var unveiled by rememberSaveable(m.id) { mutableStateOf(false) }
    val author = s.people.values.find { it.identity == m.fromIdentity && it.identity.isNotEmpty() }
    Row(
        Modifier.fillMaxWidth().padding(top = if (follows) 0.dp else 8.dp).clip(Round).background(back)
            .combinedClickable(onLongClick = pick, onClickLabel = null, onDoubleClick = reply) {}.padding(horizontal = 6.dp, vertical = 3.dp),
    ) {
        if (follows) Spacer(Modifier.width(44.dp)) else Box(Modifier.clip(Pill).clickable(enabled = author != null) { author?.let { person(it.id) } }) {
            NamedFlame(s, m.fromIdentity, m.fromName, 44.dp)
        }
        Column(Modifier.weight(1f).padding(start = 10.dp)) {
            if (!follows) Row(verticalAlignment = Alignment.CenterVertically) {
                Txt(m.fromName, Modifier.weight(1f, fill = false), Type.label, nameColor(s, m.fromIdentity, m.fromName), lines = 1)
                if (m.fromIdentity in s.bots) Box(Modifier.padding(start = 6.dp).clip(Pill).background(pal.raised).padding(horizontal = 8.dp, vertical = 2.dp)) { Dim(tr("Bot"), style = Type.tiny) }
                Dim(hour(m.time), Modifier.padding(start = 8.dp), Type.tiny)
            }
            if (mark?.sensitive == true && !unveiled) {
                Row(Modifier.padding(vertical = 4.dp).clip(Pill).background(pal.raised).clickable { unveiled = true }.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Glyph(Icon.Eye, size = 20.dp)
                    Txt(tr("Message sensible : touche pour l'afficher"), Modifier.padding(start = 10.dp), Type.small)
                }
            } else {
                blocks.flatMap { it.links }.filter { it.id != null }.take(3).forEach { Quote(s, it) }
                Prose(blocks, s, Modifier.padding(vertical = 2.dp), names) { name -> s.people.values.find { it.nickname == name }?.let { person(it.id) } }
                m.file?.let { Attachment(state, it, image) }
                s.cards[m.id]?.let { CardView(s, key, m, it) }
            }
            val small = buildList {
                if (m.id in s.edited) add(tr("modifié"))
                if (mark != null && mark.until > 0) add(tr("s'efface dans {}", span(((mark.until - clock) / 1000).coerceAtLeast(1))))
            }
            if (small.isNotEmpty()) Dim(small.joinToString(" · "), style = Type.tiny)
            s.reactions[m.id]?.let { Reactions(s, m, it) }
        }
    }
}

/** Le message cité : on le touche pour y aller. */
@Composable
private fun Quote(s: Server, link: Link) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val id = link.id ?: return
    val ours = link.tag == s.tag
    val m = remember(s.chats, s.quoted, id) { s.chats.values.firstNotNullOfOrNull { l -> l.find { it.message?.id == id }?.message } ?: s.quoted[id] }
    if (ours && m == null) LaunchedEffect(id) { store.fetch(id) }
    Row(
        Modifier.padding(vertical = 3.dp).clip(Round).background(pal.raised).clickable {
            if (ours) store.find(id) else link.server?.let { a -> store.ask(com.zogmate.app.Ask.Join(a, a.substringBefore('#'))) }
        }.padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(Icon.Reply, size = 18.dp, tint = pal.accentText)
        Column(Modifier.padding(start = 10.dp)) {
            val (head, body) = when {
                !ours -> tr("Message d'un autre serveur") to (link.server ?: "")
                m != null -> m.fromName to if (s.marks[id]?.sensitive == true) tr("Message sensible") else plain(m.text).ifEmpty { m.file?.name ?: "" }
                id in s.quoted -> tr("Message introuvable") to tr("Il a été supprimé, ou tu n'y as pas accès.")
                else -> tr("Message cité") to "…"
            }
            Txt(head, style = Type.tinyBold, color = if (m != null && ours) nameColor(s, m.fromIdentity, m.fromName) else pal.dim, lines = 1)
            Dim(body.replace(Regex("zogmate://\\S+\\s*"), ""), lines = 2)
        }
    }
}

@Composable
private fun Attachment(state: State, f: FileInfo, open: (FileInfo) -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val moving = state.transfers.find { it.id == f.id && !it.upload }
    val prefs by Local.prefs.collectAsState()
    if (f.isImage && !prefs.thrift && (state.account.showImages || f.size < 300_000)) {
        val here = arrived(f)
        Box(
            Modifier.padding(vertical = 4.dp).widthIn(max = 340.dp).heightIn(min = 80.dp, max = 320.dp).clip(Round).background(pal.raised).clickable { open(f) },
            Alignment.Center,
        ) {
            if (here != null) AsyncImage(here, f.name, Modifier.widthIn(min = 120.dp), contentScale = ContentScale.Fit)
            else Dim(moving?.let { "${it.done * 100 / it.total.coerceAtLeast(1)} %" } ?: tr("Chargement…"), Modifier.padding(40.dp))
        }
        return
    }
    if (f.mime.startsWith("video/")) return VideoBox(state, f)
    if (f.mime.startsWith("audio/")) return SoundBox(state, f)
    Row(
        Modifier.padding(vertical = 4.dp).widthIn(max = 380.dp).clip(Round).background(pal.raised)
            .clickable { store.fetchFile(f) { hands.openFile(it, f.mime) } }.padding(start = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(Icon.File)
        Column(Modifier.weight(1f, fill = false).padding(horizontal = 12.dp, vertical = 10.dp)) {
            Txt(f.name, style = Type.label, color = pal.strong, lines = 1)
            Dim(moving?.let { "${it.done * 100 / it.total.coerceAtLeast(1)} %" } ?: size(f.size), style = Type.tiny)
        }
        RoundButton(Icon.Download, tr("Enregistrer {}", f.name), { store.fetchFile(f) { hands.saveFile(it, f.name, f.mime) } })
    }
}

@OptIn(ExperimentalLayoutApi::class, ExperimentalFoundationApi::class)
@Composable
private fun Reactions(s: Server, m: Message, all: List<Reaction>) {
    val store = LocalStore.current
    var who by remember { mutableStateOf<Reaction?>(null) }
    FlowRow(Modifier.padding(vertical = 4.dp), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
        for (r in all) {
            val mine = s.identity in r.by
            Row(
                Modifier.clip(Pill).background(if (mine) pal.on else pal.raised)
                    .combinedClickable(onLongClick = { who = r }) { store.react(m.id, r.emoji) }.heightIn(min = 34.dp).padding(horizontal = 11.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Txt(r.emoji, style = Type.body)
                Txt("${r.by.size}", Modifier.padding(start = 6.dp), Type.tinyBold, if (mine) pal.onInk else pal.text)
            }
        }
    }
    who?.let { r -> Sheet({ who = null }) { SheetTitle(r.emoji, r.names.joinToString(", ")) } }
}

@Composable
private fun CardView(s: Server, key: String, m: Message, card: Card) {
    val store = LocalStore.current
    val now = System.currentTimeMillis() / 1000
    card.body.poll?.let { poll ->
        val mine = card.votes.indices.filter { s.identity in card.votes[it].by }
        val closed = card.ends in 1..now
        val open = !closed && mine.isEmpty()
        var picks by rememberSaveable(m.id) { mutableStateOf(emptyList<Int>()) }
        val total = card.votes.flatMap { it.by }.distinct().size
        Column(Modifier.padding(vertical = 4.dp).widthIn(max = 420.dp).fillMaxWidth().clip(Big).background(pal.raised).padding(14.dp), Arrangement.spacedBy(8.dp)) {
            Txt(poll.question, style = Type.label, color = pal.strong)
            Dim(
                when {
                    closed -> tr("Sondage terminé")
                    !open -> tr("Tu as voté")
                    poll.multiple -> tr("Choisis une ou plusieurs réponses, puis vote. Ton vote sera définitif.")
                    else -> tr("Choisis une réponse, puis vote. Ton vote sera définitif.")
                },
                style = Type.tiny,
            )
            poll.answers.forEachIndexed { i, answer ->
                val n = card.votes.getOrNull(i)?.by?.size ?: 0
                val on = i in picks || i in mine
                Box(
                    Modifier.fillMaxWidth().clip(Pill).background(pal.field).clickable(enabled = open) {
                        picks = if (i in picks) picks - i else if (poll.multiple) picks + i else listOf(i)
                    },
                ) {
                    Box(Modifier.matchParentSize()) { Box(Modifier.fillMaxHeight().fillMaxWidth(if (total == 0) 0f else n / total.toFloat()).background(pal.hover)) }
                    Row(Modifier.heightIn(min = 46.dp).padding(horizontal = 14.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Glyph(if (on) Icon.Done else Icon.Check, size = 19.dp, tint = if (on) pal.accentText else pal.strongest)
                        Txt(answer, Modifier.weight(1f).padding(horizontal = 10.dp), Type.small, pal.strong)
                        Dim(if (total == 0) "0 %" else "${n * 100 / total} %", style = Type.tiny)
                    }
                }
            }
            val left = if (card.ends > 0 && !closed) " · " + tr("encore {}", span(card.ends - now)) else ""
            Dim((if (total == 0) tr("Aucun vote") else if (total == 1) tr("1 vote") else tr("{} votes", total)) + left, style = Type.tiny)
            Row(Modifier.fillMaxWidth(), Arrangement.End, Alignment.CenterVertically) {
                if (!closed && (m.fromIdentity == s.identity || s.mayAt(key, Right.DELETE))) Button(tr("Terminer"), { store.send("ClosePoll") { put("id", m.id) } })
                if (open) Button(tr("Voter"), { store.vote(m.id, picks) }, Modifier.padding(start = 8.dp), main = true, enabled = picks.isNotEmpty())
            }
        }
    }
    card.body.event?.let { e ->
        Column(Modifier.padding(vertical = 4.dp).widthIn(max = 420.dp).fillMaxWidth().clip(Big).background(pal.raised).padding(14.dp), Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Glyph(Icon.Event, size = 26.dp, tint = pal.accentText)
                Column(Modifier.padding(start = 12.dp)) {
                    Txt(e.name, style = Type.label, color = pal.strong)
                    Dim(moment(e.start) + if (e.end > e.start) " – ${hour(e.end)}" else "")
                    if (e.place.isNotEmpty()) Dim(e.place)
                }
            }
            if (e.about.isNotEmpty()) Txt(e.about, style = Type.small)
            val mine = card.votes.indexOfFirst { s.identity in it.by }
            Choice(
                listOf(tr("Je participe"), tr("Peut-être"), tr("Je ne viens pas")).mapIndexed { i, t -> i to "$t  ${card.votes.getOrNull(i)?.by?.size ?: 0}" }, mine,
            ) { i -> store.vote(m.id, if (i == mine) emptyList() else listOf(i)) }
        }
    }
}

// --- Un message choisi ------------------------------------------------------------------------------------

private val QUICK = listOf("👍", "❤️", "😂", "😮", "😢", "🔥")

@Composable
private fun MessageSheet(state: State, s: Server, key: String, m: Message, close: () -> Unit, edit: (Long) -> Unit, reply: (Long) -> Unit) {
    val store = LocalStore.current
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    var page by remember { mutableStateOf("") }
    val mine = m.from == s.me || (m.fromIdentity == s.identity && s.identity.isNotEmpty())
    val private = key.startsWith("d")
    when (page) {
        "emoji" -> return EmojiSheet(close) { store.react(m.id, it); close() }
        "accuse" -> return AccuseSheet(state, s, Reported(m.fromIdentity, m.fromName, m), close)
        "delete" -> return Confirm(tr("Supprimer ce message ?"), plain(m.text).take(200).ifEmpty { m.file?.name ?: "" }, tr("Supprimer"), close) { store.delete(m.id) }
    }
    Sheet(close) {
        if (s.mayAt(key, Right.REACT)) Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), Arrangement.SpaceBetween) {
            val recent = (store.now.account.recentEmojis + QUICK).distinct().take(6)
            for (e in recent) Box(Modifier.size(48.dp).clip(Pill).background(pal.raised).clickable { store.react(m.id, e); close() }, Alignment.Center) { Txt(e, style = Type.body.copy(fontSize = 23.sp)) }
            RoundButton(Icon.React, tr("Choisir un autre émoji"), { page = "emoji" }, back = pal.raised)
        }
        if (s.closedWhy(key).isEmpty()) Item(tr("Répondre"), icon = Icon.Reply, onClick = { reply(m.id); close() })
        if (m.text.isNotBlank()) Item(tr("Copier le texte"), icon = Icon.Copy, onClick = { clipboard.setText(AnnotatedString(store.plainText(m.text))); close() })
        if (!private && s.tag.isNotEmpty()) Item(tr("Copier le lien"), sub = tr("Collé dans un message, il cite celui-ci."), icon = Icon.Link, onClick = { clipboard.setText(AnnotatedString(linkTo(s, m.id))); close() })
        m.file?.takeIf { it.mime == "image/gif" }?.let { f ->
            Item(tr("Ajouter à mes GIF"), icon = Icon.Gif, onClick = {
                store.fetchFile(f) { file -> store.toast(if (GifShelf.add(context.filesDir, file)) tr("GIF ajouté à ta collection.") else tr("Ce GIF n'a pas pu être ajouté.")) }
                close()
            })
        }
        if (mine && m.text.isNotBlank() && s.cards[m.id] == null) Item(tr("Modifier"), icon = Icon.Edit, onClick = { edit(m.id); close() })
        val pinned = s.pins[key].orEmpty().any { it.id == m.id }
        if (!private && s.mayAt(key, Right.PIN)) Item(if (pinned) tr("Détacher") else tr("Épingler"), icon = if (pinned) Icon.PinOff else Icon.Pin, onClick = { store.pin(m.id, !pinned); close() })
        if (!mine && m.fromIdentity.isNotEmpty()) Item(tr("Signaler"), icon = Icon.Megaphone, onClick = { page = "accuse" })
        if (mine || (!private && s.mayAt(key, Right.DELETE))) Item(tr("Supprimer"), icon = Icon.Delete, danger = true, onClick = { page = "delete" })
    }
}

fun linkTo(s: Server, id: Long) = "zogmate://${s.address}/m/${s.tag}-$id"

@Composable
private fun Pins(s: Server, key: String, names: List<String>, close: () -> Unit) {
    val store = LocalStore.current
    Sheet(close) {
        SheetTitle(tr("Messages épinglés"))
        val shut = store.now.account.shutOut
        val all = s.pins[key].orEmpty().filter { it.fromIdentity !in shut }
        if (all.isEmpty()) Dim(tr("Garde ici ce qui doit se retrouver : touche longtemps un message, puis « Épingler »."), Modifier.padding(8.dp))
        for (m in all) Found(s, m) { close(); store.find(m.id) }
    }
}

@Composable
private fun Found(s: Server, m: Message, where: Boolean = false, go: () -> Unit) = Item(
    m.fromName + if (where) " · ${s.title(s.keyOf(m))}" else "", sub = "${moment(m.time)}\n${plain(m.text).ifEmpty { m.file?.name ?: "" }.take(220)}",
    before = { NamedFlame(s, m.fromIdentity, m.fromName, 40.dp) }, onClick = go,
)

@Composable
fun FindSheet(state: State, s: Server, channel: Long?, close: () -> Unit) {
    val store = LocalStore.current
    var text by rememberSaveable { mutableStateOf("") }
    var here by rememberSaveable { mutableStateOf(channel != null) }
    LaunchedEffect(text, here) {
        delay(350)
        store.search(text, channel.takeIf { here })
    }
    Sheet({ store.search("", null); close() }) {
        SheetTitle(tr("Chercher dans les messages"))
        Field(text, { text = it }, hint = tr("Des mots, un pseudo…"), icon = Icon.Search)
        if (channel != null) {
            Spacer(Modifier.padding(5.dp))
            Choice(listOf(true to tr("Ce canal"), false to tr("Tout le serveur")), here) { here = it }
        }
        Spacer(Modifier.padding(5.dp))
        val f = s.search
        if (f.text.isNotEmpty() && !f.waiting && f.results.isEmpty()) Dim(tr("Aucun message ne contient « {} ».", f.text), Modifier.padding(10.dp))
        for (m in f.results) if (m.fromIdentity !in state.account.shutOut) Found(s, m, where = true) { close(); store.find(m.id) }
        if (f.more) Button(tr("Voir plus"), { store.search(f.text, channel.takeIf { here }, more = true) }, Modifier.fillMaxWidth())
        if (f.waiting) Dim(tr("Recherche…"), Modifier.padding(10.dp))
    }
}

@Composable
private fun PollForm(s: Server, key: String, close: () -> Unit) {
    val store = LocalStore.current
    var question by rememberSaveable { mutableStateOf("") }
    var answers by rememberSaveable { mutableStateOf(listOf("", "")) }
    var several by rememberSaveable { mutableStateOf(false) }
    var hours by rememberSaveable { mutableStateOf(24L) }
    val good = answers.map { it.trim() }.filter { it.isNotEmpty() }.distinct()
    Sheet(close) {
        SheetTitle(tr("Lancer un sondage"))
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Field(question, { question = it }, hint = tr("Ta question"), limit = 200)
            answers.forEachIndexed { i, a -> Field(a, { t -> answers = answers.toMutableList().also { it[i] = t } }, hint = tr("Réponse {}", i + 1), limit = 80) }
            if (answers.size < 10) Button(tr("Ajouter une réponse"), { answers = answers + "" }, icon = Icon.Add)
            Toggle(tr("Plusieurs réponses possibles"), several) { several = it }
            Choice(listOf(1L to tr("1 h"), 24L to tr("1 jour"), 72L to tr("3 jours"), 168L to tr("7 jours")), hours) { hours = it }
        }
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Lancer"), { store.poll(key, Poll(question.trim(), good, several, hours * 3600)); close() }, main = true, enabled = question.isNotBlank() && good.size > 1)
        }
    }
}

// --- Écrire --------------------------------------------------------------------------------------------------

@Composable
private fun Composer(state: State, s: Server, key: String, names: List<String>, editing: Message?, answering: Message?, done: () -> Unit) {
    val store = LocalStore.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val drafts = Drafts
    var text by remember(key, state.address) { mutableStateOf(drafts["${state.address} $key"] ?: "") }
    var file by remember(key) { mutableStateOf<File?>(null) }
    var marks by remember(key) { mutableStateOf(Marks()) }
    var page by remember { mutableStateOf("") }
    LaunchedEffect(editing?.id) { if (editing != null) text = editing.text }
    fun write(t: String) {
        text = t
        if (editing == null) drafts["${state.address} $key"] = t
    }
    fun take(uri: Uri?) {
        if (uri == null) return
        scope.launch {
            file = withContext(Dispatchers.IO) { runCatching { copyIn(context, uri) }.getOrNull() }
            if (file == null) store.toast(tr("Impossible de lire ce fichier."), error = true)
        }
    }
    Shared.file?.let { f -> LaunchedEffect(f) { file = f; Shared.file = null } }
    Shared.text?.let { t -> LaunchedEffect(t) { write(t); Shared.text = null } }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia(), ::take)
    val any = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), ::take)
    fun send() {
        val t = text.trim()
        val f = file
        when {
            editing != null -> if (t.isNotEmpty() && t != editing.text) store.edit(editing.id, t)
            t.isEmpty() && f == null -> return
            else -> {
                val full = if (answering != null && s.tag.isNotEmpty()) linkTo(s, answering.id) + "\n" + t else t
                if (f != null) store.sendFile(key, f.path, full, marks) else store.say(key, full, marks)
            }
        }
        write("")
        file = null
        marks = Marks()
        drafts.remove("${state.address} $key")
        done()
    }
    val closed = if (state.online) s.closedWhy(key) else tr("Connexion perdue : tes messages attendront le retour.")
    Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 8.dp, vertical = 6.dp)) {
        if (closed.isNotEmpty()) {
            Dim(closed, Modifier.fillMaxWidth().clip(Pill).background(pal.field).padding(16.dp), align = androidx.compose.ui.text.style.TextAlign.Center)
            return@Column
        }
        // Taper « @ » propose les gens.
        val typed = Regex("(?:^|\\s)@([\\p{L}\\p{N}_-]*)$").find(text)?.groupValues?.get(1)
        if (typed != null) {
            val found = names.filter { it.startsWith(typed, ignoreCase = true) && it != s.self?.nickname }.take(8)
            if (found.isNotEmpty()) LazyRow(Modifier.padding(bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                items(found) { n -> Button("@$n", { write(text.dropLast(typed.length) + n + " ") }) }
            }
        }
        val banner = editing?.let { tr("Tu modifies ton message") } ?: answering?.let { tr("Réponse à {}", it.fromName) }
        if (banner != null) Strip(if (editing != null) Icon.Edit else Icon.Reply, banner) { if (editing != null) write(""); done() }
        file?.let { f -> Strip(Icon.Attach, "${f.name} · ${size(f.length())}") { file = null } }
        if (marks.lifetime > 0 || marks.sensitive) Strip(
            Icon.Recent, listOfNotNull(tr("Éphémère : {}", span(marks.lifetime)).takeIf { marks.lifetime > 0 }, tr("Contenu sensible").takeIf { marks.sensitive }).joinToString(" · "),
        ) { marks = Marks() }
        state.transfers.filter { it.upload }.forEach { t -> Dim(tr("Envoi de {} : {} %", t.name, t.done * 100 / t.total.coerceAtLeast(1)), Modifier.padding(8.dp), Type.tiny, lines = 1) }
        Row(verticalAlignment = Alignment.Bottom) {
            if (editing == null) RoundButton(Icon.Add, tr("Joindre, sondage, message éphémère"), { page = "add" })
            Field(
                text, ::write, Modifier.weight(1f), hint = tr("Écrire dans {}", s.title(key)), lines = 6, limit = LONGEST,
                keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                trailing = { Box(Modifier.padding(start = 6.dp).size(26.dp).clip(Pill).clickable { page = "emoji" }) { Glyph(Icon.Mood, size = 26.dp, label = tr("Émojis")) } },
            )
            val ready = text.isNotBlank() || file != null
            RoundButton(
                if (editing != null) Icon.Check else Icon.Send, if (editing != null) tr("Enregistrer") else tr("Envoyer"), ::send, Modifier.padding(start = 6.dp),
                back = if (ready) pal.accent else pal.raised, tint = if (ready) pal.ink else pal.dim, enabled = ready,
            )
        }
    }
    when (page) {
        "emoji" -> EmojiSheet({ page = "" }, if (s.may(Right.UPLOAD) && editing == null) { f: File -> page = ""; store.sendFile(key, f.path, "") } else null) { write(text + it); store.used(it) }
        "add" -> Sheet({ page = "" }) {
            SheetTitle(tr("Ajouter à ton message"))
            if (s.may(Right.UPLOAD)) {
                Item(tr("Photo ou vidéo"), icon = Icon.Image, onClick = { page = ""; photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) })
                Item(tr("Fichier"), sub = if (s.perms.maxFileBytes > 0) tr("{} au plus", size(s.perms.maxFileBytes)) else "", icon = Icon.Attach, onClick = { page = ""; any.launch(arrayOf("*/*")) })
            }
            if (s.protocol >= 14 && s.mayAt(key, Right.CARDS) && !key.startsWith("d")) Item(tr("Sondage"), icon = Icon.Poll, onClick = { page = "poll" })
            Toggle(tr("Contenu sensible"), marks.sensitive, tr("Il faut le toucher pour le voir."), Icon.Eye) { marks = marks.copy(sensitive = it) }
            Dim(tr("S'efface après"), Modifier.padding(start = 12.dp, top = 8.dp, bottom = 6.dp), Type.tinyBold)
            Choice(LIFETIMES.map { it to if (it == 0L) tr("Jamais") else span(it) }, marks.lifetime) { marks = marks.copy(lifetime = it) }
        }
        "poll" -> PollForm(s, key) { page = "" }
    }
}

@Composable
private fun Strip(icon: Icon, text: String, close: () -> Unit) = Row(
    Modifier.fillMaxWidth().padding(bottom = 6.dp).clip(Pill).background(pal.raised).padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically,
) {
    Glyph(icon, size = 18.dp, tint = pal.accentText)
    Txt(text, Modifier.weight(1f).padding(horizontal = 10.dp), Type.small, lines = 1)
    RoundButton(Icon.Close, tr("Annuler"), close, size = 44.dp)
}

/** Ce qu'on a commencé à écrire, gardé tant que l'app vit. */
private val Drafts = mutableMapOf<String, String>()

/** Ce qu'une autre app vient de partager vers Zogmate. */
object Shared {
    var text by mutableStateOf<String?>(null)
    var file by mutableStateOf<File?>(null)
}

/** Copie un fichier choisi dans le téléphone là où le cœur sait le lire. */
fun copyIn(context: android.content.Context, uri: Uri): File {
    val name = context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    } ?: uri.lastPathSegment ?: "fichier"
    val dir = File(context.cacheDir, "envois/${System.currentTimeMillis()}").apply { mkdirs() }
    // Les envois d'hier ne servent plus.
    dir.parentFile?.listFiles()?.filter { it.lastModified() < System.currentTimeMillis() - 86_400_000 }?.forEach { it.deleteRecursively() }
    val out = File(dir, safeName(name))
    context.contentResolver.openInputStream(uri)!!.use { i -> out.outputStream().use(i::copyTo) }
    return out
}
