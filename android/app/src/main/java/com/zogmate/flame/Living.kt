package com.zogmate.flame

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import com.zogmate.model.Mood
import com.zogmate.model.tr
import kotlinx.coroutines.flow.first
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round

/** Le tour d'une flamme, en radians : où elle en est, et où elle va. Zéro : de face. */
@Stable
class Turn(private val calm: Boolean) {
    var at by mutableDoubleStateOf(0.0)
        private set
    private var goal by mutableDoubleStateOf(0.0)
    val moving get() = at != goal

    /** Un demi-tour de plus. */
    fun half() { goal = (round(goal / PI) + 1) * PI }

    /** De face ou de dos, par le plus court chemin. */
    fun to(back: Boolean) { val b = if (back) 1 else 0; goal = (round((goal / PI - b) / 2) * 2 + b) * PI }

    /** Le doigt la tient : elle reste où on la lâche. */
    fun by(angle: Double) { at += angle; goal = at }

    fun step(secs: Double) {
        at += (goal - at) * (1 - exp(-7 * min(0.05, secs)))
        if (calm || abs(goal - at) < 0.004) at = goal
    }
}

@Composable
fun rememberTurn(calm: Boolean) = remember(calm) { Turn(calm) }

/** Une flamme en vrai volume, qu'on tourne du doigt. Un toucher la retourne. */
@Composable
fun LivingFlame(
    key: String, color: Int, size: Dp, turn: Turn, modifier: Modifier = Modifier, shape: Int = 0, skin: List<Int> = emptyList(),
    whole: Boolean = false,
) {
    val context = LocalContext.current
    val closet = Closet.wardrobe.takeIf { skin.isNotEmpty() }
    val form = remember(key, shape, skin, closet) { flameForm(key, shape, skin, closet) }
    val low = if (whole) remember(form) { hanging(form) } else 0f
    val unit = with(LocalDensity.current) { size.toPx() } / (360f + low)
    var shot by remember { mutableStateOf<Shot?>(null) }
    LaunchedEffect(form, color, unit, turn) {
        val now = Now(0.0)
        suspend fun shoot(moving: Boolean) = Relief.shoot(context, form, color, Mood.Calm, now, turn.at, unit * BODY, moving)
        while (true) {
            val seen = turn.at
            shot = shoot(false)
            // Rien ne bouge : rien ne se calcule.
            snapshotFlow { turn.moving || turn.at != seen }.first { it }
            var last = withFrameNanos { it }
            var quiet = 0
            // Quelques images encore après le dernier geste, avant celle qui a tous ses détails.
            while (quiet < 6) {
                val before = turn.at
                withFrameNanos { turn.step((it - last) / 1e9); last = it }
                if (turn.at != before || turn.moving || shot?.let { faceOf(turn.at) != (it.back to it.spin) } == true) { quiet = 0; shot = shoot(true) } else quiet++
            }
        }
    }
    Canvas(
        modifier.size(size)
            .pointerInput(turn, unit) { detectHorizontalDragGestures { change, dx -> change.consume(); turn.by(dx / (180.0 * unit)) } }
            .clickable(remember { MutableInteractionSource() }, null, role = Role.Button) { turn.half() }
            .semantics { contentDescription = tr("Touche ou glisse pour la faire tourner") },
    ) {
        scale(unit, unit, Offset.Zero) {
            translate(low / 2 - 20f, -4f) {
                val solid = shot?.takeIf { it.form === form && it.color == color }
                if (solid != null) drawShot(solid, 1 / unit) else {
                    // À plat, elle se retourne comme une carte.
                    val (back, spin) = faceOf(turn.at)
                    scale(max(0.05, cos(spin)).toFloat(), 1f, Offset(200f, 0f)) { drawBody(form, color, Mood.Calm, Now(0.0), back = back) }
                }
            }
        }
    }
}
