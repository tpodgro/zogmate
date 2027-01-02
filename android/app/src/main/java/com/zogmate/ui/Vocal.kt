package com.zogmate.ui

import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.selectable
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.Local
import com.zogmate.app.Phase
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.audio.Way
import com.zogmate.model.Person
import com.zogmate.model.Right
import com.zogmate.model.Server
import com.zogmate.model.may
import com.zogmate.model.mayWatch
import com.zogmate.model.tr
import kotlinx.coroutines.delay

/** La lueur d'un appel, en haut de l'écran. */
@Composable
fun Modifier.callGlow(): Modifier = background(pal.page).background(
    Brush.verticalGradient(0f to if (pal.light) Color(0xffffd9cc) else Color(0xff3a1d15), 0.5f to Color.Transparent),
)

/** La scène du lobby demande de la place : sur un téléphone, l'appel montre mieux les gens. */
@Composable
fun roomy() = LocalConfiguration.current.screenWidthDp >= 720

/** Mon canal vocal comme un appel : tout le monde en grand, et les boutons sous le pouce. Sur tablette, le lobby aussi. */
@Composable
fun VocalScreen(state: State, voices: Voices) {
    val store = LocalStore.current
    val s = state.server ?: return
    val prefs by Local.prefs.collectAsState()
    var person by rememberSaveable { mutableStateOf<Long?>(null) }
    var scene by rememberSaveable { mutableStateOf(false) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    val here = s.inside(s.myChannel)
    val lobby = prefs.lobby && roomy()
    BackHandler { store.raise(false) }
    BoxWithConstraints(Modifier.fillMaxSize().callGlow().clickable(remember { MutableInteractionSource() }, null) {}) {
        val flat = maxHeight < 480.dp
        Column(Modifier.fillMaxSize().safeDrawingPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(Icon.Up, tr("Revenir aux canaux"), { store.raise(false) }, Modifier.rotate(180f))
                Box(Modifier.weight(1f).padding(horizontal = 6.dp), Alignment.Center) {
                    if (roomy()) Choice(listOf(false to tr("Appel"), true to tr("Lobby")), prefs.lobby, Modifier.widthIn(max = 260.dp)) { on -> Local.set { it.copy(lobby = on) } }
                }
                val table = state.play.table
                if (table != null || playable(state)) RoundButton(
                    table?.kind?.icon ?: Icon.Gamepad, if (table != null) tr("Revenir au jeu") else tr("Jouer à un jeu"),
                    { if (table != null) store.games.show(true) else choosing = true }, tint = if (table != null) pal.accentText else Color.Unspecified,
                )
                Box {
                    RoundButton(Icon.Forum, tr("Écrire"), { store.openChat(s.here) })
                    Box(Modifier.align(Alignment.TopEnd)) { Count(s.unread[s.here] ?: 0) }
                }
            }
            if (!flat) CallHead(state, s, here.size)
            for (p in here) if (p.sharing && p.id != s.me && s.mayWatch(p) && !lobby) Row(
                Modifier.padding(top = 8.dp, start = 14.dp, end = 14.dp).clip(Pill).background(pal.raised).clickable(role = Role.Button) { store.look(p.id) }
                    .heightIn(min = 48.dp).padding(horizontal = 18.dp),
                Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
            ) {
                Glyph(Icon.Monitor, size = 20.dp, tint = pal.accentText)
                Txt(tr("Regarder le partage de {}", p.nickname), Modifier.weight(1f, fill = false), Type.label, pal.strong, 1)
            }
            if (lobby && s.myChannel != 0L) BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(top = 10.dp)) {
                // Plus haut, le cadre couperait le cercle sur les côtés ; ce qui reste montre les gens.
                val tall = minOf(maxHeight, maxWidth * 1.22f)
                val room = maxHeight
                val row = room - tall >= 88.dp
                Column(Modifier.fillMaxSize()) {
                    Box(Modifier.fillMaxWidth().height(if (row) tall else room)) {
                        LobbyScene(state, voices, s, Modifier.fillMaxSize(), true, {}) { person = it }
                        RoundButton(Icon.Tune, tr("Réglages de la scène"), { scene = true }, Modifier.align(Alignment.TopEnd).padding(10.dp), back = Color(0xcc141518), tint = Color.White)
                    }
                    if (row) LazyRow(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                        items(here, { it.id }) { p -> Face(state, s, p, voices, 72.dp, 46.dp) { person = p.id } }
                    }
                }
            } else Faces(state, s, here, voices, Modifier.weight(1f)) { person = it }
            Column(Modifier.widthIn(max = 460.dp).fillMaxWidth().padding(horizontal = 10.dp)) {
                state.showing?.let { Showing(state, it) }
                Whispering(state, s)
                if (state.account.mode == "PushToTalk" && !state.micCut) TalkButton()
                VoiceControls(state, voices)
            }
        }
    }
    if (choosing) GamePicker(state) { choosing = false }
    if (scene) SceneSheet(state, s) { scene = false }
    person?.let { id -> s.people[id]?.let { PersonSheet(state, s, it) { person = null } } }
}

/** Où je suis et depuis quand, comme en haut d'un appel. */
@Composable
private fun CallHead(state: State, s: Server, count: Int) = Column(Modifier.padding(horizontal = 20.dp, vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
    Dim(tr("Appel vocal"))
    Txt(s.channels[s.myChannel]?.name ?: tr("Connexion…"), Modifier.semantics { heading() }, Type.title, pal.strong, 1, TextAlign.Center)
    val why = s.unheardOr(state)
    when {
        state.phase == Phase.Waiting -> Txt(tr("Connexion perdue. On réessaie tout seul."), style = Type.small, color = pal.red, align = TextAlign.Center)
        why.isNotEmpty() -> Txt(why, style = Type.small, color = pal.red, align = TextAlign.Center)
        else -> {
            var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
            LaunchedEffect(Unit) {
                while (true) {
                    now = System.currentTimeMillis()
                    delay(1000)
                }
            }
            val people = if (count < 2) tr("{} personne", count) else tr("{} personnes", count)
            Dim(if (state.vocalSince == 0L) people else "${clock(now - state.vocalSince)} · $people")
        }
    }
}

/** Tout le monde, aussi grand que la place le permet, sans cadre. */
@Composable
private fun Faces(state: State, s: Server, here: List<Person>, voices: Voices, modifier: Modifier, open: (Long) -> Unit) =
    BoxWithConstraints(modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
        val n = here.size.coerceAtLeast(1)
        val room = maxHeight
        val wide = maxWidth
        // Le nombre de colonnes qui donne les plus grandes flammes, sans descendre sous une taille lisible.
        fun tall(c: Int): Dp = room / ((n + c - 1) / c)
        val columns = (1..minOf((wide / 104.dp).toInt().coerceAtLeast(1), n)).maxBy { c -> minOf(tall(c) - 34.dp, wide / c - 24.dp).value }
        // Chacun prend toute sa part de l'écran : à deux, les flammes respirent au lieu de se serrer au milieu.
        val height = tall(columns).coerceAtLeast(108.dp)
        val width = minOf(wide / columns, 260.dp)
        val flame = minOf(height - 58.dp, width - 30.dp).coerceIn(60.dp, 200.dp)
        // Une liste neuve quand la taille change : sinon ceux déjà là gardent l'ancienne.
        key(columns, height) {
            LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                items(here.chunked(columns), { it.first().id }) { row ->
                    Row { for (p in row) Box(Modifier.height(height), Alignment.Center) { Face(state, s, p, voices, width, flame) { open(p.id) } } }
                }
            }
        }
    }

/** Une personne dans l'appel : des ondes partent de sa flamme quand elle parle. */
@Composable
private fun Face(state: State, s: Server, p: Person, voices: Voices, width: Dp, flame: Dp, open: () -> Unit) {
    val talking = if (p.id == s.me) voices.me else p.id in voices.speaking
    Column(Modifier.width(width).clickable(remember { MutableInteractionSource() }, null, onClick = open).padding(vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.waves(talking, calm(state)), Alignment.Center) { PersonFlame(s, p, flame, talking = talking) }
        Row(Modifier.padding(start = 4.dp, end = 4.dp, top = 6.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Txt(p.nickname, Modifier.weight(1f, fill = false), if (flame < 60.dp) Type.tiny else Type.label, nameColor(s, p.identity, p.nickname), 1)
            if (p.id in voices.whisperers) Glyph(Icon.Whisper, size = 17.dp, tint = pal.accentText, label = tr("Te chuchote"))
            if (p.id in s.muzzled) Glyph(Icon.Block, size = 17.dp, tint = pal.red, label = tr("Rendu muet par un modérateur"))
            if (p.muted) Glyph(Icon.MicOff, size = 17.dp, tint = pal.red, label = tr("Micro coupé"))
            if (p.deafened) Glyph(Icon.HeadsetOff, size = 17.dp, tint = pal.red, label = tr("Son coupé"))
        }
    }
}

/** Des ondes de voix, ou un simple halo si on veut du calme. */
@Composable
fun Modifier.waves(on: Boolean, calm: Boolean): Modifier {
    if (!on) return this
    val color = pal.accent
    if (calm) return drawBehind { drawCircle(color.copy(alpha = 0.28f), size.minDimension * 0.6f) }
    val beat by rememberInfiniteTransition(label = "voix").animateFloat(0f, 1f, infiniteRepeatable(tween(1500, easing = LinearEasing)), label = "ondes")
    return drawBehind {
        for (i in 0 until 2) {
            val k = (beat + i * 0.5f) % 1f
            drawCircle(color.copy(alpha = 0.34f * (1 - k)), size.minDimension * (0.48f + 0.2f * k))
        }
    }
}

/** À qui je chuchote, et de quoi arrêter. */
@Composable
fun Whispering(state: State, s: Server) {
    val store = LocalStore.current
    val p = state.whisperTo?.let(s.people::get) ?: return
    Row(Modifier.padding(top = 6.dp, start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Glyph(Icon.Whisper, tint = pal.accentText)
        Txt(tr("Tu chuchotes à {}", p.nickname), Modifier.weight(1f).padding(horizontal = 10.dp), Type.small, lines = 1)
        Button(tr("Arrêter"), { store.whisper(null) })
    }
}

/** Les boutons d'un appel, chacun avec son nom, et le rouge pour partir. Sur un petit écran, tout tient sur une ligne. */
@Composable
fun VoiceControls(state: State, voices: Voices) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val s = state.server ?: return
    var sharing by remember { mutableStateOf(false) }
    val tall = LocalConfiguration.current.screenHeightDp
    val flat = tall < 480
    val one = tall < 700
    val gone = if (state.inCall) tr("Raccrocher") else tr("Quitter le vocal")
    Column(Modifier.fillMaxWidth().padding(top = if (flat) 4.dp else 10.dp, bottom = if (flat) 4.dp else 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        if (!flat && hands.ways.all.size > 1) RouteBar(Modifier.padding(start = 6.dp, end = 6.dp, bottom = 14.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly, Alignment.Top) {
            val each = Modifier.weight(1f)
            Control(
                if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Coupé") else tr("Micro"), each,
                if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"), flat, if (state.micCut) pal.on else pal.raised,
                if (state.micCut) pal.onInk else if (state.noMic) pal.red else if (voices.me) pal.accentText else pal.strong,
            ) { if (state.noMic) hands.askMic() else store.cutMic() }
            if (!state.inCall) Control(
                if (state.soundCut) Icon.HeadsetOff else Icon.Headset, if (state.soundCut) tr("Coupé") else tr("Son"), each,
                if (state.soundCut) tr("Rendre le son") else tr("Couper le son"), flat,
                if (state.soundCut) pal.on else pal.raised, if (state.soundCut) pal.onInk else pal.strong,
            ) { store.cutSound() }
            if (flat) Route { act -> Control(hands.ways.now.icon(), hands.ways.now.short(), each, routeAction(), true, pal.raised, pal.strong, act) }
            if (s.may(Right.SHARE) && state.showing == null) Control(Icon.Screen, tr("Partager"), each, tr("Partager"), flat, pal.raised, pal.strong) { sharing = true }
            if (one) Control(Icon.CallEnd, if (state.inCall) tr("Raccrocher") else tr("Quitter"), each, gone, flat, HangUp, Color.White) { store.leave() }
        }
        if (!one) RoundButton(Icon.CallEnd, gone, { store.leave() }, Modifier.padding(top = 16.dp), HangUp, Color.White, 72.dp)
    }
    if (sharing) ShareSheet(state) { sharing = false }
}

/** Le rouge franc d'un téléphone qu'on raccroche. */
private val HangUp = Color(0xffdb2f45)

@Composable
private fun Control(icon: Icon, name: String, modifier: Modifier, does: String, flat: Boolean, back: Color, tint: Color, act: () -> Unit) =
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        RoundButton(icon, does, act, size = if (flat) 48.dp else 60.dp, back = back, tint = tint)
        // Le bouton se présente déjà lui-même aux lecteurs d'écran.
        if (!flat) Dim(name, Modifier.padding(top = 6.dp).wrapContentWidth(unbounded = true).clearAndSetSemantics { }, Type.tiny, 1)
    }

/** Par où sort le son : tous les choix se voient, celui du moment est plein. */
@Composable
private fun RouteBar(modifier: Modifier) {
    val hands = LocalHands.current
    val ways = hands.ways
    val said = tr("Le son sort par")
    Row(
        modifier.fillMaxWidth().clip(Pill).background(pal.field).padding(4.dp).semantics { contentDescription = said }.selectableGroup(),
        Arrangement.spacedBy(4.dp),
    ) {
        for (w in ways.all) {
            val on = w == ways.now
            val ink = if (on) pal.onInk else pal.text
            // Le nom le plus long, quand il y a foule.
            val cell = Modifier.weight(if (w == Way.Speaker && ways.all.size > 3) 1.4f else 1f).clip(Pill).background(if (on) pal.on else Color.Transparent).selectable(on, role = Role.RadioButton) { hands.way(w) }
            if (ways.all.size < 3) Row(
                cell.heightIn(min = 48.dp).padding(horizontal = 6.dp), Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
            ) {
                Glyph(w.icon(), size = 21.dp, tint = ink)
                Txt(w.short(), style = Type.tinyBold, color = ink, lines = 1)
            }
            // Avec un casque en plus, l'icône passe au-dessus du nom.
            else Column(cell.heightIn(min = 56.dp).padding(horizontal = 2.dp, vertical = 6.dp), Arrangement.Center, Alignment.CenterHorizontally) {
                Glyph(w.icon(), size = 21.dp, tint = ink)
                Txt(w.short(), style = Type.tinyBold, color = ink, lines = 1)
            }
        }
    }
}

/** Le même choix, dans une feuille : là où la place manque pour tout montrer. */
@Composable
fun Route(button: @Composable (() -> Unit) -> Unit) {
    var choosing by remember { mutableStateOf(false) }
    button { choosing = true }
    if (choosing) RouteSheet { choosing = false }
}

@Composable
fun routeAction() = tr("Choisir par où sort le son")

private fun Way.short() = when (this) {
    Way.Speaker -> tr("Haut-parleur")
    Way.Earpiece -> tr("Écouteur")
    Way.Wired -> tr("Casque")
    Way.Bluetooth -> "Bluetooth"
}
