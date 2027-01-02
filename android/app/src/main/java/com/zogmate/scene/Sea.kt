package com.zogmate.scene

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import com.zogmate.flame.mixed
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.math.PI
import kotlin.math.atan
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/** Une bête : ses images sur la planche, son rythme, et ce que l'eau lui prend de couleur. */
class Beast(private val o: JsonObject) {
    private fun n(name: String) = o.getValue(name).jsonPrimitive.double
    val y = n("y")
    val wide = o.getValue("taille").jsonArray[0].jsonPrimitive.double
    val tall = o.getValue("taille").jsonArray[1].jsonPrimitive.double
    val images = o.getValue("images").jsonPrimitive.int
    val row = o.getValue("rang").jsonPrimitive.int
    val rhythm = n("rythme")
    val veil = n("voile")
    val push = n("elan")
    val glows = o.getValue("luit").jsonPrimitive.boolean

    /** Son élan, selon où elle en est de son mouvement. */
    fun surge(beat: Double) = push * sin((beat - 0.3) * 2 * PI)
}

/** Ce qui vit derrière le dôme. Les mêmes chemins que `sea.rs`, lus dans `places.json`. */
class Sea(o: JsonObject) {
    /** Une bête et ses nombres, dans l'ordre du fichier. */
    class Swimmer(val beast: Beast, val at: DoubleArray)

    private val sheet = o.getValue("feuille").numbers()
    val width = sheet[0]
    val beasts = o.getValue("betes").jsonObject.mapValues { Beast(it.value.jsonObject) }
    val passing = swimmers(o, "passants")
    val rising = swimmers(o, "montants")
    val springs = o.getValue("bulles").numbers()
    private val water = o.getValue("eau").jsonArray.map { it.numbers() }
    private val shine = o.getValue("lueur").jsonArray.map { it.numbers() }
    private val clear = o.getValue("clarte").numbers()

    private fun JsonElement.numbers() = (this as JsonArray).let { a -> DoubleArray(a.size) { a[it].jsonPrimitive.double } }
    private fun swimmers(o: JsonObject, name: String) = o.getValue(name).jsonArray.map { r ->
        val row = r.jsonArray
        Swimmer(beasts.getValue(row[0].jsonPrimitive.contentOrNull!!), DoubleArray(row.size - 1) { row[it + 1].jsonPrimitive.double })
    }

    private fun List<DoubleArray>.at(l: Light) = (0..2).map { Math.round(mixed(this[l.a][it], this[l.b][it], l.k)).toInt() }.let { (r, g, b) -> Color.rgb(r, g, b) }
    fun waterAt(l: Light) = water.at(l)
    fun shineAt(l: Light) = shine.at(l)
    fun clearAt(l: Light) = mixed(clear[l.a], clear[l.b], l.k)
}

/** Les bêtes dans l'eau de cette heure, et le trait de lumière qui descend de la surface. */
class Shoal(val sheet: Bitmap, val scale: Double, val ray: Bitmap, val shine: Int)

private fun Int.veiled(alpha: Double) = (this and 0xffffff) or (Math.round(255 * alpha).toInt().coerceIn(0, 255) shl 24)

/** Les plus lointaines se perdent dans la couleur de l'eau. */
fun shoal(sea: Sea, drawn: Bitmap, light: Light): Shoal {
    val scale = drawn.width / sea.width
    val made = if (drawn.isMutable) drawn else drawn.copy(Bitmap.Config.ARGB_8888, true).also { drawn.recycle() }
    val g = Canvas(made)
    val veil = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_ATOP) }
    for (b in sea.beasts.values) {
        val tall = ceil(b.images.toDouble() / b.row) * b.tall
        val at = RectF(0f, (b.y * scale).toFloat(), made.width.toFloat(), ((b.y + tall) * scale).toFloat())
        if (!b.glows) g.drawRect(at, veil.apply { color = 0.veiled(1 - sea.clearAt(light)) })
        g.drawRect(at, veil.apply { color = sea.waterAt(light).veiled(b.veil) })
    }
    val shine = sea.shineAt(light)
    val ray = Bitmap.createBitmap(64, 256, Bitmap.Config.ARGB_8888)
    val c = Canvas(ray)
    val fan = Paint()
    // Il s'élargit en descendant, et s'efface sur les bords comme vers le fond.
    for (y in 0 until 256) {
        val v = y / 256.0
        val half = (32 * (1 + 2.4 * v) / 3.4).toFloat()
        fan.shader = LinearGradient(32 - half, 0f, 32 + half, 0f, intArrayOf(shine.veiled(0.0), shine.veiled((1 - v).pow(1.3)), shine.veiled(0.0)), null, Shader.TileMode.CLAMP)
        c.drawRect(32 - half, y.toFloat(), 32 + half, y + 1f, fan)
    }
    return Shoal(made, scale, ray, shine)
}

private fun part(v: Double) = v - floor(v)

/** Peint la mer, puis ce que le dôme laisse entrer de sa lumière. */
class SeaPainter(private val paint: Painter) {
    private val flat = Paint(Paint.FILTER_BITMAP_FLAG)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val lit = Paint(Paint.FILTER_BITMAP_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD) }
    private val from = Rect()
    private val to = RectF()
    private val lean = Matrix()

    /** Une bête, au milieu de (x, y). Entre deux images, la suivante se fond sur la première. */
    private fun put(c: Canvas, s: Shoal, b: Beast, x: Double, y: Double, wide: Double, left: Boolean, tilt: Double, beat: Double, alpha: Double) {
        val tall = wide * b.tall / b.wide
        val step = beat * b.images
        val one = floor(step).toInt() % b.images
        c.save()
        c.translate(x.toFloat(), y.toFloat())
        c.rotate(Math.toDegrees(tilt).toFloat())
        c.scale(if (left) -1f else 1f, 1f)
        to.set((-wide / 2).toFloat(), (-tall / 2).toFloat(), (wide / 2).toFloat(), (tall / 2).toFloat())
        fun one(n: Int, k: Double) {
            val sx = n % b.row * b.wide
            val sy = b.y + n / b.row * b.tall
            from.set((sx * s.scale).toInt(), (sy * s.scale).toInt(), ((sx + b.wide) * s.scale).toInt(), ((sy + b.tall) * s.scale).toInt())
            flat.alpha = (255 * k * alpha).toInt()
            c.drawBitmap(s.sheet, from, to, flat)
        }
        one(one, 1.0)
        one((one + 1) % b.images, step % 1)
        c.restore()
    }

    fun sea(c: Canvas, sea: Sea, s: Shoal, x0: Double, y0: Double, wide: Double, high: Double, t: Double, alpha: Double) {
        rays(c, s, x0, y0, wide, high, 7, alpha, t)
        for (w in sea.passing) {
            val b = w.beast
            val a = w.at
            val (size, level, climb, secs, start) = a
            val way = a[5]
            val many = a[6].toInt()
            val gap = a[7]
            val k = part(start + t / (secs * 1.7)) * 1.7
            // Une fois passée, la bête reste un moment hors de vue.
            if (k > 1) continue
            val tilt = atan(climb * high / (1.5 * wide)) * 2.5 * way
            for (i in 0 until many) {
                val beat = part(t * (1 + 0.06 * (i % 5)) * b.rhythm + start * 5 + i * 0.37)
                val dx = if (many > 1) (part(i * 0.755 + 0.5) - 0.5) * gap + 0.006 * sin(t * 0.5 + i * 2.1) else 0.0
                val dy = if (many > 1) (part(i * 0.57 + 0.5) - 0.5) * gap * 0.9 + 0.006 * sin(t * 0.7 + i * 1.3) else 0.0
                val x = 1.5 * k - 0.25 + dx + b.surge(beat)
                val y = level + climb * (k - 0.5) + 0.008 * sin(t * 0.35 + start * 20) + dy
                put(c, s, b, x0 + (if (way < 0) 1 - x else x) * wide, y0 + y * high, size * wide, way < 0, tilt, beat, alpha)
            }
        }
        for (w in sea.rising) {
            val b = w.beast
            val (size, x, secs, start) = w.at
            val beat = part(t * b.rhythm + start * 5)
            val sway = sin(t * 0.11 + start * 20)
            put(c, s, b, x0 + (x + 0.02 * sway) * wide, y0 + (1.05 - 1.3 * part(start + t / secs) - b.surge(beat)) * high, size * wide, false, 0.1 * sway, beat, alpha)
        }
        sea.springs.forEachIndexed { n, spring ->
            for (i in 0 until 8) {
                val k = part(i * 0.618 + n * 0.23 + t * (0.045 + 0.006 * (i % 3)))
                val force = 0.6 * sqrt(max(0.0, sin(k * PI))) * alpha
                val x = (x0 + (spring + 0.016 * (part(i * 0.377) - 0.5) + 0.005 * sin(k * 26 + i * 2)) * wide).toFloat()
                val y = (y0 + (0.82 - 0.86 * k) * high).toFloat()
                val r = wide * (0.0013 + 0.0026 * part(i * 0.73)) * (0.7 + 0.6 * k)
                fill.style = Paint.Style.FILL
                fill.color = s.shine.veiled(0.12 * force)
                c.drawCircle(x, y, (r * 0.92).toFloat(), fill)
                fill.style = Paint.Style.STROKE
                fill.strokeWidth = (r * 0.25).toFloat()
                fill.color = s.shine.veiled(0.75 * force)
                c.drawCircle(x, y, (r * 0.92).toFloat(), fill)
                paint.glow(c, (x - r * 0.36).toFloat(), (y - r * 0.36).toFloat(), r * 0.42, r * 0.42, 0xffffff, force)
            }
        }
    }

    /** Des rayons qui descendent de la surface et balancent avec la houle. */
    fun rays(c: Canvas, s: Shoal, x0: Double, y0: Double, wide: Double, high: Double, many: Int, force: Double, t: Double) {
        val tall = 0.9 * high
        for (i in 0 until many) {
            val top = 0.06 + 0.88 * (i + 0.5) / many + 0.025 * sin(t * 0.07 + i * 1.9)
            val slope = (0.1 + 0.035 * sin(t * 0.05 + i)) * wide / tall
            val half = (0.016 + 0.016 * part(i * 0.618)) * 3.4 * wide
            val pulse = 0.5 + 0.5 * sin(t * 0.23 + i * 2.4)
            lit.alpha = (255 * (0.05 + 0.2 * pulse * pulse) * force).toInt()
            lean.setValues(floatArrayOf(1f, slope.toFloat(), (x0 + top * wide).toFloat(), 0f, 1f, (y0 - 0.01 * high).toFloat(), 0f, 0f, 1f))
            c.save()
            c.concat(lean)
            to.set((-half).toFloat(), 0f, half.toFloat(), tall.toFloat())
            c.drawBitmap(s.ray, null, to, lit)
            c.restore()
        }
    }
}
