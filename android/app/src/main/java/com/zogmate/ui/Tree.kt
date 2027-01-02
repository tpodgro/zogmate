package com.zogmate.ui

import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zogmate.app.Blocked
import com.zogmate.app.Phase
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.app.tagOf
import com.zogmate.model.*
import com.zogmate.model.Target
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.input.KeyboardType
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

/** Une ligne de l'arbre des canaux. */
internal sealed interface Leaf {
    val key: String

    data class Room(val c: Channel, val depth: Int, val folded: Boolean?) : Leaf {
        override val key get() = "c${c.id}"
    }

    data class Someone(val p: Person, val depth: Int) : Leaf {
        override val key get() = "p${p.id}"
    }
}

internal fun leaves(s: Server, folded: Set<Long>): List<Leaf> = buildList {
    fun walk(parent: Long?, depth: Int) {
        for (c in s.children(parent)) {
            val kids = s.children(c.id).isNotEmpty()
            val shut = c.id in folded
            add(Leaf.Room(c, depth, if (kids) shut else null))
            s.inside(c.id).forEach { add(Leaf.Someone(it, depth + 1)) }
            if (!shut && depth < 12) walk(c.id, depth + 1)
        }
    }
    walk(null, 0)
}

@Composable
fun ServerPage(state: State, voices: Voices) {
    val store = LocalStore.current
    val s = state.server ?: return
    var menu by remember { mutableStateOf(false) }
    var person by rememberSaveable { mutableStateOf<Long?>(null) }
    var channel by rememberSaveable { mutableStateOf<Long?>(null) }
    var finding by rememberSaveable { mutableStateOf(false) }
    var folded by remember(state.address) { mutableStateOf(emptySet<Long>()) }
    var desk by rememberSaveable { mutableStateOf(false) }
    val scroll = androidx.compose.foundation.lazy.rememberLazyListState()
    var tuned by rememberSaveable { mutableStateOf<Long?>(null) }
    LaunchedEffect(state.desk, s.described) {
        if (!state.desk || !s.described) return@LaunchedEffect
        if (s.adminable) desk = true else store.toast(tr("Tu n'es plus administrateur de ce serveur."), error = true)
        store.openDesk(false)
    }
    if (desk) return ServerDesk(state, s) { desk = false }
    tuned?.let { id -> s.channels[id]?.let { return ChannelDesk(state, s, it, "") { tuned = null } } }
    Column {
        Row(
            Modifier.fillMaxWidth().clip(Round).clickable { menu = true }.padding(start = 16.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ServerIcon(s.name.ifEmpty { state.address }, s.icon, 46.dp)
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Txt(s.name.ifEmpty { state.address.substringBefore('#') }, Modifier.semantics { heading() }, Type.head, pal.strong, lines = 1)
                val n = s.people.values.count { !s.isBot(it) }
                Dim(if (!state.online && s.me == 0L) tr("Connexion…") else if (n < 2) tr("{} personne", n) else tr("{} personnes", n))
            }
            BellButton(state)
            if (state.online && s.protocol >= 20) RoundButton(Icon.Search, tr("Chercher dans les messages"), { finding = true }, size = 44.dp)
            RoundButton(Icon.Menu, tr("Menu du serveur"), { menu = true }, size = 44.dp)
        }
        LaunchedEffect(Tour.on) { if (Tour.on) scroll.scrollToItem(0) }
        if (s.me == 0L) {
            Empty(tr("On entre…"), tr("Connexion à {}", state.address), action = { Button(tr("Annuler"), { store.leave() }) })
            return@Column
        }
        val tree = remember(s.channels, s.people, s.bots, folded) { leaves(s, folded) }
        LazyColumn(Modifier.weight(1f), scroll, PaddingValues(start = 10.dp, end = 10.dp, bottom = 16.dp)) {
            // Une ligne toujours là : ce qui apparaît dessous pousse la liste au lieu de rester caché au-dessus.
            item(key = "haut") { Spacer(Modifier.height(1.dp)) }
            item(key = "propositions") { Offers(state, Modifier.padding(bottom = 8.dp)) }
            s.banner?.let { b -> item(key = "banniere") { BannerLink(b, Modifier.padding(bottom = 8.dp)) } }
            item(key = "jeu") { GameBanner(state, Modifier.padding(bottom = 8.dp)) }
            item(key = "global") {
                RoomRow(tr("Global"), Icon.Global, 0, unread = s.unread["s"] ?: 0, hot = "s" in s.mentioned, onClick = { store.openChat("s") }, onLong = {})
            }
            for (p in s.unseenShares) item(key = "vu${p.id}") {
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 8.dp, end = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    PersonFlame(s, p, 40.dp)
                    Column(Modifier.weight(1f).padding(start = 4.dp)) {
                        Txt(p.nickname, style = Type.label, color = nameColor(s, p.identity, p.nickname), lines = 1)
                        Dim(tr("Montre son écran à tout le serveur"), lines = 1)
                    }
                    Live(s, p)
                }
            }
            items(tree, key = { it.key }, contentType = { it::class }) { leaf ->
                when (leaf) {
                    is Leaf.Room -> Room(s, leaf, state.play.game(leaf.c.id), Modifier.animateItem().then(if (leaf.c.id == s.myChannel) Modifier.mark("canal") else Modifier), { channel = leaf.c.id }) {
                        folded = if (leaf.c.id in folded) folded - leaf.c.id else folded + leaf.c.id
                    }
                    is Leaf.Someone -> PersonRow(s, leaf.p, voices, leaf.depth, Modifier.animateItem().then(if (leaf.p.id != s.me && leaf.p.channel == s.myChannel) Modifier.mark("gens") else Modifier)) { person = leaf.p.id }
                }
            }
        }
    }
    if (menu) ServerMenu(state, s, { desk = true }) { menu = false }
    if (finding) FindSheet(state, s, null) { finding = false }
    person?.let { id -> s.people[id]?.let { PersonSheet(state, s, it) { person = null } } }
    channel?.let { id -> s.channels[id]?.let { ChannelSheet(state, s, it, { tuned = id }) { channel = null } } }
}

@Composable
private fun Room(s: Server, leaf: Leaf.Room, game: com.zogmate.game.Brief?, modifier: Modifier, menu: () -> Unit, fold: () -> Unit) {
    val store = LocalStore.current
    val c = leaf.c
    val key = "c${c.id}"
    val text = s.textOnly(c.id)
    val here = c.id == s.myChannel
    val shut = s.lockedOut(c.id)
    val full = c.maxClients?.let { m -> if (m > 0) "${s.inside(c.id).size}/$m" else null }
    RoomRow(
        c.name, if (text) Icon.Tag else if (s.isQuiet(c.id)) Icon.Quiet else Icon.Volume, leaf.depth, modifier, on = here,
        faded = shut, lock = if (shut) Icon.Locked else if (s.needsPassword(c) || c.id in s.hidden) Icon.Lock else null,
        extra = full ?: "", unread = s.unread[key] ?: 0, hot = key in s.mentioned, fresh = c.id in s.activity,
        folded = leaf.folded, fold = fold, onLong = menu,
        onClick = { if (text) store.openChat(key) else store.join(c.id) },
        game = game?.kind,
        talk = if (text || shut) null else ({ store.openChat(key) }),
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun RoomRow(
    name: String, icon: Icon, depth: Int, modifier: Modifier = Modifier, on: Boolean = false, faded: Boolean = false,
    lock: Icon? = null, extra: String = "", unread: Int = 0, hot: Boolean = false, fresh: Boolean = false, folded: Boolean? = null,
    fold: () -> Unit = {}, onClick: () -> Unit, onLong: () -> Unit, talk: (() -> Unit)? = null, game: com.zogmate.game.Kind? = null,
) {
    Row(
        modifier.fillMaxWidth().padding(start = (depth.coerceAtMost(6) * 14).dp, top = 2.dp).clip(Pill)
            .background(if (on) pal.raised else androidx.compose.ui.graphics.Color.Transparent)
            .combinedClickable(onClick = onClick, onLongClick = onLong).heightIn(min = 48.dp).padding(start = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val lit = on || unread > 0 || fresh
        Glyph(icon, tint = if (on) pal.accentText else pal.dim)
        Txt(name, Modifier.padding(start = 10.dp).weight(1f), Type.label, if (faded) pal.dim else if (lit) pal.strong else pal.text, lines = 1)
        if (game != null) Glyph(game.icon, Modifier.padding(horizontal = 4.dp), 18.dp, pal.accentText, tr("Partie en cours : {}", game.title))
        if (lock != null) Glyph(lock, Modifier.padding(horizontal = 4.dp), 17.dp, label = tr("Accès limité"))
        if (extra.isNotEmpty()) Dim(extra, Modifier.padding(horizontal = 6.dp))
        if (fresh && unread == 0) Box(Modifier.padding(horizontal = 4.dp).clip(Pill).background(pal.strong).padding(4.dp))
        if (unread > 0) Count(unread, hot || on)
        if (folded != null) RoundButton(if (folded) Icon.Next else Icon.Up, if (folded) tr("Déplier {}", name) else tr("Replier {}", name), fold, tint = pal.dim)
        if (talk != null) RoundButton(Icon.Forum, tr("Lire la discussion de {}", name), talk, tint = pal.dim) else Spacer(Modifier.width(12.dp))
    }
}

@Composable
fun PersonRow(s: Server, p: Person, voices: Voices, depth: Int, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val talking = if (p.id == s.me) voices.me else p.id in voices.speaking
    Row(
        modifier.fillMaxWidth().padding(start = (depth.coerceAtMost(7) * 14).dp).clip(Pill).clickable(onClick = onClick)
            .heightIn(min = 48.dp).padding(start = 8.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        PersonFlame(s, p, 40.dp, talking = talking)
        Txt(p.nickname, Modifier.weight(1f).padding(start = 4.dp), Type.label, nameColor(s, p.identity, p.nickname), lines = 1)
        if (p.id in voices.whisperers) Glyph(Icon.Whisper, size = 19.dp, tint = pal.accentText, label = tr("Te chuchote"))
        if (p.role != Role.Admin && s.isBoss(p.channel, p.identity)) Glyph(Icon.Key, size = 17.dp, tint = pal.gold, label = tr("Administrateur de ce canal"))
        RoleBadge(s, s.roleKey(p))
        if (p.sharing) Live(s, p)
        if (s.onTwitch(p)) OnTwitch(s, p)
        if (p.id in s.muzzled) Glyph(Icon.Block, size = 19.dp, tint = pal.red, label = tr("Rendu muet par un modérateur"))
        if (p.muted) Glyph(Icon.MicOff, size = 19.dp, tint = pal.red, label = tr("Micro coupé"))
        if (p.deafened) Glyph(Icon.HeadsetOff, size = 19.dp, tint = pal.red, label = tr("Son coupé"))
    }
}

/** En direct sur Twitch : un toucher et on regarde. */
@Composable
private fun OnTwitch(s: Server, p: Person) {
    val hands = LocalHands.current
    val label = tr("{} est en direct sur Twitch", p.nickname)
    Row(
        Modifier.clip(Pill).background(pal.raised).clickable(onClickLabel = tr("Regarder son stream Twitch")) { hands.link("https://www.twitch.tv/${s.twitchOf(p)}") }
            .semantics { contentDescription = label }.heightIn(min = 40.dp).padding(horizontal = 12.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
    ) {
        Glyph(Icon.Live, size = 18.dp, tint = pal.accentText)
        Txt("Twitch", style = Type.tinyBold, color = pal.strong, lines = 1)
    }
}

/** Maintenir pour parler : un bouton large, facile à trouver sans regarder. */
@Composable
fun TalkButton() {
    val store = LocalStore.current
    val haptic = LocalHapticFeedback.current
    var down by remember { mutableStateOf(false) }
    Box(
        Modifier.fillMaxWidth().padding(top = 8.dp).clip(Pill).background(if (down) pal.accent else pal.raised).heightIn(min = 64.dp)
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown()
                    down = true
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    store.talk(true)
                    try {
                        waitForUpOrCancellation()
                    } finally {
                        down = false
                        store.talk(false)
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) { Txt(if (down) tr("On t'entend") else tr("Maintiens pour parler"), style = Type.label, color = if (down) pal.ink else pal.strong) }
}

// --- Le serveur ---------------------------------------------------------------------------------------

@Composable
private fun ServerMenu(state: State, s: Server, setup: () -> Unit, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var page by remember { mutableStateOf("") }
    var about by remember { mutableStateOf<com.zogmate.model.Bookmark?>(null) }
    when (page) {
        "new" -> return ChannelForm(state, s, null, close)
        "others" -> return Sheet(close) {
            SheetTitle(tr("Changer de serveur"), tr("Touche un serveur pour voir qui s'y trouve, sans quitter celui-ci."))
            for (b in state.account.servers.filter { !com.zogmate.app.sameServer(it.address, state.address) }) Item(
                com.zogmate.app.shownName(b), sub = b.address, before = { ServerIcon(com.zogmate.app.shownName(b), null, 42.dp, kept = b.icon) },
                // D'abord voir qui s'y trouve : ma voix reste ici tant que je n'y entre pas.
                onClick = { close(); store.peek(b) }, onLong = { about = b; page = "about" },
                after = { RoundButton(Icon.More, tr("Options de {}", com.zogmate.app.shownName(b)), { about = b; page = "about" }) },
            )
            Item(tr("Rejoindre un autre serveur"), icon = Icon.Add, onClick = { page = "join" })
        }
        "about" -> about?.let { return BookmarkSheet(state, it, close) }
        "join" -> return JoinSheet(close)
        "rules" -> return Sheet(close) {
            SheetTitle(tr("Règlement"))
            Txt(s.rules, Modifier.padding(6.dp))
        }
        "name" -> return Prompt(tr("Ton pseudo sur ce serveur"), s.self?.nickname ?: "", tr("Changer"), 32, close) { name ->
            store.send("SetNickname") { put("nickname", name) }
        }
        "key" -> return Prompt(tr("Clé d'administrateur"), "", tr("Valider"), 200, close, tr("Elle s'affiche au premier lancement du serveur.")) { key ->
            store.send("UsePrivilegeKey") { put("key", key) }
        }
    }
    Sheet(close) {
        SheetTitle(s.name)
        Item(tr("Inviter un ami"), sub = tr("Envoie le lien de ce serveur"), icon = Icon.PersonAdd, onClick = { hands.share(invitation(s.alias ?: s.shorter ?: state.address)); close() })
        if (s.mayCreate) Item(tr("Créer un canal"), icon = Icon.Add, onClick = { page = "new" })
        if (s.adminable) Item(tr("Réglages du serveur"), icon = Icon.Settings, onClick = { close(); setup() })
        if (s.may(Right.NICKNAME)) Item(tr("Changer de pseudo"), icon = Icon.Edit, onClick = { page = "name" })
        if (s.rules.isNotBlank()) Item(tr("Lire le règlement"), icon = Icon.Gavel, onClick = { page = "rules" })
        if (!s.isAdmin) Item(tr("J'ai une clé d'administrateur"), icon = Icon.Key, onClick = { page = "key" })
        Item(tr("Changer de serveur"), icon = Icon.Server, onClick = { page = "others" })
        Item(tr("Quitter le serveur"), icon = Icon.Leave, danger = true, onClick = { close(); store.leave() })
    }
}

@Composable
fun Prompt(title: String, start: String, action: String, limit: Int, close: () -> Unit, sub: String = "", secret: Boolean = false, empty: Boolean = false, lines: Int = 1, hint: String = "", done: (String) -> Unit) {
    var text by rememberSaveable { mutableStateOf(start) }
    fun go() {
        if (text.isNotBlank() || empty) {
            done(text.trim())
            close()
        }
    }
    Sheet(close) {
        SheetTitle(title, sub)
        Field(text, { text = it }, limit = limit, secret = secret, lines = lines, hint = hint, done = if (lines == 1) ::go else null)
        Actions {
            Button(tr("Annuler"), close)
            Button(action, ::go, main = true, enabled = empty || text.isNotBlank())
        }
    }
}

@Composable
fun Confirm(title: String, text: String, action: String, close: () -> Unit, done: () -> Unit) = Sheet(close) {
    SheetTitle(title, text)
    Actions {
        Button(tr("Annuler"), close)
        Button(action, { done(); close() }, danger = true)
    }
}

// --- Un canal -------------------------------------------------------------------------------------------

@Composable
private fun ChannelSheet(state: State, s: Server, c: Channel, tune: () -> Unit, close: () -> Unit) {
    val store = LocalStore.current
    var page by remember { mutableStateOf("") }
    when (page) {
        "new" -> return ChannelForm(state, s, c.id, close)
        "move" -> return MoveChannelSheet(s, c, close)
        "delete" -> return DropChannel(c, close)
    }
    val text = s.textOnly(c.id)
    val shut = s.lockedOut(c.id)
    Sheet(close) {
        SheetTitle(c.name, s.abouts[c.id]?.ifEmpty { null } ?: c.topic)
        s.extras[c.id]?.banner?.let { b -> BannerLink(b, Modifier.padding(bottom = 10.dp)) }
        Facts(s, c)
        if (!text && c.id != s.myChannel && !shut) Item(tr("Entrer dans le canal"), icon = Icon.Join, onClick = { store.join(c.id); close() })
        if (!shut) Item(tr("Lire la discussion"), icon = Icon.Forum, onClick = { store.openChat("c${c.id}"); close() })
        if (c.id in s.opened && c.id != s.myChannel) Item(tr("Ne plus suivre la discussion"), icon = Icon.Close, onClick = { store.closeReading(c.id); close() })
        if (c.id in s.openChannels && c.id != s.myChannel && s.may(Right.LISTEN)) {
            val on = s.listening[s.me] == c.id
            Item(if (on) tr("Ne plus écouter") else tr("Écouter sans entrer"), icon = Icon.Hearing, onClick = {
                store.send("Listen") { put("channel", if (on) null else c.id) }
                close()
            })
        }
        state.play.game(c.id)?.takeIf { s.protocol >= 46 && c.id != s.myChannel && !shut }?.let { game ->
            Item(tr("Regarder la partie"), sub = game.kind.title, icon = game.kind.icon, onClick = { store.games.watch(c.id); close() })
        }
        if (s.mayCreate) Item(tr("Créer un sous-canal"), icon = Icon.Add, onClick = { page = "new" })
        if (s.manages(c)) {
            Item(tr("Régler le canal"), sub = tr("Son nom, sa bannière, qui entre et ce qu'on y fait"), icon = Icon.Settings, onClick = { close(); tune() })
            if (s.may(Right.CHANNELS) && s.channels.size > 1) Item(tr("Déplacer le canal"), icon = Icon.Move, onClick = { page = "move" })
            Item(tr("Supprimer le canal"), icon = Icon.Delete, danger = true, onClick = { page = "delete" })
        }
    }
}

// --- Une personne -----------------------------------------------------------------------------------------

@Composable
fun PersonSheet(state: State, s: Server, p: Person, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val mine = p.id == s.me
    var page by remember { mutableStateOf("") }
    var giving by remember { mutableStateOf<com.zogmate.model.Goods?>(null) }
    giving?.let { g -> com.zogmate.flame.Closet.wardrobe?.let { return GiveSheet(state, g, it, p.identity, close) } }
    when (page) {
        "audience" -> return AudienceSheet(s, p.id, close)
        "poke" -> return PokeSheet(state, s, p, close)
        "kick" -> return Prompt(tr("Expulser {} ?", p.nickname), "", tr("Expulser"), 200, close, tr("Cette personne pourra revenir."), empty = true, hint = tr("Raison (facultatif)")) { why ->
            store.send("Kick") { put("client", p.id); put("reason", why) }
        }
        "ban" -> return BanSheet(tr("Bannir {}", p.nickname), tr("Cette personne ne pourra plus entrer sur ce serveur pendant ce temps."), s.perms.maxBanHours.takeIf { !s.isAdmin } ?: 0, close) { why, seconds ->
            if (s.protocol >= 41) store.send("BanFor") { put("client", p.id); put("reason", why); put("seconds", seconds) }
            else store.send("Ban") { put("client", p.id); put("reason", why); put("minutes", seconds?.let { (it + 59) / 60 }) }
        }
        "bar" -> return BanSheet(tr("Bannir {} de « {} »", p.nickname, s.channels[p.channel]?.name), tr("La personne sort du canal et n'y revient pas, pour un temps ou pour toujours."), 0, close) { why, seconds ->
            store.send("BanFromChannel") { put("channel", p.channel); put("person", com.zogmate.core.json.encodeToJsonElement(com.zogmate.model.Someone(p.identity, p.nickname))); put("reason", why); put("seconds", seconds) }
        }
        "accuse" -> return AccuseSheet(state, s, Reported(p.identity, p.nickname), close)
        "move" -> return Sheet(close) {
            SheetTitle(tr("Déplacer {} vers", p.nickname))
            for (c in s.channels.values.filter { it.id != p.channel && !s.textOnly(it.id) }.sortedBy { s.channelPath(it.id) }) Item(
                c.name, icon = Icon.Volume, onClick = { store.send("Move") { put("client", p.id); put("channel", c.id) }; close() },
            )
        }
        "role" -> return RolePick(s, tr("Rôle de {}", p.nickname), s.roleKey(p), close) { k ->
            if (s.protocol >= 12) store.send("AssignRole") { put("client", p.id); put("role", k) }
            else store.send("SetRole") { put("client", p.id); put("role", Role.entries[k].name) }
        }
    }
    var large by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(p.id) { store.send("GetPresence") { put("client", p.id) } }
    Sheet(close) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.clip(Big).clickable(role = androidx.compose.ui.semantics.Role.Button, onClickLabel = tr("Agrandir sa flamme")) { large = true }) { PersonFlame(s, p, 92.dp) }
            if (large) Portrait(p.identity.ifEmpty { p.nickname }, p.nickname, s.colorOf(p.identity, p.nickname), s.shapes[p.identity] ?: 0, s.skins[p.identity].orEmpty(), calm(state)) { large = false }
            Column(Modifier.padding(start = 14.dp)) {
                Txt(p.nickname, Modifier.semantics { heading() }, Type.title, nameColor(s, p.identity, p.nickname), lines = 1)
                val role = s.roleStyle(s.roleKey(p))
                Txt("${td(role?.name ?: "")} · #${tagOf(p.identity)}", style = Type.small, color = if (role != null && s.roleKey(p) > 0) readable(role.color, pal.light) else pal.dim)
                s.presence[p.id]?.let { v ->
                    val since = v.connected + (System.currentTimeMillis() - v.at) / 1000
                    Dim(if (v.idle > 300) tr("Inactif depuis {}", span(v.idle)) else tr("Connecté depuis {}", span(since)))
                }
            }
        }
        (if (mine) state.sparks.owned else s.proofs[p.identity]?.owned)?.let { CardMedals(it, Modifier.padding(start = 8.dp, top = 10.dp)) }
        s.profiles[p.identity]?.about?.takeIf { it.isNotBlank() }?.let { Txt(it, Modifier.padding(horizontal = 8.dp, vertical = 12.dp), Type.body) }
        s.twitchOf(p).takeIf { it.isNotEmpty() }?.let { channel ->
            Item(if (s.onTwitch(p)) tr("Regarder son stream Twitch") else tr("Chaîne Twitch"), sub = "twitch.tv/$channel", icon = Icon.Live, onClick = { hands.link("https://www.twitch.tv/$channel") })
        }
        (if (mine) state.sparks.owned else s.proofs[p.identity]?.owned)?.takeIf { !s.isBot(p) }?.let { o ->
            val may = !mine && state.sparks.wallet?.sending?.gifts == true
            Wishes(if (mine) tr("Tes envies") else tr("Ses envies"), o, if (may) ({ g -> store.purse.hush(); giving = g }) else null)
        }
        Spacer(Modifier.padding(top = 6.dp))
        if (mine) {
            Dim(tr("C'est toi. Ta flamme et ton pseudo se règlent dans l'onglet Toi."), Modifier.padding(8.dp))
            return@Sheet
        }
        val a = state.account
        if (p.channel == s.myChannel || s.listening[s.me] == p.channel) {
            var v by remember(p.id) { mutableStateOf(a.userVolumes[p.identity] ?: 1f) }
            Gauge(tr("Volume de sa voix"), v, 0f..2f, "${(v * 100).toInt()} %", done = { store.volume(p, (v * 20).toInt() / 20f) }) { v = it }
        }
        if (p.sharing && s.mayWatch(p)) Item(tr("Regarder son partage"), icon = Icon.Monitor, onClick = { close(); store.look(p.id) })
        if (p.sharing) s.audience(p.id).size.let { n ->
            Item(if (n == 0) tr("Personne ne regarde son partage") else if (n == 1) tr("1 personne regarde son partage") else tr("{} personnes regardent son partage", n), icon = Icon.Eye, enabled = n > 0, onClick = { page = "audience" })
        }
        if (s.may(Right.PRIVATE)) Item(tr("Écrire en privé"), icon = Icon.Mail, onClick = { close(); store.openDm(p) })
        state.account.friends.find { it.identity == p.identity && it.callable }?.takeIf { !state.inCall }?.let { f ->
            Item(tr("Appeler"), sub = tr("Directement, sans serveur"), icon = Icon.Call, onClick = { close(); hands.call(f.identity) })
        }
        if (s.may(Right.WHISPER) && p.channel != 0L) {
            val on = state.whisperTo == p.id
            val no = s.noWhisper(p)
            Item(
                if (on) tr("Arrêter de chuchoter") else tr("Chuchoter"), sub = no.ifEmpty { tr("Ta voix ne va plus qu'à cette personne, où qu'elle soit.") },
                icon = Icon.Whisper, enabled = no.isEmpty() || on, onClick = { store.whisper(if (on) null else p.id); close() },
            )
        }
        if (s.may(Right.POKE)) {
            val no = s.noPoke(p)
            Item(tr("Poker"), sub = no, icon = Icon.Poke, enabled = no.isEmpty(), onClick = { page = "poke" })
        }
        val friend = a.friends.any { it.identity == p.identity }
        if (friend) Item(tr("Retirer de tes amis"), icon = Icon.Heart, onClick = { store.unfriend(p.identity); close() })
        else Item(
            tr("Ajouter en ami"), sub = if (p.id in s.sentRequests) tr("Demande envoyée") else "", icon = Icon.PersonAdd, enabled = p.id !in s.sentRequests,
            onClick = { store.askFriend(p); close() },
        )
        val b = a.blocked[p.identity] ?: Blocked()
        val shut = p.identity in a.shutOut
        if (!shut) {
        Toggle(tr("Bloquer ses pokes"), b.pokes, icon = Icon.Block) { store.block(p, b.copy(pokes = it)) }
        Toggle(tr("Bloquer ses chuchotements"), b.whispers, icon = Icon.Block) { store.block(p, b.copy(whispers = it)) }
        Toggle(tr("Ignorer ses objets"), b.tosses, tr("Pendant les jeux, tu ne verras ni n'entendras plus ce que cette personne lance"), Icon.Block) { store.block(p, b.copy(tosses = it)) }
        }
        Toggle(tr("Bloquer cette personne"), shut, tr("Tu ne la lis plus, tu ne l'entends plus, et elle ne peut plus t'écrire. Elle n'en saura rien."), Icon.Block) {
            if (it) store.shutOut(p.identity, p.nickname) else store.unblock(p.identity)
        }
        if (!s.isBot(p)) Item(tr("Signaler"), sub = tr("Au créateur de Zogmate"), icon = Icon.Megaphone, onClick = { page = "accuse" })
        val here = s.channels[p.channel]
        val tended = s.fine && here != null && !s.isBot(p) && p.role != Role.Admin && s.manages(here)
        val barred = tended && p.channel != s.home && !s.isBoss(p.channel, p.identity)
        val roles = s.mayAssign(s.roleKey(p)) && s.roleOrder.count { s.mayAssign(it) } > 1
        val tools = s.canMove(p) || s.canKick(p) || s.canBan(p) || s.canMuzzle(p) || roles || tended
        if (tools) {
            Txt(tr("Modération"), Modifier.padding(start = 12.dp, top = 14.dp, bottom = 2.dp), Type.tinyBold, pal.dim)
            if (s.canMove(p)) Item(tr("Déplacer"), icon = Icon.Move, onClick = { page = "move" })
            if (s.canMuzzle(p)) {
                val on = p.id in s.muzzled
                Item(if (on) tr("Rendre la parole") else tr("Rendre muet pour tous"), icon = Icon.MicOff, onClick = {
                    store.send("Muzzle") { put("client", p.id); put("on", !on) }
                    close()
                })
            }
            if (roles) Item(tr("Changer son rôle"), sub = s.roleName(s.roleKey(p)), icon = Icon.Shield, onClick = { page = "role" })
            if (s.canKick(p)) Item(tr("Expulser"), icon = Icon.Leave, danger = true, onClick = { page = "kick" })
            if (tended) {
                val boss = s.isBoss(p.channel, p.identity)
                Toggle(tr("Administrateur de ce canal"), boss, tr("Règle ce canal et choisit qui y entre, sans aucun droit sur le reste du serveur"), Icon.Crown) { on ->
                    val old = s.access[p.channel] ?: com.zogmate.model.Access()
                    fun List<com.zogmate.model.Someone>.less() = filter { it.identity != p.identity }
                    val me = com.zogmate.model.Someone(p.identity, p.nickname)
                    val next = old.copy(admins = if (on) old.admins.less() + me else old.admins.less(), guests = old.guests.less(), banned = emptyList())
                    store.send("SetChannelAccess") { put("channel", p.channel); put("access", com.zogmate.core.json.encodeToJsonElement(next)) }
                }
            }
            if (barred) Item(tr("Exclure de « {} »", here?.name), sub = tr("La personne sort du canal, une fois : elle peut y revenir"), icon = Icon.Leave, danger = true, onClick = {
                store.send("Move") { put("client", p.id); put("channel", s.home) }
                close()
            })
            if (barred && s.protocol >= 41) Item(tr("Bannir de « {} »", here?.name), icon = Icon.Block, danger = true, onClick = { page = "bar" })
            if (s.canBan(p)) Item(tr("Bannir"), icon = Icon.Gavel, danger = true, onClick = { page = "ban" })
        }
    }
}
