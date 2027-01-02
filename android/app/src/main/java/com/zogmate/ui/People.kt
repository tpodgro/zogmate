package com.zogmate.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.rememberAsyncImagePainter
import com.zogmate.app.Store
import com.zogmate.app.Voices
import com.zogmate.flame.FlameView
import com.zogmate.model.FileInfo
import com.zogmate.model.Mood
import com.zogmate.model.Person
import com.zogmate.model.Server
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.io.File

val LocalStore = staticCompositionLocalOf<Store> { error("pas d'app") }
val LocalLevels = compositionLocalOf<State<Map<Long, Float>>> { mutableStateOf(emptyMap()) }

/** Relève la force des voix tant que quelqu'un parle à l'écran. */
@Composable
fun WithLevels(voices: Voices, content: @Composable () -> Unit) {
    val store = LocalStore.current
    val levels = remember { mutableStateOf<Map<Long, Float>>(emptyMap()) }
    val someone = voices.speaking.isNotEmpty() || voices.me
    LaunchedEffect(someone) {
        while (someone) {
            levels.value = withContext(Dispatchers.IO) { store.levels() }
            delay(60)
        }
        levels.value = emptyMap()
    }
    CompositionLocalProvider(LocalLevels provides levels, content = content)
}

/** La flamme de quelqu'un du serveur, avec son humeur du moment. */
@Composable
fun PersonFlame(server: Server, p: Person, size: Dp, modifier: Modifier = Modifier, talking: Boolean = false) {
    val levels = LocalLevels.current
    FlameView(
        p.identity.ifEmpty { p.nickname }, server.colorOf(p.identity, p.nickname), size, modifier,
        server.shapes[p.identity] ?: 0, server.skins[p.identity].orEmpty(), server.mood(p, talking),
    ) { levels.value[p.id] ?: 0.6f }
}

/** La flamme de quelqu'un qu'on ne connaît que par son identité et son nom. */
@Composable
fun NamedFlame(server: Server?, identity: String, name: String, size: Dp, modifier: Modifier = Modifier, mood: Mood = Mood.Calm) = FlameView(
    identity.ifEmpty { name }, flameColor(name, server?.looks?.get(identity)), size, modifier,
    server?.shapes?.get(identity) ?: 0, server?.skins?.get(identity).orEmpty(), mood,
)

@Composable
fun nameColor(server: Server?, identity: String, name: String): Color =
    readable(flameColor(name, server?.looks?.get(identity)), pal.light)

/** Un fichier du serveur, dès qu'il est arrivé. */
@Composable
fun arrived(file: FileInfo?): File? {
    val store = LocalStore.current
    var here by remember(file?.id) { mutableStateOf<File?>(null) }
    LaunchedEffect(file?.id) { file?.let { f -> store.fetchFile(f) { here = it } } }
    return here
}

/** L'image d'un serveur, ou ses initiales sur sa couleur. */
@Composable
fun ServerIcon(name: String, icon: FileInfo?, size: Dp, modifier: Modifier = Modifier, kept: String? = null) {
    val store = LocalStore.current
    // Quand je n'y suis pas, celle de ma dernière visite.
    val file = arrived(icon) ?: remember(kept, icon?.id) { store.icon(icon?.id ?: kept) }
    val back = flameColor(name, null)
    Box(modifier.size(size).clip(androidx.compose.foundation.shape.RoundedCornerShape(size * 0.32f)).background(Color(0xff000000 or back.toLong())), Alignment.Center) {
        val letters = name.split(' ', '-', '_').filter { it.isNotBlank() }.take(2).joinToString("") { it.take(1).uppercase() }
        Txt(letters.ifEmpty { "?" }, style = if (size > 50.dp) Type.title else Type.head, color = pal.ink)
        if (file != null) Image(rememberAsyncImagePainter(file), null, Modifier.size(size), contentScale = ContentScale.Crop)
    }
}
