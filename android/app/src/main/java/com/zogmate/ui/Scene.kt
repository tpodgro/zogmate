package com.zogmate.ui

import android.content.Context
import android.graphics.RectF
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.res.ResourcesCompat
import com.zogmate.R
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.model.Right
import com.zogmate.model.Server
import com.zogmate.model.may
import com.zogmate.model.mayWatch
import com.zogmate.model.tr
import com.zogmate.scene.Decor
import com.zogmate.scene.Light
import com.zogmate.scene.Place
import com.zogmate.scene.Plan
import com.zogmate.scene.lightAt
import com.zogmate.scene.lobbyHour
import com.zogmate.scene.placeOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import androidx.compose.animation.core.withInfiniteAnimationFrameNanos

private var decor: Decor? = null
private fun decor(context: Context) = decor ?: Decor(context.applicationContext).also { decor = it }

/** Le téléphone demande moins de mouvement, ou je l'ai choisi. */
@Composable
fun calm(state: State): Boolean {
    val context = LocalContext.current
    val system = remember { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    return system || state.account.calm
}

/**
 * Mon canal en vrai : chacun sa flamme, autour du feu. `whole` : en plein écran, où on glisse
 * pour regarder autour. `person` et `elsewhere` disent ce qu'on touche.
 */
@Composable
fun LobbyScene(state: State, voices: Voices, s: Server, modifier: Modifier, whole: Boolean, elsewhere: () -> Unit, person: (Long) -> Unit) {
    val store = LocalStore.current
    val context = LocalContext.current
    val lobby = store.lobby
    val calm = calm(state)
    val place = s.placeOf(s.myChannel, state.account.lobbyPlace)
    var minute by remember { mutableLongStateOf(0) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(60_000)
            minute++
        }
    }
    val light: Light = remember(minute, state.account.lobbyLight) { lightAt(lobbyHour(state.account.lobbyLight)) }
    var plan by remember(place) { mutableStateOf<Plan?>(null) }
    var wide by remember { mutableIntStateOf(0) }
    var lives by remember { mutableStateOf(lobby.lives()) }
    var frame by remember { mutableLongStateOf(0) }
    var clock by remember { mutableStateOf(0.0) }
    val levels = LocalLevels.current
    val latest by rememberUpdatedState(Triple(state, voices, s))
    val sharer = s.inside(s.myChannel).firstOrNull { it.sharing && it.id != s.me && s.mayWatch(it) }
    val screen = remember { RectF() }
    LaunchedEffect(Unit) {
        lobby.medium = ResourcesCompat.getFont(context, R.font.rubik_medium) ?: lobby.medium
        lobby.bold = ResourcesCompat.getFont(context, R.font.rubik_bold) ?: lobby.bold
    }
    LaunchedEffect(place) { plan = withContext(Dispatchers.IO) { runCatching { decor(context).plan(place) }.getOrNull() } }
    LaunchedEffect(place, light, lives, wide) {
        if (wide == 0) return@LaunchedEffect
        // Les arrivées se suivent : une seule composition pour toutes.
        if (lobby.ground != null) delay(120)
        val made = withContext(Dispatchers.Default) { runCatching { decor(context).bake(place, light, lives, wide) }.getOrNull() } ?: return@LaunchedEffect
        lobby.show(made, fade = !calm)
        frame++
    }
    val now = plan
    LaunchedEffect(now, calm) {
        val p = now ?: return@LaunchedEffect
        fun step(dt: Double) {
            val (st, v, sv) = latest
            lobby.step(sv, v, levels.value, st.account.userVolumes, { id, name -> flameColor(name, sv.looks[id]) }, p, dt, calm)
            val new = lobby.lives()
            if (new != lives) lives = new
            if (!calm) clock += dt
        }
        // En revenant, chacun est déjà assis.
        repeat(40) { step(0.05) }
        frame++
        var last = withInfiniteAnimationFrameNanos { it }
        while (true) {
            // Personne ne parle : la scène respire, deux fois moins vite.
            if (!lobby.busy) delay(if (calm) 90 else 24)
            withInfiniteAnimationFrameNanos { at ->
                step(((at - last) / 1e9).coerceAtMost(0.1))
                last = at
                frame = at
            }
        }
    }
    val said = tr("Le lobby de {}", s.channels[s.myChannel]?.name)
    Canvas(
        modifier.clipToBounds().background(Color(0xff2b2321)).semantics { contentDescription = said }
            .onSizeChanged { wide = (maxOf(it.width, it.height * 3 / 2) * 1.15f).toInt() / 160 * 160 + 160 }
            .pointerInput(whole) {
                detectTapGestures(
                    onDoubleTap = if (whole) ({ lobby.goal = Offset.Zero }) else null,
                    onTap = { at ->
                        val who = latest.third.people[latest.third.inside(latest.third.myChannel).firstOrNull { it.sharing && it.id != latest.third.me }?.id]
                        val hit = lobby.people.entries.lastOrNull { !it.value.gone && it.value.box.contains(at.x, at.y) }
                        when {
                            hit != null -> person(hit.key)
                            who != null && screen.contains(at.x, at.y) -> store.look(who.id)
                            else -> elsewhere()
                        }
                    },
                )
            }
            .pointerInput(whole) {
                if (whole) detectDragGestures { _, by ->
                    lobby.goal = Offset((lobby.goal.x - by.x / size.width * 2.2f).coerceIn(-1f, 1f), (lobby.goal.y - by.y / size.height * 2.2f).coerceIn(-1f, 1f))
                }
            },
    ) {
        frame
        val p = now ?: return@Canvas
        val foot = 36.dp.toPx().toDouble()
        val at = lobby.draw(this, p, place, light, clock + 1, density, foot, if (whole) 1.0 else 1.12, sharer?.let { tr("Partage de {}", it.nickname) })
        if (at != null) screen.set(at) else screen.setEmpty()
    }
}

/** Le lobby en grand. */
@Composable
fun LobbyScreen(state: State, voices: Voices, s: Server, close: () -> Unit, person: (Long) -> Unit) {
    val hands = LocalHands.current
    val store = LocalStore.current
    var setting by rememberSaveable { mutableStateOf(false) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    BackHandler { close() }
    val here = s.inside(s.myChannel)
    BoxWithConstraints(Modifier.fillMaxSize().background(pal.page)) {
        // Debout, le cadre garde tout le cercle à l'image ; couché, la scène prend l'écran.
        val tall = maxHeight > maxWidth
        val scene = if (tall) Modifier.fillMaxWidth().height(minOf(maxWidth * 1.22f, maxHeight * 0.7f)) else Modifier.fillMaxSize()
        Column(Modifier.fillMaxSize()) {
            LobbyScene(state, voices, s, scene, true, {}, person)
            if (tall) LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(start = 10.dp, end = 10.dp, top = 10.dp, bottom = 110.dp)) {
                items(here, { it.id }) { c -> PersonRow(s, c, voices, 0) { person(c.id) } }
            }
        }
        Row(Modifier.fillMaxWidth().safeDrawingPadding().padding(10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val back = Color(0xcc141518)
            RoundButton(Icon.Back, tr("Quitter le plein écran"), close, back = back, tint = Color.White)
            Box(Modifier.weight(1f)) {
                Box(Modifier.clip(Pill).background(back).padding(horizontal = 16.dp, vertical = 10.dp)) {
                    Txt(s.channels[s.myChannel]?.name ?: "", style = Type.label, color = Color.White, lines = 1)
                }
            }
            if (state.play.table != null || playable(state)) RoundButton(
                state.play.table?.kind?.icon ?: Icon.Gamepad, if (state.play.table != null) tr("Revenir au jeu") else tr("Jouer à un jeu"),
                { if (state.play.table != null) { close(); store.games.show(true) } else choosing = true }, back = back, tint = Color.White,
            )
            RoundButton(Icon.Forum, tr("Écrire"), { close(); store.openChat(s.here) }, back = back, tint = Color.White)
            RoundButton(Icon.Tune, tr("Réglages de la scène"), { setting = true }, back = back, tint = Color.White)
        }
        Row(Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            val back = Color(0xff26282e)
            RoundButton(
                if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"),
                { if (state.noMic) hands.askMic() else store.cutMic() }, size = 56.dp,
                back = if (state.micCut) pal.redSolid else back, tint = if (state.micCut) pal.red else if (voices.me) Color(0xffff8a5c) else Color.White,
            )
            RoundButton(
                if (state.soundCut) Icon.HeadsetOff else Icon.Headset, if (state.soundCut) tr("Rendre le son") else tr("Couper le son"),
                { store.cutSound() }, size = 56.dp, back = if (state.soundCut) pal.redSolid else back, tint = if (state.soundCut) pal.red else Color.White,
            )
        }
    }
    if (choosing) GamePicker(state) { choosing = false }
    if (setting) SceneSheet(state, s) { setting = false }
}

/** La lumière, le lieu, et de quoi se passer de la scène. */
@Composable
fun SceneSheet(state: State, s: Server, close: () -> Unit) {
    val store = LocalStore.current
    val context = LocalContext.current
    val channel = s.myChannel
    val may = s.places != null && s.may(Right.CHANNELS)
    val locked = channel in s.lockedPlaces.orEmpty()
    var all by rememberSaveable { mutableStateOf(false) }
    val everyone = may && (locked || all)
    Sheet(close) {
        SheetTitle(tr("Réglages de la scène"))
        Section(tr("Lumière")) {
            Choice(listOf(0 to tr("Ton heure"), 1 to tr("Jour"), 2 to tr("Nuit")), state.account.lobbyLight, Modifier.padding(6.dp)) { store.patch { put("lobby_light", it) } }
        }
        Section(tr("Lieu")) {
            if (may && !locked) Choice(listOf(false to tr("Pour moi"), true to tr("Pour tout le canal")), all, Modifier.padding(6.dp)) { all = it }
            if (locked && !may) Dim(tr("Ce lieu a été choisi pour tout le canal."), Modifier.padding(12.dp))
            else {
                val chosen = if (everyone) s.places?.get(channel) ?: 0 else state.account.lobbyPlace
                val cards = listOf<Place?>(null) + Place.entries
                for (row in cards.chunked(3)) Row(Modifier.fillMaxWidth().padding(6.dp), Arrangement.spacedBy(8.dp)) {
                    for (p in row) {
                        val n = p?.let { it.ordinal + 1 } ?: 0
                        val on = chosen == n
                        Column(
                            Modifier.weight(1f).clip(Round).selectable(on, role = Role.RadioButton) { store.setPlace(n, everyone) },
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            val mini = remember(p) { p?.let { runCatching { context.assets.open("lieux/${it.file}-mini.webp").use(android.graphics.BitmapFactory::decodeStream).asImageBitmap() }.getOrNull() } }
                            Box(
                                Modifier.fillMaxWidth().aspectRatio(5f / 3).clip(Round).background(pal.raised)
                                    .then(if (on) Modifier.border(3.dp, pal.accent, Round) else Modifier),
                                Alignment.Center,
                            ) {
                                if (mini != null) Image(mini, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                else Glyph(Icon.Home, tint = pal.dim)
                            }
                            Txt(p?.title ?: if (everyone) tr("Automatique") else tr("Celui du canal"), Modifier.padding(vertical = 4.dp), Type.tiny, if (on) pal.strong else pal.dim, 1)
                        }
                    }
                    repeat(3 - row.size) { Box(Modifier.weight(1f)) }
                }
            }
            if (everyone && s.lockedPlaces != null) Toggle(
                tr("Verrouiller la scène"), locked,
                if (locked) tr("Tout le monde voit le lieu choisi ici") else tr("Tout le monde verra ce lieu, même ceux qui en ont choisi un autre"), Icon.Lock,
            ) { all = true; store.lockPlace(it) }
        }
        Section(tr("Affichage")) {
            Toggle(tr("Masquer la scène"), state.account.sceneHidden, tr("Seulement chez toi"), Icon.Eye) { store.patch { put("scene_hidden", it) } }
            Toggle(tr("Réduire les animations"), state.account.calm, icon = Icon.Moon) { store.patch { put("calm", it) } }
        }
    }
}
