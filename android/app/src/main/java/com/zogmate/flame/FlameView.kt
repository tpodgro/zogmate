package com.zogmate.flame

import androidx.compose.animation.core.withInfiniteAnimationFrameNanos
import android.content.Context
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.graphics.Paint as RawPaint
import android.graphics.Rect
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke as Line
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.unit.Dp
import com.zogmate.model.Mood
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Le catalogue et la planche des outils, lus une seule fois et loin de l'écran. */
object Closet {
    var wardrobe by mutableStateOf<Wardrobe?>(null)
        private set
    internal var sheet: android.graphics.Bitmap? = null
        private set

    suspend fun load(context: Context) {
        if (wardrobe != null) return
        val made = withContext(Dispatchers.Default) {
            sheet = context.assets.open("outils/repos.webp").use(BitmapFactory::decodeStream)
            Wardrobe(context.assets.open("accessoires.json").bufferedReader().use { it.readText() })
        }
        wardrobe = made
    }
}

private fun Int.solid() = Color(0xff000000 or toLong())

/** `points` : où elle est une fois tournée ; `seam` : un pixel, pour les joints. */
internal fun DrawScope.paint(part: Stroke, points: List<P> = part.points, closed: Boolean = part.closed, seam: Float = 1f, fade: Double = 1.0) {
    val tool = part.tool
    if (tool != null) {
        val sheet = Closet.sheet ?: return
        val (x, y, w, h) = tool.sheet
        val (a, b, _, d) = points
        val m = Matrix().apply {
            setValues(
                floatArrayOf(
                    ((b.x - a.x) / w).toFloat(), ((d.x - a.x) / h).toFloat(), a.x.toFloat(),
                    ((b.y - a.y) / w).toFloat(), ((d.y - a.y) / h).toFloat(), a.y.toFloat(), 0f, 0f, 1f,
                ),
            )
        }
        drawIntoCanvas {
            val c = it.nativeCanvas
            c.save()
            c.concat(m)
            c.drawBitmap(
                sheet, Rect(x.toInt(), y.toInt(), (x + w).toInt(), (y + h).toInt()),
                Rect(0, 0, w.toInt(), h.toInt()), RawPaint(RawPaint.FILTER_BITMAP_FLAG),
            )
            c.restore()
        }
        return
    }
    val path = Path()
    points.forEachIndexed { i, p ->
        if (i == 0) path.moveTo(p.x.toFloat(), p.y.toFloat()) else path.lineTo(p.x.toFloat(), p.y.toFloat())
    }
    if (closed) path.close()
    val ink = part.color.solid().copy(alpha = (part.alpha * fade).toFloat().coerceIn(0f, 1f))
    if (part.width > 0) {
        drawPath(path, ink, style = Line(part.width.toFloat(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    } else {
        drawPath(path, ink)
        if (part.seam) drawPath(path, ink, style = Line(seam, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

/** Peint une flamme dans le repère de 400 de côté. */
fun DrawScope.drawFlame(form: Form, color: Int, mood: Mood, now: Now, gaze: P = P(0.0, 0.0), blink: Boolean = false) =
    drawBody(form, color, mood, now, gaze, blink)

/**
 * La même, pour une scène. `back` : de dos, sans visage ; `fade` : ce qu'on voit du visage et de
 * la tenue pendant qu'elle s'allume ; `relief` : la lumière du lieu, posée sur le corps seul.
 */
fun DrawScope.drawBody(
    form: Form, color: Int, mood: Mood, now: Now, gaze: P = P(0.0, 0.0), blink: Boolean = false,
    back: Boolean = false, fade: Float = 1f, relief: (() -> Unit)? = null,
) {
    val body = Path()
    fun dress(depth: Depth) {
        if (fade <= 0.02f) return
        val (facets, parts) = skinParts(form, depth, mood, now, color, gaze, blink, back).partition { it.cut }
        fun DrawScope.put(all: List<Stroke>) = scale(fade, fade, Offset(200f, 270f)) { all.forEach { paint(it) } }
        // Des facettes s'arrêtent au bord de la flamme.
        if (facets.isNotEmpty()) clipPath(body) { put(facets) }
        put(parts)
    }
    for (c in flameCurves(form, now)) {
        body.moveTo(c.from.x.toFloat(), c.from.y.toFloat())
        for ((a, b, p) in c.steps) {
            body.cubicTo(a.x.toFloat(), a.y.toFloat(), b.x.toFloat(), b.y.toFloat(), p.x.toFloat(), p.y.toFloat())
        }
        body.close()
    }
    // De dos, sa silhouette est le reflet de celle de face.
    if (back) body.transform(androidx.compose.ui.graphics.Matrix().apply { translate(400f, 0f); scale(-1f, 1f) })
    dress(Depth.Behind)
    if (form.wears("matiere") > 0) {
        val stops = listOf(30, 80, 130, 180, 215, 250, 290, 330, 368)
            .map { (it - 30) / 338f to form.colorAt(color, it.toDouble()).solid() }.toTypedArray()
        drawPath(body, Brush.linearGradient(*stops, start = Offset(0f, 30f), end = Offset(0f, 368f)))
    } else {
        drawPath(body, color.solid())
    }
    if (relief != null) clipPath(body) { relief() }
    dress(Depth.Under)
    if (!back) {
        if (fade > 0.02f) scale(fade, fade, Offset(200f, 270f)) { flameFace(form, mood, now, gaze, blink).forEach { paint(it.onSkin(form, color)) } }
    }
    dress(Depth.Over)
    if (fade >= 1f) snores(now).forEach { paint(it) }
}

/**
 * La flamme de quelqu'un. Seule la voix l'anime (charte : c'est la seule animation
 * continue) ; `level` donne sa force.
 */
@Composable
fun FlameView(
    key: String,
    color: Int,
    size: Dp,
    modifier: Modifier = Modifier,
    shape: Int = 0,
    skin: List<Int> = emptyList(),
    mood: Mood = Mood.Calm,
    back: Boolean = false,
    /** Plus petite s'il le faut, pour montrer ce qui dépasse du pied. */
    whole: Boolean = false,
    level: (() -> Float)? = null,
) {
    val closet = Closet.wardrobe.takeIf { skin.isNotEmpty() }
    val form = remember(key, shape, skin, closet) { flameForm(key, shape, skin, closet) }
    var time by remember { mutableDoubleStateOf(0.0) }
    var voice by remember { mutableDoubleStateOf(0.0) }
    val talks = mood == Mood.Talking && level != null
    var gum by remember { mutableStateOf<Gum?>(null) }
    LaunchedEffect(talks) {
        if (!talks) {
            time = 0.0
            voice = 0.0
            gum = null
            return@LaunchedEffect
        }
        val start = withInfiniteAnimationFrameNanos { it }
        var last = start
        val chewing = Chewing()
        while (true) withInfiniteAnimationFrameNanos {
            val dt = (it - last) / 1e9
            last = it
            time = (it - start) / 1e9
            gum = chewing.step(true, dt)
            voice += ((level?.invoke()?.toDouble() ?: 0.0) - voice) * (1 - Math.exp(-dt * 14))
        }
    }
    val pose = when (mood) {
        Mood.Mute -> Pose.MUTE
        Mood.Deaf -> Pose.DEAF
        Mood.Away -> Pose.AWAY
        else -> Pose.CALM
    }
    Canvas(modifier.size(size)) {
        val low = if (whole) hanging(form) else 0f
        val k = this.size.minDimension / (360f + low)
        scale(k, k, Offset.Zero) {
            translate(low / 2 - 20f, -4f) { drawBody(form, color, mood, Now(time, voice, pose, gum = gum), back = back) }
        }
    }
}

/** Ce qui dépasse du pied de la flamme quand elle porte une cravate, un costume ou une longue barbe. */
internal fun hanging(form: Form): Float {
    val closet = form.closet ?: return 0f
    val low = listOf("barbe" to "barbe", "parure" to "parure", "parure" to "parure2").maxOf { (slot, place) ->
        val n = form.wears(place)
        if (n == 0) 0.0 else closet.layers(slot, n).filter { it.vif == null }.maxOfOrNull { l -> (l.points.maxOfOrNull { it.y } ?: 0.0) + l.width / 2 } ?: 0.0
    }
    return (low - BASE).coerceAtLeast(0.0).toFloat()
}
