package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import com.zogmate.flame.P
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

val VILLAGE_ART = listOf("ciel", "lune", "nuages", "nuit", "jour", "lueurs", "halo", "devant")

/** Toujours le même tirage pour la même chose. */
private fun luck(i: Int, salt: Int): Double {
    val v = sin(i * 127.1 + salt * 311.7) * 43758.5453
    return v - floor(v)
}

private fun gently(x: Double) = x * x * (3 - 2 * x)

/** Le village de « Loup-garou », vivant : son ciel, ses fumées, son feu et sa brume. */
class Sky(private val smoke: List<P>, private val fire: P?) {
    private var day = 0.0
    private var red = 0.0
    private var last = 0.0
    private var over = false
    private val add = PorterDuffXfermode(PorterDuff.Mode.ADD)
    private val pen = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private val veil = Paint()
    private val line = Paint(Paint.ANTI_ALIAS_FLAG)
    private val tints = HashMap<Int, PorterDuffColorFilter>()
    private val from = Rect()
    private val to = RectF()
    private val path = Path()

    private fun tint(color: Int) = tints.getOrPut(color) { PorterDuffColorFilter(OPAQUE_INK or color, PorterDuff.Mode.MULTIPLY) }
    private fun put(c: Canvas, img: Bitmap, x: Double, y: Double, w: Double, h: Double, a: Double, half: Int? = null) {
        pen.alpha = (255 * a.coerceIn(0.0, 1.0)).toInt()
        pen.xfermode = if (over) add else null
        to.set(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat())
        if (half == null) c.drawBitmap(img, null, to, pen)
        else {
            from.set(0, img.height / 2 * half, img.width, img.height / 2 * (half + 1))
            c.drawBitmap(img, from, to, pen)
        }
    }

    /** Du plus loin au plus près. `up` : le jour s'est levé ; `prowl` : les Loups-garous rôdent, ou ont gagné. */
    fun paint(c: Canvas, w: Double, h: Double, time: Double, up: Boolean, prowl: Boolean, calm: Boolean, art: (String) -> Bitmap?) {
        val gap = time - last
        val dt = if (last == 0.0 || gap > 1) 99.0 else gap.coerceIn(0.0, 0.1)
        last = time
        fun near(a: Double, b: Double, secs: Double) = if (calm || dt > 1) b else a + (b - a).coerceIn(-dt / secs, dt / secs)
        day = near(day, if (up) 1.0 else 0.0, 2.6)
        red = near(red, if (prowl) 1.0 else 0.0, 1.6)
        val d = gently(day)
        val r = gently(red)
        val n = 1 - d
        val t = if (calm) 20.0 else time
        val k = max(w / 1920, h / 1200) * 1.02
        val vw = 1920 * k
        val vh = 1200 * k
        val x0 = (w - vw) / 2
        val y0 = h - vh * 0.99
        val halo = art("halo")
        fun blob(color: Int, x: Double, y: Double, rad: Double, a: Double, tall: Double = 1.0) {
            if (halo == null || a <= 0.004) return
            pen.colorFilter = tint(color)
            put(c, halo, x - rad, y - rad * tall, rad * 2, rad * 2 * tall, a)
            pen.colorFilter = null
        }
        fun band(color: Int, y: Double, high: Double, speed: Double, a: Double, shift: Double = 0.0) {
            val img = art("nuages") ?: return
            if (a <= 0.004) return
            val wide = high * 4
            var x = -(((t * speed + shift * wide) % wide) + wide) % wide
            pen.colorFilter = tint(color)
            while (x < w) {
                put(c, img, x, y, wide + 1, high, a)
                x += wide
            }
            pen.colorFilter = null
        }
        over = false
        c.drawColor(0xff0b1030.toInt())
        art("ciel")?.let {
            put(c, it, 0.0, 0.0, w, h, 1.0, 0)
            if (d > 0) put(c, it, 0.0, 0.0, w, h, d, 1)
        }
        over = true
        for (i in 0 until 46) {
            val b = luck(i, 2)
            val s = luck(i, 3)
            blob(0xdfe6ff, luck(i, 1) * w, b * b * h * 0.42, (1.6 + 3.2 * s) * UNIT, n * (0.25 + 0.75 * abs(sin(t * (0.5 + s) + i * 2))))
        }
        // La lune se couche quand le soleil se lève.
        val size = (min(w, h) * 0.085).coerceIn(28.0 * UNIT, 74.0 * UNIT)
        val mx = w / 2 + min(w * 0.36, vw * 0.26)
        val my = h * (0.14 + 0.6 * d)
        val sx = w / 2 - min(w * 0.34, vw * 0.27)
        val sy = h * (0.14 + 0.62 * n)
        blob(0xffe0a0, mx, my, size * 4.6, 0.36 * n * (1 - r))
        blob(0xff4a30, mx, my, size * 5.4, 0.62 * n * r)
        blob(0xfff0c0, sx, sy, size * 6, 0.5 * d)
        blob(0xfffbe8, sx, sy, size * 1.9, d)
        blob(0xffffff, sx, sy, size * 1.2, d)
        over = false
        art("lune")?.let {
            for ((color, a) in listOf(0xffffff to n, 0xff8a68 to n * r)) if (a > 0.004) {
                pen.colorFilter = tint(color)
                put(c, it, mx - size, my - size, size * 2, size * 2, a)
                pen.colorFilter = null
            }
        }
        val deck = max(h * 0.2, 90.0 * UNIT)
        band(0x7f86c8, h * 0.015, deck * 1.25, 7.0 * UNIT, 0.42 * n)
        band(0xffffff, h * 0.015, deck * 1.25, 7.0 * UNIT, 0.9 * d)
        band(0xa99ad0, h * 0.15, deck, 13.0 * UNIT, 0.36 * n, 0.45)
        band(0xffffff, h * 0.15, deck, 13.0 * UNIT, 0.75 * d, 0.45)
        if (!calm) fliers(c, w, h, t, d, r)
        if (d < 1) art("nuit")?.let { put(c, it, x0, y0, vw, vh, 1.0) }
        if (d > 0) art("jour")?.let { put(c, it, x0, y0, vw, vh, d) }
        if (n > 0) art("lueurs")?.let {
            over = true
            put(c, it, x0, y0, vw, vh, n * (0.87 + 0.08 * sin(t * 2.3) + 0.05 * sin(t * 5.9)), 0)
            put(c, it, x0, y0, vw, vh, n * (0.87 + 0.08 * sin(t * 1.7 + 2) + 0.05 * sin(t * 4.6 + 1)), 1)
        }
        // Les cheminées fument.
        over = false
        smoke.forEachIndexed { i, spot ->
            val x = x0 + spot.x * vw
            val y = y0 + spot.y * vh
            if (x < -0.06 * vw || x > w + 0.02 * vw) return@forEachIndexed
            for (q in 0 until 7) {
                val p = (t * 0.1 + q / 7.0 + i * 0.37) % 1
                val a = min(1.0, p * 7) * (1 - p).pow(1.4)
                val sway = sin(t * 0.7 + p * 5 + i) * 0.006 * p
                val rad = (0.006 + 0.022 * p) * vw
                blob(0x9a98c4, x + (0.045 * p * p + sway) * vw, y - 0.15 * p * vh, rad, a * 0.34 * n)
                blob(0xffffff, x + (0.045 * p * p + sway) * vw, y - 0.15 * p * vh, rad, a * 0.6 * d)
            }
        }
        if (fire != null) {
            val x = x0 + fire.x * vw
            val y = y0 + fire.y * vh
            over = true
            blob(0xff7a28, x, y - 0.02 * vh, 0.075 * vw, (0.42 + 0.06 * sin(t * 9)) * (0.35 + 0.65 * n))
            for (q in 0 until 16) {
                val p = (t * 1.15 + q * 0.618) % 1
                val side = luck(q, 5) - 0.5
                val wave = sin(t * 6 + q * 2.4) * 0.003 * p
                blob(
                    if (p < 0.35) 0xffc860 else if (p < 0.7) 0xff8a2c else 0xe8401c, x + (side * 0.026 * (1 - p) + wave) * vw, y + (0.006 - 0.075 * p) * vh,
                    0.0155 * vw * (1 - p * 0.72), 0.62 * (1 - p).pow(0.7), 1.35,
                )
            }
            for (q in 0 until 9) {
                val p = (t * 0.32 + q * 0.271) % 1
                blob(0xffb050, x + (sin(t * 1.3 + q * 3) * 0.018 * p + (luck(q, 6) - 0.5) * 0.03) * vw, y - (0.03 + 0.24 * p) * vh, (2.6 * (1 - p) + 0.8) * UNIT, 1 - p)
            }
        }
        over = false
        band(0xb3b8f0, h * 0.56, h * 0.3, -10.0 * UNIT, 0.17 * n + 0.05 * d, 0.2)
        band(0xa8a4e0, h * 0.7, h * 0.36, 16.0 * UNIT, 0.2 * n + 0.04 * d, 0.7)
        // Des lucioles la nuit, des feuilles le jour.
        for (q in 0 until 18) {
            val a = luck(q, 7)
            val b = luck(q, 8)
            val s = luck(q, 9)
            val x = (a + 0.035 * sin(t * (0.3 + s * 0.4) + q)) * w
            val y = (0.52 + 0.42 * b + 0.03 * sin(t * (0.5 + a * 0.5) + q * 2)) * h
            over = true
            val lit = max(0.0, sin(t * (0.7 + s) + q * 1.7))
            blob(0xd8ff7a, x, y, 9.0 * UNIT, 0.5 * n * lit)
            blob(0xfbffd0, x, y, 3.0 * UNIT, n * lit)
            over = false
            if (d > 0.01 && q < 9) {
                val p = (t * (0.035 + 0.02 * s) + a) % 1
                val turn = t * (1 + s) + q
                line.style = Paint.Style.FILL
                line.color = listOf(0xe8803a, 0xf0b04a, 0xc85a34)[q % 3]
                line.alpha = (255 * d * min(1.0, 5 * (1 - p))).toInt()
                c.save()
                c.translate((((b + p * 0.35) % 1) * w + sin(turn) * 16 * UNIT).toFloat(), (p * h).toFloat())
                c.rotate(Math.toDegrees(turn).toFloat())
                val flat = ((1.2 + 2.4 * abs(sin(turn))) * UNIT).toFloat()
                c.drawOval(-5.5f * UNIT, -flat, 5.5f * UNIT, flat, line)
                c.restore()
            }
        }
        // Les branches, tout près.
        art("devant")?.let { img ->
            val high = h * 1.04
            val broad = high / 2
            val away = max(0.0, broad * 0.62 - w * 0.17)
            for ((color, a) in listOf(0x3d4a86 to 1.0, 0xe6f0dc to d)) if (a > 0.004) for (side in listOf(1, -1)) {
                c.save()
                if (side < 0) {
                    c.translate(w.toFloat(), 0f)
                    c.scale(-1f, 1f)
                }
                c.translate((-away - 8 * UNIT + sin(t * 0.55 + side) * 4 * UNIT).toFloat(), (-h * 0.02 + sin(t * 0.4 + side * 2) * 3 * UNIT).toFloat())
                c.rotate(Math.toDegrees(sin(t * 0.5 + side) * 0.006).toFloat())
                pen.colorFilter = tint(color)
                put(c, img, 0.0, 0.0, broad, high, a)
                pen.colorFilter = null
                c.restore()
            }
        }
        // De l'ombre sous les textes, et la peur quand les loups sortent.
        fun dark(a: Double) = ((255 * a).toInt() shl 24) or 0x08081e
        veil.shader = LinearGradient(0f, 0f, 0f, h.toFloat(), intArrayOf(dark(0.5 - 0.2 * d), dark(0.16 - 0.11 * d), dark(0.16 - 0.11 * d), dark(0.6)), floatArrayOf(0f, 0.3f, 0.72f, 1f), Shader.TileMode.CLAMP)
        c.drawRect(0f, 0f, w.toFloat(), h.toFloat(), veil)
        if (r > 0.004) {
            val beat = ((0.34 + 0.08 * sin(t * 1.8)) * r * 255).toInt()
            val far = hypot(w, h) * 0.56
            val inner = (min(w, h) * 0.3 / far).toFloat()
            veil.shader = RadialGradient((w / 2).toFloat(), (h / 2).toFloat(), far.toFloat(), intArrayOf(0x00960a14, 0x00960a14, (beat shl 24) or 0x960a14), floatArrayOf(0f, inner, 1f), Shader.TileMode.CLAMP)
            c.drawRect(0f, 0f, w.toFloat(), h.toFloat(), veil)
        }
    }

    /** Des oiseaux le jour, des chauves-souris la nuit. */
    private fun fliers(c: Canvas, w: Double, h: Double, t: Double, d: Double, r: Double) {
        fun flock(count: Int, bat: Boolean, a: Double, size: Double, speed: Double, flap: Double) {
            if (a < 0.01) return
            line.color = if (bat) 0xff0c0a20.toInt() else 0xff2d4a68.toInt()
            line.alpha = (255 * a).toInt()
            line.strokeCap = Paint.Cap.ROUND
            line.strokeWidth = 1.8f * UNIT
            line.style = if (bat) Paint.Style.FILL else Paint.Style.STROKE
            for (i in 0 until count) {
                val p = (t * speed * (0.8 + 0.4 * luck(i, 11)) + luck(i, 12)) % 1.3 - 0.15
                val x = ((if (i % 2 == 1) 1 - p else p) * w).toFloat()
                val y = ((0.08 + 0.22 * luck(i, 13) + 0.025 * sin(t * 0.8 + i * 3)) * h).toFloat()
                val s = (size * UNIT * (0.7 + 0.6 * luck(i, 14))).toFloat()
                val u = sin(t * flap + i * 2).toFloat()
                path.rewind()
                if (bat) {
                    path.moveTo(x, y)
                    path.quadTo(x - s * 0.5f, y - s * 0.7f * u - s * 0.2f, x - s, y - s * 0.35f * u)
                    path.quadTo(x - s * 0.55f, y - s * 0.1f * u + s * 0.12f, x, y + s * 0.3f)
                    path.quadTo(x + s * 0.55f, y - s * 0.1f * u + s * 0.12f, x + s, y - s * 0.35f * u)
                    path.quadTo(x + s * 0.5f, y - s * 0.7f * u - s * 0.2f, x, y)
                } else {
                    path.moveTo(x - s, y - s * 0.4f * u)
                    path.quadTo(x - s * 0.4f, y - s * 0.35f, x, y)
                    path.quadTo(x + s * 0.4f, y - s * 0.35f, x + s, y - s * 0.4f * u)
                }
                c.drawPath(path, line)
            }
        }
        flock(5, false, d * 0.8, 10.0, 0.022, 6.0)
        flock(4, true, (1 - d) * (0.55 + 0.4 * r), 13.0, 0.05, 13.0)
    }

    companion object {
        private const val UNIT = 1
        private const val OPAQUE_INK = 0xff000000.toInt()
    }
}
