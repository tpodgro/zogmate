package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.zogmate.flame.LivingFlame
import com.zogmate.flame.rememberTurn
import com.zogmate.model.tr

/** Une flamme en plein écran, qu'on tourne du doigt. */
@Composable
fun Portrait(key: String, name: String, color: Int, shape: Int, skin: List<Int>, calm: Boolean, close: () -> Unit) {
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        BoxWithConstraints(Modifier.fillMaxSize().background(pal.page).safeDrawingPadding(), Alignment.Center) {
            val size = min(maxWidth * 0.8f, maxHeight * 0.66f)
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LivingFlame(key, color, size, rememberTurn(calm), shape = shape, skin = skin, whole = true)
                Txt(name, style = Type.title, color = readable(color, pal.light))
                Dim(tr("Touche ou glisse pour la faire tourner"))
            }
            RoundButton(Icon.Close, tr("Fermer"), close, Modifier.align(Alignment.TopStart).padding(8.dp), back = pal.panel)
        }
    }
}
