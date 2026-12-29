package com.zogmate.ui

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
private sealed interface Leaf {
    val key: String

    data class Room(val c: Channel, val depth: Int, val folded: Boolean?) : Leaf {
        override val key get() = "c${c.id}"
    }

    data class Someone(val p: Person, val depth: Int) : Leaf {
        override val key get() = "p${p.id}"
    }
}

private fun leaves(s: Server, folded: Set<Long>): List<Leaf> = buildList {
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
    var whole by rememberSaveable { mutableStateOf(false) }
    var folded by remember(state.address) { mutableStateOf(emptySet<Long>()) }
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
            if (state.online && s.protocol >= 20) RoundButton(Icon.Search, tr("Chercher dans les messages"), { finding = true })
            RoundButton(Icon.Menu, tr("Menu du serveur"), { menu = true })
        }
        if (s.me == 0L) {
            Empty(tr("On entre…"), tr("Connexion à {}", state.address), action = { Button(tr("Annuler"), { store.leave() }) })
            return@Column
        }
        val tree = remember(s.channels, s.people, s.bots, folded) { leaves(s, folded) }
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(start = 10.dp, end = 10.dp, bottom = 16.dp)) {
            if (!state.account.sceneHidden && s.myChannel != 0L) item(key = "lobby") {
                if (!whole) Box(Modifier.padding(bottom = 8.dp).fillMaxWidth().height(248.dp).clip(Big)) {
                    LobbyScene(state, voices, s, Modifier.fillMaxSize(), false, { whole = true }) { person = it }
                    RoundButton(Icon.Fullscreen, tr("Voir le lobby en grand"), { whole = true }, Modifier.align(Alignment.TopEnd).padding(8.dp), back = Color(0x99141518), tint = Color.White)
                } else Box(Modifier.height(248.dp))
            }
            item(key = "jeu") { GameBanner(state, Modifier.padding(bottom = 8.dp)) }
            item(key = "global") {
                RoomRow(tr("Global"), Icon.Global, 0, unread = s.unread["s"] ?: 0, hot = "s" in s.mentioned, onClick = { store.openChat("s") }, onLong = {})
            }
            items(tree, key = { it.key }, contentType = { it::class }) { leaf ->
                when (leaf) {
                    is Leaf.Room -> Room(s, leaf, state.play.game(leaf.c.id), Modifier.animateItem(), { channel = leaf.c.id }) {
                        folded = if (leaf.c.id in folded) folded - leaf.c.id else folded + leaf.c.id
                    }
                    is Leaf.Someone -> PersonRow(s, leaf.p, voices, leaf.depth, Modifier.animateItem()) { person = leaf.p.id }
                }
            }
        }
    }
    if (whole && s.myChannel != 0L) androidx.compose.ui.window.Dialog({ whole = false }, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        LobbyScreen(state, voices, s, { whole = false }) { person = it }
    }
    if (menu) ServerMenu(state, s) { menu = false }
    if (finding) FindSheet(state, s, null) { finding = false }
    person?.let { id -> s.people[id]?.let { PersonSheet(state, s, it) { person = null } } }
    channel?.let { id -> s.channels[id]?.let { ChannelSheet(state, s, it) { channel = null } } }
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
        onClick = { if (text || here) store.openChat(key) else store.join(c.id) },
        game = game?.kind,
        talk = if (text || shut) null else ({ store.openChat(key) }),
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RoomRow(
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
        when (p.role) {
            Role.Admin -> Glyph(Icon.Crown, size = 18.dp, tint = pal.gold, label = tr("Administrateur"))
            Role.Moderator -> Glyph(Icon.Shield, size = 18.dp, label = tr("Modérateur"))
            Role.Member -> Unit
        }
        if (p.sharing) Live(s, p)
        if (p.id in s.muzzled) Glyph(Icon.Block, size = 19.dp, tint = pal.red, label = tr("Rendu muet par un modérateur"))
        if (p.muted) Glyph(Icon.MicOff, size = 19.dp, tint = pal.red, label = tr("Micro coupé"))
        if (p.deafened) Glyph(Icon.HeadsetOff, size = 19.dp, tint = pal.red, label = tr("Son coupé"))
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
private fun ServerMenu(state: State, s: Server, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var page by remember { mutableStateOf("") }
    when (page) {
        "new" -> return ChannelForm(s, null, null, close)
        "others" -> return Sheet(close) {
            SheetTitle(tr("Changer de serveur"))
            for (b in state.account.servers.filter { !com.zogmate.app.sameServer(it.address, state.address) }) Item(
                com.zogmate.app.shownName(b), sub = b.address, before = { ServerIcon(com.zogmate.app.shownName(b), null, 42.dp) },
                onClick = { close(); hands.join(b.address) },
            )
            Item(tr("Rejoindre un autre serveur"), icon = Icon.Add, onClick = { page = "join" })
        }
        "join" -> return JoinSheet(close)
        "setup" -> return SetupSheet(state, close)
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
        Item(tr("Inviter un ami"), sub = tr("Envoie le lien de ce serveur"), icon = Icon.PersonAdd, onClick = { hands.share(invitation(state.address)); close() })
        if (s.mayCreate) Item(tr("Créer un canal"), icon = Icon.Add, onClick = { page = "new" })
        if (s.may(Right.SERVER)) Item(tr("Réglages du serveur"), icon = Icon.Settings, onClick = { store.openSetup(); page = "setup" })
        if (s.may(Right.NICKNAME)) Item(tr("Changer de pseudo"), icon = Icon.Edit, onClick = { page = "name" })
        if (s.rules.isNotBlank()) Item(tr("Lire le règlement"), icon = Icon.Gavel, onClick = { page = "rules" })
        if (!s.isAdmin) Item(tr("J'ai une clé d'administrateur"), icon = Icon.Key, onClick = { page = "key" })
        Item(tr("Changer de serveur"), icon = Icon.Server, onClick = { page = "others" })
        Item(tr("Quitter le serveur"), icon = Icon.Leave, danger = true, onClick = { close(); store.leave() })
    }
}

/** Le nom, l'accueil et les limites du serveur. Les rôles et les images se règlent sur PC. */
@Composable
private fun SetupSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val setup = state.setup ?: return Sheet(close) { SheetTitle(tr("Réglages du serveur"), tr("Un instant…")) }
    fun was(key: String) = setup[key].text() ?: ""
    fun count(key: String) = was(key).takeIf { it != "0" } ?: ""
    var name by rememberSaveable(setup) { mutableStateOf(was("name")) }
    var motd by rememberSaveable(setup) { mutableStateOf(was("motd")) }
    var rules by rememberSaveable(setup) { mutableStateOf(was("rules")) }
    var locked by rememberSaveable(setup) { mutableStateOf(was("password").isNotEmpty()) }
    var password by rememberSaveable(setup) { mutableStateOf(was("password")) }
    var people by rememberSaveable(setup) { mutableStateOf(count("max_clients")) }
    var size by rememberSaveable(setup) { mutableStateOf(count("max_file_mb")) }
    val digits = KeyboardOptions(keyboardType = KeyboardType.Number)
    @Composable
    fun label(text: String) = Txt(text, Modifier.padding(start = 6.dp, top = 14.dp, bottom = 6.dp), Type.tinyBold, pal.dim)
    Sheet(close) {
        SheetTitle(tr("Réglages du serveur"), tr("Les rôles et les images se règlent sur ton PC."))
        label(tr("Nom"))
        Field(name, { name = it }, limit = 48)
        label(tr("Message d'accueil"))
        Field(motd, { motd = it }, limit = 500, lines = 4)
        label(tr("Règlement, à accepter avant d'entrer"))
        Field(rules, { rules = it }, limit = 4000, lines = 8, hint = tr("Vide : pas de règlement"))
        Toggle(tr("Mot de passe"), locked, icon = Icon.Lock) { locked = it }
        if (locked) Field(password, { password = it }, limit = 128, hint = tr("Mot de passe du serveur"))
        label(tr("Nombre de personnes au plus"))
        Field(people, { t -> people = t.filter(Char::isDigit).take(5) }, hint = tr("Sans limite"), keyboard = digits)
        label(tr("Taille d'un fichier au plus, en Mo"))
        Field(size, { t -> size = t.filter(Char::isDigit).take(7) }, hint = tr("Sans limite"), keyboard = digits)
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Enregistrer"), {
                store.saveSetup {
                    put("name", name.trim()); put("motd", motd.trim()); put("rules", rules.trim())
                    put("password", password.takeIf { locked && it.isNotEmpty() })
                    put("max_clients", people.toLongOrNull() ?: 0); put("max_file_mb", size.toLongOrNull() ?: 0)
                }
                close()
            }, main = true, enabled = name.isNotBlank() && (!locked || password.isNotEmpty()))
        }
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
private fun ChannelSheet(state: State, s: Server, c: Channel, close: () -> Unit) {
    val store = LocalStore.current
    var page by remember { mutableStateOf("") }
    when (page) {
        "edit" -> return ChannelForm(s, c, null, close)
        "new" -> return ChannelForm(s, null, c.id, close)
        "delete" -> return Confirm(
            tr("Supprimer « {} » ?", c.name), tr("Ses messages et ses sous-canaux partent avec lui. C'est définitif."), tr("Supprimer"), close,
        ) { store.send("DeleteChannel") { put("channel", c.id) } }
    }
    val text = s.textOnly(c.id)
    val shut = s.lockedOut(c.id)
    Sheet(close) {
        SheetTitle(c.name, s.abouts[c.id] ?: c.topic)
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
            Item(tr("Modifier le canal"), icon = Icon.Edit, onClick = { page = "edit" })
            Item(tr("Supprimer le canal"), icon = Icon.Delete, danger = true, onClick = { page = "delete" })
        }
    }
}

/** Créer un canal, ou le modifier. */
@Composable
private fun ChannelForm(s: Server, c: Channel?, parent: Long?, close: () -> Unit) {
    val store = LocalStore.current
    var name by rememberSaveable { mutableStateOf(c?.name ?: "") }
    var topic by rememberSaveable { mutableStateOf(c?.topic ?: "") }
    var text by rememberSaveable { mutableStateOf(c != null && s.textOnly(c.id)) }
    var locked by rememberSaveable { mutableStateOf(c?.hasPassword == true) }
    var key by rememberSaveable { mutableStateOf("") }
    var most by rememberSaveable { mutableStateOf(c?.maxClients?.takeIf { it > 0 }?.toString() ?: "") }
    val lasting = s.may(Right.CHANNELS)
    var permanent by rememberSaveable { mutableStateOf(lasting) }
    var quiet by rememberSaveable { mutableStateOf(c != null && s.isQuiet(c.id)) }
    var noText by rememberSaveable { mutableStateOf(c != null && s.silences[c.id]?.text == true) }
    var noVoice by rememberSaveable { mutableStateOf(c != null && s.silences[c.id]?.voice == true) }
    fun go() {
        val password = key.trim().takeIf { locked && it.isNotEmpty() }
        if (c == null) {
            if (text) store.send("CreateTextChannel") { put("name", name.trim()); put("parent", parent); put("password", password) }
            else store.send("CreateChannel") { put("name", name.trim()); put("parent", parent); put("password", password); put("permanent", permanent) }
        } else {
            store.send("EditChannel") {
                put("channel", c.id); put("name", name.trim()); put("topic", topic.trim()); put("password", password)
                put("keep_password", locked && password == null); put("max_clients", most.toLongOrNull()?.takeIf { it > 0 })
            }
            if (quiet != s.isQuiet(c.id)) store.sendRaw("SetChannelRule", com.zogmate.core.json.encodeToJsonElement(ChannelRule(c.id, quiet, s.lockOf(c.id))))
            val old = s.silences[c.id] ?: ChannelSilence(c.id)
            val new = ChannelSilence(c.id, noText, noVoice)
            if (old != new) store.sendRaw("SetChannelSilence", com.zogmate.core.json.encodeToJsonElement(new))
        }
        close()
    }
    Sheet(close) {
        SheetTitle(if (c != null) tr("Modifier le canal") else if (parent != null) tr("Créer dans « {} »", s.channels[parent]?.name) else tr("Créer un canal"))
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (c == null && lasting) Choice(listOf(false to tr("Vocal"), true to tr("Texte seulement")), text) { text = it }
            Field(name, { name = it }, hint = tr("Nom du canal"), limit = 64)
            if (c != null) Field(topic, { topic = it }, hint = tr("Sujet, en quelques mots"), limit = 200)
            Column {
                Toggle(tr("Mot de passe"), locked, icon = Icon.Lock) { locked = it }
                if (locked) Field(key, { key = it }, hint = if (c?.hasPassword == true) tr("Laisse vide pour garder le même") else tr("Mot de passe du canal"), secret = true)
                if (c == null && lasting && !text) Toggle(tr("Garder le canal quand il est vide"), permanent, icon = Icon.Pin) { permanent = it }
                if (c != null) {
                    if (!text) {
                        Toggle(tr("Ne pas déranger"), quiet, tr("Ni pokes ni chuchotements venus d'ailleurs."), Icon.Quiet) { quiet = it }
                        Toggle(tr("Couper la voix"), noVoice, tr("On y écrit seulement."), Icon.MicOff) { noVoice = it }
                    }
                    Toggle(tr("Couper les messages"), noText, icon = Icon.Forum) { noText = it }
                }
            }
            if (c != null && !text) Field(most, { most = it.filter(Char::isDigit).take(3) }, hint = tr("Nombre de places (vide : sans limite)"), icon = Icon.People,
                keyboard = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Number))
        }
        Actions {
            Button(tr("Annuler"), close)
            Button(if (c == null) tr("Créer") else tr("Enregistrer"), ::go, main = true, enabled = name.isNotBlank())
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
    when (page) {
        "poke" -> return Prompt(tr("Poker {}", p.nickname), "", tr("Envoyer"), 200, close, tr("Son application sonne et vibre, avec ton message si tu en mets un."), empty = true, hint = tr("Message (facultatif)")) { text ->
            store.send("Poke") { put("client", p.id); put("message", text); put("voice", state.account.pokeVoice) }
        }
        "kick" -> return Prompt(tr("Expulser {} ?", p.nickname), "", tr("Expulser"), 200, close, tr("Cette personne pourra revenir."), empty = true, hint = tr("Raison (facultatif)")) { why ->
            store.send("Kick") { put("client", p.id); put("reason", why) }
        }
        "ban" -> return BanSheet(s, p, close)
        "move" -> return Sheet(close) {
            SheetTitle(tr("Déplacer {} vers", p.nickname))
            for (c in s.channels.values.filter { it.id != p.channel && !s.textOnly(it.id) }.sortedBy { s.channelPath(it.id) }) Item(
                c.name, icon = Icon.Volume, onClick = { store.send("Move") { put("client", p.id); put("channel", c.id) }; close() },
            )
        }
        "role" -> return Sheet(close) {
            SheetTitle(tr("Rôle de {}", p.nickname))
            val all = s.customRoles.map { it.id } + listOf(2, 1, 0)
            for (k in all.sortedByDescending { k -> s.customRoles.find { it.id == k }?.let { it.base.ordinal * 10 + 5 } ?: (k * 10) }) Item(
                td(s.roleStyle(k)?.name ?: ""), icon = Icon.Shield,
                after = { if (s.roleKey(p) == k) Glyph(Icon.Check, tint = pal.accentText) },
                onClick = {
                    if (s.protocol >= 12) store.send("AssignRole") { put("client", p.id); put("role", k) }
                    else store.send("SetRole") { put("client", p.id); put("role", Role.entries[k].name) }
                    close()
                },
            )
        }
    }
    LaunchedEffect(p.id) { store.send("GetPresence") { put("client", p.id) } }
    Sheet(close) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            PersonFlame(s, p, 92.dp)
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
        s.profiles[p.identity]?.about?.takeIf { it.isNotBlank() }?.let { Txt(it, Modifier.padding(horizontal = 8.dp, vertical = 12.dp), Type.body) }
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
        Toggle(tr("Bloquer ses pokes"), b.pokes, icon = Icon.Block) { store.block(p, b.copy(pokes = it)) }
        Toggle(tr("Bloquer ses chuchotements"), b.whispers, icon = Icon.Block) { store.block(p, b.copy(whispers = it)) }
        val tools = s.canMove(p) || s.canKick(p) || s.canBan(p) || s.canMuzzle(p) || s.isAdmin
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
            if (s.isAdmin) Item(tr("Changer son rôle"), icon = Icon.Shield, onClick = { page = "role" })
            if (s.canKick(p)) Item(tr("Expulser"), icon = Icon.Leave, danger = true, onClick = { page = "kick" })
            if (s.canBan(p)) Item(tr("Bannir"), icon = Icon.Gavel, danger = true, onClick = { page = "ban" })
        }
    }
}

@Composable
private fun BanSheet(s: Server, p: Person, close: () -> Unit) {
    val store = LocalStore.current
    var minutes by rememberSaveable { mutableStateOf<Long?>(60) }
    var why by rememberSaveable { mutableStateOf("") }
    val most = s.perms.maxBanHours.takeIf { it > 0 && !s.isAdmin }?.times(60)
    val all = listOf(60L to tr("1 h"), 1440L to tr("1 jour"), 10080L to tr("7 jours"), null to tr("Toujours"))
        .filter { (m, _) -> most == null || (m != null && m <= most) }
    Sheet(close) {
        SheetTitle(tr("Bannir {}", p.nickname), tr("Cette personne ne pourra plus entrer sur ce serveur pendant ce temps."))
        if (all.isNotEmpty()) Choice(all, minutes) { minutes = it }
        Spacer(Modifier.padding(5.dp))
        Field(why, { why = it }, hint = tr("Raison (facultatif)"), limit = 200)
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Bannir"), { store.send("Ban") { put("client", p.id); put("reason", why.trim()); put("minutes", minutes ?: most) }; close() }, danger = true)
        }
    }
}
