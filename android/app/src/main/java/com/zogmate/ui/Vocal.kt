package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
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
import com.zogmate.model.tr

/** Mon canal vocal comme un appel : tout le monde en grand ou autour du feu, et les boutons sous le pouce. */
@Composable
fun VocalScreen(state: State, voices: Voices) {
    val store = LocalStore.current
    val s = state.server ?: return
    val prefs by Local.prefs.collectAsState()
    var person by rememberSaveable { mutableStateOf<Long?>(null) }
    var scene by rememberSaveable { mutableStateOf(false) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    val here = s.inside(s.myChannel)
    BackHandler { store.raise(false) }
    BoxWithConstraints(Modifier.fillMaxSize().background(pal.page).clickable(remember { MutableInteractionSource() }, null) {}) {
        val flat = maxHeight < 480.dp
        Column(Modifier.fillMaxSize().safeDrawingPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(Icon.Up, tr("Revenir aux canaux"), { store.raise(false) }, Modifier.rotate(180f))
                Column(Modifier.weight(1f).padding(horizontal = 6.dp)) {
                    Txt(s.channels[s.myChannel]?.name ?: tr("Connexion…"), Modifier.semantics { heading() }, Type.head, pal.strong, 1)
                    val why = s.unheardOr(state)
                    when {
                        state.phase == Phase.Waiting -> Txt(tr("Connexion perdue. On réessaie tout seul."), style = Type.small, color = pal.red, lines = 2)
                        why.isNotEmpty() -> Txt(why, style = Type.small, color = pal.red, lines = 2)
                        else -> Dim(if (here.size < 2) tr("{} personne", here.size) else tr("{} personnes", here.size), lines = 1)
                    }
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
            if (!flat) Choice(listOf(false to tr("Appel"), true to tr("Lobby")), prefs.lobby, Modifier.padding(horizontal = 14.dp).widthIn(max = 420.dp)) { on ->
                Local.set { it.copy(lobby = on) }
            }
            if (prefs.lobby && s.myChannel != 0L) BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(top = 10.dp)) {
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
                        items(here, { it.id }) { p ->
                            Column(Modifier.width(72.dp).clip(Round).clickable { person = p.id }.padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                                PersonFlame(s, p, 46.dp, talking = if (p.id == s.me) voices.me else p.id in voices.speaking)
                                Txt(p.nickname, style = Type.tiny, color = nameColor(s, p.identity, p.nickname), lines = 1)
                            }
                        }
                    }
                }
            } else Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp)) { Tiles(s, here, voices) { person = it } }
            Column(Modifier.widthIn(max = 520.dp).fillMaxWidth().padding(horizontal = 10.dp)) {
                state.showing?.let { Showing(state, it) }
                Whispering(state, s)
                if (state.account.mode == "PushToTalk" && !state.micCut) TalkButton()
                VoiceControls(state, voices, flat)
            }
        }
    }
    if (choosing) GamePicker(state) { choosing = false }
    if (scene) SceneSheet(state, s) { scene = false }
    person?.let { id -> s.people[id]?.let { PersonSheet(state, s, it) { person = null } } }
}

/** Chacun dans sa case, aussi grande que la place le permet. */
@Composable
private fun Tiles(s: Server, here: List<Person>, voices: Voices, open: (Long) -> Unit) = Column {
    for (p in here) if (p.sharing && p.id != s.me) Row(
        Modifier.fillMaxWidth().padding(bottom = 8.dp).clip(Round).background(pal.panel).padding(start = 14.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Txt(tr("Partage de {}", p.nickname), Modifier.weight(1f), Type.label, pal.strong, 1)
        Live(s, p)
    }
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        val n = here.size.coerceAtLeast(1)
        val gap = 8.dp
        // Le nombre de colonnes qui donne les plus grandes flammes, sans descendre sous une case lisible.
        val most = (maxWidth / 104.dp).toInt().coerceAtLeast(1)
        fun tall(c: Int): Dp = (maxHeight - gap * ((n + c - 1) / c - 1)) / ((n + c - 1) / c)
        fun broad(c: Int): Dp = (maxWidth - gap * (c - 1)) / c
        val columns = (1..minOf(most, n)).maxBy { c -> minOf(tall(c), broad(c)).value }
        val height = tall(columns).coerceIn(108.dp, 300.dp)
        val flame = (minOf(height - 40.dp, broad(columns) - 28.dp)).coerceIn(64.dp, 168.dp)
        // Une grille neuve quand la taille change : sinon les cases déjà là gardent l'ancienne.
        key(columns, height) { LazyVerticalGrid(
            GridCells.Fixed(columns), Modifier.fillMaxSize(),
            horizontalArrangement = Arrangement.spacedBy(gap), verticalArrangement = Arrangement.spacedBy(gap, Alignment.CenterVertically),
        ) { items(here, { it.id }) { p -> Tile(s, p, voices, height, flame, Modifier.animateItem()) { open(p.id) } } } }
    }
}

@Composable
private fun Tile(s: Server, p: Person, voices: Voices, height: Dp, flame: Dp, modifier: Modifier, open: () -> Unit) {
    val talking = if (p.id == s.me) voices.me else p.id in voices.speaking
    val edge by animateColorAsState(if (talking) pal.accent else Color.Transparent, label = "parle")
    Column(
        modifier.fillMaxWidth().height(height).clip(Big).background(pal.panel).border(3.dp, edge, Big).clickable(onClick = open).padding(horizontal = 8.dp, vertical = 6.dp),
        Arrangement.SpaceBetween, Alignment.CenterHorizontally,
    ) {
        Box(Modifier.weight(1f), Alignment.Center) { PersonFlame(s, p, flame, talking = talking) }
        Row(Modifier.padding(horizontal = 4.dp, vertical = 2.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Txt(p.nickname, Modifier.weight(1f, fill = false), Type.small, nameColor(s, p.identity, p.nickname), 1)
            if (p.id in voices.whisperers) Glyph(Icon.Whisper, size = 17.dp, tint = pal.accentText, label = tr("Te chuchote"))
            if (p.id in s.muzzled) Glyph(Icon.Block, size = 17.dp, tint = pal.red, label = tr("Rendu muet par un modérateur"))
            if (p.muted) Glyph(Icon.MicOff, size = 17.dp, tint = pal.red, label = tr("Micro coupé"))
            if (p.deafened) Glyph(Icon.HeadsetOff, size = 17.dp, tint = pal.red, label = tr("Son coupé"))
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

/** Les boutons d'un appel, chacun avec son nom : micro, son, sortie, partage, partir. */
@Composable
fun VoiceControls(state: State, voices: Voices, flat: Boolean) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val s = state.server ?: return
    var sharing by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(top = if (flat) 4.dp else 10.dp, bottom = if (flat) 4.dp else 12.dp), Arrangement.SpaceEvenly, Alignment.Top) {
        val each = Modifier.weight(1f)
        Control(
            if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Coupé") else tr("Micro"), each,
            if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"), flat, if (state.micCut) pal.redSolid else pal.raised,
            if (state.micCut || state.noMic) pal.red else if (voices.me) pal.accentText else pal.strong,
        ) { if (state.noMic) hands.askMic() else store.cutMic() }
        if (!state.inCall) Control(
            if (state.soundCut) Icon.HeadsetOff else Icon.Headset, if (state.soundCut) tr("Coupé") else tr("Son"), each,
            if (state.soundCut) tr("Rendre le son") else tr("Couper le son"), flat,
            if (state.soundCut) pal.redSolid else pal.raised, if (state.soundCut) pal.red else pal.strong,
        ) { store.cutSound() }
        Route { act -> Control(hands.ways.now.icon(), hands.ways.now.short(), each, routeAction(), flat, pal.raised, pal.strong, act) }
        if (s.may(Right.SHARE) && state.showing == null) Control(Icon.Screen, tr("Partager"), each, tr("Partager"), flat, pal.raised, pal.strong) { sharing = true }
        Control(Icon.CallEnd, if (state.inCall) tr("Raccrocher") else tr("Quitter"), each, if (state.inCall) tr("Raccrocher") else tr("Quitter le vocal"), flat, pal.redSolid, pal.red) { store.leave() }
    }
    if (sharing) ShareSheet(state) { sharing = false }
}

@Composable
private fun Control(icon: Icon, name: String, modifier: Modifier, does: String, flat: Boolean, back: Color, tint: Color, act: () -> Unit) =
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        RoundButton(icon, does, act, size = if (flat) 48.dp else 58.dp, back = back, tint = tint)
        // Le bouton se présente déjà lui-même aux lecteurs d'écran.
        if (!flat) Dim(name, Modifier.padding(top = 6.dp).wrapContentWidth(unbounded = true).clearAndSetSemantics { }, Type.tiny, 1)
    }

private val simple = setOf(Way.Speaker, Way.Earpiece)

/** Entre haut-parleur et écouteur, un toucher suffit ; avec un casque, on choisit dans une liste. */
@Composable
fun Route(button: @Composable (() -> Unit) -> Unit) {
    val hands = LocalHands.current
    var choosing by remember { mutableStateOf(false) }
    val ways = hands.ways
    button { if (ways.all.toSet() == simple) hands.way(if (ways.now == Way.Speaker) Way.Earpiece else Way.Speaker) else choosing = true }
    if (choosing) RouteSheet { choosing = false }
}

@Composable
fun routeAction(): String {
    val ways = LocalHands.current.ways
    return if (ways.all.toSet() != simple) tr("Choisir par où sort le son")
    else if (ways.now == Way.Speaker) tr("Passer sur l'écouteur") else tr("Passer sur le haut-parleur")
}

private fun Way.short() = when (this) {
    Way.Speaker -> tr("Haut-parleur")
    Way.Earpiece -> tr("Écouteur")
    Way.Wired -> tr("Casque")
    Way.Bluetooth -> "Bluetooth"
}
