package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import com.zogmate.flame.P
import com.zogmate.flame.clamp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

// La mèche du poker : une flamme court sur le bord de la table et arrive devant moi quand mon temps
// est fini, et les secondes brûlent sur le rebord. Mêmes dessins que `gui/fuse.rs` et `gui/blazing.rs`.

/** Les dernières millisecondes, où tout rougeoie. */
private const val HOT = 3000
private const val RED = 0xff502b
private const val AMBER = 0xff8f3f
private const val PALE = 0xffe09a
private const val WHITE_HOT = 0xfff0d0
private const val ASH = 0x170c0c
private const val CORD = 0xffb45c

private fun alpha(ink: Int, a: Double) = (clamp(a) * 255).toInt() shl 24 or ink

/** Le bourrelet de la table, dont on fait le tour depuis ma place : `at` donne l'endroit, de 0 à 1. */
internal class Rail(private val points: List<P>) {
    private val far = FloatArray(points.size).also { for (i in 1 until points.size) it[i] = it[i - 1] + hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y).toFloat() }
    fun at(k: Double): P {
        val to = (clamp(k) * far.last()).toFloat()
        val n = far.indexOfFirst { it >= to }.coerceIn(1, far.size - 1)
        val part = ((to - far[n - 1]) / max(far[n] - far[n - 1], 1e-6f)).toDouble()
        val (a, b) = points[n - 1] to points[n]
        return P(a.x + (b.x - a.x) * part, a.y + (b.y - a.y) * part)
    }

    fun along(k: Double): P {
        val (a, b) = at(k - 0.012) to at(k + 0.012)
        val d = max(hypot(b.x - a.x, b.y - a.y), 1e-6)
        return P((b.x - a.x) / d, (b.y - a.y) / d)
    }
}

internal class Fuse(private val brush: Brush) {
    private val path = Path()
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeJoin = Paint.Join.ROUND }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val blazing = Blazing()

    private fun glow(c: Canvas, x: Double, y: Double, rx: Double, ry: Double, ink: Int, a: Double) = brush.paint.glow(c, x.toFloat(), y.toFloat(), rx, ry, ink, clamp(a))

    /** Une langue de feu : elle penche et ondule, la pointe en retard sur le pied. */
    private fun tongue(c: Canvas, foot: P, wide: Double, high: Double, lean: Double, t: Double, ink: Int) {
        val right = ArrayList<P>()
        path.reset()
        for (n in 0..16) {
            val s = n / 16.0
            val sway = (sin(t * 10 - s * 5) * 0.15 + sin(t * 16.7 - s * 8 + 1) * 0.07) * s
            val x = foot.x + high * (lean * s.pow(1.5) + sway)
            val y = foot.y - high * s * (1 - 0.22 * abs(lean) * s)
            val w = wide * sqrt(min(s / 0.2 + 0.03, 1.0)) * (1 - s).pow(0.8) * (1 + 0.12 * sin(t * 13 - s * 9))
            if (n == 0) path.moveTo((x - w).toFloat(), y.toFloat()) else path.lineTo((x - w).toFloat(), y.toFloat())
            right += P(x + w, y + w * lean * 0.5)
        }
        for (p in right.asReversed()) path.lineTo(p.x.toFloat(), p.y.toFloat())
        path.close()
        fill.color = alpha(ink, 1.0)
        c.drawPath(path, fill)
    }

    /** Il reste `left` millisecondes sur `from`. En mouvements réduits, la mèche raccourcit sans danser. */
    fun paint(c: Canvas, rail: Rail, unit: Double, wide: Boolean, left: Long, from: Long, time: Double, calm: Boolean) {
        // Où la mèche s'arrête de chaque côté de mes cartes, et où brûlent les secondes.
        val (gap, count) = if (wide) 0.14 to 0.105 else 0.13 to 0.088
        val t = if (calm) 0.6 else time
        val ink = if (left <= HOT) RED else CORD
        val end = 1 - gap
        val tip = gap + (end - gap) * min(left.toDouble() / from, 1.0)
        val at = rail.at(tip)
        fun cord(a: Double, b: Double, w: Double, color: Int) {
            if (b - a < 0.001) return
            val steps = max(ceil((b - a) * 160), 2.0).toInt()
            path.reset()
            for (n in 0..steps) rail.at(a + (b - a) * n / steps).let { if (n == 0) path.moveTo(it.x.toFloat(), it.y.toFloat()) else path.lineTo(it.x.toFloat(), it.y.toFloat()) }
            line.color = color
            line.strokeWidth = (w * unit).toFloat()
            c.drawPath(path, line)
        }
        cord(tip, end, 0.05, alpha(ASH, 0.45))
        cord(gap, tip, 0.05, alpha(ink, 1.0))
        rail.at(gap).let { fill.color = alpha(ink, 1.0); c.drawCircle(it.x.toFloat(), it.y.toFloat(), (0.025 * unit).toFloat(), fill) }
        cord(gap, tip, 0.016, alpha(WHITE_HOT, 0.7))
        // Ce qui vient de brûler refroidit.
        for (k in 0 until 9) {
            val spot = tip + (k + 0.5) * 0.003
            if (spot > end) break
            rail.at(spot).let { glow(c, it.x, it.y, 0.07 * unit, 0.05 * unit, RED, (1 - k / 9.0) * (0.6 + 0.3 * sin(t * 7 + k * 2.3))) }
        }
        // Une flammèche, couchée à l'opposé de sa course.
        val back = rail.along(tip).x
        val lean = back * 0.8 + 0.2 * sin(t * 3.1)
        val breath = 1 + 0.16 * sin(t * 8.3) + 0.1 * sin(t * 13.1)
        glow(c, at.x, at.y, 0.42 * unit, 0.32 * unit, AMBER, 0.34)
        val foot = P(at.x, at.y + 0.02 * unit)
        tongue(c, foot, 0.055 * unit, 0.27 * breath * unit, lean, t, AMBER)
        tongue(c, foot, 0.055 * 0.55 * unit, 0.27 * 0.6 * breath * unit, lean, t, PALE)
        // Quelques étincelles giclent du point qui brûle.
        if (!calm) for (n in 0 until 7) {
            val go = t * (1.3 + n % 3 * 0.35) + n / 7.0
            val life = go - floor(go)
            val odd = sin(floor(go) * 78.2 + n * 37.7)
            val up = abs(cos(floor(go) * 41.3 + n * 11.1))
            val r = 0.04 * (1.2 - life) * unit
            glow(c, at.x + life * (back * 0.35 + odd * 0.4) * unit, at.y + (0.45 * life * life - (up * 0.55 + 0.15) * life) * unit, r, r, PALE, 1 - life)
        }
        glow(c, at.x, at.y, 0.11 * unit, 0.09 * unit, WHITE_HOT, 0.95)
        val side = if (wide) rail.along(count) else P(1.0, 0.0)
        val high = clamp(unit * 0.74, 24.0, 72.0)
        val (x, y) = rail.at(count)
        val heat = 1 - left.toDouble() / from
        glow(c, x, y - high * 0.1, 1.3 * high, 1.05 * high, 0xff7a34, (0.26 + 0.16 * heat + 0.04 * sin(t * 9)) * if (calm) 1.0 else min((from - left) / 400.0, 1.0))
        blazing.paint(c, P(x, y), side, high, left, from, t, calm)
    }
}

/** La demi-largeur d'un trait, les cases où l'on calcule le feu, leur côté, et le haut de la première rangée. */
private const val EMBER = 0.1f
private const val WIDE = 78
private const val HIGH = 84
private const val CELL = 0.021f
private const val TOP = -0.62f

/** Un nombre fait de feu : à chaque seconde, la flamme enfle et prend la forme du suivant. */
private class Blazing {
    private val shapes = HashMap<Int, FloatArray>()
    private val image: Bitmap = Bitmap.createBitmap(WIDE, HIGH, Bitmap.Config.ARGB_8888)
    private val dots = IntArray(WIDE * HIGH)
    private val smooth = Paint(Paint.FILTER_BITMAP_FLAG)
    private val place = Matrix()
    private var drawn = Double.NaN

    private class Arc(val x: Float, val y: Float, val rx: Float, val ry: Float, val from: Float, val to: Float)

    /** Le trait de chaque chiffre, haut de 1 et centré : des points, et des arcs. */
    private fun strokes(digit: Int): List<List<Any>> = when (digit) {
        0 -> listOf(listOf(Arc(0f, 0.5f, 0.2f, 0.4f, 0f, 360f)))
        1 -> listOf(listOf(P(-0.17, 0.25), P(0.04, 0.1), P(0.04, 0.9)))
        2 -> listOf(listOf(Arc(0f, 0.31f, 0.2f, 0.21f, -170f, 35f), P(-0.2, 0.9), P(0.22, 0.9)))
        3 -> listOf(listOf(Arc(-0.02f, 0.29f, 0.19f, 0.19f, -150f, 90f)), listOf(Arc(-0.02f, 0.69f, 0.22f, 0.21f, -90f, 150f)))
        4 -> listOf(listOf(P(0.1, 0.9), P(0.1, 0.1), P(-0.23, 0.66), P(0.24, 0.66)))
        5 -> listOf(listOf(P(0.18, 0.1), P(-0.15, 0.1), P(-0.17, 0.46), Arc(0f, 0.65f, 0.21f, 0.25f, -115f, 145f)))
        6 -> listOf(listOf(Arc(0f, 0.67f, 0.2f, 0.23f, 0f, 360f)), listOf(P(0.12, 0.1), P(-0.1, 0.34), P(-0.2, 0.66)))
        7 -> listOf(listOf(P(-0.2, 0.1), P(0.21, 0.1), P(-0.06, 0.9)))
        8 -> listOf(listOf(Arc(0f, 0.29f, 0.17f, 0.19f, 0f, 360f)), listOf(Arc(0f, 0.69f, 0.21f, 0.21f, 0f, 360f)))
        else -> listOf(listOf(Arc(0f, 0.33f, 0.2f, 0.23f, 0f, 360f)), listOf(P(-0.12, 0.9), P(0.1, 0.66), P(0.2, 0.34)))
    }

    private fun u(col: Int) = (col - (WIDE - 1) / 2f) * CELL
    private fun v(row: Int) = TOP + row * CELL

    /** À quelle distance du trait de ce nombre se trouve chaque case. */
    private fun shape(n: Int) = shapes.getOrPut(n) {
        val text = n.toString()
        val lines = text.flatMapIndexed { i, digit ->
            val aside = (i - (text.length - 1) / 2.0) * 0.56
            strokes(digit - '0').map { stroke ->
                stroke.flatMap { bit ->
                    if (bit is Arc) (0..18).map { k -> ((bit.from + (bit.to - bit.from) * k / 18) * PI / 180).let { a -> P(bit.x + bit.rx * cos(a) + aside, bit.y + bit.ry * sin(a)) } }
                    else listOf((bit as P).let { P(it.x + aside, it.y) })
                }
            }
        }.flatMap { it.zipWithNext() }
        FloatArray(WIDE * HIGH) { i ->
            val x = u(i % WIDE)
            val y = v(i / WIDE)
            lines.minOf { (a, b) ->
                val dx = b.x - a.x
                val dy = b.y - a.y
                val k = clamp(((x - a.x) * dx + (y - a.y) * dy) / max(dx * dx + dy * dy, 1e-9))
                hypot(x - a.x - dx * k, y - a.y - dy * k)
            }.toFloat()
        }
    }

    private fun mix(a: Float, b: Float, k: Float) = a + (b - a) * k
    private fun soft(k: Float) = k * k * (3 - 2 * k)
    private fun hash(i: Float, j: Float) = (sin(i * 127.1f + j * 311.7f) * 43_758.547f).let { it - floor(it) }
    private fun noise(x: Float, y: Float): Float {
        val i = floor(x)
        val j = floor(y)
        val a = soft(x - i)
        return mix(mix(hash(i, j), hash(i + 1, j), a), mix(hash(i, j + 1), hash(i + 1, j + 1), a), soft(y - j))
    }

    private fun read(shape: FloatArray, col: Float, row: Float): Float {
        val c = col.coerceIn(0f, WIDE - 1.001f)
        val r = row.coerceIn(0f, HIGH - 1.001f)
        val a = c - c.toInt()
        val m = r.toInt() * WIDE + c.toInt()
        return mix(mix(shape[m], shape[m + 1], a), mix(shape[m + WIDE], shape[m + WIDE + 1], a), r - r.toInt())
    }

    fun paint(c: Canvas, at: P, along: P, high: Double, left: Long, from: Long, time: Double, calm: Boolean) {
        // Trente images par seconde suffisent à ce feu, et ménagent les petits téléphones.
        if (abs(time - drawn) >= 0.03 || calm || drawn.isNaN()) {
            drawn = time
            burn(left, from, time.toFloat(), calm)
        }
        val cell = (CELL * high).toFloat()
        val x = (-(WIDE) / 2f) * cell
        val y = ((TOP - CELL / 2 - 0.62f) * high).toFloat()
        // Le nombre suit le bord de la table, sans se coucher.
        place.setValues(floatArrayOf(cell * along.x.toFloat(), 0f, at.x.toFloat() + x * along.x.toFloat(), cell * along.y.toFloat(), cell, at.y.toFloat() + x * along.y.toFloat() + y, 0f, 0f, 1f))
        c.drawBitmap(image, place, smooth)
    }

    private fun burn(left: Long, from: Long, t: Float, calm: Boolean) {
        val secs = ((left + 999) / 1000).toInt()
        val first = secs * 1000L >= from
        val k = soft(if (first || calm) 1f else min((secs * 1000L - left) / 480f, 1f))
        val now = shape(secs)
        val old = shape(if (first) secs else secs + 1)
        val swell = sin(PI.toFloat() * k)
        val heat = 1 - left.toFloat() / from
        val birth = if (calm) 1f else min((from - left) / 400f, 1f)
        val thick = EMBER * (0.25f + 0.75f * birth) + 0.022f * swell
        val wild = 0.024f + 0.012f * heat + 0.03f * swell
        val reach = (0.042f + 0.02f * heat + 0.012f * swell) / CELL
        fun far(col: Float, row: Float): Float = read(now, col, row).let { if (k >= 1) it else mix(read(old, col, row), it, k) }
        for (row in 0 until HIGH) for (col in 0 until WIDE) {
            val u = u(col)
            val v = v(row)
            val sway = (sin(v * 7 + t * 8 + u * 3) * 0.6f + sin(v * 15 + t * 13 - u * 6) * 0.4f) * wild / CELL
            val lick = noise(u * 11 + 40, v * 4 + t * 4.2f)
            val body = thick - far(col + sway, row.toFloat())
            // Ce qui brûle plus bas monte jusqu'ici, en s'amincissant ; moins dans le chiffre, qui reste lisible.
            val cost = (0.004f + 0.022f * lick) * (1 + 1.6f * (v * 4).coerceIn(0f, 1f))
            var hot = body
            for (n in 1..10) hot = max(hot, thick - n * cost - far(col + sway * (1 + n * 0.4f), row + n * reach))
            dots[row * WIDE + col] = if (hot <= 0) 0 else {
                val solid = min(hot / 0.018f, 1f)
                val amber = ((max(body, hot - 0.03f) - 0.012f) / 0.035f).coerceIn(0f, 1f)
                val shade = 0.02f + 0.045f * lick + 0.022f * (1 - v).coerceIn(0f, 1f)
                val core = ((body - shade) / 0.04f).coerceIn(0f, 1f)
                fun part(red: Float, orange: Float, pale: Float) = mix(mix(red, orange, amber), pale, core).toInt()
                ((solid * 255).toInt() shl 24) or (part(240f, 255f, 255f) shl 16) or (part(62f, 143f, 236f) shl 8) or part(28f, 48f, 170f)
            }
        }
        image.setPixels(dots, 0, WIDE, 0, 0, WIDE, HIGH)
    }
}
