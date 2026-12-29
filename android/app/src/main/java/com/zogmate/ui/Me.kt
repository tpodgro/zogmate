package com.zogmate.ui

import android.net.Uri
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zogmate.app.Account
import com.zogmate.app.Local
import com.zogmate.app.QUIET
import com.zogmate.app.State
import com.zogmate.core.json
import com.zogmate.flame.Closet
import com.zogmate.flame.FACE_NAMES
import com.zogmate.flame.FlameView
import com.zogmate.flame.SHAPE_NAMES
import com.zogmate.flame.SLOTS
import com.zogmate.model.Look
import com.zogmate.model.Right
import com.zogmate.model.may
import com.zogmate.model.tr
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

private enum class Page { Look, Voice, Alerts, App, Devices, About }

@Composable
fun myColor(a: Account) = flameColor(a.nickname, a.look.takeIf { a.lookSet })

@Composable
fun MePage(state: State) {
    var page by rememberSaveable { mutableStateOf<Page?>(null) }
    BackHandler(page != null) { page = null }
    when (page) {
        null -> Menu(state) { page = it }
        Page.Look -> SubPage(tr("Ta flamme"), { page = null }) { Appearance(state) }
        Page.Voice -> SubPage(tr("Voix"), { page = null }) { VoiceSettings(state) }
        Page.Alerts -> SubPage(tr("Sons et notifications"), { page = null }) { AlertSettings(state) }
        Page.App -> SubPage(tr("Application"), { page = null }) { AppSettings(state) }
        Page.Devices -> SubPage(tr("Mes appareils"), { page = null }) { Devices(state) }
        Page.About -> SubPage(tr("À propos"), { page = null }) { About(state) }
    }
}

@Composable
private fun Menu(state: State, go: (Page) -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val a = state.account
    var naming by remember { mutableStateOf(false) }
    var telling by remember { mutableStateOf(false) }
    Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 14.dp)) {
        Column(Modifier.fillMaxWidth().padding(vertical = 18.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.clip(Big).clickable(onClickLabel = tr("Changer ta flamme")) { go(Page.Look) }.padding(8.dp)) {
                FlameView(state.me.identity.ifEmpty { a.nickname }, myColor(a), 128.dp, shape = a.shape, skin = a.skin)
            }
            Txt(a.nickname, Modifier.padding(top = 6.dp).semantics { heading() }, Type.title, readable(myColor(a), pal.light))
            Dim("#${state.me.tag}")
        }
        Section(tr("Profil")) {
            Item(tr("Pseudo"), sub = a.nickname, icon = Icon.Person, onClick = { naming = true })
            Item(tr("À propos de toi"), sub = a.about.ifEmpty { tr("Quelques mots que les autres verront") }, icon = Icon.Info, onClick = { telling = true })
            Item(tr("Ta flamme"), sub = tr("Couleur, silhouette, visage et tenue"), icon = Icon.Palette, onClick = { go(Page.Look) })
        }
        Section(tr("Réglages")) {
            Item(tr("Voix"), sub = tr("Micro, bruit de fond, volume"), icon = Icon.Mic, onClick = { go(Page.Voice) })
            Item(tr("Sons et notifications"), icon = Icon.Volume, onClick = { go(Page.Alerts) })
            Item(tr("Application"), sub = tr("Thème, langue, batterie"), icon = Icon.Settings, onClick = { go(Page.App) })
            Item(tr("Mes appareils"), sub = tr("Le même compte sur ton PC et ton téléphone"), icon = Icon.Devices, onClick = { go(Page.Devices) })
            Item(tr("À propos"), sub = "Zogmate ${state.me.version}", icon = Icon.Verified, onClick = { go(Page.About) })
        }
        if (hands.battery != null) Section(tr("Pour ne rien rater")) {
            Item(
                tr("Laisser Zogmate tourner écran éteint"), sub = tr("Sans ça, ton téléphone peut couper le vocal au bout de quelques minutes."),
                icon = Icon.Bolt, onClick = hands.battery,
            )
        }
        Spacer(Modifier.height(12.dp))
    }
    if (naming) Prompt(tr("Ton pseudo"), a.nickname, tr("Enregistrer"), 32, { naming = false }) { name ->
        store.patch { put("nickname", name) }
        if (state.online && state.server?.may(Right.NICKNAME) == true) store.send("SetNickname") { put("nickname", name) }
    }
    if (telling) Prompt(tr("À propos de toi"), a.about, tr("Enregistrer"), 190, { telling = false }, tr("Quelques mots que les autres verront"), empty = true, lines = 4) { store.about(it) }
}

@Composable
private fun SubPage(title: String, back: () -> Unit, content: @Composable ColumnScope.() -> Unit) = Column {
    Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
        RoundButton(Icon.Back, tr("Revenir"), back)
        Txt(title, Modifier.padding(start = 4.dp).semantics { heading() }, Type.head, pal.strong)
    }
    Column(Modifier.weight(1f).imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 6.dp), content = content)
}

// --- Apparence -----------------------------------------------------------------------------------------

private val COLORS = listOf(
    0xff502b, 0xff8a3d, 0xe8b04a, 0xd6d34a, 0x8bc75a, 0x3ecf7a, 0x6db3a4, 0x45b8d6, 0x5a8dee, 0x8fa3d9, 0x9a7bea, 0xc86bd8,
    0xd98fa6, 0xf0607f, 0xb5835a, 0xb9bcc7,
)

@Composable
private fun slotName(slot: String) = when (slot) {
    "yeux" -> tr("Yeux")
    "bouche" -> tr("Bouche")
    "lunettes" -> tr("Lunettes")
    "tete" -> tr("Tête")
    "parure" -> tr("Parure")
    "outil" -> tr("Objet")
    "meches" -> tr("Mèches")
    "matiere" -> tr("Matière")
    "barbe" -> tr("Barbe")
    else -> tr("Coupe")
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Appearance(state: State) {
    val store = LocalStore.current
    val a = state.account
    val key = state.me.identity.ifEmpty { a.nickname }
    val color = myColor(a)
    val shape = a.shape and 15
    val face = a.shape shr 4
    val closet = Closet.wardrobe
    var slot by rememberSaveable { mutableStateOf("yeux") }
    Box(Modifier.fillMaxWidth().clip(Big).background(pal.panel).padding(12.dp), Alignment.Center) {
        FlameView(key, color, 170.dp, shape = a.shape, skin = a.skin)
    }
    Spacer(Modifier.height(14.dp))
    Section(tr("Couleur")) {
        FlowRow(Modifier.padding(8.dp), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
            COLORS.forEach { c ->
                val on = a.lookSet && (a.look.badge ?: a.look.name) == c
                Box(
                    Modifier.size(48.dp).clip(Pill).background(if (on) pal.on else Color.Transparent).selectable(on) { store.look(Look(name = c, badge = c, mark = a.look.mark)) }
                        .semantics { contentDescription = "#%06x".format(c) }.padding(4.dp).clip(Pill).background(pal.panel).padding(3.dp).clip(Pill)
                        .background(Color(0xff000000 or c.toLong())),
                )
            }
        }
    }
    Section(tr("Silhouette")) {
        Shelf((0..SHAPE_NAMES.size).toList(), shape, { if (it == 0) tr("Au hasard") else tr(SHAPE_NAMES[it - 1]) }, { store.shape(it or (face shl 4)) }) {
            FlameView(key, color, 72.dp, shape = it or (face shl 4))
        }
    }
    Section(tr("Visage")) {
        Shelf((0..FACE_NAMES.size).toList(), face, { if (it == 0) tr("Au hasard") else tr(FACE_NAMES[it - 1]) }, { store.shape(shape or (it shl 4)) }) {
            FlameView(key, color, 72.dp, shape = shape or (it shl 4))
        }
    }
    if (closet != null) Section(tr("Tenue")) {
        LazyRow(Modifier.padding(6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(SLOTS.size, { SLOTS[it] }) { i ->
                val on = SLOTS[i] == slot
                Box(Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on) { slot = SLOTS[i] }.padding(horizontal = 16.dp, vertical = 11.dp)) {
                    Txt(slotName(SLOTS[i]), style = Type.tinyBold, color = if (on) pal.onInk else pal.text)
                }
            }
        }
        val at = SLOTS.indexOf(slot)
        val worn = a.skin.getOrNull(at) ?: 0
        // Les objets gratuits, et ceux déjà portés depuis le PC.
        val all = remember(slot, worn, closet) { listOf(0) + (1..closet.count(slot)).filter { closet.level(slot, it) == 0 || it == worn } }
        fun with(n: Int) = (a.skin + List((at + 1 - a.skin.size).coerceAtLeast(0)) { 0 }).toMutableList().also { it[at] = n }
        Shelf(all, worn, { if (it == 0) tr("Rien") else "" }, { store.skin(with(it)) }) { FlameView(key, color, 84.dp, shape = a.shape, skin = with(it)) }
        Dim(tr("Les objets gagnés avec des Sparks se choisissent sur ton PC et se portent ici aussi."), Modifier.padding(10.dp))
    }
}

@Composable
private fun <T> Shelf(all: List<T>, chosen: T, name: (T) -> String, pick: (T) -> Unit, draw: @Composable (T) -> Unit) {
    LazyRow(Modifier.padding(6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(all.size) { i ->
            val v = all[i]
            val on = v == chosen
            Column(
                Modifier.clip(Round).background(if (on) pal.hover else pal.field).selectable(on) { pick(v) }.padding(10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                draw(v)
                val n = name(v)
                if (n.isNotEmpty()) Txt(n, Modifier.padding(top = 4.dp), Type.tinyBold, if (on) pal.strong else pal.dim, lines = 1)
            }
        }
    }
}

// --- Voix --------------------------------------------------------------------------------------------------

@Composable
private fun VoiceSettings(state: State) {
    val store = LocalStore.current
    val a = state.account
    Section(tr("Ton micro s'ouvre")) {
        Choice(listOf("Vad" to tr("Quand tu parles"), "PushToTalk" to tr("Quand tu appuies"), "Continuous" to tr("Tout le temps")), a.mode, Modifier.padding(6.dp)) { m -> store.patch { put("mode", m) } }
        if (a.mode == "PushToTalk") Dim(tr("Un grand bouton apparaît en bas de l'écran : maintiens-le pour parler."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
        if (a.mode == "Vad") {
            var level by remember { mutableIntStateOf(-90) }
            LaunchedEffect(state.online) {
                while (state.online) {
                    level = withContext(Dispatchers.IO) { store.micLevel() }
                    delay(70)
                }
            }
            var db by remember(a.vadDb) { mutableFloatStateOf(a.vadDb.toFloat()) }
            Gauge(
                tr("Sensibilité"), -db, 10f..80f, tr("{} dB", db.toInt()), tr("Plus à droite, ta voix passe même quand tu parles doucement."),
                done = { store.patch { put("vad_db", db.toInt()) } },
            ) { db = -it }
            if (state.online) Column(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) {
                Box(Modifier.fillMaxWidth().height(12.dp).clip(Pill).background(pal.field)) {
                    val k = ((level + 90) / 90f).coerceIn(0f, 1f)
                    Box(Modifier.fillMaxHeight().fillMaxWidth(k).clip(Pill).background(if (level >= db) pal.accent else pal.strongest))
                }
                Dim(if (level >= db) tr("On t'entend") else tr("Parle : la barre devient orange quand ta voix passe."), Modifier.padding(top = 6.dp))
            }
        }
    }
    Section(tr("Qualité de ta voix")) {
        Toggle(tr("Retirer les bruits de fond"), a.denoise, tr("Ventilateur, rue, clavier."), Icon.Quiet) { store.patch { put("denoise", it) } }
        Toggle(tr("Éviter l'écho du haut-parleur"), a.echo, icon = Icon.Speaker) { store.patch { put("echo", it) } }
        Toggle(tr("Voix plus claire"), a.clarity, icon = Icon.Tune) { store.patch { put("clarity", it) } }
        Toggle(tr("Couper les graves inutiles"), a.lowCut, tr("Vent, pas, vibrations de la table."), Icon.Tune) { store.patch { put("low_cut", it) } }
        var gain by remember(a.micGain) { mutableFloatStateOf(a.micGain) }
        Gauge(tr("Volume de ton micro"), gain, -20f..20f, (if (gain > 0) "+" else "") + tr("{} dB", gain.toInt()), done = { store.patch { put("mic_gain", gain.toInt().toFloat()) } }) { gain = it }
        Choice(listOf(24_000 to tr("Économe"), 64_000 to tr("Normale"), 128_000 to tr("Excellente")), listOf(24_000, 64_000, 128_000).minBy { kotlin.math.abs(it - a.bitrate) }, Modifier.padding(6.dp)) { b -> store.patch { put("bitrate", b) } }
        Dim(tr("Une qualité plus haute consomme plus de données. Elle change à la prochaine connexion."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
    }
    Section(tr("Ce que tu entends")) {
        var volume by remember(a.voiceVolume) { mutableFloatStateOf(a.voiceVolume) }
        Gauge(tr("Volume des voix"), volume, 0f..2f, "${(volume * 100).toInt()} %", done = { store.patch { put("voice_volume", volume) } }) { volume = it }
        Toggle(tr("Égaliser les voix"), a.evenVoices, tr("Personne ne crie plus fort que les autres."), Icon.People) { store.patch { put("even_voices", it) } }
    }
}

// --- Sons et notifications ------------------------------------------------------------------------------------

@Composable
private fun AlertSettings(state: State) {
    val store = LocalStore.current
    val a = state.account
    val prefs by Local.prefs.collectAsState()
    Section(tr("Notifications")) {
        val kinds = listOf(
            "private" to tr("Messages privés"), "mention" to tr("Quand on te tague"), "message" to tr("Messages de ton canal"),
            "poke" to tr("Pokes"), "request" to tr("Demandes d'ami"), "join" to tr("Arrivées dans ton canal"), "leave" to tr("Départs de ton canal"), "share" to tr("Partages d'écran"),
        )
        for ((kind, name) in kinds) Toggle(name, a.alertChoices[kind] ?: (kind !in QUIET)) { on ->
            store.patch { put("alert_choices", json.encodeToJsonElement(a.alertChoices + (kind to on))) }
        }
        Toggle(tr("Montrer le texte des messages"), prefs.preview, tr("Sinon, la notification dit seulement qu'il y en a un."), Icon.Eye) { on -> Local.set { it.copy(preview = on) } }
        Toggle(tr("Vibrer"), prefs.vibrate) { on -> Local.set { it.copy(vibrate = on) } }
    }
    Section(tr("Sons")) {
        Toggle(tr("Jouer les sons"), a.sounds, tr("Arrivées, messages, micro coupé…"), Icon.Music) { store.patch { put("sounds", it) } }
        var volume by remember(a.soundVolume) { mutableFloatStateOf(a.soundVolume) }
        if (a.sounds) Gauge(tr("Volume des sons"), volume, 0f..1.5f, "${(volume * 100).toInt()} %", done = { store.patch { put("sound_volume", volume) } }) { volume = it }
        if (a.sounds) Toggle(tr("Une voix lit les annonces"), a.soundVoice, tr("« Untel a rejoint le canal » au lieu d'un son."), Icon.Megaphone) { store.patch { put("sound_voice", it) } }
        Toggle(tr("Silence quand ton son est coupé"), a.quietDeaf, icon = Icon.HeadsetOff) { store.patch { put("quiet_deaf", it) } }
    }
    Section(tr("Pokes")) {
        Toggle(tr("Recevoir des pokes"), a.acceptPokes, icon = Icon.Poke) { on ->
            store.patch { put("accept_pokes", on) }
            if (state.online) store.send("SetPrefs") { put("accept_pokes", on) }
        }
    }
}

// --- Application ------------------------------------------------------------------------------------------------

@Composable
private fun AppSettings(state: State) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val prefs by Local.prefs.collectAsState()
    Section(tr("Thème")) {
        Choice(listOf("auto" to tr("Comme le téléphone"), "sombre" to tr("Sombre"), "clair" to tr("Clair")), prefs.theme, Modifier.padding(6.dp)) { t -> Local.set { it.copy(theme = t) } }
    }
    Section(tr("Langue")) {
        Choice(listOf("auto" to tr("Comme le téléphone"), "fr" to "Français", "en" to "English"), state.account.language, Modifier.padding(6.dp)) { l -> store.patch { put("language", l) } }
    }
    Section(tr("Écran et données")) {
        Toggle(tr("Garder l'écran allumé en vocal"), prefs.awake, icon = Icon.Glow) { on -> Local.set { it.copy(awake = on) } }
        Toggle(tr("Afficher les images dans les discussions"), state.account.showImages, tr("Sinon, touche-les pour les télécharger."), Icon.Image) { store.patch { put("auto_download_images", it) } }
        Toggle(tr("Prévenir des nouvelles versions"), state.account.checkUpdates, icon = Icon.Update) { store.patch { put("check_updates", it) } }
    }
    Section(tr("Appels entre amis")) {
        Toggle(tr("Laisser mes amis m'appeler"), state.account.directCalls, tr("Un appel va droit d'un appareil à l'autre, sans serveur."), Icon.Call) { store.patch { put("direct_calls", it) } }
        if (state.account.directCalls) Toggle(
            tr("Être joignable quand Zogmate est fermé"), prefs.reachable,
            tr("Ton téléphone reste à l'écoute : il use un peu plus de batterie."), Icon.Recent,
        ) { on ->
            Local.set { it.copy(reachable = on) }
            if (on) hands.battery?.invoke()
        }
    }
    hands.battery?.let { battery ->
        Section(tr("Vocal écran éteint")) {
            Item(tr("Laisser Zogmate tourner écran éteint"), sub = tr("Sans ça, ton téléphone peut couper le vocal au bout de quelques minutes."), icon = Icon.Bolt, onClick = battery)
            if (Build.MANUFACTURER.lowercase() in setOf("xiaomi", "redmi", "poco")) {
                Dim(tr("Sur Xiaomi et Redmi : appuie longtemps sur l'icône de Zogmate, puis Infos, active « Démarrage automatique » et choisis « Aucune restriction » dans Économiseur de batterie."), Modifier.padding(12.dp))
            }
        }
    }
}

// --- Mes appareils ----------------------------------------------------------------------------------------------

@Composable
private fun Devices(state: State) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val scope = rememberCoroutineScope()
    var code by remember { mutableStateOf<String?>(null) }
    var linking by remember { mutableStateOf(false) }
    var filing by remember { mutableStateOf<Boolean?>(null) }
    var busy by remember { mutableStateOf(false) }
    Section("") {
        Toggle(tr("Garder mes appareils à jour"), state.account.syncDevices, tr("Pseudo, amis, serveurs et réglages suivent d'un appareil à l'autre, chiffrés."), Icon.Refresh) { on ->
            store.patch { put("sync_devices", on) }
            if (on) store.sync()
        }
    }
    Section(tr("Ajouter un appareil")) {
        val c = code
        if (c != null) {
            Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Txt(c, style = Type.title, color = pal.strong)
                Dim(tr("Sur l'autre appareil, choisis « J'ai déjà Zogmate » et tape ce code. Ne le donne à personne d'autre : il ouvre ton compte."), Modifier.padding(vertical = 10.dp), align = androidx.compose.ui.text.style.TextAlign.Center)
                Button(tr("Annuler ce code"), { store.withdraw(c); code = null })
            }
        } else Item(if (busy) tr("Un instant…") else tr("Afficher un code"), sub = tr("Pour ouvrir ton compte sur un autre appareil"), icon = Icon.Key, enabled = !busy, onClick = {
            busy = true
            scope.launch { code = store.offer(); busy = false }
        })
        Item(tr("Reprendre le compte d'un autre appareil"), sub = tr("Remplace celui de ce téléphone"), icon = Icon.Download, onClick = { linking = true })
    }
    Section(tr("Fichier de compte")) {
        Item(tr("Exporter mon compte"), sub = tr("Une sauvegarde protégée par un mot de passe, pour ne jamais perdre ton compte"), icon = Icon.Download, onClick = { filing = true })
        Item(tr("Importer un fichier de compte"), sub = tr("Remplace celui de ce téléphone"), icon = Icon.Folder, onClick = { filing = false })
    }
    if (linking) LinkSheet { linking = false }
    filing?.let { FileSheet(it) { filing = null } }
}

/** Le compte dans un fichier, écrit ou relu là où la personne le choisit. */
@Composable
private fun FileSheet(export: Boolean, close: () -> Unit) {
    val store = LocalStore.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    fun run(uri: Uri?) {
        if (uri == null || busy) return
        busy = true
        scope.launch {
            // Le cœur ne lit que de vrais fichiers : on passe par une copie, effacée aussitôt.
            val copy = File(context.cacheDir, "compte.zogmate")
            val files = context.contentResolver
            val ok = try {
                if (export) {
                    store.export(copy.path, password) && withContext(Dispatchers.IO) { files.openOutputStream(uri)!!.use { o -> copy.inputStream().use { it.copyTo(o) } }; true }
                } else {
                    withContext(Dispatchers.IO) { files.openInputStream(uri)!!.use { i -> copy.outputStream().use(i::copyTo) } }
                    store.import(copy.path, password)
                }
            } catch (_: java.io.IOException) {
                store.toast(tr("Ce fichier ne s'ouvre pas. Essaie un autre dossier."), true)
                false
            } finally {
                copy.delete()
            }
            busy = false
            if (ok) {
                store.toast(if (export) tr("Compte exporté. Garde ce fichier et son mot de passe en lieu sûr.") else tr("C'est fait : tes amis et tes serveurs sont là."))
                close()
            }
        }
    }
    val write = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream"), ::run)
    val read = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), ::run)
    val ready = !busy && if (export) password.length >= 8 else password.isNotEmpty()
    Sheet(close) {
        SheetTitle(
            if (export) tr("Exporter mon compte") else tr("Importer un fichier de compte"),
            if (export) tr("Choisis un mot de passe. Sans lui, personne ne peut ouvrir le fichier, toi compris.")
            else tr("Le compte du fichier remplace celui de ce téléphone. Exporte d'abord celui-ci si tu y tiens."),
        )
        Field(password, { password = it }, hint = if (export) tr("8 caractères au moins") else tr("Mot de passe du fichier"), icon = Icon.Key, secret = true)
        Actions {
            Button(tr("Annuler"), close)
            Button(if (busy) tr("Un instant…") else if (export) tr("Exporter") else tr("Choisir le fichier"), {
                if (export) write.launch("mon-compte.zogmate") else read.launch(arrayOf("*/*"))
            }, main = true, enabled = ready)
        }
    }
}

// --- À propos ----------------------------------------------------------------------------------------------------

@Composable
private fun About(state: State) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxWidth().padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        FlameView("Zogmate", 0xff502b, 110.dp)
        Txt("Zogmate", Modifier.padding(top = 8.dp), Type.title, pal.strong)
        Dim(tr("Version {}", state.me.version))
    }
    Section("") {
        Item(tr("Chercher une mise à jour"), icon = Icon.Update, onClick = { scope.launch { store.checkUpdate(told = true) } })
        Item(tr("Site de Zogmate"), icon = Icon.Global, onClick = { hands.link("https://zogmate.com/") })
        Item(tr("Code source"), sub = "AGPL-3.0", icon = Icon.Code, onClick = { hands.link("https://github.com/tpodgro/zogmate") })
        Item(tr("Vie privée"), sub = tr("Pas de compte, pas de publicité, rien de vendu."), icon = Icon.Shield, onClick = { hands.link("https://github.com/tpodgro/zogmate/blob/main/PRIVACY.md") })
    }
}
