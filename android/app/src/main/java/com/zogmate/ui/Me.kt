package com.zogmate.ui

import kotlinx.serialization.json.buildJsonObject
import com.zogmate.model.voicing
import com.zogmate.model.noticesBy
import com.zogmate.model.soundSet
import com.zogmate.model.commonSet
import com.zogmate.model.soundSetName
import com.zogmate.model.SOUND_SETS
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.lazy.items
import com.zogmate.model.notices
import com.zogmate.model.notice
import com.zogmate.model.eased
import com.zogmate.model.commonNotice
import com.zogmate.model.changes
import com.zogmate.model.canSpeak
import com.zogmate.model.allNotices
import com.zogmate.model.Voicing
import com.zogmate.model.UNHEARD
import com.zogmate.model.BY_VOICE
import com.zogmate.model.BY_SOUND
import android.net.Uri
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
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
import com.zogmate.app.Go
import com.zogmate.app.Account
import com.zogmate.app.Local
import com.zogmate.app.QUIET
import com.zogmate.app.State
import com.zogmate.app.balance
import com.zogmate.app.veiled
import com.zogmate.game.amount
import com.zogmate.core.json
import com.zogmate.flame.Closet
import com.zogmate.flame.FACE_NAMES
import com.zogmate.flame.FlameView
import com.zogmate.flame.LivingFlame
import com.zogmate.flame.rememberTurn
import com.zogmate.flame.SHAPE_NAMES
import com.zogmate.flame.SLOTS
import com.zogmate.model.Look
import com.zogmate.model.Right
import com.zogmate.model.may
import com.zogmate.model.text
import com.zogmate.model.tr
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

private enum class Page { Look, Sparks, Feedback, Voice, Alerts, App, Devices, Report, About, Medals }

@Composable
fun myColor(a: Account) = flameColor(a.nickname, a.look.takeIf { a.lookSet })

@Composable
fun MePage(state: State) {
    var page by rememberSaveable { mutableStateOf<Page?>(null) }
    BackHandler(page != null) { page = null }
    LaunchedEffect(Reporting.on) {
        if (Reporting.on) page = Page.Report
        Reporting.on = false
    }
    val store = LocalStore.current
    LaunchedEffect(state.leading) {
        when (state.leading) {
            Go.Sparks -> { page = Page.Sparks; store.arrived() }
            // La page des appareils ouvre d'elle-même la sauvegarde.
            Go.Backup -> page = Page.Devices
            else -> Unit
        }
    }
    when (page) {
        null -> Menu(state) { page = it }
        Page.Look -> WardrobePage(state, "couleur") { page = null }
        Page.Sparks -> SubPage("Sparks", { page = null }) { SparksPage(state) }
        Page.Medals -> SubPage(tr("Badges"), { page = null }) { MedalsPage(state) }
        Page.Feedback -> SubPage(tr("Donner ton avis"), { page = null }) { FeedbackPage(state) }
        Page.Voice -> SubPage(tr("Voix"), { page = null }) { VoiceSettings(state) }
        Page.Alerts -> SubPage(tr("Sons et notifications"), { page = null }) { AlertSettings(state) }
        Page.App -> SubPage(tr("Application"), { page = null }) { AppSettings(state) }
        Page.Devices -> SubPage(tr("Mes appareils"), { page = null }) { Devices(state) }
        Page.Report -> SubPage(tr("Signaler un problème"), { page = null }) { ReportPage(state) }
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
    var twitching by remember { mutableStateOf(false) }
    var large by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 14.dp)) {
        Column(Modifier.fillMaxWidth().padding(vertical = 18.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            val me = state.me.identity.ifEmpty { a.nickname }
            Box(Modifier.fillMaxWidth(), Alignment.Center) {
                LivingFlame(me, myColor(a), 176.dp, rememberTurn(calm(state)), Modifier.padding(8.dp), a.shape, a.skin, whole = true)
                RoundButton(Icon.Fullscreen, tr("Agrandir ta flamme"), { large = true }, Modifier.align(Alignment.TopEnd), back = pal.panel)
            }
            if (large) Portrait(me, a.nickname, myColor(a), a.shape, a.skin, calm(state)) { large = false }
            Txt(a.nickname, Modifier.padding(top = 6.dp).semantics { heading() }, Type.title, readable(myColor(a), pal.light))
            val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
            Row(
                Modifier.clip(Pill).clickable(onClickLabel = tr("Copier ton code ami"), role = Role.Button) {
                    clipboard.setText(androidx.compose.ui.text.AnnotatedString("${a.nickname.trim()}#${state.me.code}"))
                    store.toast(tr("Ton code ami est copié."))
                }.heightIn(min = 44.dp).padding(horizontal = 14.dp),
                Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
            ) {
                Dim("#${state.me.tag}")
                Glyph(Icon.Copy, size = 16.dp, tint = pal.dim)
            }
            Row(
                Modifier.padding(top = 10.dp).clip(Pill).background(pal.panel).clickable(onClickLabel = tr("Voir tes Sparks")) { go(Page.Sparks) }.heightIn(min = 44.dp).padding(horizontal = 16.dp),
                Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
            ) {
                Balance(state, 24.dp, Type.label)
            }
        }
        Section(tr("Profil")) {
            Item(tr("Pseudo"), sub = a.nickname, icon = Icon.Person, onClick = { naming = true })
            Item(tr("À propos de toi"), sub = a.about.ifEmpty { tr("Quelques mots que les autres verront") }, icon = Icon.Info, onClick = { telling = true })
            Item(tr("Ta chaîne Twitch"), sub = a.twitch?.takeIf { it.isNotEmpty() }?.let { "twitch.tv/$it" } ?: tr("Les autres verront quand tu es en direct"), icon = Icon.Live, onClick = { twitching = true })
            Item(tr("Ta flamme"), sub = tr("Couleur, silhouette, visage et tenue"), icon = Icon.Palette, onClick = { go(Page.Look) })
            Item("Sparks", sub = tr("Ta saison, tes défis et ce qui en rapporte"), icon = Icon.Diamond, onClick = { go(Page.Sparks) })
            state.sparks.owned?.takeIf { it.since != null }?.let { o ->
                Item(tr("Badges"), sub = tr("{} gagnés sur {}", com.zogmate.app.Medals.of(o).size, com.zogmate.app.Medals.families.sumOf { it.medals.size }), icon = Icon.Star, onClick = { go(Page.Medals) })
            }
        }
        Section(tr("Réglages")) {
            Item(tr("Voix"), sub = tr("Micro, bruit de fond, volume"), icon = Icon.Mic, onClick = { go(Page.Voice) })
            Item(tr("Sons et notifications"), icon = Icon.Volume, onClick = { go(Page.Alerts) })
            Item(tr("Application"), sub = tr("Thème, langue, batterie"), icon = Icon.Settings, onClick = { go(Page.App) })
            Item(tr("Mes appareils"), sub = tr("Le même compte sur ton PC et ton téléphone"), icon = Icon.Devices, onClick = { go(Page.Devices) })
            Item(tr("Donner ton avis"), sub = tr("Une idée, un problème : dis-le au créateur de Zogmate"), icon = Icon.Megaphone, onClick = { go(Page.Feedback) })
            Item(tr("Signaler un problème"), sub = tr("Un rapport à relire, puis à transmettre toi-même"), icon = Icon.Info, onClick = { go(Page.Report) })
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
    if (twitching) Prompt(tr("Ta chaîne Twitch"), a.twitch ?: "", tr("Enregistrer"), 80, { twitching = false }, tr("Son nom ou son adresse. Vide : aucune chaîne."), empty = true, hint = "twitch.tv/…") { text ->
        val channel = com.zogmate.model.twitchChannel(text)
        if (channel == null && text.isNotEmpty()) store.toast(tr("Ce n'est pas un nom de chaîne Twitch."), error = true) else store.setTwitch(channel ?: "")
    }
    if (telling) Prompt(tr("À propos de toi"), a.about, tr("Enregistrer"), 190, { telling = false }, tr("Quelques mots que les autres verront"), empty = true, lines = 4) { store.about(it) }
}

@Composable
fun SubPage(title: String, back: () -> Unit, content: @Composable ColumnScope.() -> Unit) = Column {
    Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
        RoundButton(Icon.Back, tr("Revenir"), back)
        Txt(title, Modifier.padding(start = 4.dp).semantics { heading() }, Type.head, pal.strong)
    }
    Column(Modifier.weight(1f).imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 6.dp), content = content)
}

// --- Voix --------------------------------------------------------------------------------------------------

@Composable
private fun VoiceSettings(state: State) {
    val store = LocalStore.current
    val a = state.account
    var testing by remember { mutableStateOf(false) }
    var fine by rememberSaveable { mutableStateOf(false) }
    if (testing) MicTest(state) { testing = false }
    Button(tr("Tester et régler mon micro"), { testing = true }, Modifier.fillMaxWidth().padding(bottom = 14.dp), icon = Icon.Mic, main = true)
    Section(tr("Ton micro s'ouvre")) {
        Choice(listOf("Vad" to tr("Quand tu parles"), "PushToTalk" to tr("Quand tu appuies"), "Continuous" to tr("Tout le temps")), a.mode, Modifier.padding(6.dp)) { m -> store.patch { put("mode", m) } }
        if (a.mode == "PushToTalk") Dim(tr("Un grand bouton apparaît en bas de l'écran : maintiens-le pour parler."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
        if (a.mode == "Vad" && a.gate != "voice") {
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
        if (a.mode == "Vad") Column(Modifier.padding(start = 6.dp, end = 6.dp, bottom = 6.dp)) { Pills(
            tr("Ce qui ouvre le micro"),
            when (a.gate) {
                "volume" -> tr("S'ouvre à tout ce qui dépasse le seuil, même un bruit")
                "voice" -> tr("S'ouvre dès qu'on reconnaît une voix, sans seuil")
                else -> tr("S'ouvre si on reconnaît une voix et qu'elle dépasse le seuil")
            },
            listOf("hybrid" to tr("Voix et volume"), "voice" to tr("Voix seule"), "volume" to tr("Volume seul")), a.gate,
        ) { g -> store.patch { put("gate", g) } } }
    }
    Section(tr("Le son de ma voix")) {
        val way = a.voicing
        Choice(listOf(Voicing.Auto to tr("Automatique"), Voicing.Natural to tr("Naturel"), Voicing.Noisy to tr("Pièce bruyante")), way, Modifier.padding(6.dp)) { v ->
            store.patch { for ((k, x) in v.changes()) if (x is Boolean) put(k, x) else put(k, x as Int) }
        }
        Dim(
            when (way) {
                Voicing.Auto -> tr("Conseillé : s'adapte à ton micro et à ta pièce")
                Voicing.Natural -> tr("Presque aucun traitement, pour un bon micro au calme")
                Voicing.Noisy -> tr("Le plus possible contre le bruit")
                Voicing.Custom -> tr("Réglé à la main. Automatique est conseillé")
            },
            Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        )
        var gain by remember(a.micGain) { mutableFloatStateOf(a.micGain) }
        Gauge(tr("Volume de ton micro"), gain, -20f..20f, (if (gain > 0) "+" else "") + tr("{} dB", gain.toInt()), done = { store.patch { put("mic_gain", gain.toInt().toFloat()) } }) { gain = it }
        Choice(listOf(24_000 to tr("Économe"), 64_000 to tr("Normale"), 128_000 to tr("Excellente")), listOf(24_000, 64_000, 128_000).minBy { kotlin.math.abs(it - a.bitrate) }, Modifier.padding(6.dp)) { b -> store.patch { put("bitrate", b) } }
        Dim(tr("Une qualité plus haute consomme plus de données. Elle change à la prochaine connexion."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
        Item(tr("Régler à la main"), icon = Icon.Tune, onClick = { fine = !fine }, after = { Glyph(if (fine) Icon.Up else Icon.Next) })
        if (fine) {
            Toggle(tr("Retirer les bruits de fond"), a.denoise, tr("Ventilateur, rue, clavier."), Icon.Quiet) { store.patch { put("denoise", it) } }
            if (a.denoise) {
                Choice(listOf(true to tr("Force automatique"), false to tr("À la main")), a.eased, Modifier.padding(6.dp)) { on -> store.patch { put("denoise_auto", on); if (on) put("denoise_level", 100) } }
                if (!a.eased) {
                    var force by remember(a.denoiseLevel) { mutableFloatStateOf(a.denoiseLevel.toFloat()) }
                    Gauge(tr("Force contre le bruit"), force, 10f..100f, "${force.toInt()} %", tr("À baisser si ta voix paraît étouffée"), done = { store.patch { put("denoise_level", force.toInt()) } }) { force = it }
                }
            }
            Toggle(tr("Atténuer la frappe au clavier"), a.typing) { store.patch { put("typing", it) } }
            Toggle(tr("Éviter l'écho du haut-parleur"), a.echo, icon = Icon.Speaker) { store.patch { put("echo", it) } }
            Toggle(tr("Voix plus claire"), a.clarity, icon = Icon.Glow) { store.patch { put("clarity", it) } }
            Toggle(tr("Couper les graves inutiles"), a.lowCut, tr("Vent, pas, vibrations de la table."), Icon.Tune) { store.patch { put("low_cut", it) } }
            for ((key, name, value) in listOf(Triple("bass", tr("Graves"), a.bass), Triple("treble", tr("Aigus"), a.treble))) {
                var v by remember(key, value) { mutableFloatStateOf(value.toFloat()) }
                val n = kotlin.math.round(v).toInt()
                Gauge(name, v, -8f..8f, (if (n > 0) "+" else "") + tr("{} dB", n), done = { store.patch { put(key, n) } }) { v = it }
            }
        }
    }
    Section(tr("Ce que tu entends")) {
        var volume by remember(a.voiceVolume) { mutableFloatStateOf(a.voiceVolume) }
        Gauge(tr("Volume des voix"), volume, 0f..2f, "${(volume * 100).toInt()} %", done = { store.patch { put("voice_volume", volume) } }) { volume = it }
        Toggle(tr("Égaliser les voix"), a.evenVoices, tr("Personne ne crie plus fort que les autres."), Icon.People) { store.patch { put("even_voices", it) } }
        Toggle(tr("Baisser les autres quand je parle"), a.duck, tr("Utile sur haut-parleur, si on s'entend encore chez toi"), Icon.Speaker) { store.patch { put("duck", it) } }
        if (a.duck) {
            var by by remember(a.duckDb) { mutableFloatStateOf(a.duckDb.toFloat()) }
            Gauge(tr("De combien"), by, 3f..30f, tr("{} dB", by.toInt()), done = { store.patch { put("duck_db", by.toInt()) } }) { by = it }
        }
    }
}

// --- Sons et notifications ------------------------------------------------------------------------------------

@Composable
private fun AlertSettings(state: State) {
    val store = LocalStore.current
    val a = state.account
    val prefs by Local.prefs.collectAsState()
    var choosing by remember { mutableStateOf(false) }
    var each by remember { mutableStateOf(false) }
    var styling by remember { mutableStateOf(false) }
    if (styling) SoundSetSheet(state) { styling = false }
    if (each) NoticesSheet(state) { each = false }
    if (choosing) VoicesSheet(state) { choosing = false }
    Section(tr("Notifications")) {
        val kinds = listOf(
            "private" to tr("Messages privés"), "mention" to tr("Quand on te tague"), "message" to tr("Messages de ton canal"),
            "live" to tr("Directs sur Twitch"), "poke" to tr("Pokes"), "request" to tr("Demandes d'ami"), "join" to tr("Arrivées dans ton canal"), "leave" to tr("Départs de ton canal"), "share" to tr("Partages d'écran"),
        )
        for ((kind, name) in kinds) Toggle(name, a.alertChoices[kind] ?: (kind !in QUIET)) { on ->
            store.patch { put("alert_choices", json.encodeToJsonElement(a.alertChoices + (kind to on))) }
        }
        Toggle(tr("Montrer le texte des messages"), prefs.preview, tr("Sinon, la notification dit seulement qu'il y en a un."), Icon.Eye) { on -> Local.set { it.copy(preview = on) } }
        Toggle(tr("Vibrer"), prefs.vibrate) { on -> Local.set { it.copy(vibrate = on) } }
        Toggle(tr("Me rappeler au poker"), prefs.pokerCall, tr("Quand il me reste dix secondes, le téléphone vibre et la table revient.")) { on -> Local.set { it.copy(pokerCall = on) } }
    }
    Section(tr("Sons")) {
        Toggle(tr("Jouer les sons"), a.sounds, tr("Arrivées, messages, micro coupé…"), Icon.Music) { store.patch { put("sounds", it) } }
        var volume by remember(a.soundVolume) { mutableFloatStateOf(a.soundVolume) }
        if (a.sounds) Gauge(tr("Volume des sons"), volume, 0f..1.5f, "${(volume * 100).toInt()} %", done = { store.patch { put("sound_volume", volume) } }) { volume = it }
        if (a.sounds) {
            val way = a.commonNotice()
            Dim(tr("Annoncer par"), Modifier.padding(start = 12.dp, top = 8.dp, bottom = 6.dp), Type.tinyBold)
            Choice(listOf(BY_SOUND to tr("Un son"), BY_VOICE to tr("Une voix")), way ?: "", Modifier.padding(horizontal = 6.dp)) { w -> store.patch { put("notices", json.encodeToJsonElement(a.noticesBy(w))) } }
            Dim(if (way == null) tr("Un peu des deux, comme tu l'as choisi.") else tr("Ce que tu as coupé le reste."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
            Item(tr("Style des sons"), sub = a.commonSet()?.let(::soundSetName) ?: tr("Mélangé"), icon = Icon.Music, onClick = { styling = true }, after = { Glyph(Icon.Next) })
            Item(tr("Choisir son par son"), sub = tr("Une voix, un son ou rien, pour chaque nouvelle"), icon = Icon.Tune, onClick = { each = true }, after = { Glyph(Icon.Next) })
        }
        if (a.sounds && BY_VOICE in a.allNotices().values) Item(tr("La voix des annonces"), sub = voiceChosen(state), icon = Icon.Whisper, onClick = { choosing = true })
        Toggle(tr("Silence quand ton son est coupé"), a.quietDeaf, icon = Icon.HeadsetOff) { store.patch { put("quiet_deaf", it) } }
    }
    Section(tr("Pokes")) {
        Toggle(tr("Recevoir des pokes"), a.acceptPokes, icon = Icon.Poke) { on ->
            store.patch { put("accept_pokes", on) }
            if (state.online) store.send("SetPrefs") { put("accept_pokes", on) }
        }
        if (a.acceptPokes) Toggle(tr("Lire à voix haute le message d'un poke"), a.pokeSpeech, tr("Quand la personne qui te poke l'a demandé"), Icon.Volume) { store.patch { put("poke_speech", it) } }
        if (a.acceptPokes) Column(Modifier.padding(start = 6.dp, end = 6.dp, bottom = 6.dp)) { Pills(
            tr("Pokes par minute, au plus"), if (state.server?.pokeLimit == 0) tr("De la même personne. Ce serveur n'a pas de limite.") else tr("De la même personne"),
            listOf(null, 1, 3, 5, 10, 0).map { it to if (it == null) tr("Celle du serveur") else if (it == 0) tr("Sans limite") else "$it" }, a.pokeLimit,
        ) { store.limitPokes(it) } }
    }
    if (a.blocked.isNotEmpty()) Section(tr("Personnes bloquées")) {
        for ((identity, who) in a.blocked.entries.sortedBy { it.value.name.lowercase() }) {
            val what = listOfNotNull(tr("Pokes").takeIf { who.pokes }, tr("Chuchotements").takeIf { who.whispers }, tr("Objets des jeux").takeIf { who.tosses }).joinToString(", ")
            Item(who.name.ifEmpty { "#" + identity.take(5) }, sub = what, icon = Icon.Block, after = { Button(tr("Débloquer"), { store.unblock(identity) }) })
        }
    }
    Section("") {
        Item(tr("Ne garder que l'important"), sub = tr("Remet les sons et les notifications conseillés"), icon = Icon.Undo, onClick = {
            val spoken = a.commonNotice() == BY_VOICE
            store.patch {
                put("notices", buildJsonObject {}); put("alert_choices", buildJsonObject {}); put("sound_presence", true); put("sound_messages", true); put("sound_voice", spoken)
            }
            store.toast(tr("Les réglages conseillés sont remis."))
        })
    }
}

/** Les ensembles de sons : on en touche un, il se choisit et s'entend. */
@Composable
private fun SoundSetSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val now = state.account.commonSet()
    Sheet(close) {
        SheetTitle(tr("Style des sons"), tr("Pour tous les sons. Tu peux ensuite en changer un par un."))
        for (id in SOUND_SETS) Item(
            soundSetName(id), icon = if (id == now) Icon.Volume else Icon.Play, onClick = {
                store.patch { put("sound_set", id); put("sound_choices", buildJsonObject {}) }
                store.tellCore("play") { put("sound", "mention"); put("preview", true) }
            }, after = { if (id == now) Glyph(Icon.Check, tint = pal.accentText, label = tr("Choisi")) },
        )
    }
}

/** Une voix, un son ou rien, pour chaque nouvelle. Ce qu'on choisit s'entend tout de suite. */
@Composable
private fun NoticesSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val a = state.account
    var at by remember { mutableStateOf("") }
    fun hear(sound: String) = store.tellCore("play") { put("sound", sound); put("preview", true) }
    Sheet(close) {
        SheetTitle(tr("Choisir son par son"))
        for ((title, sounds) in notices()) Section(title) {
            for ((sound, name) in sounds) {
                val way = a.notice(sound)
                Item(
                    name, sub = when (way) { BY_VOICE -> tr("Une voix"); BY_SOUND -> tr("Un son"); else -> tr("Rien") },
                    onClick = { at = if (at == sound) "" else sound },
                    after = { if (way != UNHEARD) RoundButton(Icon.Play, tr("Écouter {}", name), { hear(sound) }) },
                )
                if (at == sound) Choice(
                    listOf(BY_VOICE to tr("Une voix"), BY_SOUND to tr("Un son"), UNHEARD to tr("Rien")).filter { canSpeak(sound) || it.first != BY_VOICE }, way,
                    Modifier.padding(start = 6.dp, end = 6.dp, bottom = 8.dp),
                ) { w ->
                    store.patch { put("notices", json.encodeToJsonElement(a.notices + (sound to w))) }
                    if (w != UNHEARD) hear(sound)
                }
                if (at == sound && way == BY_SOUND) LazyRow(Modifier.padding(bottom = 8.dp), contentPadding = PaddingValues(horizontal = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(SOUND_SETS) { id ->
                        val on = a.soundSet(sound) == id
                        Box(
                            Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.RadioButton) {
                                store.patch { put("sound_choices", json.encodeToJsonElement(a.soundChoices + (sound to id))) }
                                hear(sound)
                            }.heightIn(min = 44.dp).padding(horizontal = 14.dp), Alignment.Center,
                        ) { Txt(soundSetName(id), style = Type.tinyBold, color = if (on) pal.onInk else pal.text) }
                    }
                }
            }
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
        Toggle(tr("Réduire les animations"), state.account.calm, icon = Icon.Moon) { store.patch { put("calm", it) } }
        Toggle(tr("Afficher les images dans les discussions"), state.account.showImages, tr("Sinon, touche-les pour les télécharger."), Icon.Image) { store.patch { put("auto_download_images", it) } }
        Toggle(tr("Économiser le réseau"), prefs.thrift, tr("Voix plus légère et fichiers envoyés doucement. Les images s'affichent quand tu les touches."), Icon.Download) { on -> Local.set { it.copy(thrift = on) }; store.tuneAll() }
        Toggle(tr("Prévenir des nouvelles versions"), state.account.checkUpdates, icon = Icon.Update) { store.patch { put("check_updates", it) } }
    }
    if (roomy() && state.online && state.server?.myChannel != 0L) Section(tr("Lobby")) {
        state.server?.takeIf { state.online && it.myChannel != 0L }?.let { s ->
            var scene by remember { mutableStateOf(false) }
            Item(tr("Lieu et lumière"), icon = Icon.Glow, onClick = { scene = true }, after = { Glyph(Icon.Next) })
            if (scene) SceneSheet(state, s) { scene = false }
        }
    }
    Section(tr("GIF")) {
        var key by remember { mutableStateOf<String?>(null) }
        val own = !state.account.giphyKey.isNullOrEmpty()
        Item(tr("Clé GIPHY"), sub = if (own) tr("Ta clé est utilisée") else tr("Pour chercher des GIF avec ta propre clé"), icon = Icon.Key, onClick = { key = state.account.giphyKey.orEmpty() })
        key?.let { k ->
            Sheet({ key = null }) {
                SheetTitle(tr("Clé GIPHY"), tr("Gratuite sur developers.giphy.com. Vide, Zogmate utilise la sienne."))
                Field(k, { key = it.trim() }, icon = Icon.Key, limit = 100)
                Actions {
                    Button(tr("Créer une clé"), { hands.link("https://developers.giphy.com") }, icon = Icon.Open)
                    Button(tr("Enregistrer"), { store.patch { put("giphy_key", k) }; key = null }, main = true, enabled = k.isEmpty() || k.length >= 16)
                }
            }
        }
    }
    if (state.online) Section("") { Item(tr("Revoir la visite"), sub = tr("Une minute, cinq étapes."), icon = Icon.Eye, onClick = Tour::start) }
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
    var scanning by remember { mutableStateOf(false) }
    var filing by remember { mutableStateOf<Boolean?>(null) }
    var busy by remember { mutableStateOf(false) }
    LaunchedEffect(state.leading) {
        if (state.leading == Go.Backup) {
            filing = true
            store.arrived()
        }
    }
    Section("") {
        Toggle(tr("Garder mes appareils à jour"), state.account.syncDevices, tr("Pseudo, amis, serveurs et réglages suivent d'un appareil à l'autre, chiffrés."), Icon.Refresh) { on ->
            store.patch { put("sync_devices", on) }
            if (on) store.sync()
        }
    }
    if (canScan()) Section(tr("Mon PC")) {
        Item(
            if (state.giving) tr("Connexion du PC…") else tr("Connecter un PC"), sub = if (state.giving) tr("Garde le QR code affiché sur le PC.") else tr("Scanne le QR code que Zogmate affiche sur ton PC"),
            icon = Icon.Camera, enabled = !state.giving, onClick = { scanning = true },
        )
    }
    if (scanning) Scanner({ scanning = false }, ::pcLink, tr("Sur ton PC, ouvre Zogmate et choisis « J'ai déjà Zogmate ». Puis vise le QR code."), typed = false) { link ->
        scanning = false
        store.ask(com.zogmate.app.Ask.Pc(link))
    }
    Section(tr("Ajouter un appareil")) {
        val c = code
        if (c != null) {
            Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                QrCode(deviceLink(c), 208.dp, tr("QR code pour ajouter un appareil"))
                Txt(c, Modifier.padding(top = 14.dp), Type.head, pal.strong, align = androidx.compose.ui.text.style.TextAlign.Center)
                Dim(tr("Avec un téléphone, scanne ce QR code. Sur un PC, choisis « J'ai déjà Zogmate » et tape le code. Ne le donne à personne d'autre : il ouvre ton compte."), Modifier.padding(vertical = 10.dp), align = androidx.compose.ui.text.style.TextAlign.Center)
                Button(tr("Annuler ce code"), { store.withdraw(c); code = null })
            }
        } else Item(if (busy) tr("Un instant…") else tr("Afficher un code"), sub = tr("Pour ouvrir ton compte sur un autre appareil"), icon = Icon.Key, enabled = !busy, onClick = {
            busy = true
            scope.launch { code = store.offer(); busy = false }
        })
        Item(tr("Reprendre le compte d'un autre appareil"), sub = tr("Remplace celui de ce téléphone"), icon = Icon.Download, onClick = { linking = true })
    }
    Section(tr("Fichier de compte")) {
        if (!state.account.backedUp) Txt(
            tr("Pas encore sauvegardé. Si ton téléphone tombe en panne, personne ne peut te rendre ton tag, tes rôles, tes amis et tes Sparks."),
            Modifier.padding(horizontal = 12.dp, vertical = 8.dp), Type.small, pal.red,
        )
        Item(tr("Sauvegarder mon compte"), sub = tr("Une sauvegarde protégée par un mot de passe, pour ne jamais perdre ton compte"), icon = Icon.Download, onClick = { filing = true })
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
                store.toast(if (export) tr("Compte sauvegardé. Garde ce fichier et son mot de passe en lieu sûr.") else tr("C'est fait : tes amis et tes serveurs sont là."))
                close()
            }
        }
    }
    val write = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream"), ::run)
    val read = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), ::run)
    val ready = !busy && if (export) password.length >= 8 else password.isNotEmpty()
    Sheet(close) {
        SheetTitle(
            if (export) tr("Sauvegarder mon compte") else tr("Importer un fichier de compte"),
            if (export) tr("Choisis un mot de passe. Sans lui, personne ne peut ouvrir le fichier, toi compris.")
            else tr("Le compte du fichier remplace celui de ce téléphone. Exporte d'abord celui-ci si tu y tiens."),
        )
        Field(password, { password = it }, hint = if (export) tr("8 caractères au moins") else tr("Mot de passe du fichier"), icon = Icon.Key, secret = true)
        Actions {
            Button(tr("Annuler"), close)
            Button(if (busy) tr("Un instant…") else if (export) tr("Sauvegarder") else tr("Choisir le fichier"), {
                if (export) write.launch("mon-compte.zogmate") else read.launch(arrayOf("*/*"))
            }, main = true, enabled = ready)
        }
    }
}

// --- À propos ----------------------------------------------------------------------------------------------------

/** On vient de demander le rapport depuis ailleurs. */
object Reporting {
    var on by mutableStateOf(false)
}

@Composable
private fun ReportPage(state: State) {
    val hands = LocalHands.current
    val store = LocalStore.current
    val context = androidx.compose.ui.platform.LocalContext.current
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    var text by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        val sound = store.quietly("output_report").text().orEmpty()
        text = withContext(Dispatchers.IO) { com.zogmate.app.Report.write(context, store.now, sound) }
    }
    Dim(tr("Dis en quelques mots ce qui s'est passé, tout en haut. Relis, retire ce que tu veux, puis envoie-le toi-même. Rien ne part tout seul ; les adresses et les noms sont déjà cachés."), Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
    Field(text, { text = it }, lines = 14, limit = 200_000)
    Actions {
        Button(tr("Copier"), {
            clipboard.setText(androidx.compose.ui.text.AnnotatedString(text))
            store.toast(tr("Rapport copié : colle-le dans un message."))
            com.zogmate.app.Report.forget(context)
        }, icon = Icon.Copy)
        Button(tr("Partager"), { hands.share(text); com.zogmate.app.Report.forget(context) }, icon = Icon.Send, main = true, enabled = text.isNotEmpty())
    }
}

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
        Item(tr("Code source"), sub = "PolyForm Strict 1.0.0", icon = Icon.Code, onClick = { hands.link("https://github.com/tpodgro/zogmate") })
        Item(tr("Vie privée"), sub = tr("Pas de compte, pas de publicité, rien de vendu."), icon = Icon.Shield, onClick = { hands.link("https://github.com/tpodgro/zogmate/blob/main/PRIVACY.md") })
    }
}
