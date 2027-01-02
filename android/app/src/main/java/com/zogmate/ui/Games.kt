package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.game.*
import com.zogmate.model.Right
import com.zogmate.model.Server
import com.zogmate.model.may
import com.zogmate.model.mayIn
import com.zogmate.model.Shop
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

/** Peut-on jouer dans mon canal ? */
fun playable(state: State): Boolean {
    val s = state.server ?: return false
    return state.play.briefs != null && s.myChannel != 0L && s.afkChannel != s.myChannel && !state.inCall
}

/** Le millième de seconde courant, rafraîchi cinq fois par seconde. */
@Composable
internal fun beat(): Long {
    var now by remember { mutableLongStateOf(0) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(200)
            now++
        }
    }
    return now
}

/** La partie en cours, ou de quoi en lancer une, au-dessus des canaux. */
@Composable
fun GameBanner(state: State, modifier: Modifier = Modifier) {
    val store = LocalStore.current
    var choosing by remember { mutableStateOf(false) }
    val p = state.play
    val t = p.table
    if (t == null && !playable(state)) return
    Row(
        modifier.fillMaxWidth().clip(Round).background(pal.panel).clickable(role = Role.Button) { if (t != null) store.games.show(true) else choosing = true }
            .heightIn(min = 56.dp).padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(t?.kind?.icon ?: Icon.Gamepad, size = 24.dp, tint = pal.accentText)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            if (t == null) {
                Txt(tr("Jouer à un jeu"), style = Type.label, color = pal.strong)
                Dim(tr("Gribouille, poker, loup-garou…"))
            } else {
                val name = t.kind.title
                Txt(
                    when {
                        p.far -> tr("Tu regardes {} dans {}", name, state.server?.channels?.get(t.channel)?.name)
                        t.me == null && t.stage == Stage.Waiting -> tr("{} propose une partie : {}", t.hostName, name)
                        else -> tr("Partie en cours : {}", name)
                    },
                    style = Type.label, color = pal.strong,
                )
                Txt(if (t.me == null) tr("Voir la partie") else tr("Revenir au jeu"), style = Type.small, color = pal.accentText)
            }
        }
        Glyph(Icon.Next, size = 20.dp)
    }
    if (choosing) GamePicker(state) { choosing = false }
}

@Composable
fun GamePicker(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val protocol = state.server?.protocol ?: 0
    Sheet(close) {
        SheetTitle(tr("À quoi on joue ?"), tr("La partie s'ouvre dans ton canal et tu la gères. Tu règles tout avant de commencer."))
        for (kind in Kind.entries.filter { protocol >= it.since }) GameTheme(kind) {
            Column(
                Modifier.padding(bottom = 14.dp).fillMaxWidth().clip(Big).background(pal.panel).border(1.5.dp, LocalStyle.current.edge, Big)
                    .clickable(role = Role.Button) { close(); store.games.open(kind) }.padding(8.dp),
            ) {
                GameArt(kind, Modifier.fillMaxWidth().height(140.dp).clip(Round))
                Txt(kind.title, Modifier.padding(start = 10.dp, end = 10.dp, top = 10.dp), titleOf(kind, Type.head), pal.strong)
                Txt(kind.pitch, Modifier.padding(start = 10.dp, end = 10.dp, top = 4.dp, bottom = 10.dp), Type.small)
            }
        }
    }
}

// --- Le cadre ----------------------------------------------------------------------------------------

@Composable
fun GameScreen(state: State, voices: Voices) {
    val p = state.play
    val t = p.table ?: return
    val store = LocalStore.current
    val spots = remember(t.id, t.stage) { Spots() }
    BackHandler { store.games.show(false) }
    if (t.kind == Kind.Refuge) NightSounds(p, t)
    DisposableEffect(Unit) { onDispose { forgetImages() } }
    GameTheme(t.kind) {
        CompositionLocalProvider(LocalSpots provides spots) {
            Column(Modifier.fillMaxSize().background(LocalStyle.current.strip).statusBarsPadding().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) {
                Strip(state, voices, p, t)
                var home by remember { mutableStateOf<LayoutCoordinates?>(null) }
                Box(Modifier.weight(1f).fillMaxWidth().background(pal.chat).imePadding().onGloballyPositioned { home = it }) {
                    CompositionLocalProvider(LocalHome provides { home }) {
                        Column(Modifier.fillMaxSize()) {
                            Box(Modifier.weight(1f).fillMaxWidth()) {
                                when (t.stage) {
                                    Stage.Waiting -> WaitingRoom(state, p, t)
                                    Stage.Draw -> Sketch(state, p, t, t.draw!!)
                                    Stage.Poker -> Parlor(state, p, t, t.poker!!)
                                    Stage.Refuge -> Refuge(state, p, t, t.night!!)
                                    Stage.Wolves -> Village(state, p, t, t.village!!)
                                    Stage.Over -> Podium(state, p, t)
                                }
                                if (p.paused) Rest(state, p, t)
                            }
                            if (t.stage != Stage.Waiting) StandBand(state, p, t)
                        }
                        Flights(state, p, t)
                        p.recess?.ballot?.let { Vote(p, it, t) }
                    }
                }
                Box(Modifier.fillMaxWidth().background(pal.chat).navigationBarsPadding())
            }
        }
    }
}

/** Le cadre du jeu, pour savoir où sont les flammes. */
val LocalHome = androidx.compose.runtime.compositionLocalOf<() -> LayoutCoordinates?> { { null } }

/** Dit où se voit la flamme de cette place. */
@Composable
fun Modifier.spot(seat: Int): Modifier {
    val spots = LocalSpots.current
    val home = LocalHome.current
    DisposableEffect(seat, spots) { onDispose { spots.all.remove(seat) } }
    return onGloballyPositioned {
        val h = home() ?: return@onGloballyPositioned
        if (!it.isAttached || !h.isAttached) return@onGloballyPositioned
        val at = h.localPositionOf(it, Offset(it.size.width / 2f, it.size.height / 2f))
        val s = Spot(at.x, at.y, minOf(it.size.width, it.size.height) / 2f)
        if (spots.all[seat] != s) spots.all[seat] = s
    }
}

/** La flamme d'un joueur, avec son humeur et sa voix s'il est là. */
@Composable
fun SeatFlame(state: State, t: Table, seat: Int, size: Dp, modifier: Modifier = Modifier, asleep: Boolean = false, aim: Boolean = true) {
    val one = t.seats[seat]
    val s = state.server
    val who = s?.people?.values?.find { it.identity == one.identity }
    val m = if (aim) modifier.spot(seat) else modifier
    if (who != null && !asleep) PersonFlame(s, who, size, m)
    else NamedFlame(s, one.identity, one.name, size, m, if (one.robot && !asleep) com.zogmate.model.Mood.Calm else com.zogmate.model.Mood.Away)
}

@Composable
private fun Strip(state: State, voices: Voices, p: Play, t: Table) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var menu by remember { mutableStateOf(false) }
    var reacting by remember { mutableStateOf(false) }
    val s = state.server
    Column(Modifier.fillMaxWidth().background(LocalStyle.current.strip)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 62.dp).padding(vertical = 3.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundButton(Icon.Back, tr("Revoir le lobby, la partie continue"), { store.games.show(false) }, size = 44.dp, tint = pal.strong)
            Column(Modifier.weight(1f).padding(horizontal = 6.dp)) {
                Txt(if (p.far) "${t.kind.title} · ${s?.channels?.get(t.channel)?.name}" else t.kind.title, Modifier.semantics { heading() }, titleOf(t.kind, Type.label), pal.strong, 1)
                Under(p, t)
            }
            if (t.total > 0 && t.stage != Stage.Poker && t.stage != Stage.Waiting) Clock(p, t)
            if (t.me != null && t.mayCheer() && s?.may(Right.REACT) == true) RoundButton(Icon.React, tr("Réagir au-dessus de ta flamme"), { reacting = true }, size = 44.dp, tint = pal.strong)
            RoundButton(
                if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"),
                { if (state.noMic) hands.askMic() else store.cutMic() }, size = 44.dp, tint = if (state.micCut) pal.red else if (voices.me) pal.accentText else pal.strong,
            )
            RoundButton(Icon.More, tr("Menu de la partie"), { menu = true }, size = 44.dp, tint = pal.strong)
        }
        val d = t.draw
        if (d?.phase == DrawPhase.Drawing) Letters(d.word)
        Box(Modifier.fillMaxWidth().height(2.dp).background(LocalStyle.current.edge))
    }
    if (menu) GameMenu(state, p, t) { menu = false }
    if (reacting) ReactSheet(state, p, t) { reacting = false }
}

@Composable
private fun Under(p: Play, t: Table) {
    beat()
    val text = when (t.stage) {
        Stage.Waiting -> tr("On attend les joueurs")
        Stage.Over -> tr("La partie est finie")
        Stage.Draw -> tr("Manche {} sur {}", t.draw!!.round, t.number("rounds"))
        Stage.Refuge -> nightState(t.night!!)
        Stage.Wolves -> villageState(t.village!!)
        Stage.Poker -> {
            val v = t.poker!!
            val up = maxOf(0, v.raiseIn - p.age()) / 1000
            val (small, big) = v.blinds
            if (p.cash) tr("Cashgame, blindes {} / {}", small, big)
            else if (up > 0) tr("Blindes {} / {}, elles montent dans {}", small, big, "${up / 60}:${(up % 60).toString().padStart(2, '0')}")
            else tr("Blindes {} / {}, elles montent au prochain coup", small, big)
        }
    }
    Dim(text, style = Type.tiny, lines = 2)
}

@Composable
private fun Clock(p: Play, t: Table) {
    beat()
    val left = p.left()
    val secs = (left + 999) / 1000
    val hot = secs <= 10
    val ring = if (hot) pal.red else pal.accentText
    val under = pal.raised
    Box(Modifier.size(42.dp), Alignment.Center) {
        Canvas(Modifier.size(36.dp)) {
            val w = Stroke(4.dp.toPx(), cap = StrokeCap.Round)
            drawCircle(under, style = w)
            drawArc(ring, -90f, 360f * left / t.total, false, style = w)
        }
        Txt("$secs", style = Type.tinyBold, color = pal.strong)
    }
}

/** Le mot : une case par lettre. */
@Composable
private fun Letters(word: String) {
    BoxWithConstraints(Modifier.fillMaxWidth().padding(bottom = 8.dp), Alignment.Center) {
        val units = word.sumOf { if (it == ' ') 0.6 else 1.0 }
        val each = minOf(28.dp, (maxWidth - 24.dp) / units.toFloat())
        val said = word.toList().joinToString(" ")
        Row(Modifier.semantics(mergeDescendants = true) { this[androidx.compose.ui.semantics.SemanticsProperties.ContentDescription] = listOf(said) }) {
            for (c in word) Column(Modifier.width(each * if (c == ' ') 0.6f else 1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Txt(if (c == '_') " " else c.uppercase(), style = if (each < 20.dp) Type.label else Type.head, color = pal.strong, lines = 1)
                Box(Modifier.width(each * 0.72f).height(3.dp).background(if (c == '_' || c.isLetterOrDigit()) pal.dim else Color.Transparent))
            }
        }
    }
}

@Composable
private fun GameMenu(state: State, p: Play, t: Table, close: () -> Unit) {
    val store = LocalStore.current
    val games = store.games
    val me = state.me.identity
    val host = p.hosting(me)
    var page by remember { mutableStateOf("") }
    val prefs by Local.prefs.collectAsState()
    // Éliminé à une place payée, on garde sa part en partant.
    val safe = t.places > 1 && t.me != null && t.poker?.hands?.getOrNull(t.me)?.status == com.zogmate.game.Status.Out
    val losing = t.runs && t.stake > 0 && !safe
    when (page) {
        "leave" -> return Confirm(
            if (p.cash) tr("Quitter la table ?") else tr("Quitter la partie ?"),
            if (p.cash) tr("Tu repars avec tes jetons, ce coup-ci est abandonné.") else if (losing) tr("Ta mise sera perdue.") else tr("Les autres continuent sans toi."),
            tr("Quitter"), close,
        ) { games.act("Leave"); close() }
        "close" -> return Confirm(tr("Fermer la partie ?"), if (t.runs && t.kind != Kind.Poker && t.stake > 0) tr("Elle s'arrête pour tout le monde, et chacun retrouvera sa mise.") else tr("Elle s'arrête pour tout le monde."), tr("Fermer"), close) { games.act("Close"); close() }
        "rules" -> return PokerRules(p, t, close)
        "hands" -> return HandsSheet(p, close)
        "test" -> return Drill(p, t, close)
        "sound" -> return Unit
    }
    Sheet(close) {
        SheetTitle(t.kind.title)
        if (p.mayPause(me) && !p.paused) Item(
            if (host) tr("Mettre la partie en pause") else tr("Proposer une pause aux joueurs"), icon = Icon.Pause, enabled = host || p.recess?.ballot == null,
            onClick = { games.act("Pause", true); close() },
        )
        if (t.kind == Kind.Poker) {
            Item(tr("Règles de la partie"), icon = Icon.Info, onClick = { page = "rules" })
            Item(tr("Historique des mains"), icon = Icon.Recent, onClick = { page = "hands" })
        }
        if (host && t.kind.robots && t.runs && t.robots > 0 && (state.server?.protocol ?: 0) >= 42) Item(tr("Mode test"), icon = Icon.Tool, onClick = { page = "test" })
        Gauge(tr("Son du jeu"), prefs.gameVolume.toFloat(), 0f..100f, "${prefs.gameVolume} %", tr("Pour toi seulement"), done = { games.effect("rejoint") }) { games.volume(Math.round(it)) }
        if (t.me != null) Item(tr("Quitter la partie"), icon = Icon.Leave, danger = true, onClick = {
            val free = t.stage == Stage.Waiting || !t.runs
            if (free) { games.act("Leave"); close() } else page = "leave"
        })
        if (p.far) {
            Item(tr("Entrer dans le canal"), icon = Icon.Join, onClick = { store.join(t.channel); close() })
            Item(tr("Arrêter de regarder"), icon = Icon.Close, onClick = { games.unwatch(); close() })
        } else if (host || state.server?.mayIn(t.channel, Right.CHANNELS) == true) Item(tr("Fermer la partie"), icon = Icon.Close, danger = true, onClick = { page = "close" })
    }
}

// --- Réagir et lancer ---------------------------------------------------------------------------------

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReactSheet(state: State, p: Play, t: Table, target: Int? = null, close: () -> Unit) {
    val store = LocalStore.current
    val games = store.games
    val s = state.server ?: return
    var item by remember { mutableStateOf<String?>(null) }
    @Composable
    fun grid(all: Collection<String>, chosen: String? = null, pick: (String) -> Unit) = FlowRow(Modifier.fillMaxWidth(), Arrangement.SpaceAround, maxItemsInEachRow = 6) {
        for (e in all) Box(Modifier.size(52.dp).clip(Round).background(if (e == chosen) pal.raised else Color.Transparent).clickable { pick(e) }, Alignment.Center) { Txt(e, style = Type.title) }
    }
    Sheet(close) {
        if (target == null) {
            SheetTitle(tr("Réagir"))
            grid(Dealer.CHEERS) { games.cheer(it); close() }
        }
        if (p.mayThrow(s) && s.may(Right.REACT)) {
            Txt(if (target != null) tr("Lancer un objet sur {}", t.name(target)) else tr("Lancer un objet"), Modifier.padding(start = 6.dp, top = 14.dp, bottom = 8.dp), Type.label, pal.strong)
            val all = p.targets()
            val wait by produceState(games.cooling()) { while (value > 0) { kotlinx.coroutines.delay(250); value = games.cooling() } }
            if (wait > 0) Dim(tr("Prochain objet dans {} s", (wait + 999) / 1000), Modifier.padding(start = 6.dp, bottom = 6.dp))
            grid(Dealer.THROWS.keys, item) {
                if (wait > 0) return@grid
                val to = target ?: all.singleOrNull()
                if (to != null) { games.throwAt(to, it); close() } else item = it
            }
            item?.let { one ->
                Txt("$one ${tr("Sur qui ?")}", Modifier.padding(start = 6.dp, top = 14.dp, bottom = 8.dp), Type.label, pal.strong)
                for (i in all) Item(t.name(i), before = { SeatFlame(state, t, i, 36.dp, aim = false) }, onClick = { games.throwAt(i, one); close() })
            }
        }
    }
}

// --- La pause -------------------------------------------------------------------------------------------

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Rest(state: State, p: Play, t: Table) {
    val store = LocalStore.current
    val paused = p.recess?.paused ?: return
    beat()
    Column(
        Modifier.fillMaxSize().background(pal.chat).clickable(remember { MutableInteractionSource() }, null) {}.verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) { t.seats.indices.forEach { SeatFlame(state, t, it, 46.dp, asleep = true) } }
        Txt(tr("Partie en pause"), style = titleOf(t.kind, Type.title), color = pal.strong, align = TextAlign.Center)
        Txt(pausedText(paused), align = TextAlign.Center)
        val s = (paused.since + android.os.SystemClock.elapsedRealtime() - p.recessAt) / 1000
        Dim(tr("Depuis {}", "${s / 60}:${(s % 60).toString().padStart(2, '0')}"))
        if (p.mayPause(state.me.identity)) {
            val host = p.hosting(state.me.identity)
            Button(if (host) tr("Reprendre la partie") else tr("Proposer de reprendre"), { store.games.act("Pause", false) }, icon = Icon.Play, main = true, enabled = host || p.recess.ballot == null)
            if (!host) Dim(tr("Le gérant peut aussi reprendre la partie quand il veut."), align = TextAlign.Center)
        }
    }
}

@Composable
private fun BoxScope.Vote(p: Play, b: Ballot, t: Table) {
    val store = LocalStore.current
    beat()
    Column(
        Modifier.align(Alignment.TopCenter).padding(12.dp).widthIn(max = 420.dp).clip(Big).background(pal.panel).border(1.5.dp, LocalStyle.current.edge, Big)
            .semantics { liveRegion = LiveRegionMode.Polite }.padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Txt(ballotText(b), style = Type.label, color = pal.strong)
        val left = (maxOf(0, b.left - (android.os.SystemClock.elapsedRealtime() - p.recessAt)) + 999) / 1000
        Dim("${tr("{} pour, {} contre, sur {} joueurs", b.yes, b.no, b.voters)} · $left s")
        if (b.mine != null) Dim(if (b.mine) tr("Tu as voté oui.") else tr("Tu as voté non."))
        else if (t.me != null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(tr("Oui"), { store.games.act("Ballot", true) }, main = true)
            Button(tr("Non"), { store.games.act("Ballot", false) })
        }
    }
}

// --- Les spectateurs --------------------------------------------------------------------------------------

private fun Server.maySit(p: Play, t: Table) = protocol >= (if (p.far) 47 else 44) && t.me == null && me !in p.stands
private fun Server.mayRise(p: Play, t: Table) = protocol >= (if (p.far) 47 else 44) && t.me == null && me in p.stands

@Composable
private fun StandBand(state: State, p: Play, t: Table) {
    val s = state.server ?: return
    val store = LocalStore.current
    val all = p.stands.mapNotNull { s.people[it] }
    if (all.isEmpty() && !s.maySit(p, t)) return
    Row(Modifier.fillMaxWidth().background(pal.panel).heightIn(min = 48.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Glyph(Icon.Eye, size = 20.dp)
        Txt(if (all.isEmpty()) tr("Personne n'est assis") else tr("Spectateurs ({})", all.size), style = Type.tinyBold)
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(4.dp)) { for (u in all.take(6)) PersonFlame(s, u, 30.dp) }
        if (s.maySit(p, t) || s.mayRise(p, t)) SitButton(s.maySit(p, t)) { store.games.act("Watch", it) }
    }
}

@Composable
private fun SitButton(sit: Boolean, act: (Boolean) -> Unit) = Box(
    Modifier.clip(Pill).background(pal.raised).clickable(role = Role.Button) { act(sit) }.heightIn(min = 40.dp).padding(horizontal = 16.dp), Alignment.Center,
) { Txt(if (sit) tr("S'asseoir") else tr("Se lever"), style = Type.tinyBold, color = pal.strong) }

// --- La salle d'attente -------------------------------------------------------------------------------------

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WaitingRoom(state: State, p: Play, t: Table) {
    val store = LocalStore.current
    val games = store.games
    val s = state.server ?: return
    val host = p.hosting(state.me.identity)
    val kind = t.kind
    val here = t.seats.filter { it.here }
    val edge = LocalStyle.current.edge
    Column(Modifier.fillMaxSize().motif().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
        Column(Modifier.widthIn(max = 640.dp).fillMaxWidth().background(pal.chat).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            GameArt(kind, Modifier.fillMaxWidth().height(150.dp).clip(Round), t, p.room)
            Dim(kind.pitch)
            Txt(tr("Joueurs ({} sur {})", t.seats.size, kind.most), style = Type.label, color = pal.dim)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), maxItemsInEachRow = 3) {
                t.seats.forEachIndexed { i, seat ->
                    Box(Modifier.weight(1f).clip(Round).background(pal.panel).border(1.5.dp, edge, Round)) {
                        Column(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 10.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                            SeatFlame(state, t, i, 52.dp)
                            Txt(seat.name, style = Type.tinyBold, color = pal.strong, lines = 1)
                            if (p.cash) Txt(if (seat.paid) tr("{} jetons", amount(p.coming(i))) else tr("Sans jetons"), style = Type.tiny, color = if (seat.paid) pal.greenText else pal.dim)
                            else if (t.stake > 0) Txt(if (seat.paid) tr("Mise déposée") else tr("Sans mise"), style = Type.tiny, color = if (seat.paid) pal.greenText else pal.dim)
                        }
                        if (seat.identity == t.host) Glyph(Icon.Star, Modifier.padding(9.dp), 16.dp, LocalStyle.current.gold, tr("Gère la partie"))
                        if (host && seat.identity != state.me.identity) Box(
                            Modifier.align(Alignment.TopEnd).size(40.dp).clip(Pill).clickable(onClickLabel = tr("Enlever de la partie")) { games.act("Remove", JsonPrimitive(seat.identity)) }, Alignment.Center,
                        ) { Glyph(Icon.Close, size = 15.dp, label = "${tr("Enlever de la partie")} : ${seat.name}") }
                    }
                }
                repeat((3 - t.seats.size % 3) % 3) { Spacer(Modifier.weight(1f)) }
            }
            val stake = t.stake
            val paid = t.me != null && t.seats[t.me].paid
            when {
                p.far -> {
                    Button(tr("Entrer dans le canal"), { store.join(t.channel) }, Modifier.fillMaxWidth(), main = true)
                    Dim(tr("Tu regardes d'un autre canal. Pour jouer, entre dans celui de la partie."))
                }
                p.cash || (stake > 0 && !paid) -> StakeRoom(state, p, t)
                t.me == null -> {
                    val full = t.seats.size >= kind.most
                    Button(if (full) tr("La table est pleine") else tr("Rejoindre la partie"), { games.act("Join") }, Modifier.fillMaxWidth(), main = true, enabled = !full)
                }
                !host -> Dim(tr("{} lancera la partie quand tout le monde sera prêt.", t.hostName))
            }
            val sitting = p.stands.mapNotNull { s.people[it] }
            if (sitting.isNotEmpty() || s.maySit(p, t)) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Txt(tr("Spectateurs ({})", sitting.size), style = Type.label, color = pal.dim)
                Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(4.dp)) { for (u in sitting.take(6)) PersonFlame(s, u, 32.dp) }
                if (s.maySit(p, t) || s.mayRise(p, t)) SitButton(s.maySit(p, t)) { games.act("Watch", it) }
            }
            if (host) {
                val ready = if (p.cash || stake > 0) t.seats.filter { it.here && it.paid }.size.let { it >= 2 && (p.cash || it == here.size) } else here.size >= kind.least
                Button(tr("Commencer"), { games.act("Start") }, Modifier.fillMaxWidth(), main = true, enabled = ready)
                if (here.size < kind.least) Dim(
                    if (kind.least > 2) tr("Il faut être au moins {}. Tout le canal voit ta partie et peut la rejoindre.", kind.least)
                    else tr("Il faut être au moins deux. Tout le canal voit ta partie et peut la rejoindre."),
                ) else if (stake > 0 && here.any { !it.paid }) Dim(tr("On commence quand chacun a déposé sa mise."))
                // Les robots ne misent pas.
                if (kind.robots && s.protocol >= 42 && stake == 0L) Robots(t)
                if (kind != Kind.Poker && s.protocol >= 52 && Shop.live) Card { WagerSetup(t) }
                Setup(state, p, t)
            } else Tags(p, t)
            if (kind == Kind.Refuge) RefugeRules()
            if (kind == Kind.Wolves) VillageRules()
        }
    }
}

@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) = Column(
    modifier.fillMaxWidth().clip(Big).background(pal.panel).border(1.5.dp, LocalStyle.current.edge, Big).padding(16.dp),
    verticalArrangement = Arrangement.spacedBy(8.dp), content = content,
)

/** Des choix courts, côte à côte. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun <T> Pills(label: String, hint: String, choices: List<Pair<T, String>>, now: T?, after: @Composable () -> Unit = {}, pick: (T) -> Unit) {
    Column(Modifier.padding(top = 8.dp)) {
        Txt(label, style = Type.label, color = pal.strong)
        if (hint.isNotEmpty()) Dim(hint, style = Type.small)
        FlowRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((value, text) in choices) {
                val on = value == now
                Box(
                    Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.RadioButton) { pick(value) }
                        .heightIn(min = 44.dp).padding(horizontal = 16.dp), Alignment.Center,
                ) { Txt(text, style = Type.small, color = if (on) pal.onInk else pal.strong) }
            }
            after()
        }
    }
}

@Composable
fun Fold(title: String, content: @Composable ColumnScope.() -> Unit) {
    var open by rememberSaveable(title) { mutableStateOf(false) }
    Card {
        Row(Modifier.fillMaxWidth().clip(Round).clickable { open = !open }.heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
            Txt(title, Modifier.weight(1f), Type.label, pal.strong)
            Glyph(if (open) Icon.Up else Icon.Next)
        }
        if (open) content()
    }
}

@Composable
private fun Robots(t: Table) {
    val games = LocalStore.current.games
    fun set(n: Int) = games.test(JsonObject(mapOf("Robots" to JsonPrimitive(n))))
    if (t.robots == 0 && t.seats.size < t.kind.least) return Button(tr("Essayer seul, avec des robots"), { set(6) }, Modifier.fillMaxWidth(), Icon.Tool)
    Card {
        Pills(
            "${tr("Mode test")} · ${tr("Robots")}", tr("Ils tiennent les places libres. Pendant la partie, le menu en haut de l'écran déclenche ce que tu veux voir."),
            listOf(0, 3, 6, 11, t.robots).distinct().sorted().map { it to "$it" }, t.robots, pick = ::set,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Tags(p: Play, t: Table) {
    val all = when (t.kind) {
        Kind.Draw -> listOf(
            tr("{} manches", t.number("rounds")), tr("{} par dessin", turnLabel(t.number("seconds"))),
            if (t.flag("english")) tr("Mots en anglais") else tr("Mots en français"), if (t.custom > 0) tr("{} mots ajoutés", t.custom) else "",
        )
        Kind.Poker -> listOf(if (p.room > 0) roomName(p.room) else "") + if (p.cash) listOf(tr("Cashgame"), tr("Blindes {} / {}", p.felt!!.house.cash, p.felt.house.cash * 2), tr("{} s pour jouer", t.number("seconds")))
        else listOf(
            if ((p.felt?.house?.rebuy ?: 0) > 0) tr("Recave jusqu'au niveau {}", p.felt!!.house.rebuy) else "",
            if (t.stake > 0) tr("Mise : {} Sparks", amount(t.stake)) else tr("Gratuit"), if (t.stake > 0 && t.places > 1) winnersLabel(t.places) else "", tr("{} s pour jouer", t.number("seconds")), tr("Blindes toutes les {} min", t.number("level")),
        )
        Kind.Refuge -> listOf(
            nightPlaceName(t.nightPlace), voiceName(t.setup["voices"]?.jsonPrimitive?.contentOrNull), tr("Souffleurs : {}", blowersFor(t.number("blowers"), maxOf(4, t.seats.size))),
            tr("{} corvées chacun", choresEach(t.number("chores"))), tr("{} s pour voter", t.number("talk")),
        )
        Kind.Wolves -> listOf(
            castText(villageCast(t, maxOf(5, t.seats.size))), if (t.flag("mayor")) tr("Avec un maire") else "", if (t.flag("reveal")) "" else tr("Rôles secrets"),
            tr("{} de débat", turnLabel(t.number("talk"))),
        )
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (x in (if (t.stake > 0 && t.kind != Kind.Poker) listOf(tr("Mise : {} Sparks", amount(t.stake))) else emptyList()) + all) if (x.isNotEmpty()) Box(Modifier.clip(Pill).background(pal.raised).padding(horizontal = 12.dp, vertical = 5.dp)) { Txt(x, style = Type.tinyBold, color = pal.strong) }
    }
}

fun voiceName(v: String?) = when (v) {
    "Meetings" -> tr("Voix aux réunions")
    "Always" -> tr("Voix toujours ouvertes")
    else -> tr("Voix de près")
}
fun voiceHint(v: String?) = when (v) {
    "Meetings" -> tr("Silence jusqu'à la prochaine réunion")
    "Always" -> tr("Tout le monde s'entend, sauf les flammes éteintes")
    else -> tr("On n'entend que les flammes proches de soi")
}

@Composable
private fun Setup(state: State, p: Play, t: Table) {
    val games = LocalStore.current.games
    fun n(k: String): (Int) -> Unit = { games.setup(k to JsonPrimitive(it)) }
    fun secs(vararg all: Int) = all.map { it to "$it s" }
    Card {
        when (t.kind) {
            Kind.Draw -> {
                Pills(tr("Manches"), tr("Chacun dessine une fois par manche"), listOf(2, 3, 5, 8).map { it to "$it" }, t.number("rounds"), pick = n("rounds"))
                val times = listOf(60, 80, 120, 180)
                val now = t.number("seconds")
                var typed by rememberSaveable(now) { mutableStateOf(if (now in times) "" else turnLabel(now)) }
                Pills(tr("Temps pour dessiner et deviner"), tr("Ou écris ta durée, de 10 s à 15 min"), times.map { it to turnLabel(it) }, now, pick = n("seconds"))
                Field(typed, { typed = it }, hint = tr("Ex. : 2 min 30"), limit = 16, done = { readTurn(typed)?.let(n("seconds")) ?: run { typed = "" } })
                Pills(tr("Langue des mots"), "", listOf(false to "Français", true to "English"), t.flag("english")) { games.setup("english" to JsonPrimitive(it)) }
                val words = t.setup["words"]?.jsonArray.orEmpty().map { it.jsonPrimitive.content }
                var own by rememberSaveable(words.size) { mutableStateOf(words.joinToString(", ")) }
                Txt(tr("Ajouter mes mots"), Modifier.padding(top = 8.dp), Type.label, pal.strong)
                Field(own, { own = it }, hint = tr("Séparés par des virgules : raclette, Bob en vacances, le chat de Zoé"), lines = 5, limit = 7000)
                val list = own.split(',', ';', '\n').map { it.trim() }.filter { it.isNotEmpty() }.take(200)
                if (list != words) Button(tr("Garder ces mots"), { games.setup("words" to JsonArray(list.map(::JsonPrimitive))) })
                Toggle(tr("Ne jouer qu'avec mes mots"), t.flag("only_mine"), tr("À partir de dix mots"), enabled = words.size >= 10) { games.setup("only_mine" to JsonPrimitive(it)) }
            }
            Kind.Refuge -> {
                val blowers = t.number("blowers")
                val voices = t.setup["voices"]?.jsonPrimitive?.contentOrNull ?: "Near"
                if ((state.server?.protocol ?: 0) >= 42) Pills(tr("Carte"), "", NIGHT_PLACES.map { it to nightPlaceName(it) }, t.nightPlace) { n("blowers")((blowers and 15) or (NIGHT_PLACES.indexOf(it) shl 4)) }
                Pills(tr("Voix"), voiceHint(voices), listOf("Near" to tr("De près"), "Meetings" to tr("Aux réunions"), "Always" to tr("Toujours")), voices) { games.setup("voices" to JsonPrimitive(it)) }
                Pills(tr("Souffleurs"), tr("Jamais plus d'un pour trois flammes"), listOf(0 to tr("Auto ({})", blowersFor(0, maxOf(4, t.seats.size))), 1 to "1", 2 to "2", 3 to "3"), blowers and 15) { n("blowers")((blowers and 15.inv()) or it) }
                Pills(tr("Corvées par flamme"), tr("Plus il y en a, plus la partie dure"), listOf(0 to tr("Auto ({})", 10), 5 to "5", 8 to "8"), t.number("chores"), pick = n("chores"))
                Pills(tr("Temps pour voter"), "", secs(45, 90, 150), t.number("talk"), pick = n("talk"))
                Pills(tr("Entre deux souffles"), "", listOf(0 to tr("Auto ({} s)", breathFor(0, maxOf(4, t.seats.size)))) + secs(25, 40, 90), t.number("breath"), pick = n("breath"))
                Pills(tr("Révéler les rôles"), tr("Après un vote, dit si la personne chassée soufflait"), listOf(true to tr("Oui"), false to tr("Non")), t.flag("reveal")) { games.setup("reveal" to JsonPrimitive(it)) }
            }
            Kind.Wolves -> VillageSetup(t)
            Kind.Poker -> {
                if ((state.server?.protocol ?: 0) >= 49) RoomChoice(p.room) { games.act("Room", it) }
                StakeSetup(state, p, t)
                Pills(tr("Temps pour jouer"), "", secs(15, 30, 60), t.number("seconds"), pick = n("seconds"))
                if (!p.cash) {
                    val level = t.number("level")
                    Pills(tr("Partie"), tr("Les blindes montent toutes les {} minutes", level), listOf(2 to tr("Courte"), 4 to tr("Normale"), 8 to tr("Longue")), level, pick = n("level"))
                    if (p.felt != null) {
                        val now = p.felt.house.rebuy
                        Pills(
                            tr("Recave"), if (now > 0) tr("On peut remettre sa mise, ou rejoindre la partie, pendant les {} premières minutes environ", now * level) else tr("Éliminé, on ne revient pas."),
                            listOf(0 to tr("Non")) + listOf(2, 4, 6).map { it to tr("{} niveaux", it) }, now,
                        ) { games.act("House", buildJsonObject { put("rebuy", it); put("cash", p.felt.house.cash) }) }
                    }
                }
            }
        }
    }
}

/** Les salles au choix, chacune en petit avec son nom. */
@Composable
private fun RoomChoice(now: Int, pick: (Int) -> Unit) = Column(Modifier.padding(top = 8.dp)) {
    Txt(tr("Salle"), style = Type.label, color = pal.strong)
    Row(Modifier.padding(top = 8.dp).horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        for (n in ROOMS.indices) {
            val on = n == now
            Column(Modifier.width(124.dp).clip(Round).background(if (on) pal.on else pal.raised).selectable(on, role = Role.RadioButton) { pick(n) }.padding(4.dp)) {
                gameImage(roomImage("salle", n, "mini"))?.let {
                    Image(it.asImageBitmap(), null, Modifier.fillMaxWidth().height(74.dp).clip(Round), contentScale = ContentScale.Crop)
                } ?: Spacer(Modifier.height(74.dp))
                Txt(roomName(n), Modifier.padding(horizontal = 6.dp, vertical = 7.dp), Type.tinyBold, if (on) pal.onInk else pal.strong, lines = 1)
            }
        }
    }
}

// --- Le mode test --------------------------------------------------------------------------------------------

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Drill(p: Play, t: Table, close: () -> Unit) {
    val games = LocalStore.current.games
    val still = t.seats.any { it.robot && !it.here }
    fun does(value: kotlinx.serialization.json.JsonElement) = JsonObject(mapOf(t.kind.name to value))
    fun one(k: String, v: Any) = does(JsonObject(mapOf(k to if (v is Boolean) JsonPrimitive(v) else JsonPrimitive(v as String))))
    @Composable
    fun line(title: String, vararg all: Triple<String, Boolean, JsonObject>) {
        Txt(title, Modifier.padding(start = 6.dp, top = 12.dp, bottom = 8.dp), Type.label, pal.strong)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((label, on, what) in all) Button(label, { games.test(what); close() }, enabled = on)
        }
    }
    Sheet(close) {
        SheetTitle(tr("Mode test"), tr("Tu déclenches ce que tu veux voir."))
        val robots = Triple(if (still) tr("Relancer les robots") else tr("Arrêter les robots"), true, JsonObject(mapOf("Freeze" to JsonPrimitive(!still))))
        t.village?.let { v ->
            if (t.me != null) line(tr("Changer de carte"), *WolfRole.entries.map { Triple(it.title, v.role != it, one("Role", it.name)) }.toTypedArray())
            line(tr("La partie"), Triple(tr("Passer à la suite"), true, does(JsonPrimitive("Skip"))))
            line(tr("Robots"), robots)
            line(
                tr("Voir une fin"), Triple(tr("Le village gagne !"), true, one("End", "Village")), Triple(tr("Les Loups-garous gagnent !"), true, one("End", "Wolves")),
                Triple(tr("Les amoureux gagnent !"), true, one("End", "Lovers")), Triple(tr("Personne ne gagne"), true, one("End", "Nobody")),
            )
        }
        t.night?.let { v ->
            val night = v.phase == NightPhase.Night
            val quiet = night && v.trouble == null
            val blower = v.blows(t.me)
            val out = v.gone(t.me)
            if (t.me != null) line(
                tr("Toi"), Triple(if (blower) tr("Devenir une flamme") else tr("Devenir Souffleur"), true, one("Blower", !blower)),
                Triple(if (out) tr("Me rallumer") else tr("M'éteindre"), night, one("Out", !out)), Triple(tr("Souffle prêt"), blower, does(JsonPrimitive("Ready"))),
            )
            line(
                tr("Pendant la nuit"), Triple(tr("Bourrasque"), quiet, one("Trick", "Gust")), Triple(tr("Tempête"), quiet, one("Trick", "Storm")),
                Triple(tr("Réunion"), night, does(JsonPrimitive("Meet"))), Triple(tr("Passer à la suite"), !night, does(JsonPrimitive("Skip"))),
            )
            line(tr("Robots"), robots)
            line(
                tr("Voir une fin"), Triple(tr("Corvées finies"), true, one("End", "Chores")), Triple(tr("Souffleurs chassés"), true, one("End", "Chased")),
                Triple(tr("Flammes trop peu nombreuses"), true, one("End", "Outnumbered")), Triple(tr("Feu éteint par la tempête"), true, one("End", "Storm")),
            )
        }
    }
}
