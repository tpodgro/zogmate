package com.zogmate.ui

import androidx.compose.foundation.layout.size
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.material3.CircularProgressIndicator
import com.zogmate.app.Go
import com.zogmate.app.Folder
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.app.addressIn
import com.zogmate.app.codeOf
import com.zogmate.app.sameServer
import com.zogmate.app.shownName
import com.zogmate.app.Voices
import com.zogmate.flame.FlameView
import com.zogmate.model.Bookmark
import com.zogmate.model.Friend
import com.zogmate.model.Mood
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import com.zogmate.model.tr
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

/** Le premier écran : un pseudo suffit, ou le code donné par son PC. */
@Composable
fun Welcome() {
    val store = LocalStore.current
    var linking by rememberSaveable { mutableStateOf(false) }
    var name by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    /** Rien, ou ce qui peut être le code d'un ami ou d'un créateur. */
    val fits = code.isBlank() || (code.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' || it == ' ' } && code.count { it != '-' && it != ' ' } in 3..16)
    fun enter() {
        if (name.isNotBlank() && fits) store.patch { put("nickname", name.trim()); put("terms", com.zogmate.app.TERMS); if (code.isNotBlank()) put("sponsor_code", code.trim()) }
    }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        FlameView(name.ifBlank { "Zogmate" }, if (name.isBlank()) 0xff502b else flameColor(name, null), 148.dp)
        Spacer(Modifier.height(20.dp))
        Txt(tr("Bienvenue sur Zogmate"), Modifier.semantics { heading() }, Type.title, pal.strong, align = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Dim(tr("Parle avec tes amis, sans compte ni publicité. Choisis juste ton pseudo."), Modifier.widthIn(max = 380.dp), Type.body, align = TextAlign.Center)
        Spacer(Modifier.height(28.dp))
        Column(Modifier.widthIn(max = 420.dp)) {
            Field(
                name, { name = it }, hint = tr("Ton pseudo"), icon = Icon.Person, limit = 32, done = ::enter, back = pal.panel,
                keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Words),
            )
            Dim(tr("Code d'invitation (facultatif)"), Modifier.padding(start = 6.dp, top = 14.dp, bottom = 6.dp))
            Field(code, { code = it }, hint = tr("Celui d'un ami ou d'un créateur"), icon = Icon.Handshake, limit = 32, done = ::enter, back = pal.panel)
            if (!fits) Txt(tr("Ce code n'est pas complet. Corrige-le, ou laisse vide."), Modifier.padding(start = 6.dp, top = 6.dp), Type.small, pal.red)
            Spacer(Modifier.height(14.dp))
            val hands = LocalHands.current
            Txt(
                tr("En continuant, tu acceptes les conditions d'utilisation. Touche ici pour les lire."),
                Modifier.padding(bottom = 10.dp).clip(Round).clickable(role = androidx.compose.ui.semantics.Role.Button) { hands.link(termsPage()) }.heightIn(min = 48.dp).padding(6.dp), Type.small, pal.accentText,
            )
            Button(tr("C'est parti"), ::enter, Modifier.fillMaxWidth(), main = true, enabled = name.isNotBlank() && fits)
            Spacer(Modifier.height(12.dp))
            Button(tr("J'ai déjà Zogmate sur mon PC"), { linking = true }, Modifier.fillMaxWidth(), icon = Icon.Devices)
        }
    }
    if (linking) LinkSheet { linking = false }
}

/** Reprendre son compte avec le code affiché par un autre appareil. */
@Composable
fun LinkSheet(close: () -> Unit) {
    val store = LocalStore.current
    val scope = rememberCoroutineScope()
    var code by rememberSaveable { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    /** Plus aucun appareil : son code de secours suffit. */
    var rescuing by rememberSaveable { mutableStateOf(false) }
    val length = if (rescuing) RESCUE_LENGTH else CODE_LENGTH
    fun go() {
        if (code.length < length || busy) return
        busy = true
        scope.launch {
            val ok = store.claim(if (rescuing) grouped(code) else code)
            busy = false
            if (ok) {
                store.toast(tr("C'est fait : tes amis et tes serveurs sont là."))
                close()
            }
        }
    }
    Sheet(close) {
        SheetTitle(
            tr("Reprendre ton compte"),
            if (rescuing) tr("Avec le code de secours que tu as noté, ou son image.")
            else tr("Sur ton autre appareil, ouvre Réglages, « Mes appareils », puis « Ajouter un appareil »."),
        )
        var scanning by rememberSaveable { mutableStateOf(false) }
        if (canScan()) {
            Button(tr("Scanner le QR code"), { scanning = true }, Modifier.fillMaxWidth(), icon = Icon.Camera, main = true, enabled = !busy)
            Dim(tr("Ou tape le code affiché :"), Modifier.padding(start = 6.dp, top = 16.dp, bottom = 8.dp))
        }
        if (scanning) Scanner({ scanning = false }) { read -> scanning = false; rescuing = read.length == RESCUE_LENGTH; code = read; go() }
        if (busy) Row(
            Modifier.fillMaxWidth().padding(vertical = 10.dp).clip(Big).background(pal.field).padding(16.dp).semantics { liveRegion = LiveRegionMode.Polite },
            Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
        ) {
            CircularProgressIndicator(Modifier.size(24.dp), pal.accent, 3.dp)
            Column {
                Txt(tr("On cherche ton compte"), style = Type.label, color = pal.strong)
                Dim(if (rescuing) tr("Quelques secondes.") else tr("Garde le code affiché sur l'autre appareil. Cela peut prendre une minute."))
            }
        }
        // Avec un appareil photo, le clavier attend qu'on touche les cases : il cacherait le bouton.
        androidx.compose.runtime.key(rescuing) { CodeField(code, !canScan(), { next ->
            val full = next.length == length && next != code
            code = next
            // Le dernier caractère suffit : rien à valider.
            if (full) go()
        }, ::go, length, if (rescuing) 4 else 5, if (rescuing) 3 else 4, if (rescuing) tr("Ton code de secours") else tr("Code de ton PC")) }
        if (rescuing) {
            val open = openRescue { read -> code = read; go() }
            Item(tr("Ouvrir l'image du code"), sub = tr("Celle que tu as enregistrée, ou une photo"), icon = Icon.Image, enabled = !busy, onClick = open)
        }
        if (!busy) Item(
            if (rescuing) tr("Reprendre depuis un autre appareil") else tr("J'ai un code de secours"), icon = if (rescuing) Icon.Devices else Icon.Key,
            sub = if (rescuing) "" else tr("Si tu n'as plus ton PC ni ton ancien téléphone"), onClick = { rescuing = !rescuing; code = "" },
        )
        Actions {
            Button(tr("Annuler"), close)
            Button(if (busy) tr("Un instant…") else tr("Reprendre"), ::go, main = !canScan(), enabled = code.length == length && !busy)
        }
    }
}

@Composable
fun PageTitle(text: String, after: @Composable (RowScope.() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 14.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Txt(text, Modifier.weight(1f).semantics { heading() }, Type.title, pal.strong, lines = 1)
        after?.invoke(this)
    }
}

@Composable
fun ServersPage(state: State) {
    var adding by rememberSaveable { mutableStateOf(false) }
    Column {
        PageTitle(tr("Serveurs")) { BellButton(state) }
        if (state.ended.isNotEmpty()) Row(Modifier.padding(horizontal = 14.dp, vertical = 6.dp)) {
            Section("") { Item(state.ended, icon = Icon.Info) }
        }
        if (state.account.servers.isEmpty()) {
            Empty(
                tr("Aucun serveur pour l'instant"),
                tr("Demande à un ami l'adresse ou le lien de son serveur, puis colle-le ici."),
                art = { FlameView("Zogmate", 0xff502b, 110.dp) },
                action = { Button(tr("Rejoindre un serveur"), { adding = true }, icon = Icon.Add, main = true) },
            )
            OfferCard(state, Modifier.padding(horizontal = 14.dp))
        } else {
            Servers(state, Modifier.weight(1f))
            OfferCard(state, Modifier.padding(start = 14.dp, end = 14.dp, top = 8.dp))
            Box(Modifier.fillMaxWidth().padding(16.dp)) {
                Button(tr("Rejoindre un serveur"), { adding = true }, Modifier.fillMaxWidth(), icon = Icon.Add, main = true)
            }
        }
    }
    if (adding) JoinSheet { adding = false }
}

@Composable
fun Servers(state: State, modifier: Modifier = Modifier, picked: () -> Unit = {}) {
    val hands = LocalHands.current
    var about by remember { mutableStateOf<Bookmark?>(null) }
    val all = state.account.servers
    val groups = buildList {
        add(tr("Favoris") to all.filter { it.favorite && it.folder == 0 })
        add(tr("Récents") to all.filter { !it.favorite && it.folder == 0 }.reversed())
    }.filter { it.second.isNotEmpty() }
    val folders = state.account.folders
    val store = LocalStore.current
    var arranging by remember { mutableStateOf<Folder?>(null) }
    LazyColumn(modifier.fillMaxWidth(), contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp)) {
        @Composable
        fun row(b: Bookmark) {
            val here = state.server != null && sameServer(b.address, state.address)
            Item(
                shownName(b), sub = if (here) tr("Tu y es") else b.address, onClick = { picked(); hands.join(b.address) },
                onLong = { about = b }, before = { ServerIcon(shownName(b), state.server?.icon.takeIf { here }, 46.dp, kept = b.icon) },
                after = { RoundButton(Icon.More, tr("Options de {}", shownName(b)), { about = b }) },
            )
        }
        items(folders, key = { "dossier ${it.id}" }) { f ->
            val list = all.filter { it.folder == f.id }
            Section("") {
                Item(
                    f.name, sub = if (list.isEmpty()) tr("Vide") else if (list.size == 1) tr("1 serveur") else tr("{} serveurs", list.size), icon = if (f.open) Icon.FolderOpen else Icon.Folder,
                    onClick = { store.saveFolders(folders.map { if (it.id == f.id) it.copy(open = !it.open) else it }) }, onLong = { arranging = f },
                    after = { RoundButton(Icon.More, tr("Options de {}", f.name), { arranging = f }) },
                )
                if (f.open) for (b in list) row(b)
            }
        }
        items(groups, key = { it.first + it.second.first().address }) { (title, list) ->
            Section(if (groups.size > 1 || folders.isNotEmpty()) title else "") { for (b in list) row(b) }
        }
    }
    about?.let { BookmarkSheet(state, it) { about = null } }
    arranging?.let { FolderSheet(it) { arranging = null } }
}

@Composable
private fun FolderSheet(f: Folder, close: () -> Unit) {
    val store = LocalStore.current
    var naming by remember { mutableStateOf(false) }
    if (naming) return Prompt(tr("Nom du dossier"), f.name, tr("Enregistrer"), 40, close) { name ->
        store.saveFolders(store.now.account.folders.map { if (it.id == f.id) it.copy(name = name) else it })
    }
    Sheet(close) {
        SheetTitle(f.name)
        Item(tr("Renommer"), icon = Icon.Edit, onClick = { naming = true })
        Item(tr("Supprimer le dossier"), sub = tr("Ses serveurs restent dans ta liste."), icon = Icon.Delete, danger = true, onClick = { store.dropFolder(f.id); close() })
    }
}

@Composable
fun BookmarkSheet(state: State, b: Bookmark, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    fun change(f: (Bookmark) -> Bookmark?) {
        store.saveServers(store.now.account.servers.mapNotNull { if (it.address == b.address) f(it) else it })
        close()
    }
    var page by remember { mutableStateOf("") }
    if (page == "new") return Prompt(tr("Nom du dossier"), "", tr("Créer"), 40, close) { store.newFolder(it, b.address) }
    if (page == "folder") return Sheet(close) {
        SheetTitle(tr("Ranger dans un dossier"), shownName(b))
        for (f in store.now.account.folders) Item(f.name, icon = Icon.Folder, onClick = { change { it.copy(folder = f.id) } }, after = { if (f.id == b.folder) Glyph(Icon.Check, tint = pal.accentText) })
        if (b.folder != 0) Item(tr("Sortir du dossier"), icon = Icon.Undo, onClick = { change { it.copy(folder = 0) } })
        Item(tr("Nouveau dossier"), icon = Icon.Add, onClick = { page = "new" })
    }
    Sheet(close) {
        SheetTitle(shownName(b), b.address)
        Item(
            if (b.favorite) tr("Retirer des favoris") else tr("Mettre en favori"), icon = if (b.favorite) Icon.StarEmpty else Icon.Star,
            onClick = { change { it.copy(favorite = !it.favorite) } },
        )
        Item(tr("Ranger dans un dossier"), icon = Icon.Folder, onClick = { page = "folder" })
        Item(tr("Inviter un ami"), sub = tr("Envoie le lien de ce serveur"), icon = Icon.PersonAdd, onClick = { hands.share(invitation(b.address)); close() })
        val here = state.online && sameServer(b.address, state.address)
        if (b.address in state.account.adminOf) Item(
            // Il faut y être pour les voir, et donc quitter celui d'où je parle.
            if (here || state.phase == com.zogmate.app.Phase.Off) tr("Réglages du serveur") else tr("Entrer et ouvrir les réglages du serveur"), icon = Icon.Settings,
            onClick = {
                close()
                store.plan(com.zogmate.app.Landing(b.address, setup = true))
                hands.join(b.address)
            },
        )
        Item(tr("Retirer de la liste"), icon = Icon.Delete, danger = true, onClick = { change { null } })
    }
}

fun invitation(address: String) = "https://app.zogmate.com/?s=" + android.net.Uri.encode(address)

@Composable
fun JoinSheet(close: () -> Unit) {
    val hands = LocalHands.current
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    var text by rememberSaveable { mutableStateOf("") }
    fun go() {
        val address = addressIn(text)
        if (address.isNotBlank()) {
            close()
            hands.join(address)
        }
    }
    Sheet(close) {
        SheetTitle(tr("Rejoindre un serveur"), tr("Colle le lien ou l'adresse qu'on t'a donnés."))
        Field(
            text, { text = it }, hint = tr("zogma ou MonServeur#K7QF2M9XTB"), icon = Icon.Link, done = ::go,
            keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
            trailing = {
                if (text.isEmpty()) RoundButton(Icon.Paste, tr("Coller"), { text = clipboard.getText()?.text?.trim().orEmpty() })
                else RoundButton(Icon.Close, tr("Effacer"), { text = "" })
            },
        )
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Rejoindre"), ::go, main = true, enabled = text.isNotBlank())
        }
    }
}

// --- Amis -------------------------------------------------------------------------------------------

@Composable
fun FriendsPage(state: State) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    val a = state.account
    val server = state.server
    var adding by rememberSaveable { mutableStateOf(false) }
    var about by remember { mutableStateOf<Friend?>(null) }
    val here = server?.people?.values?.associateBy { it.identity }.orEmpty()
    LaunchedEffect(state.notes) { store.bell.see { it.go == Go.Friends } }
    Column {
        PageTitle(tr("Amis")) { Button(tr("Ajouter"), { adding = true }, icon = Icon.PersonAdd, main = a.friends.isEmpty()); BellButton(state) }
        LazyColumn(contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp)) {
            val asks = server?.requests.orEmpty().mapNotNull { server?.people?.get(it) }
            if (asks.isNotEmpty() || a.asks.isNotEmpty()) item {
                Section(tr("Ils veulent t'ajouter")) {
                    for (p in asks) Ask(p.nickname, p.identity, state) { yes -> store.answerFriend(p.id, yes) }
                    for (k in a.asks) Ask(k.name, k.identity, state) { yes -> store.answerAsk(k, yes) }
                }
            }
            val (on, off) = a.friends.sortedBy { it.name.lowercase() }.partition { it.identity in here }
            if (on.isNotEmpty()) item {
                Section(tr("Avec toi sur ce serveur")) {
                    for (f in on) {
                        val p = here.getValue(f.identity)
                        Item(
                            p.nickname, sub = server?.channels?.get(p.channel)?.name ?: "", onClick = { store.openDm(p) }, onLong = { about = f },
                            before = { PersonFlame(server!!, p, 44.dp) }, after = {
                                RoundButton(Icon.Mail, tr("Écrire à {}", p.nickname), { store.openDm(p) })
                                if (f.callable) RoundButton(Icon.Call, tr("Appeler {}", p.nickname), { hands.call(f.identity) })
                            },
                        )
                    }
                }
            }
            if (off.isNotEmpty()) item {
                Section(tr("Ailleurs")) {
                    for (f in off) Item(
                        f.name.ifEmpty { tr("Ami") },
                        sub = when {
                            f.awaited -> tr("Demande envoyée")
                            f.lastServerName.isNotEmpty() -> tr("Vu sur {} · {}", f.lastServerName, ago(f.lastSeen))
                            else -> tr("Pas encore croisé")
                        },
                        onClick = { about = f }, before = { NamedFlame(server, f.identity, f.name, 44.dp, mood = Mood.Away) },
                        after = { if (f.callable) RoundButton(Icon.Call, tr("Appeler {}", f.name), { hands.call(f.identity) }, back = pal.raised) },
                    )
                }
            }
            if (a.invites.isNotEmpty()) item {
                Section(tr("On les cherche")) {
                    for (i in a.invites) Item(
                        i.name.ifEmpty { "#${i.code}" }, sub = tr("Ta demande part dès que son application est ouverte."), icon = Icon.Recent,
                        after = { RoundButton(Icon.Close, tr("Ne plus chercher"), { store.forgetInvite(i) }) },
                    )
                }
            }
            if (a.friends.isEmpty() && a.invites.isEmpty() && a.asks.isEmpty() && asks.isEmpty()) item {
                Empty(
                    tr("Tes amis apparaîtront ici"), tr("Échangez vos codes ami, ou ajoute quelqu'un depuis un serveur."),
                    art = { FlameView("ami", 0x6db3a4, 100.dp) },
                )
            }
            item {
                Section(tr("Ton code ami")) {
                    val code = "${a.nickname.trim()}#${state.me.code}"
                    Item(
                        code, sub = tr("Touche-le pour le copier, puis donne-le à un ami."), icon = Icon.Tag, onClick = { clipboard.setText(androidx.compose.ui.text.AnnotatedString(code)); store.toast(tr("Copié.")) },
                        after = { RoundButton(Icon.Send, tr("Partager"), { hands.share(code) }, back = pal.raised) },
                    )
                }
            }
        }
    }
    if (adding) AddFriend(state) { adding = false }
    about?.let { f ->
        Sheet({ about = null }) {
            SheetTitle(f.name)
            if (f.callable) Item(tr("Appeler"), sub = tr("Directement, sans serveur"), icon = Icon.Call, onClick = { about = null; hands.call(f.identity) })
            if (state.online && !state.inCall) Item(tr("Écrire"), icon = Icon.Mail, onClick = { about = null; store.writeTo(f) })
            if (f.lastServer.isNotEmpty()) Item(
                tr("Rejoindre {}", f.lastServerName.ifEmpty { f.lastServer }), sub = tr("Le dernier serveur où tu l'as vu"), icon = Icon.Join,
                onClick = { about = null; hands.join(f.lastServer) },
            )
            Item(tr("Retirer de tes amis"), icon = Icon.Delete, danger = true, onClick = { store.unfriend(f.identity); about = null })
        }
    }
}

@Composable
private fun Ask(name: String, identity: String, state: State, answer: (Boolean) -> Unit) = Item(
    name, before = { NamedFlame(state.server, identity, name, 44.dp) },
    after = {
        RoundButton(Icon.Close, tr("Refuser {}", name), { answer(false) }, back = pal.raised)
        Spacer(Modifier.width(8.dp))
        RoundButton(Icon.Check, tr("Accepter {}", name), { answer(true) }, back = pal.accent, tint = pal.ink)
    },
)

@Composable
private fun AddFriend(state: State, close: () -> Unit) {
    val store = LocalStore.current
    var text by rememberSaveable { mutableStateOf("") }
    var wrong by remember { mutableStateOf(false) }
    fun go() {
        if (store.addFriend(text)) close() else wrong = true
    }
    Sheet(close) {
        SheetTitle(tr("Ajouter un ami"), tr("Son code est dans son onglet Amis : un pseudo, un dièse et dix caractères."))
        Field(
            text, { text = it; wrong = false }, hint = tr("Pseudo#CODE"), icon = Icon.PersonAdd, done = ::go,
            keyboard = KeyboardOptions(autoCorrectEnabled = false),
        )
        if (wrong) Txt(tr("Ce code n'est pas complet. Il ressemble à {}.", "Léa#${codeOf(state.me.identity.reversed())}"), Modifier.padding(10.dp), Type.small, pal.red)
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Ajouter"), ::go, main = true, enabled = text.isNotBlank())
        }
    }
}

// --- Messages ----------------------------------------------------------------------------------------

@Composable
fun TalkPage(state: State, voices: Voices) {
    val store = LocalStore.current
    val s = state.server
    Column {
        PageTitle(tr("Messages")) { BellButton(state) }
        if (s == null || !state.online) {
            Empty(tr("Rejoins d'abord un serveur"), tr("Tu pourras écrire à tout le monde dans Global, ou en privé à une personne."), art = { FlameView("message", 0x8fa3d9, 100.dp) })
            return@Column
        }
        LazyColumn(contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp)) {
            item {
                Section(tr("Tout le serveur")) {
                    Item(
                        tr("Global"), sub = lastWords(s, "s"), icon = Icon.Global, onClick = { store.openChat("s") },
                        after = { Count(s.unread["s"] ?: 0, "s" in s.mentioned) },
                    )
                }
            }
            if (s.dms.isNotEmpty()) item {
                Section(tr("Privés")) {
                    for (d in s.dms.reversed()) {
                        val p = s.people[d.key.drop(1).toLong()]
                        Item(
                            d.name, sub = lastWords(s, d.key), onClick = { store.openChat(d.key) },
                            before = { if (p != null) PersonFlame(s, p, 44.dp, talking = p.id in voices.speaking) else NamedFlame(s, d.identity, d.name, 44.dp, mood = Mood.Away) },
                            after = {
                                Count(s.unread[d.key] ?: 0)
                                RoundButton(Icon.Close, tr("Fermer la discussion avec {}", d.name), { store.closeDm(d.key) }, tint = pal.dim)
                            },
                        )
                    }
                }
            }
            val others = s.people.values.filter { it.id != s.me && !s.isBot(it) && s.dms.none { d -> d.identity == it.identity } }
                .sortedBy { it.nickname.lowercase() }
            if (others.isNotEmpty()) item {
                Section(tr("Écrire à quelqu'un")) {
                    for (p in others) Item(p.nickname, onClick = { store.openDm(p) }, before = { PersonFlame(s, p, 40.dp) })
                }
            }
        }
    }
}

@Composable
private fun lastWords(s: com.zogmate.model.Server, key: String): String {
    val shut = LocalStore.current.now.account.shutOut
    val m = s.chats[key]?.lastOrNull { it.message != null && it.message.fromIdentity !in shut }?.message ?: return ""
    val words = if (s.marks[m.id]?.sensitive == true) tr("Message sensible") else com.zogmate.model.plain(m.text).ifEmpty { m.file?.name ?: "" }
    return "${m.fromName} : ${words.lineSequence().first().take(80)}"
}
