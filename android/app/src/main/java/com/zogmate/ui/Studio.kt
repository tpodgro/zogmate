package com.zogmate.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.LifecycleStartEffect
import com.zogmate.app.Lens
import com.zogmate.app.Show
import com.zogmate.app.State
import com.zogmate.model.count
import com.zogmate.model.tr
import com.zogmate.scene.Place
import kotlinx.serialization.json.JsonArray

/** L'image d'un lieu, petite et à toucher. */
@Composable
fun RowScope.PlaceCard(place: Place?, title: String, on: Boolean, pick: () -> Unit) {
    val context = LocalContext.current
    val mini = remember(place) { place?.let { runCatching { context.assets.open("lieux/${it.file}-mini.webp").use(BitmapFactory::decodeStream).asImageBitmap() }.getOrNull() } }
    Column(Modifier.weight(1f).clip(Round).selectable(on, role = Role.RadioButton, onClick = pick), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(5f / 3).clip(Round).background(pal.raised).then(if (on) Modifier.border(3.dp, pal.accent, Round) else Modifier),
            Alignment.Center,
        ) {
            if (mini != null) Image(mini, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) else Glyph(Icon.Home, tint = pal.dim)
        }
        Txt(title, Modifier.padding(vertical = 4.dp), Type.tiny, if (on) pal.strong else pal.dim, 1)
    }
}

/** L'image de ma caméra : ce que les autres verront, et de quoi la changer. */
@Composable
fun Studio(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    var front by rememberSaveable { mutableStateOf(true) }
    val facing = state.showing?.let { it != Show.Back } ?: front
    val done = { store.keepLens(); close() }
    // La caméra ne reste pas allumée derrière une autre app.
    LifecycleStartEffect(front, state.showing) {
        store.shell.studio(front)
        onStopOrDispose { store.shell.studio(null) }
    }
    Dialog(done, DialogProperties(usePlatformDefaultWidth = false)) {
        BoxWithConstraints(Modifier.fillMaxSize().background(pal.rail).safeDrawingPadding()) {
            val look = state.account.cameraLook
            val flip = { if (state.showing != null) hands.show(if (facing) Show.Back else Show.Front) else front = !front }
            if (maxWidth > maxHeight) Row(Modifier.fillMaxSize().padding(12.dp), Arrangement.spacedBy(14.dp)) {
                Seen(look, facing, flip, Modifier.weight(1f).fillMaxHeight())
                Panel(look, done, Modifier.weight(1f))
            } else Column(Modifier.fillMaxSize().padding(horizontal = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Seen(look, facing, flip, Modifier.padding(top = 10.dp).fillMaxWidth().heightIn(max = this@BoxWithConstraints.maxHeight * 0.42f).fillMaxHeight())
                Panel(look, done, Modifier.weight(1f).widthIn(max = 560.dp))
            }
        }
    }
}

/** Ce que verront les autres. Recadrée, l'image se glisse. */
@Composable
private fun Seen(look: Lens, front: Boolean, flip: () -> Unit, modifier: Modifier) {
    val store = LocalStore.current
    val image by frames(-1, false)
    val ready by rememberUpdatedState(look.cropped)
    var whole by remember { mutableStateOf(0 to 0) }
    LaunchedEffect(front, image == null, look.cropped) {
        val size = store.quietly("camera_size") as? JsonArray ?: return@LaunchedEffect
        whole = size[0].count() to size[1].count()
    }
    Box(modifier.clip(Big).background(Color(0xff09090c)), Alignment.Center) {
        val seen = image
        if (seen == null) Dim(tr("L'image arrive…"))
        else Image(
            seen, tr("Ce que tu montres"),
            Modifier.aspectRatio(seen.width.toFloat() / seen.height, matchHeightConstraintsFirst = seen.height > seen.width).clip(Round).pointerInput(Unit) {
                detectDragGestures { change, by ->
                    if (!ready) return@detectDragGestures
                    change.consume()
                    val (w, h) = whole
                    if (w >= 2 && h >= 2) store.lens { it.slid(by.x / size.width, by.y / size.height, w, h) }
                }
            },
            contentScale = ContentScale.Fit,
        )
        if (seen != null && look.cropped) Txt(
            tr("Glisse l'image pour te cadrer"), Modifier.align(Alignment.BottomStart).padding(10.dp).clip(Pill).background(Color(0xbe000000)).padding(horizontal = 12.dp, vertical = 6.dp), Type.tiny, Color.White,
        )
        RoundButton(Icon.CameraFlip, if (front) tr("Passer à la caméra arrière") else tr("Passer à la caméra avant"), flip, Modifier.align(Alignment.TopEnd).padding(8.dp), back = Color(0xbe000000), tint = Color.White)
    }
}

@Composable
private fun Panel(look: Lens, done: () -> Unit, modifier: Modifier) {
    val store = LocalStore.current
    Column(modifier) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(top = 12.dp)) {
            Section(tr("Arrière-plan")) {
                Choice(listOf("real" to tr("Le mien"), "blurred" to tr("Flouté"), "hidden" to tr("Très flouté"), "scene" to tr("Une scène")), look.behind, Modifier.padding(6.dp)) { b -> store.lens { it.copy(behind = b) } }
                if (look.behind != "real") Dim(tr("Demande un peu de batterie tant que la caméra filme"), Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
                if (look.behind == "scene") {
                    for (row in Place.entries.chunked(3)) Row(Modifier.fillMaxWidth().padding(6.dp), Arrangement.spacedBy(8.dp)) {
                        for (p in row) PlaceCard(p, p.title, look.place == p.ordinal + 1) { store.lens { it.copy(place = p.ordinal + 1) } }
                        repeat(3 - row.size) { Box(Modifier.weight(1f)) }
                    }
                    Txt(tr("Lumière"), Modifier.padding(start = 12.dp, top = 6.dp), Type.tinyBold, pal.dim)
                    for (row in listOf(
                        listOf("now" to tr("L'heure qu'il est"), "morning" to tr("Matin"), "day" to tr("Jour")), listOf("sunset" to tr("Coucher"), "night" to tr("Nuit")),
                    )) Choice(row, look.moment, Modifier.padding(6.dp)) { m -> store.lens { it.copy(moment = m) } }
                }
            }
            Section(tr("Cadrage")) {
                Toggle(tr("Inverser horizontalement"), look.mirror, tr("Comme dans un miroir. Les autres te voient inversé aussi"), Icon.CameraFlip) { store.lens { it.flipped() } }
                Choice(listOf("whole" to tr("Entière"), "square" to tr("Carrée"), "tall" to tr("Verticale")), look.shape, Modifier.padding(6.dp)) { s -> store.lens { it.copy(shape = s) } }
                Gauge(tr("Zoom"), look.zoom.toFloat(), 100f..300f, "${look.zoom} %", tr("Agrandie, l'image se glisse pour te cadrer")) { v -> store.lens { it.copy(zoom = Math.round(v)) } }
            }
            Section(tr("Couleurs")) {
                for (row in listOf(
                    listOf("none" to tr("Aucun"), "warm" to tr("Chaud"), "cold" to tr("Froid")),
                    listOf("vivid" to tr("Vif"), "sepia" to tr("Sépia"), "gray" to tr("Noir et blanc")),
                )) Choice(row, look.filter, Modifier.padding(6.dp)) { f -> store.lens { it.copy(filter = f) } }
                Gauge(tr("Luminosité"), look.light.toFloat(), -50f..50f, signed(look.light)) { v -> store.lens { it.copy(light = Math.round(v)) } }
                Gauge(tr("Contraste"), look.contrast.toFloat(), -50f..50f, signed(look.contrast)) { v -> store.lens { it.copy(contrast = Math.round(v)) } }
            }
        }
        Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), Arrangement.spacedBy(10.dp, Alignment.End)) {
            Button(tr("Tout remettre à zéro"), { store.lens { Lens() } }, enabled = look != Lens())
            Button(tr("C'est bon"), done, main = true)
        }
    }
}

private fun signed(n: Int) = if (n > 0) "+$n" else "$n"
