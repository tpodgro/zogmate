package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.Caller
import com.zogmate.app.Phase
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.model.Friend
import com.zogmate.model.Mood
import com.zogmate.model.Right
import com.zogmate.model.may
import com.zogmate.model.tr
import kotlinx.coroutines.delay

/** Un ami qu'on peut appeler : son application a déjà parlé à la mienne. */
val Friend.callable get() = rendezvous.isNotEmpty() && !awaited

private fun clock(ms: Long): String {
    val s = (ms / 1000).coerceAtLeast(0)
    return if (s < 3600) "%d:%02d".format(s / 60, s % 60) else "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60)
}

/** Où en est l'appel, en quelques mots. */
@Composable
fun callWords(state: State): String {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(state.callSince) {
        while (true) {
            now = System.currentTimeMillis()
            delay(1000)
        }
    }
    val alone = (state.server?.people?.size ?: 0) < 2
    return when {
        state.phase == Phase.Waiting -> tr("Connexion perdue. On réessaie tout seul.")
        state.callSince != 0L && alone && state.dials.isEmpty() -> tr("Il n'y a plus que toi")
        state.callSince != 0L -> clock(now - state.callSince)
        state.dials.containsValue(true) -> tr("Ça sonne…")
        state.dials.isNotEmpty() -> tr("On cherche son téléphone…")
        else -> tr("Connexion…")
    }
}

private fun nameOf(state: State, identity: String) = state.account.friends.find { it.identity == identity }?.name ?: tr("Ami")

/** Avec qui je suis, ou qui j'appelle. */
fun callTitle(state: State): String {
    val me = state.server?.me
    val here = state.server?.people?.values.orEmpty().filter { it.id != me }.map { it.nickname }
    return here.ifEmpty { state.dials.keys.map { nameOf(state, it) } }.joinToString().ifEmpty { tr("Appel") }
}

/** Un appel entre amis : leurs flammes en grand, et les boutons sous le pouce. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CallScreen(state: State, voices: Voices) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var inviting by remember { mutableStateOf(false) }
    var routes by remember { mutableStateOf(false) }
    var sharing by remember { mutableStateOf(false) }
    val s = state.server ?: return
    val lower = { hands.unlocked { store.lower(true) } }
    BackHandler { lower() }
    BoxWithConstraints(Modifier.fillMaxSize().background(pal.page).clickable(remember { MutableInteractionSource() }, null) {}) {
        val flat = maxHeight < 480.dp
        Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                RoundButton(Icon.Minimize, tr("Réduire l'appel"), lower)
                Row {
                    if (state.online) RoundButton(Icon.Forum, tr("Écrire"), { hands.unlocked { store.openChat(s.here) } })
                    if (state.online) RoundButton(Icon.PersonAdd, tr("Ajouter quelqu'un à l'appel"), { inviting = true })
                }
            }
            val others = s.people.values.filter { it.id != s.me }
            val waited = state.dials.keys.filter { k -> others.none { it.identity == k } }
            val count = others.size + waited.size
            val size: Dp = if (flat) 84.dp else if (count <= 1) 176.dp else if (count <= 4) 116.dp else 84.dp
            Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), Arrangement.Center, Alignment.CenterHorizontally) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(20.dp)) {
                    for (p in others) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        PersonFlame(s, p, size, talking = p.id in voices.speaking)
                        if (count > 1) Txt(p.nickname, Modifier.widthIn(max = size + 24.dp), Type.label, pal.strong, 1)
                        if (p.muted) Dim(tr("Micro coupé"), style = Type.tiny)
                        if (p.sharing) Box(Modifier.padding(top = 8.dp)) { Live(s, p) }
                    }
                    for (k in waited) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        NamedFlame(s, k, nameOf(state, k), size, mood = Mood.Away)
                        if (count > 1) Txt(nameOf(state, k), Modifier.widthIn(max = size + 24.dp), Type.label, pal.dim, 1)
                    }
                }
                Spacer(Modifier.height(if (flat) 8.dp else 20.dp))
                if (count <= 1) Txt(callTitle(state), Modifier.semantics { heading() }, Type.title, pal.strong, 1, TextAlign.Center)
                Dim(callWords(state), Modifier.padding(top = 4.dp).semantics { liveRegion = LiveRegionMode.Polite }, Type.body, align = TextAlign.Center)
                state.back?.let { Dim(tr("Tu retrouveras {} en raccrochant.", it.name), Modifier.padding(top = 10.dp), align = TextAlign.Center) }
            }
            Column(Modifier.widthIn(max = 460.dp).fillMaxWidth()) {
                state.showing?.let { Showing(state, it) }
                Row(Modifier.fillMaxWidth().padding(vertical = if (flat) 6.dp else 16.dp), Arrangement.SpaceEvenly) {
                    RoundButton(
                        if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"),
                        { if (state.noMic) hands.askMic() else store.cutMic() }, size = 60.dp,
                        back = if (state.micCut) pal.redSolid else pal.raised, tint = if (state.micCut || state.noMic) pal.red else if (voices.me) pal.accentText else pal.strong,
                    )
                    RoundButton(hands.ways.now.icon(), tr("Choisir par où sort le son"), { routes = true }, size = 60.dp, back = pal.raised, tint = pal.strong)
                    if (s.may(Right.SHARE) && state.showing == null) RoundButton(Icon.Camera, tr("Partager"), { sharing = true }, size = 60.dp, back = pal.raised, tint = pal.strong)
                    RoundButton(Icon.CallEnd, tr("Raccrocher"), { store.leave() }, size = 60.dp, back = pal.redSolid, tint = pal.red)
                }
            }
        }
    }
    if (sharing) ShareSheet(state) { sharing = false }
    if (routes) RouteSheet { routes = false }
    if (inviting) Sheet({ inviting = false }) {
        SheetTitle(tr("Ajouter à l'appel"))
        val here = s.people.values.map { it.identity }
        val free = state.account.friends.filter { it.callable && it.identity !in here && it.identity !in state.dials }.sortedBy { it.name.lowercase() }
        if (free.isEmpty()) Dim(tr("Aucun autre ami à appeler pour l'instant."), Modifier.padding(12.dp))
        for (f in free) Item(
            f.name, before = { NamedFlame(s, f.identity, f.name, 44.dp) }, onClick = { inviting = false; store.call(f.identity) },
            after = { Glyph(Icon.Call, tint = pal.accentText) },
        )
    }
}

/** Un ami appelle : l'écran entier attend la réponse. */
@Composable
fun Ringing(state: State, caller: Caller) {
    val store = LocalStore.current
    val hands = LocalHands.current
    BackHandler { }
    BoxWithConstraints(Modifier.fillMaxSize().background(pal.page).clickable(remember { MutableInteractionSource() }, null) {}) {
        val flat = maxHeight < 480.dp
        Column(Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.weight(1f), Arrangement.Center, Alignment.CenterHorizontally) {
                NamedFlame(state.server, caller.identity, caller.name, if (flat) 96.dp else 188.dp)
                Spacer(Modifier.height(if (flat) 8.dp else 24.dp))
                Txt(caller.name.ifEmpty { tr("Ami") }, Modifier.semantics { heading(); liveRegion = LiveRegionMode.Assertive }, Type.title, pal.strong, 2, TextAlign.Center)
                Dim(tr("t'appelle sur Zogmate"), Modifier.padding(top = 4.dp), Type.body)
                Dim(
                    when {
                        state.inCall -> tr("Répondre raccroche l'appel en cours.")
                        state.phase != Phase.Off -> tr("Tu quittes le serveur le temps de l'appel.")
                        else -> tr("Appel direct, chiffré de bout en bout.")
                    },
                    Modifier.padding(top = 14.dp), align = TextAlign.Center,
                )
            }
            Row(Modifier.widthIn(max = 420.dp).fillMaxWidth().padding(bottom = if (flat) 0.dp else 28.dp), Arrangement.SpaceEvenly) {
                Choice(Icon.CallEnd, tr("Refuser"), pal.redSolid, pal.red, store::refuse)
                Choice(Icon.Call, tr("Répondre"), pal.accent, pal.ink, hands.answer)
            }
        }
    }
}

@Composable
private fun Choice(icon: Icon, label: String, back: Color, tint: Color, act: () -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally) {
    RoundButton(icon, label, act, size = 76.dp, back = back, tint = tint)
    Txt(label, Modifier.padding(top = 10.dp), Type.label, pal.strong)
}
