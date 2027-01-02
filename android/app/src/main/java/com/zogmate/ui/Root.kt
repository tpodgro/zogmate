package com.zogmate.ui

import androidx.compose.runtime.LaunchedEffect
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.zogmate.app.Go
import com.zogmate.app.Phase
import com.zogmate.app.Show
import com.zogmate.model.sharer
import com.zogmate.app.State
import com.zogmate.app.Store
import com.zogmate.app.Voices
import com.zogmate.audio.Ways
import com.zogmate.audio.Way
import com.zogmate.flame.FlameView
import com.zogmate.model.tr
import com.zogmate.model.unheardWhy

enum class Tab(val icon: Icon) { Servers(Icon.Forum), Talk(Icon.Mail), Friends(Icon.People), Me(Icon.Person) }

private fun Tab.title() = when (this) {
    Tab.Servers -> tr("Serveurs")
    Tab.Talk -> tr("Messages")
    Tab.Friends -> tr("Amis")
    Tab.Me -> tr("Toi")
}

/** Ce que l'écran demande au téléphone. */
class Hands(
    /** Demande le micro et les notifications, puis se connecte. */
    val join: (String) -> Unit = {},
    val askMic: () -> Unit = {},
    /** Demande le micro, puis appelle cet ami. */
    val call: (String) -> Unit = {},
    val answer: () -> Unit = {},
    /** Fait ceci une fois le téléphone déverrouillé. */
    val unlocked: (() -> Unit) -> Unit = { it() },
    /** Fait ceci une fois que le téléphone a vérifié qui le tient : empreinte, visage ou code. */
    val proven: (() -> Unit) -> Unit = { it() },
    val ways: Ways = Ways(),
    val way: (Way) -> Unit = {},
    val share: (String) -> Unit = {},
    val openFile: (java.io.File, String) -> Unit = { _, _ -> },
    val saveFile: (java.io.File, String, String) -> Unit = { _, _, _ -> },
    val link: (String) -> Unit = {},
    val battery: (() -> Unit)? = null,
    /** Demande l'accord du téléphone, puis montre l'écran ou une caméra. */
    val show: (Show) -> Unit = {},
    /** Tourne l'écran en largeur, même si le téléphone garde le sien droit. */
    val sideways: (Boolean) -> Unit = {},
    /** Cache les barres du système. */
    val alone: (Boolean) -> Unit = {},
    /** Demande la caméra, puis fait ceci. */
    val camera: (() -> Unit) -> Unit = { it() },
)

val LocalHands = androidx.compose.runtime.staticCompositionLocalOf { Hands() }

@Composable
fun Root(store: Store, hands: Hands, theme: String) {
    val state by store.state.collectAsStateWithLifecycle()
    val voices by store.voices.collectAsStateWithLifecycle()
    ZogTheme(theme) {
        CompositionLocalProvider(LocalStore provides store, LocalHands provides hands) {
            Box(Modifier.fillMaxSize().background(pal.rail)) {
                when {
                    state.failure.isNotEmpty() -> Empty(
                        tr("Zogmate ne démarre pas"), state.failure, Modifier.align(Alignment.Center),
                    )
                    !state.ready -> Unit
                    state.account.nickname.isBlank() -> Welcome()
                    state.account.terms < com.zogmate.app.TERMS -> TermsScreen()
                    else -> WithLevels(voices) {
                        val calling = state.inCall && !state.lowered && state.chat == null && state.watching == null
                        val playing = state.play.shown && state.play.table != null
                        val vocal = state.inVocal && !playing
                        // Ce qui est couvert ne se lit pas non plus à voix haute.
                        val hidden = if (calling || vocal || playing || state.caller != null) Modifier.clearAndSetSemantics { } else Modifier
                        if (!state.small || state.watching == null) Box(hidden) { Main(state, voices) }
                        val s = state.server
                        if (state.play.shown && state.play.table != null && !calling && state.watching == null && !state.small) GameScreen(state, voices)
                        if (calling) CallScreen(state, voices)
                        AnimatedVisibility(vocal && !state.small, enter = slideInVertically { it / 3 } + fadeIn(), exit = slideOutVertically { it / 3 } + fadeOut()) { VocalScreen(state, voices) }
                        state.watching?.let { s?.sharer(it) }?.let { WatchScreen(state, voices, s!!, it) }
                    }
                }
                state.caller?.let { if (!state.small) Ringing(state, it) }
                if (!state.small) Toasts(state, Modifier.align(Alignment.TopCenter))
            }
            if (state.belling) BellSheet(state)
            Questions(state)
            if (state.offer.awaits && !state.offer.later && state.caller == null && !state.inCall && !state.small) OfferReady(state)
        }
    }
}

@Composable
private fun Main(state: State, voices: Voices) {
    val store = LocalStore.current
    var tab by rememberSaveable { mutableStateOf(Tab.Servers) }
    LaunchedEffect(Reporting.on) { if (Reporting.on) tab = Tab.Me }
    LaunchedEffect(state.leading) {
        when (state.leading) {
            null -> Unit
            Go.Friends -> { tab = Tab.Friends; store.arrived() }
            else -> tab = Tab.Me
        }
    }
    LaunchedEffect(Tour.on) { if (Tour.on) tab = Tab.Servers }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 720.dp
        BackHandler(state.chat != null && !wide) { store.openChat(null) }
        BackHandler(state.chat == null && tab != Tab.Servers) { tab = Tab.Servers }
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                Column(Modifier.width(360.dp).fillMaxHeight()) { Home(state, voices, tab) { tab = it } }
                Box(Modifier.weight(1f).fillMaxHeight().background(pal.chat)) {
                    if (state.chat != null && state.server != null) ChatScreen(state, voices, state.server, state.chat, wide = true)
                    else Empty(tr("Aucune discussion ouverte"), tr("Touche un canal ou une personne pour lire et écrire ici."), Modifier.align(Alignment.Center))
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) { Home(state, voices, tab) { tab = it } }
            AnimatedContent(
                state.chat.takeIf { state.server != null },
                transitionSpec = {
                    if (targetState != null && initialState != null) fadeIn() togetherWith fadeOut()
                    else (slideInHorizontally { it / 3 } + fadeIn()) togetherWith (slideOutHorizontally { it / 3 } + fadeOut())
                },
                label = "discussion",
            ) { chat ->
                val server = state.server
                if (chat != null && server != null) {
                    // La discussion couvre tout : rien dessous ne doit se laisser toucher.
                    Box(Modifier.fillMaxSize().background(pal.chat).clickable(remember { MutableInteractionSource() }, null) {}) {
                        ChatScreen(state, voices, server, chat, wide = false)
                    }
                }
            }
        }
        if (state.online && state.chat == null) TourVeil()
    }
}

@Composable
private fun androidx.compose.foundation.layout.ColumnScope.Home(state: State, voices: Voices, tab: Tab, go: (Tab) -> Unit) {
    Box(Modifier.weight(1f).statusBarsPadding()) {
        when (tab) {
            Tab.Servers -> if (state.phase == Phase.Off || state.inCall) ServersPage(state) else state.peek?.let { PeekPage(state, it) } ?: ServerPage(state, voices)
            Tab.Talk -> TalkPage(state, voices)
            Tab.Friends -> FriendsPage(state)
            Tab.Me -> MePage(state)
        }
    }
    AnimatedVisibility(state.phase != Phase.Off, enter = slideInVertically { it }, exit = slideOutVertically { it }) {
        VoiceBar(state, voices)
    }
    val unread = state.server?.let { s -> s.unread.filterKeys { it.startsWith("d") }.values.sum() } ?: 0
    val asks = state.account.asks.size + (state.server?.requests?.size ?: 0)
    Row(
        Modifier.fillMaxWidth().background(pal.rail).navigationBarsPadding().padding(horizontal = 8.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceAround,
    ) {
        for (t in Tab.entries) {
            val on = t == tab
            Column(
                Modifier.weight(1f).clip(Round).selectable(on, role = Role.Tab) { go(t) }.heightIn(min = 52.dp).padding(vertical = 5.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
            ) {
                Box {
                    Box(Modifier.clip(Pill).background(if (on) pal.raised else pal.rail).padding(horizontal = 16.dp, vertical = 4.dp)) {
                        if (t == Tab.Me) {
                            val a = state.account
                            FlameView(state.me.identity.ifEmpty { a.nickname }, flameColor(a.nickname, a.look.takeIf { a.lookSet }), 24.dp, shape = a.shape, skin = a.skin)
                        } else Glyph(t.icon, size = 24.dp, tint = if (on) pal.strong else pal.dim)
                    }
                    Box(Modifier.align(Alignment.TopEnd)) { Count(if (t == Tab.Talk) unread else if (t == Tab.Friends) asks else 0) }
                }
                Txt(t.title(), style = Type.tinyBold, color = if (on) pal.strong else pal.dim, lines = 1)
            }
        }
    }
}

/** Où je suis en vocal, et de quoi me couper ou partir, toujours sous le pouce. */
@Composable
private fun VoiceBar(state: State, voices: Voices) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val s = state.server ?: return
    val why = s.unheardOr(state)
    Column(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp).mark("voix").clip(Big).background(pal.panel).padding(8.dp)) {
        if (state.phase == Phase.Waiting) {
            Row(Modifier.padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Txt(tr("Connexion perdue"), style = Type.label, color = pal.strong)
                    Dim(tr("On réessaie tout seul."))
                }
                Button(tr("Réessayer"), store::retryNow)
                RoundButton(Icon.Leave, tr("Quitter le serveur"), { store.leave() }, tint = pal.red)
            }
            return@Column
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            s.self?.let { me -> PersonFlame(s, me, 40.dp, Modifier.padding(horizontal = 4.dp), talking = voices.me) }
            if (state.inCall) Column(Modifier.weight(1f).clip(Round).clickable(onClickLabel = tr("Ouvrir l'appel")) { store.lower(false) }.padding(6.dp)) {
                Txt(callTitle(state), style = Type.label, color = pal.strong, lines = 1)
                Txt(why.ifEmpty { callWords(state) }, style = Type.tiny, color = if (why.isNotEmpty()) pal.red else pal.accentText, lines = 1)
            } else Column(Modifier.weight(1f).clip(Round).clickable(onClickLabel = tr("Ouvrir le vocal")) { store.raise(true) }.padding(6.dp)) {
                Txt(s.channels[s.myChannel]?.name ?: tr("Connexion…"), style = Type.label, color = pal.strong, lines = 1)
                val text = when {
                    why.isNotEmpty() -> why
                    voices.whispering -> tr("Tu chuchotes")
                    voices.me -> tr("On t'entend")
                    else -> tr("Voir tout le monde")
                }
                Txt(text, style = Type.tiny, color = if (why.isNotEmpty()) pal.red else pal.accentText, lines = 2)
            }
            RoundButton(
                if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"),
                { if (state.noMic) hands.askMic() else store.cutMic() },
                back = if (state.micCut) pal.redSolid else pal.raised, tint = if (state.micCut) pal.red else pal.strong,
            )
            if (state.soundCut) RoundButton(Icon.HeadsetOff, tr("Rendre le son"), { store.cutSound() }, Modifier.padding(start = 6.dp), back = pal.redSolid, tint = pal.red)
            else Route { act -> RoundButton(hands.ways.now.icon(), routeAction(), act, Modifier.padding(start = 6.dp), back = pal.raised, tint = pal.strong) }
            RoundButton(Icon.CallEnd, if (state.inCall) tr("Raccrocher") else tr("Quitter le vocal"), { store.leave() }, Modifier.padding(start = 6.dp), back = pal.redSolid, tint = pal.red)
        }
        state.showing?.let { Showing(state, it) }
        if (state.account.mode == "PushToTalk" && !state.micCut) TalkButton()
        Whispering(state, s)
    }
}

@Composable
fun RouteSheet(close: () -> Unit) {
    val hands = LocalHands.current
    Sheet(close) {
        SheetTitle(tr("Le son sort par"))
        for (w in hands.ways.all) Item(
            w.title(), icon = w.icon(), onClick = { hands.way(w); close() },
            after = { if (w == hands.ways.now) Glyph(Icon.Check, tint = pal.accentText, label = tr("Choisi")) },
        )
    }
}

fun com.zogmate.model.Server.unheardOr(state: State): String = when {
    state.phase != Phase.Online -> ""
    held -> tr("Réponds d'abord au règlement")
    state.noMic -> tr("Pas de micro : touche-le pour l'autoriser")
    else -> unheardWhy()
}

fun Way.icon() = when (this) {
    Way.Speaker -> Icon.Speaker
    Way.Earpiece -> Icon.Earpiece
    Way.Wired, Way.Bluetooth -> Icon.Headset
}

fun Way.title() = when (this) {
    Way.Speaker -> tr("Haut-parleur")
    Way.Earpiece -> tr("Écouteur du téléphone")
    Way.Wired -> tr("Casque filaire")
    Way.Bluetooth -> tr("Casque Bluetooth")
}

@Composable
private fun Toasts(state: State, modifier: Modifier) {
    val store = LocalStore.current
    // Sous l'en-tête : « Revenir » reste à portée de doigt.
    Column(modifier.safeDrawingPadding().padding(start = 12.dp, end = 12.dp, top = 68.dp).widthIn(max = 480.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (t in state.toasts) Row(
            Modifier.fillMaxWidth().clip(Round).background(if (t.error) pal.redSolid else pal.float)
                .clickable { store.dismiss(t.id) }.semantics { liveRegion = LiveRegionMode.Polite }.padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (t.gains.isNotEmpty()) GainLines(t.gains, Modifier.weight(1f))
            else Txt(t.text, Modifier.weight(1f), Type.small, if (t.error) pal.red else pal.strong)
            if (t.gains.isNotEmpty()) RoundButton(Icon.Close, tr("Fermer"), { store.dismiss(t.id) })
            t.action?.let { (name, act) -> Button(name, { act(); store.dismiss(t.id) }) }
        }
    }
}
