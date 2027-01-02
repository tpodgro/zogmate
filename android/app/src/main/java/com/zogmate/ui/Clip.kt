package com.zogmate.ui

import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import android.view.TextureView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.RangeSlider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.zogmate.app.State
import com.zogmate.app.safeName
import com.zogmate.model.Person
import com.zogmate.model.Right
import com.zogmate.model.Server
import com.zogmate.model.closedWhy
import com.zogmate.model.may
import com.zogmate.model.tr
import kotlinx.coroutines.launch
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Un clip dure au moins une seconde. */
private const val SHORTEST = 1000f

/** Choisir un moment dans ce qu'on vient de voir, puis le garder ou l'envoyer. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ClipMaker(state: State, s: Server, p: Person, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val context = LocalContext.current
    val dir = remember { File(context.cacheDir, "clips/${System.currentTimeMillis()}").apply { parentFile?.deleteRecursively(); mkdirs() } }
    val whole = remember { File(dir, "tout.mp4") }
    var long by remember { mutableStateOf(0f) }
    var part by remember { mutableStateOf(0f..0f) }
    var title by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf<File?>(null) }

    LaunchedEffect(Unit) {
        val seconds = store.clipOpen(p.id, whole.path)
        withContext(Dispatchers.Main) {
            if (seconds == null) return@withContext close()
            long = (seconds * 1000).toFloat()
            part = (long - state.account.clipSeconds.coerceAtLeast(1) * 1000).coerceAtLeast(0f)..long
            Jukebox.start(context, "clip", whole, true, false)
            Jukebox.within(part.start.toLong()..part.endInclusive.toLong())
        }
    }
    DisposableEffect(Unit) {
        onDispose {
            Jukebox.stop()
            store.clipClose()
        }
    }
    Ticking()

    done?.let { file ->
        return Sheet(close) {
            SheetTitle(tr("Ton clip est prêt"), "${file.name} · ${size(file.length())}")
            val here = s.here
            if (s.may(Right.UPLOAD) && s.closedWhy(here).isEmpty()) Item(tr("Envoyer dans {}", s.title(here)), icon = Icon.Send, onClick = { close(); store.sendFile(here, file.path, ""); store.toast(tr("Le clip part dans le tchat.")) })
            Item(tr("Garder dans le téléphone"), sub = tr("Dossier Téléchargements, Zogmate"), icon = Icon.Download, onClick = { hands.saveFile(file, file.name, "video/mp4") })
            Item(tr("Ouvrir dans une autre app"), icon = Icon.Open, onClick = { hands.openFile(file, "video/mp4") })
        }
    }
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Column(Modifier.fillMaxSize().background(Color(0xff141518)).safeDrawingPadding().imePadding().padding(12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(Icon.Close, tr("Fermer"), close, tint = Color.White)
                Txt(tr("Choisis ton moment"), Modifier.weight(1f).padding(horizontal = 8.dp), Type.head, Color.White, lines = 1)
            }
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                if (Jukebox.id == "clip") AndroidView({ TextureView(it).also(Jukebox::show) }, Modifier.aspectRatio(Jukebox.ratio).clip(Round))
                else Txt(tr("Préparation…"), color = Color.White)
            }
            Column(Modifier.widthIn(max = 640.dp).fillMaxWidth().clip(Big).background(Color(0xff26262d)).padding(14.dp), Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    RoundButton(if (Jukebox.playing) Icon.Pause else Icon.Play, if (Jukebox.playing) tr("Mettre en pause") else tr("Lire"), Jukebox::toggle, tint = Color.White, enabled = long > 0)
                    Txt(tr("{} s gardées", ((part.endInclusive - part.start) / 1000).toInt()), Modifier.weight(1f).padding(start = 8.dp), Type.label, Color.White)
                    Txt("${minutes(part.start.toLong())} – ${minutes(part.endInclusive.toLong())}", style = Type.small, color = Color(0xffc8c8d0))
                }
                if (long > SHORTEST) RangeSlider(
                    part,
                    { new ->
                        // La poignée qu'on tient pousse l'autre plutôt que de la croiser.
                        val moved = if (new.start != part.start) new.start else new.endInclusive
                        part = if (new.endInclusive - new.start >= SHORTEST) new
                        else if (new.start != part.start) new.start.coerceAtMost(long - SHORTEST).let { it..it + SHORTEST }
                        else new.endInclusive.coerceAtLeast(SHORTEST).let { it - SHORTEST..it }
                        Jukebox.seek(moved.toLong())
                    },
                    Modifier.semantics { contentDescription = tr("Début et fin du clip") }, valueRange = 0f..long,
                    onValueChangeFinished = { Jukebox.within(part.start.toLong()..part.endInclusive.toLong()) },
                    startThumb = { Grip() }, endThumb = { Grip() },
                    track = { r ->
                        val from = r.activeRangeStart / long
                        val to = r.activeRangeEnd / long
                        Row(Modifier.fillMaxWidth().height(10.dp).clip(Pill).background(Color(0xff45454f))) {
                            if (from > 0) Spacer(Modifier.weight(from))
                            Box(Modifier.weight((to - from).coerceAtLeast(0.001f)).fillMaxSize().background(pal.accent))
                            if (to < 1) Spacer(Modifier.weight(1 - to))
                        }
                    },
                )
                Field(title, { title = it }, hint = tr("Clip de {}", p.nickname), limit = 60)
                Actions {
                    Button(tr("Annuler"), close)
                    Button(if (busy) tr("Un instant…") else tr("Garder ce moment"), {
                        busy = true
                        store.scope.launch {
                            val day = SimpleDateFormat("yyyy-MM-dd HH'h'mm", Locale.ROOT).format(Date())
                            val file = File(dir, safeName("${title.trim().ifEmpty { p.nickname }} $day.mp4"))
                            if (store.clipSave(part.start / 1000.0, part.endInclusive / 1000.0, file.path)) {
                                Jukebox.stop()
                                done = file
                            }
                            busy = false
                        }
                    }, main = true, enabled = long > 0 && !busy)
                }
            }
        }
    }
}

@Composable
private fun Grip() = Box(Modifier.size(28.dp, 34.dp), Alignment.Center) { Box(Modifier.size(14.dp, 34.dp).clip(Pill).background(Color.White)) }
