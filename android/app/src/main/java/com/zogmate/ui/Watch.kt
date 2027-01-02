package com.zogmate.ui

import com.zogmate.app.Lens
import com.zogmate.app.Local
import com.zogmate.app.NATIVE
import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import com.zogmate.model.sharer
import com.zogmate.model.isClosed
import androidx.compose.foundation.layout.fillMaxHeight
import com.zogmate.model.audience
import com.zogmate.model.sharers
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State as Seen
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zogmate.app.Show
import com.zogmate.app.State
import com.zogmate.app.Voices
import com.zogmate.model.Person
import com.zogmate.model.Server
import com.zogmate.model.mayWatch
import com.zogmate.model.tr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import java.nio.ByteBuffer

/** Au-delà, un téléphone ne sait plus afficher l'image d'un seul tenant. */
private const val MOST = 8192

/** Les images d'un partage, au fil de l'eau. `sharer` à zéro : ce que je montre ; à -1 : ma caméra seule. */
@Composable
fun frames(sharer: Long, camera: Boolean): Seen<ImageBitmap?> {
    val store = LocalStore.current
    return produceState<ImageBitmap?>(null, sharer, camera) {
        withContext(Dispatchers.Default) {
            var room = ByteBuffer.allocateDirect(4)
            val size = IntArray(2)
            // Une image se remplit pendant que l'autre s'affiche.
            val pair = arrayOfNulls<Bitmap>(3)
            var seen = 0L
            var turn = 0
            while (isActive) {
                val got = store.picture(sharer, camera, seen, room, size)
                val (w, h) = size
                if (got < 0) {
                    delay(12)
                    continue
                }
                if (w !in 1..MOST || h !in 1..MOST) {
                    delay(500)
                    continue
                }
                if (got == 0L) {
                    room = ByteBuffer.allocateDirect(w * h * 4)
                    continue
                }
                seen = got
                turn = (turn + 1) % pair.size
                val into = pair[turn]?.takeIf { it.width == w && it.height == h } ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { pair[turn] = it }
                room.rewind()
                room.limit(w * h * 4)
                into.copyPixelsFromBuffer(room)
                room.clear()
                into.prepareToDraw()
                value = into.asImageBitmap()
                delay(8)
            }
        }
    }
}

/** Une image qu'on pince pour grossir. */
@Composable
private fun Stream(state: State, s: Server, p: Person, tools: Boolean, hideCamera: Boolean, modifier: Modifier, facing: (Boolean) -> Unit = {}, sized: (ImageBitmap) -> Unit = {}, tap: () -> Unit) {
    val screen by frames(p.id, false)
    val camera by frames(p.id, true)
    var zoom by remember(p.id) { mutableFloatStateOf(1f) }
    var shift by remember(p.id) { mutableStateOf(Offset.Zero) }
    val act by androidx.compose.runtime.rememberUpdatedState(tap)
    val image = screen
    LaunchedEffect(camera != null) { facing(camera != null) }
    LaunchedEffect(image?.width, image?.height) { image?.let(sized) }
    Box(
        modifier.clipToBounds()
            .pointerInput(p.id) {
                detectTapGestures(
                    onDoubleTap = { at ->
                        val near = zoom < 1.5f
                        zoom = if (near) 2.5f else 1f
                        shift = if (near) Offset(size.width / 2f - at.x, size.height / 2f - at.y) * 1.5f else Offset.Zero
                    },
                    onTap = { act() },
                )
            }
            .pointerInput(p.id) {
                detectTransformGestures { _, pan, by, _ ->
                    zoom = (zoom * by).coerceIn(1f, 6f)
                    val far = Offset(size.width * (zoom - 1) / 2, size.height * (zoom - 1) / 2)
                    shift = (shift * by + pan).let { Offset(it.x.coerceIn(-far.x, far.x), it.y.coerceIn(-far.y, far.y)) }
                }
            },
    ) {
        if (image == null) Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
            PersonFlame(s, p, 96.dp)
            Txt(tr("L'image arrive…"), Modifier.padding(top = 12.dp), Type.label, Color.White)
        } else Image(
            image, tr("Partage de {}", p.nickname),
            Modifier.fillMaxSize().graphicsLayer {
                scaleX = zoom
                scaleY = zoom
                translationX = shift.x
                translationY = shift.y
            },
            contentScale = ContentScale.Fit, filterQuality = FilterQuality.Medium,
        )
        val face = camera
        if (face != null && !hideCamera && !state.small) Box(Modifier.fillMaxSize().safeDrawingPadding().padding(12.dp)) {
            Image(
                face, tr("Caméra de {}", p.nickname),
                Modifier.align(Alignment.TopEnd).padding(top = if (tools) 60.dp else 0.dp).heightIn(max = 150.dp)
                    .aspectRatio(face.width.toFloat() / face.height, matchHeightConstraintsFirst = true).clip(Round).clickable { tap() },
            )
        }
    }
}

/** Ce que quelqu'un montre, en plein écran, et ce que d'autres montrent à côté. */
@Composable
fun WatchScreen(state: State, voices: Voices, s: Server, p: Person) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var tools by rememberSaveable { mutableStateOf(true) }
    var wide by rememberSaveable { mutableStateOf(false) }
    var volume by remember { mutableStateOf(false) }
    var public by remember { mutableStateOf(false) }
    var clip by remember { mutableStateOf(false) }
    var hideCamera by rememberSaveable(p.id) { mutableStateOf(false) }
    var face by remember(p.id) { mutableStateOf(false) }
    var image by remember(p.id) { mutableStateOf("") }
    val around = state.beside.mapNotNull(s::sharer)
    BackHandler { store.look(null) }
    LaunchedEffect(tools, volume, public) {
        if (tools && !volume && !public) {
            delay(5000)
            tools = false
        }
    }
    LaunchedEffect(tools, state.small) { hands.alone(!tools && !state.small) }
    DisposableEffect(Unit) {
        onDispose {
            hands.alone(false)
            hands.sideways(false)
        }
    }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        @Composable
        fun main(modifier: Modifier) = Stream(state, s, p, tools, hideCamera, modifier, { face = it }, { image = "${it.width} × ${it.height}" }) { tools = !tools }
        // Dans un coin de l'écran, un seul suffit.
        if (around.isEmpty() || state.small) main(Modifier.fillMaxSize())
        else BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
            val across = maxWidth > maxHeight
            val all = listOf(p) + around
            val columns = if (across || all.size == 4) 2 else 1
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                for (row in all.chunked(columns)) Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(3.dp)) {
                    for (o in row) androidx.compose.runtime.key(o.id) {
                        val cell = Modifier.weight(1f).fillMaxHeight()
                        if (o.id == p.id) main(cell) else Box(cell) {
                            Stream(state, s, o, false, true, Modifier.fillMaxSize()) { tools = !tools }
                            if (tools) Row(
                                Modifier.align(Alignment.TopStart).padding(6.dp).clip(Pill).background(Color(0xb3141518)), verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Txt(o.nickname, Modifier.clickable(onClickLabel = tr("Mettre devant")) { store.look(o.id) }.padding(horizontal = 14.dp, vertical = 12.dp), Type.small, Color.White, lines = 1)
                                RoundButton(Icon.Close, tr("Ne plus regarder {}", o.nickname), { store.unlook(o.id) }, tint = Color.White)
                            }
                        }
                    }
                }
            }
        }
        if (!state.small) AnimatedVisibility(tools, Modifier.align(Alignment.TopCenter), enter = fadeIn(), exit = fadeOut()) {
            Row(
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color(0xcc000000), Color.Transparent))).safeDrawingPadding().padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RoundButton(Icon.Close, tr("Arrêter de regarder"), { store.look(null) }, tint = Color.White)
                Column(Modifier.weight(1f).padding(horizontal = 8.dp)) {
                    Txt(p.nickname, style = Type.head, color = Color.White, lines = 1)
                    if (image.isNotEmpty()) Txt(image, style = Type.tiny, color = Color(0xffc8c8d0))
                }
                val n = s.audience(p.id).size
                if (n > 0) Row(
                    Modifier.clip(Pill).clickable(onClickLabel = tr("Voir qui regarde")) { public = true }.heightIn(min = 48.dp).padding(horizontal = 12.dp),
                    Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
                ) {
                    Glyph(Icon.Eye, size = 20.dp, tint = Color.White, label = tr("Regardent"))
                    Txt("$n", style = Type.label, color = Color.White)
                }
                if (face) RoundButton(Icon.Camera, if (hideCamera) tr("Montrer la caméra") else tr("Cacher la caméra"), { hideCamera = !hideCamera }, tint = if (hideCamera) Color(0xff9a9aa6) else Color.White)
                RoundButton(if (wide) Icon.FullscreenExit else Icon.Fullscreen, if (wide) tr("Remettre droit") else tr("Mettre en largeur"), { wide = !wide; hands.sideways(wide) }, tint = Color.White)
            }
        }
        if (!state.small) AnimatedVisibility(tools, Modifier.align(Alignment.BottomCenter), enter = fadeIn(), exit = fadeOut()) {
            Column(
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xcc000000)))).safeDrawingPadding().padding(12.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                val others = s.sharers.filter { o -> o.id != p.id && o.id !in state.beside }
                if (others.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                    for (o in others) Row(Modifier.clip(Pill).background(Color(0xcc303038)), verticalAlignment = Alignment.CenterVertically) {
                        Row(Modifier.clickable(onClickLabel = tr("Regarder le partage de {}", o.nickname)) { store.look(o.id) }.heightIn(min = 48.dp).padding(start = 16.dp, end = 10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                            Glyph(Icon.Monitor, size = 19.dp, tint = Color.White)
                            Txt(o.nickname, style = Type.label, color = Color.White, lines = 1)
                        }
                        if (state.beside.size < 3) RoundButton(Icon.Add, tr("Regarder aussi {}, à côté", o.nickname), { store.beside(o.id) }, tint = Color.White)
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    RoundButton(
                        if (state.micCut) Icon.MicOff else Icon.Mic, if (state.micCut) tr("Rendre le micro") else tr("Couper le micro"),
                        { if (state.noMic) hands.askMic() else store.cutMic() }, size = 56.dp,
                        back = if (state.micCut) pal.redSolid else Color(0x99303038), tint = if (state.micCut) pal.red else if (voices.me) Color(0xffff8a5c) else Color.White,
                    )
                    RoundButton(
                        if (state.soundCut) Icon.HeadsetOff else Icon.Headset, if (state.soundCut) tr("Rendre le son") else tr("Couper le son"),
                        { store.cutSound() }, size = 56.dp,
                        back = if (state.soundCut) pal.redSolid else Color(0x99303038), tint = if (state.soundCut) pal.red else Color.White,
                    )
                    RoundButton(Icon.Movie, tr("Garder un clip"), { clip = true }, size = 56.dp, back = Color(0x99303038), tint = Color.White)
                    RoundButton(Icon.Volume, tr("Volume du partage"), { volume = true }, size = 56.dp, back = Color(0x99303038), tint = Color.White)
                }
            }
        }
    }
    if (clip) ClipMaker(state, s, p) { clip = false }
    if (volume) Sheet({ volume = false }) {
        SheetTitle(tr("Volume du partage"), if (around.isEmpty()) tr("Le son de ce que montre {}. Sa voix se règle à part.", p.nickname) else tr("Le son de ce qu'on te montre. Les voix se règlent à part."))
        for (o in listOf(p) + around) {
            val v = store.shareGain(o)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) {
                    Gauge(if (around.isEmpty()) tr("Volume") else o.nickname, v, 0f..2f, if (v == 0f) tr("Coupé") else "${Math.round(v * 100)} %") { store.shareVolume(o, Math.round(it * 100) / 100f) }
                }
                RoundButton(
                    if (v == 0f) Icon.VolumeOff else Icon.Volume, if (v == 0f) tr("Rendre le son de {}", o.nickname) else tr("Couper le son de {}", o.nickname),
                    { store.muteShare(o) }, back = if (v == 0f) pal.redSolid else pal.raised, tint = if (v == 0f) pal.red else pal.strong,
                )
            }
        }
    }
    if (public) AudienceSheet(s, p.id) { public = false }
}

/** Ceux qui regardent. Ceux d'un autre canal que celui du partage disent lequel. */
@Composable
fun AudienceSheet(s: Server, sharer: Long, close: () -> Unit) = Sheet(close) {
    val all = s.audience(sharer)
    SheetTitle(if (all.isEmpty()) tr("Personne ne regarde pour le moment") else if (all.size == 1) tr("1 personne regarde") else tr("{} personnes regardent", all.size))
    val home = s.people[sharer]?.channel
    for (o in all) Item(o.nickname, sub = if (o.channel != home) s.channels[o.channel]?.name ?: "" else "", before = { PersonFlame(s, o, 40.dp) })
}

/** À côté d'une personne qui partage : un toucher et on regarde. */
@Composable
fun Live(s: Server, p: Person) {
    val store = LocalStore.current
    if (!s.mayWatch(p)) return Glyph(Icon.Monitor, size = 19.dp, tint = pal.accentText, label = tr("Partage son écran"))
    val label = tr("Regarder le partage de {}", p.nickname)
    Row(
        Modifier.clip(Pill).background(pal.raised).clickable(role = Role.Button, onClickLabel = label) { store.look(p.id) }
            .semantics { contentDescription = label }.heightIn(min = 40.dp).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Glyph(Icon.Monitor, size = 18.dp, tint = pal.accentText)
        Txt(tr("Regarder"), style = Type.tinyBold, color = pal.strong, lines = 1)
    }
}

/** Montrer son écran ou sa caméra, et à qui. */
@Composable
fun ShareSheet(state: State, close: () -> Unit) {
    val hands = LocalHands.current
    val s = state.server ?: return
    var studio by rememberSaveable { mutableStateOf(false) }
    if (studio) Studio(state) { studio = false }
    Sheet(close) {
        SheetTitle(tr("Partager"))
        if (state.showing != Show.Front && state.showing != Show.Back) Item(tr("Ma caméra"), sub = tr("Tu choisis l'avant ou l'arrière quand tu veux"), icon = Icon.Camera, onClick = { close(); hands.show(Show.Front) })
        if (state.showing != Show.Screen) Item(tr("Mon écran"), sub = tr("Tout ce qui s'y affiche, notifications comprises. Le son du téléphone reste chez toi."), icon = Icon.Screen, onClick = { close(); hands.show(Show.Screen) })
        // Pendant que je montre mon écran, la caméra ne peut pas filmer à côté.
        Item(
            tr("L'image de ta caméra"), sub = if (state.showing == Show.Screen) tr("Arrête d'abord de montrer ton écran") else if (state.account.cameraLook == Lens()) tr("Filtres, cadrage, arrière-plan") else tr("Réglée à ton goût"),
            icon = Icon.Tune, enabled = state.showing != Show.Screen, onClick = { hands.camera { studio = true } },
        )
        ShareQuality()
        if (s.shareNoWhispers != null) {
            val store = LocalStore.current
            Toggle(tr("Accepter les chuchotements"), state.account.shareWhispers, tr("On peut te chuchoter pendant que tu partages ton écran"), Icon.Whisper, change = store::shareWhispers)
        }
        if (!state.inCall) ShareRules(state, s)
    }
}

/** Plus net ou plus fluide : tout de suite, même pendant le partage. */
@Composable
private fun ShareQuality() {
    val store = LocalStore.current
    val prefs by Local.prefs.collectAsState()
    Column(Modifier.padding(top = 10.dp)) {
        Txt(tr("Résolution"), Modifier.padding(start = 12.dp, bottom = 6.dp), Type.tinyBold, pal.dim)
        Choice(listOf(480, 720, 1080, 1440).map { it to "${it}p" } + (NATIVE to tr("Écran")), prefs.sharp) { store.quality(sharp = it) }
        Txt(tr("Images par seconde"), Modifier.padding(start = 12.dp, top = 12.dp, bottom = 6.dp), Type.tinyBold, pal.dim)
        Choice(listOf(15, 24, 30, 60).map { it to "$it" }, prefs.pace) { store.quality(pace = it) }
        Dim(tr("Plus c'est haut, plus il faut de débit et de batterie."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
    }
}

/** Qui voit mon partage, et ce qu'on y entend. */
@Composable
private fun ShareRules(state: State, s: Server) {
    val store = LocalStore.current
    val all = store.reachAll()
    val closed = s.isClosed(s.myChannel)
    if (s.protocol >= 40) Column(Modifier.padding(top = 10.dp)) {
        var chosen by remember(all, state.showing) { mutableStateOf(all) }
        Choice(listOf(true to tr("Tout le serveur"), false to tr("Mon canal")), chosen) { chosen = it; store.setReach(it) }
        val hidden = generateSequence(s.channels[s.myChannel]) { c -> c.parent?.let(s.channels::get) }.take(20).any { it.id in s.hidden }
        Dim(
            if (!chosen) tr("Seulement ceux qui sont ici avec toi") else if (hidden) tr("Tous voient ton pseudo et ton partage, jamais le nom du canal")
            else if (closed) tr("Même ceux qui ne peuvent pas entrer dans ce canal") else tr("Tous ceux qui sont connectés"),
            Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        )
        // Réservé au canal, personne n'écoute d'ailleurs.
        if (chosen) Toggle(
            tr("Faire entendre les voix de mon canal"), state.account.shareVoices,
            if (closed) tr("Ceux qui ne peuvent pas entrer ici n'entendent que toi") else tr("À ceux qui regardent d'un autre canal. Les personnes de ton canal sont prévenues."), Icon.Hearing,
        ) { store.shareVoices(it) }
    }
    if (s.protocol >= 22) Toggle(tr("Mes spectateurs m'entendent toujours"), state.account.streamVoice, tr("Même quand mon micro est coupé dans le canal"), Icon.Mic) { store.streamVoice(it) }
}

/** Ce que je montre en ce moment, et de quoi l'arrêter. */
@Composable
fun Showing(state: State, what: Show) {
    val store = LocalStore.current
    val s = state.server ?: return
    var more by remember { mutableStateOf(false) }
    var public by remember { mutableStateOf(false) }
    if (more) ShareSheet(state) { more = false }
    if (public) AudienceSheet(s, s.me) { public = false }
    val hands = LocalHands.current
    Row(Modifier.fillMaxWidth().padding(top = 8.dp, start = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        val mine by frames(0, false)
        val image = mine
        // Pour l'écran, l'aperçu se filmerait lui-même.
        if (what != Show.Screen && image != null) Image(image, tr("Ce que tu montres"), Modifier.size(64.dp).clip(Round), contentScale = ContentScale.Crop)
        else Box(Modifier.size(48.dp), Alignment.Center) { Glyph(Icon.Screen, tint = pal.accentText) }
        Column(Modifier.weight(1f).clip(Round).clickable(onClickLabel = tr("Voir qui regarde")) { public = true }.padding(vertical = 4.dp)) {
            Txt(if (what == Show.Screen) tr("Tu partages ton écran") else tr("On voit ta caméra"), style = Type.small, lines = 2)
            val n = s.audience(s.me).size
            Dim(if (n == 0) tr("Personne ne regarde") else if (n == 1) tr("1 personne regarde") else tr("{} personnes regardent", n))
            if (state.micCut && state.account.streamVoice && s.protocol >= 22) Txt(tr("Tes spectateurs t'entendent encore"), style = Type.small, color = pal.accentText)
        }
        RoundButton(Icon.Tune, tr("Régler le partage"), { more = true }, back = pal.raised, tint = pal.strong)
        if (what != Show.Screen) RoundButton(Icon.CameraFlip, tr("Changer de caméra"), { hands.show(if (what == Show.Front) Show.Back else Show.Front) }, back = pal.raised, tint = pal.strong)
        Button(tr("Arrêter"), store::hide)
    }
}
