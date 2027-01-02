package com.zogmate.ui

import android.content.Context
import android.view.TextureView
import androidx.annotation.OptIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import coil3.compose.AsyncImage
import androidx.compose.runtime.collectAsState
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.model.FileInfo
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import java.io.File

/** Un seul son ou une seule vidéo à la fois : lancer l'un arrête l'autre. */
object Jukebox {
    private var player: ExoPlayer? = null

    /** Le fichier en cours. */
    var id by mutableStateOf<String?>(null)
        private set
    var playing by mutableStateOf(false)
        private set
    var ended by mutableStateOf(false)
        private set
    var broken by mutableStateOf(false)
        private set
    var ratio by mutableFloatStateOf(16 / 9f)
        private set
    var at by mutableLongStateOf(0)
        private set
    var length by mutableLongStateOf(0)
        private set

    /** `alone` : personne ne parle à côté, la musique d'une autre app se met en pause. */
    @OptIn(UnstableApi::class)
    fun start(context: Context, name: String, file: File, video: Boolean, alone: Boolean) {
        stop()
        val p = ExoPlayer.Builder(context.applicationContext).build()
        val kind = if (video) C.AUDIO_CONTENT_TYPE_MOVIE else C.AUDIO_CONTENT_TYPE_MUSIC
        p.setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(kind).build(), alone)
        p.setHandleAudioBecomingNoisy(true)
        p.addListener(object : Player.Listener {
            override fun onIsPlayingChanged(on: Boolean) { playing = on }
            override fun onPlaybackStateChanged(state: Int) {
                ended = state == Player.STATE_ENDED
                tick()
            }
            override fun onPlayerError(error: PlaybackException) { broken = true }
            override fun onVideoSizeChanged(size: VideoSize) {
                if (size.width > 0 && size.height > 0) ratio = size.width * size.pixelWidthHeightRatio / size.height
            }
        })
        p.setMediaItem(MediaItem.fromUri(android.net.Uri.fromFile(file)))
        p.prepare()
        p.play()
        player = p
        id = name
    }

    fun toggle() {
        val p = player ?: return
        if (ended) p.seekTo(0)
        if (p.isPlaying) p.pause() else p.play()
    }

    fun seek(ms: Long) {
        player?.seekTo(ms.coerceIn(0, length))
        at = ms
    }

    private var part: LongRange? = null

    /** Ne lit plus que ce passage, en boucle. */
    fun within(range: LongRange) {
        part = range
        player?.run { seekTo(range.first); play() }
    }

    fun show(view: TextureView) { player?.setVideoTextureView(view) }

    fun tick() {
        val p = player ?: return
        at = p.currentPosition
        length = p.duration.coerceAtLeast(0)
        part?.let { if (at >= it.last || ended) { p.seekTo(it.first); p.play() } }
    }

    fun stop() {
        player?.release()
        player = null
        part = null
        id = null
        playing = false
        ended = false
        broken = false
        ratio = 16 / 9f
        at = 0
        length = 0
    }
}

fun minutes(ms: Long): String = (ms / 1000).let { "${it / 60}:${"%02d".format(it % 60)}" }

@Composable
fun Ticking() {
    LaunchedEffect(Jukebox.playing) {
        while (Jukebox.playing) {
            Jukebox.tick()
            delay(100)
        }
    }
}

/** Le curseur : tant qu'on le tient, il ne suit pas la lecture. */
@Composable
private fun Seeker(modifier: Modifier) {
    var held by remember { mutableStateOf<Float?>(null) }
    val length = Jukebox.length.coerceAtLeast(1).toFloat()
    Slide(
        tr("Position dans la lecture"), (held ?: Jukebox.at.toFloat()).coerceIn(0f, length), 0f..length, modifier,
        done = { held?.let { Jukebox.seek(it.toLong()) }; held = null },
    ) { held = it }
}

/** Un son du fil : il s'écoute sur place. */
@Composable
fun SoundBox(state: State, f: FileInfo) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val context = LocalContext.current
    val moving = state.transfers.find { it.id == f.id && !it.upload }
    val mine = Jukebox.id == f.id
    val on = mine && Jukebox.playing
    if (mine) Ticking()
    Column(Modifier.padding(vertical = 4.dp).widthIn(max = 380.dp).fillMaxWidth().clip(Big).background(pal.raised).padding(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            RoundButton(
                if (on) Icon.Pause else Icon.Play, if (on) tr("Mettre en pause") else tr("Écouter {}", f.name),
                { if (mine && !Jukebox.broken) Jukebox.toggle() else store.fetchFile(f) { Jukebox.start(context, f.id, it, false, !store.now.online) } },
                back = pal.on, tint = pal.onInk,
            )
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Txt(f.name, style = Type.label, color = pal.strong, lines = 1)
                Dim(
                    when {
                        moving != null -> "${moving.done * 100 / moving.total.coerceAtLeast(1)} %"
                        mine && Jukebox.broken -> tr("Ce téléphone ne sait pas lire ce fichier.")
                        mine && Jukebox.length > 0 -> "${minutes(Jukebox.at)} / ${minutes(Jukebox.length)}"
                        else -> size(f.size)
                    },
                    style = Type.tiny,
                )
            }
            RoundButton(Icon.Download, tr("Enregistrer {}", f.name), { store.fetchFile(f) { hands.saveFile(it, f.name, f.mime) } })
        }
        if (mine && Jukebox.length > 0) Seeker(Modifier.fillMaxWidth().padding(horizontal = 10.dp))
    }
}

/** Une vidéo du fil : sa première image, puis en grand quand on la touche. */
@Composable
fun VideoBox(state: State, f: FileInfo) {
    val store = LocalStore.current
    var big by remember { mutableStateOf<File?>(null) }
    // Une petite vidéo arrive d'elle-même : on en voit la première image.
    val prefs by Local.prefs.collectAsState()
    val here = if (state.account.showImages && !prefs.thrift && f.size < 5_000_000) arrived(f) else null
    val moving = state.transfers.find { it.id == f.id && !it.upload }
    Box(
        Modifier.padding(vertical = 4.dp).widthIn(max = 340.dp).fillMaxWidth().heightIn(max = 320.dp).aspectRatio(16 / 9f).clip(Round).background(Color(0xff1f2024))
            .clickable(onClickLabel = tr("Regarder {}", f.name)) { store.fetchFile(f) { big = it } },
        Alignment.Center,
    ) {
        if (here != null) AsyncImage(here, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        Box(Modifier.size(56.dp).clip(Pill).background(Color(0xb3141518)), Alignment.Center) {
            if (moving == null) Glyph(Icon.Play, size = 30.dp, tint = Color.White)
            else Txt("${moving.done * 100 / moving.total.coerceAtLeast(1)} %", style = Type.tinyBold, color = Color.White)
        }
        Row(Modifier.align(Alignment.BottomStart).padding(8.dp).clip(Pill).background(Color(0xb3141518)).padding(horizontal = 10.dp, vertical = 4.dp)) {
            Txt("${f.name} · ${size(f.size)}", style = Type.tiny, color = Color.White, lines = 1)
        }
    }
    big?.let { file -> Cinema(f, file) { big = null } }
}

@Composable
private fun Cinema(f: FileInfo, file: File, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val context = LocalContext.current
    var tools by remember { mutableStateOf(true) }
    DisposableEffect(file) {
        Jukebox.start(context, f.id, file, true, !store.now.online)
        onDispose { Jukebox.stop() }
    }
    Ticking()
    LaunchedEffect(tools, Jukebox.playing) {
        if (tools && Jukebox.playing) {
            delay(3000)
            tools = false
        }
    }
    val up = tools || !Jukebox.playing
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val view = LocalView.current
        DisposableEffect(view, Jukebox.playing) {
            view.keepScreenOn = Jukebox.playing
            onDispose { view.keepScreenOn = false }
        }
        Box(
            Modifier.fillMaxSize().background(Color.Black).pointerInput(Unit) {
                detectTapGestures(
                    // Toucher deux fois à gauche ou à droite : dix secondes en arrière ou en avant.
                    onDoubleTap = { Jukebox.seek(Jukebox.at + if (it.x < size.width / 2) -10_000 else 10_000) },
                    onTap = { tools = !tools },
                )
            }.semantics { contentDescription = f.name },
            Alignment.Center,
        ) {
            if (Jukebox.id == f.id) AndroidView({ TextureView(it).also(Jukebox::show) }, Modifier.aspectRatio(Jukebox.ratio))
            if (Jukebox.broken) Txt(tr("Ce téléphone ne sait pas lire ce fichier."), color = Color.White)
            if (up) {
                val back = Color(0x99141518)
                Row(Modifier.align(Alignment.TopCenter).fillMaxWidth().safeDrawingPadding().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    RoundButton(Icon.Close, tr("Fermer"), close, back = back, tint = Color.White)
                    Txt(f.name, Modifier.weight(1f).padding(horizontal = 12.dp), Type.small, Color.White, lines = 1)
                    RoundButton(Icon.Download, tr("Enregistrer"), { hands.saveFile(file, f.name, f.mime) }, back = back, tint = Color.White)
                }
                Row(
                    Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(12.dp).widthIn(max = 720.dp).fillMaxWidth().clip(Pill).background(back).padding(horizontal = 6.dp),
                    Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
                ) {
                    RoundButton(if (Jukebox.playing) Icon.Pause else Icon.Play, if (Jukebox.playing) tr("Mettre en pause") else tr("Lire"), Jukebox::toggle, tint = Color.White)
                    Seeker(Modifier.weight(1f))
                    Txt("${minutes(Jukebox.at)} / ${minutes(Jukebox.length)}", Modifier.padding(end = 12.dp), Type.tiny, Color.White)
                }
            }
        }
    }
}
