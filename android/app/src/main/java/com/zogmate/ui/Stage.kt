package com.zogmate.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.text.TextPaint
import android.text.TextUtils
import androidx.compose.animation.core.withInfiniteAnimationFrameNanos
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State as Shown
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.core.content.res.ResourcesCompat
import com.zogmate.R
import com.zogmate.app.State
import com.zogmate.core.json
import com.zogmate.flame.Closet
import com.zogmate.flame.Form
import com.zogmate.flame.Now
import com.zogmate.flame.P
import com.zogmate.flame.Pose
import com.zogmate.flame.drawBody
import com.zogmate.flame.flameForm
import com.zogmate.flame.BASE
import com.zogmate.game.Kind
import com.zogmate.game.Play
import com.zogmate.game.Seat
import com.zogmate.game.Table
import com.zogmate.model.Mood
import com.zogmate.model.Person
import com.zogmate.model.Server
import com.zogmate.scene.OPAQUE
import com.zogmate.scene.Painter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** Le style de chaque jeu (`styles.json`) : ses couleurs, sa police de titre et son motif. */
class Style(val colors: Palette, val gold: Color, val edge: Color, val strip: Color, val motif: Color, val stroke: Float, val step: Offset, val shapes: List<FloatArray>)

private var sheet: JsonObject? = null
fun gameJson(context: Context, name: String): JsonObject? = runCatching {
    context.assets.open("jeux/$name.json").bufferedReader().use { json.parseToJsonElement(it.readText()).jsonObject }
}.getOrNull()

private val styles = HashMap<Pair<Kind, Boolean>, Style>()
private fun styleOf(context: Context, kind: Kind, light: Boolean): Style = styles.getOrPut(kind to light) {
    val o = (sheet ?: gameJson(context, "styles")!!.also { sheet = it }).getValue(kind.name).jsonObject
    val night = (o["nuit"] as? JsonObject)?.takeIf { !light }
    val c = (night ?: o).getValue("couleurs").jsonObject
    fun hex(v: String) = Color(0xff000000 or v.drop(1).toLong(16))
    fun k(name: String) = hex(c.getValue(name).jsonPrimitive.content)
    val dark = o["sombre"]?.jsonPrimitive?.booleanOrNull == true || night != null
    val base = if (dark) Dark else Light
    val motif = o.getValue("motif").jsonObject
    Style(
        base.copy(
            light = !dark, page = k("rail"), rail = k("rail"), panel = k("panel"), chat = k("chat"), raised = k("raised"), hover = k("hover"),
            strongest = k("hover"), line = k("line"), text = k("text"), strong = k("strong"), dim = k("dim"), float = k("panel"), field = k("rail"),
            accentText = k("accent"), on = k("strong"), onInk = k("chat"), off = k("hover"), greenText = k("green"), red = k("red"),
        ),
        k("gold"), k("edge"), k("strip"), hex((night ?: motif)[if (night != null) "motif" else "couleur"]!!.jsonPrimitive.content),
        motif.getValue("trait").jsonPrimitive.double.toFloat(),
        motif.getValue("pas").jsonArray.let { Offset(it[0].jsonPrimitive.double.toFloat(), it[1].jsonPrimitive.double.toFloat()) },
        motif.getValue("formes").jsonArray.map { l -> l.jsonArray.flatMap { p -> p.jsonArray.map { it.jsonPrimitive.double.toFloat() } }.toFloatArray() },
    )
}

val LocalStyle = staticCompositionLocalOf<Style> { error("hors d'un jeu") }

/** La police des titres du jeu : la sienne, ou Rubik. */
@Composable
fun titleOf(kind: Kind, base: TextStyle): TextStyle = when (kind) {
    Kind.Draw -> base.copy(fontFamily = remember { FontFamily(Font(R.font.atelier)) })
    Kind.Poker -> base.copy(fontFamily = remember { FontFamily(Font(R.font.salle)) })
    Kind.Wolves -> base.copy(fontFamily = remember { FontFamily(Font(R.font.village)) })
    Kind.Refuge -> base
}

/** Les couleurs du jeu prennent la place de celles du thème. */
@Composable
fun GameTheme(kind: Kind, content: @Composable () -> Unit) {
    val style = styleOf(LocalContext.current, kind, pal.light)
    CompositionLocalProvider(LocalPalette provides style.colors, LocalStyle provides style, content = content)
}

/** Le motif du jeu, répété sur le fond. */
@Composable
fun Modifier.motif(): Modifier {
    val s = LocalStyle.current
    val back = pal.chat
    return drawBehind {
        drawRect(back)
        val c = drawContext.canvas.nativeCanvas
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = s.stroke; color = s.motif.toArgb(); strokeJoin = Paint.Join.ROUND }
        val path = Path()
        for (line in s.shapes) for (i in line.indices step 2) if (i == 0) path.moveTo(line[0], line[1]) else path.lineTo(line[i], line[i + 1])
        c.save()
        c.clipRect(0f, 0f, size.width, size.height)
        c.scale(density, density)
        var y = 0f
        while (y < size.height / density) {
            var x = 0f
            while (x < size.width / density) {
                c.save()
                c.translate(x, y)
                c.drawPath(path, paint)
                c.restore()
                x += s.step.x
            }
            y += s.step.y
        }
        c.restore()
    }
}

// --- Les images des jeux ----------------------------------------------------------------------------

private val images = HashMap<String, Bitmap?>()

/** Une image d'un jeu, une fois lue. Elle reste en mémoire tant qu'on joue. */
@Composable
fun gameImage(name: String): Bitmap? {
    val context = LocalContext.current
    val held = remember(name) { androidx.compose.runtime.mutableStateOf(images[name]) }
    LaunchedEffect(name) {
        if (held.value == null) held.value = withContext(Dispatchers.IO) { loadImage(context, name) }.also { images[name] = it }
    }
    return held.value
}

private fun loadImage(context: Context, name: String) = runCatching {
    val low = (context.getSystemService(Context.ACTIVITY_SERVICE) as android.app.ActivityManager).memoryClass < 192
    context.assets.open("jeux/$name.webp").use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = if (low) 2 else 1 }) }
}.getOrNull()

fun forgetImages() = images.clear()

@Composable
fun gamePlan(name: String): JsonObject? {
    val context = LocalContext.current
    return remember(name) { gameJson(context, name) }
}

// --- Peindre ------------------------------------------------------------------------------------------

/** Le temps qui passe, en secondes : trente images par seconde, ou arrêté si on préfère le calme. */
@Composable
fun gameClock(calm: Boolean, fps: Int = 30): Shown<Double> {
    val time = remember { mutableDoubleStateOf(1.0) }
    LaunchedEffect(calm, fps) {
        if (calm) return@LaunchedEffect
        var last = 0L
        while (true) withInfiniteAnimationFrameNanos { at ->
            if (last == 0L) last = at
            else if (at - last >= 900_000_000L / fps) {
                time.doubleValue += ((at - last) / 1e9).coerceAtMost(0.1)
                last = at
            }
        }
    }
    return time
}

/** Où se voit la flamme de chaque place, dans le cadre du jeu. */
class Spots {
    val all = HashMap<Int, Spot>()
}

/** Le milieu d'une flamme et son rayon. `beside` : les bulles se posent à côté. */
data class Spot(val x: Float, val y: Float, val r: Float, val beside: Boolean = false)

val LocalSpots = staticCompositionLocalOf { Spots() }

/** Peint en points d'écran, sans déborder du cadre. */
inline fun DrawScope.inDp(paint: (android.graphics.Canvas, Double, Double) -> Unit) {
    val c = drawContext.canvas.nativeCanvas
    c.save()
    c.clipRect(0f, 0f, size.width, size.height)
    c.scale(density, density)
    paint(c, (size.width / density).toDouble(), (size.height / density).toDouble())
    c.restore()
}

/** Tout ce qu'il faut pour peindre à la main les gens d'une table. */
class Brush(context: Context) {
    val paint = Painter()
    val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    val image = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    val words = TextPaint(Paint.ANTI_ALIAS_FLAG)
    val medium: Typeface = ResourcesCompat.getFont(context, R.font.rubik_medium) ?: Typeface.DEFAULT
    val bold: Typeface = ResourcesCompat.getFont(context, R.font.rubik_bold) ?: Typeface.DEFAULT_BOLD
    private val forms = HashMap<String, Pair<Any, Form>>()
    private val box = RectF()

    private fun form(s: Server?, identity: String, name: String): Form {
        val shape = s?.shapes?.get(identity) ?: 0
        val skin = s?.skins?.get(identity).orEmpty()
        val key = shape to skin
        val id = identity.ifEmpty { name }
        forms[id]?.let { if (it.first == key) return it.second }
        return flameForm(id, shape, skin, Closet.wardrobe).also { forms[id] = key to it }
    }

    fun color(s: Server?, one: Seat): Int = flameColor(one.name, s?.looks?.get(one.identity))
    fun color(s: Server?, t: Table, seat: Int): Int = color(s, t.seats[seat])

    /**
     * La flamme d'une place, posée à `y`. `looks` : ce qu'elle regarde ; `fire` : d'où vient la
     * lumière ; `voice` : sa voix, de 0 à 1, sinon celle du moment ; `asleep` : elle dort.
     */
    fun flame(
        scope: DrawScope, state: State, table: Table, seat: Int, x: Double, y: Double, size: Double, looks: P, fire: P, time: Double,
        levels: Map<Long, Float>, asleep: Boolean = false, voice: Double? = null, jolt: P = P(0.0, 0.0), alpha: Float = 1f, day: Double = 0.55,
    ) = flame(scope, state, table.seats[seat], x, y, size, looks, fire, time, levels, asleep, voice, jolt, alpha, day)

    /** La même, pour quelqu'un qui n'a pas de place à la table. */
    fun flame(
        scope: DrawScope, state: State, one: Seat, x: Double, y: Double, size: Double, looks: P, fire: P, time: Double,
        levels: Map<Long, Float>, asleep: Boolean = false, voice: Double? = null, jolt: P = P(0.0, 0.0), alpha: Float = 1f, day: Double = 0.55,
    ) = with(scope) {
        val s = state.server
        val who = s?.people?.values?.find { it.identity == one.identity }
        val seed = (one.identity.hashCode().mod(997)) / 997.0
        val loud = who?.let { levels[it.id] } ?: 0f
        val mood = when {
            asleep || (who == null && !one.robot) -> Mood.Away
            who == null -> Mood.Calm
            voice != null -> Mood.Talking
            else -> s.mood(who, loud > 0.03f)
        }
        val level = voice ?: if (mood == Mood.Talking) 0.16 + 0.84 * loud else 0.0
        val c = drawContext.canvas.nativeCanvas
        val fx = x + jolt.x * size * 0.42
        val fy = y + jolt.y * size * 0.42
        paint.shadow(c, x, y, size * 0.5, 0.45 * alpha)
        val my = fy - size * 0.4
        fun toward(p: P): P {
            val n = hypot(p.x - fx, p.y - my).let { if (it == 0.0) 1.0 else it }
            return P((p.x - fx) / n, (p.y - my) / n)
        }
        val warm = toward(fire)
        val lamp = paint.lamp(doubleArrayOf(1.12, 0.97, 0.9), warm.x, warm.y, 0.45 / 0.65, fire.y > my, 0.46, 1.0, 0.25 + 0.4 * min(1.0, level))
        val pose = when (mood) {
            Mood.Mute -> Pose.MUTE
            Mood.Deaf -> Pose.DEAF
            Mood.Away -> Pose.AWAY
            else -> Pose.CALM
        }
        val layer = if (alpha < 1f) c.saveLayerAlpha((fx - size).toFloat(), (fy - size * 1.2).toFloat(), (fx + size).toFloat(), (fy + size * 0.3).toFloat(), (alpha * 255).toInt()) else c.save()
        val k = (size / 400).toFloat()
        c.translate(fx.toFloat() - 200 * k, fy.toFloat() - BASE.toFloat() * k)
        c.scale(k, k)
        val t = time + seed * 9
        drawBody(
            form(s, one.identity, one.name), color(s, one), mood, Now(t, level, pose, gum = gum(one.identity, mood == Mood.Talking, time)), toward(looks),
            (time + seed * 5) % (3 + seed * 3) < 0.15, relief = { paint.relief(c, lamp, 368 * pose.sag * 0.35) },
        )
        c.restoreToCount(layer)
    }

    private class Chewer(var seen: Double) { val chewing = com.zogmate.flame.Chewing() }
    private val chewers = HashMap<String, Chewer>()

    /** Sa bulle de chewing-gum. Le temps arrêté (animations réduites), elle ne suit rien. */
    private fun gum(who: String, talking: Boolean, time: Double): com.zogmate.flame.Gum? {
        if (time == 1.0) return null
        val one = chewers.getOrPut(who) { Chewer(time) }
        val dt = (time - one.seen).coerceIn(0.0, 0.1)
        one.seen = time
        return one.chewing.step(talking, dt)
    }

    fun disc(c: android.graphics.Canvas, x: Double, y: Double, r: Double, color: Int) {
        if (r < 0.2) return
        fill.color = color
        c.drawCircle(x.toFloat(), y.toFloat(), r.toFloat(), fill)
    }

    fun put(c: android.graphics.Canvas, image: Bitmap, x: Double, y: Double, w: Double, h: Double, alpha: Double = 1.0) {
        box.set(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat())
        this.image.alpha = (255 * alpha.coerceIn(0.0, 1.0)).toInt()
        c.drawBitmap(image, null, box, this.image)
        this.image.alpha = 255
    }

    fun shine(c: android.graphics.Canvas, image: Bitmap, x: Double, y: Double, w: Double, h: Double, strength: Double) {
        box.set(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat())
        paint.light(c, image, box, strength)
    }

    fun icon(c: android.graphics.Canvas, icon: Icon, x: Double, y: Double, size: Double, color: Int) {
        c.save()
        c.translate((x - size / 2).toFloat(), (y + size / 2).toFloat())
        c.scale((size / 960).toFloat(), (size / 960).toFloat())
        fill.color = color
        c.drawPath(icon.native, fill)
        c.restore()
    }

    fun measure(text: String, size: Double, face: Typeface = bold): Double {
        words.typeface = face
        words.textSize = size.toFloat()
        return words.measureText(text).toDouble()
    }

    fun write(c: android.graphics.Canvas, text: String, x: Double, y: Double, size: Double, color: Int, align: Paint.Align = Paint.Align.CENTER, face: Typeface = bold, most: Double = 0.0) {
        words.typeface = face
        words.textSize = size.toFloat()
        words.color = color
        words.textAlign = align
        val shown = if (most > 0) TextUtils.ellipsize(text, words, most.toFloat(), TextUtils.TruncateAt.END).toString() else text
        c.drawText(shown, x.toFloat(), (y + size * 0.35).toFloat(), words)
    }

    /** Un texte centré dans une pastille, gardé dans la zone. */
    fun tag(c: android.graphics.Canvas, w: Double, x: Double, y: Double, text: String, size: Double, back: Int, ink: Int, pad: Double = size, low: Double = 0.0, top: Double = w, most: Double = 0.0) {
        words.typeface = bold
        words.textSize = size.toFloat()
        val shown = if (most > 0) TextUtils.ellipsize(text, words, most.toFloat(), TextUtils.TruncateAt.END).toString() else text
        val half = words.measureText(shown) / 2 + pad / 2
        val inside = max(low + half, min(top - half, x))
        val cx = max(half + 4, min(w - half - 4, inside))
        val high = size * 1.55
        fill.color = back
        c.drawRoundRect((cx - half).toFloat(), (y - high / 2).toFloat(), (cx + half).toFloat(), (y + high / 2).toFloat(), (high / 2).toFloat(), (high / 2).toFloat(), fill)
        write(c, shown, cx, y, size, ink)
    }
}

@Composable
fun rememberBrush(): Brush {
    val context = LocalContext.current
    return remember { Brush(context) }
}

/** De combien une flamme recule sous le choc d'un objet, en rayons. */
fun Play.jolt(identity: String, calm: Boolean): P {
    if (calm || tosses.isEmpty()) return P(0.0, 0.0)
    var x = 0.0
    var y = 0.0
    val now = android.os.SystemClock.elapsedRealtime()
    for (t in tosses) {
        val age = (now - t.at - com.zogmate.game.Dealer.TOSS_FLIGHT) / 1000.0
        if (t.to != identity || t.item in GIFTS || age !in 0.0..0.8) continue
        val k = exp(-age * 6)
        x += sin(age * 34) * 0.24 * k
        y += 0.06 * k
    }
    return P(x, y)
}

val GIFTS = setOf("🌹", "💋", "🍺")
const val GOLD = 0xffffb45c.toInt()
const val DARK = 0xff141518.toInt()
