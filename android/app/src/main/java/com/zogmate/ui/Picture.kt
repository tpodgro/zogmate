package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import coil3.compose.AsyncImage
import com.zogmate.model.FileInfo
import com.zogmate.model.tr

/** Une image en plein écran : on pince pour l'agrandir, on touche deux fois pour revenir. */
@Composable
fun Picture(f: FileInfo, close: () -> Unit) {
    val hands = LocalHands.current
    val file = arrived(f)
    var zoom by remember { mutableFloatStateOf(1f) }
    var at by remember { mutableStateOf(Offset.Zero) }
    val moves = rememberTransformableState { z, pan, _ ->
        zoom = (zoom * z).coerceIn(1f, 8f)
        at = if (zoom == 1f) Offset.Zero else at + pan * zoom
    }
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            if (file != null) AsyncImage(
                file, f.name,
                Modifier.fillMaxSize().transformable(moves).pointerInput(Unit) {
                    detectTapGestures(onDoubleTap = {
                        zoom = if (zoom > 1f) 1f else 2.5f
                        at = Offset.Zero
                    })
                }.graphicsLayer { scaleX = zoom; scaleY = zoom; translationX = at.x; translationY = at.y },
                contentScale = ContentScale.Fit,
            ) else Txt(tr("Chargement…"), Modifier.align(Alignment.Center), color = Color.White)
            Row(Modifier.fillMaxWidth().safeDrawingPadding().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
                val back = Color(0x99141518)
                RoundButton(Icon.Close, tr("Fermer"), close, back = back, tint = Color.White)
                Txt(f.name, Modifier.weight(1f).padding(horizontal = 12.dp), Type.small, Color.White, lines = 1)
                if (file != null) RoundButton(Icon.Download, tr("Enregistrer"), { hands.saveFile(file, f.name, f.mime) }, back = back, tint = Color.White)
            }
        }
    }
}
