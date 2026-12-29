package com.zogmate.ui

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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State as Seen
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

/** Les images d'un partage, au fil de l'eau. `sharer` à zéro : ce que je montre. */
@Composable
private fun frames(sharer: Long, camera: Boolean): Seen<ImageBitmap?> {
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

/** Ce que quelqu'un montre, en plein écran. On pince pour grossir, on touche pour les boutons. */
@Composable
fun WatchScreen(state: State, voices: Voices, s: Server, p: Person) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var tools by rememberSaveable { mutableStateOf(true) }
    var wide by rememberSaveable { mutableStateOf(false) }
    var volume by remember { mutableStateOf(false) }
    var hideCamera by rememberSaveable(p.id) { mutableStateOf(false) }
    val screen by frames(p.id, false)
    val camera by frames(p.id, true)
    BackHandler { store.look(null) }
    LaunchedEffect(tools, volume) {
        if (tools && !volume) {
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
    var zoom by remember(p.id) { mutableFloatStateOf(1f) }
    var shift by remember(p.id) { mutableStateOf(Offset.Zero) }
    Box(
        Modifier.fillMaxSize().background(Color.Black)
            .pointerInput(p.id) {
                detectTapGestures(
                    onDoubleTap = { at ->
                        val near = zoom < 1.5f
                        zoom = if (near) 2.5f else 1f
                        shift = if (near) Offset(size.width / 2f - at.x, size.height / 2f - at.y) * 1.5f else Offset.Zero
                    },
                    onTap = { tools = !tools },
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
        val image = screen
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
                    .aspectRatio(face.width.toFloat() / face.height, matchHeightConstraintsFirst = true).clip(Round).clickable { tools = !tools },
            )
        }
        if (!state.small) AnimatedVisibility(tools, Modifier.align(Alignment.TopCenter), enter = fadeIn(), exit = fadeOut()) {
            Row(
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color(0xcc000000), Color.Transparent))).safeDrawingPadding().padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RoundButton(Icon.Close, tr("Arrêter de regarder"), { store.look(null) }, tint = Color.White)
                Column(Modifier.weight(1f).padding(horizontal = 8.dp)) {
                    Txt(p.nickname, style = Type.head, color = Color.White, lines = 1)
                    if (image != null) Txt("${image.width} × ${image.height}", style = Type.tiny, color = Color(0xffc8c8d0))
                }
                if (face != null) RoundButton(Icon.Camera, if (hideCamera) tr("Montrer la caméra") else tr("Cacher la caméra"), { hideCamera = !hideCamera }, tint = if (hideCamera) Color(0xff9a9aa6) else Color.White)
                RoundButton(if (wide) Icon.FullscreenExit else Icon.Fullscreen, if (wide) tr("Remettre droit") else tr("Mettre en largeur"), { wide = !wide; hands.sideways(wide) }, tint = Color.White)
            }
        }
        if (!state.small) AnimatedVisibility(tools, Modifier.align(Alignment.BottomCenter), enter = fadeIn(), exit = fadeOut()) {
            Column(
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xcc000000)))).safeDrawingPadding().padding(12.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                val others = s.people.values.filter { it.sharing && it.id != p.id && s.mayWatch(it) }
                if (others.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                    for (o in others) Button(o.nickname, { store.look(o.id) }, icon = Icon.Monitor)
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
                    RoundButton(Icon.Volume, tr("Volume du partage"), { volume = true }, size = 56.dp, back = Color(0x99303038), tint = Color.White)
                }
            }
        }
    }
    if (volume) Sheet({ volume = false }) {
        var v by remember { mutableFloatStateOf(store.shareVolumes[p.identity] ?: 1f) }
        SheetTitle(tr("Volume du partage"), tr("Le son de ce que montre {}. Sa voix se règle à part.", p.nickname))
        Gauge(tr("Volume"), v, 0f..2f, "${(v * 100).toInt()} %") { v = it; store.shareVolume(p, it) }
    }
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

/** Montrer son écran ou sa caméra. */
@Composable
fun ShareSheet(close: () -> Unit) {
    val hands = LocalHands.current
    Sheet(close) {
        SheetTitle(tr("Partager"), tr("Les personnes de ton canal pourront regarder."))
        Item(tr("Ma caméra"), sub = tr("Tu choisis l'avant ou l'arrière quand tu veux"), icon = Icon.Camera, onClick = { close(); hands.show(Show.Front) })
        Item(tr("Mon écran"), sub = tr("Tout ce qui s'y affiche, notifications comprises. Le son du téléphone reste chez toi."), icon = Icon.Screen, onClick = { close(); hands.show(Show.Screen) })
    }
}

/** Ce que je montre en ce moment, et de quoi l'arrêter. */
@Composable
fun Showing(what: Show) {
    val store = LocalStore.current
    val hands = LocalHands.current
    Row(Modifier.fillMaxWidth().padding(top = 8.dp, start = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        val mine by frames(0, false)
        val image = mine
        // Pour l'écran, l'aperçu se filmerait lui-même.
        if (what != Show.Screen && image != null) Image(image, tr("Ce que tu montres"), Modifier.size(64.dp).clip(Round), contentScale = ContentScale.Crop)
        else Box(Modifier.size(48.dp), Alignment.Center) { Glyph(Icon.Screen, tint = pal.accentText) }
        Txt(if (what == Show.Screen) tr("Tu partages ton écran") else tr("On voit ta caméra"), Modifier.weight(1f), Type.small, lines = 2)
        if (what != Show.Screen) RoundButton(Icon.CameraFlip, tr("Changer de caméra"), { hands.show(if (what == Show.Front) Show.Back else Show.Front) }, back = pal.raised, tint = pal.strong)
        Button(tr("Arrêter"), store::hide)
    }
}
