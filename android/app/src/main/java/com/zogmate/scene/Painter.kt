package com.zogmate.scene

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import com.zogmate.flame.BASE
import com.zogmate.flame.clamp
import com.zogmate.flame.mixed
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

const val OPAQUE = 0xff000000.toInt()

/** De quoi peindre la lumière, le feu et le relief des flammes, au lobby comme dans les jeux. */
class Painter {
    /** Un halo de lumière : une seule tache blanche, teintée. */
    val dot by lazy {
        Bitmap.createBitmap(128, 128, Bitmap.Config.ARGB_8888).also {
            val shine = RadialGradient(64f, 64f, 64f, intArrayOf(-1, 0x75ffffff, 0x00ffffff), floatArrayOf(0f, 0.4f, 1f), Shader.TileMode.CLAMP)
            Canvas(it).drawRect(0f, 0f, 128f, 128f, Paint().apply { shader = shine })
        }
    }
    private val light = Paint(Paint.FILTER_BITMAP_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD) }
    private val tints = HashMap<Int, PorterDuffColorFilter>()
    private val place = RectF()

    fun glow(c: Canvas, x: Float, y: Float, rx: Double, ry: Double, color: Int, strength: Double) {
        if (strength <= 0.01) return
        light.alpha = (255 * min(1.0, strength)).toInt()
        light.colorFilter = tints.getOrPut(color or OPAQUE) { PorterDuffColorFilter(color or OPAQUE, PorterDuff.Mode.SRC_IN) }
        place.set((x - rx).toFloat(), (y - ry).toFloat(), (x + rx).toFloat(), (y + ry).toFloat())
        c.drawBitmap(dot, null, place, light)
    }

    private val soft = Paint(Paint.FILTER_BITMAP_FLAG).apply { colorFilter = PorterDuffColorFilter(OPAQUE, PorterDuff.Mode.SRC_IN) }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)

    /** Une image de lumière, ajoutée à ce qui est dessous. */
    fun light(c: Canvas, image: Bitmap, at: RectF, strength: Double) {
        light.colorFilter = null
        light.alpha = (255 * clamp(strength)).toInt()
        c.drawBitmap(image, null, at, light)
    }

    fun shadow(c: Canvas, x: Double, y: Double, half: Double, strength: Double) {
        soft.alpha = (255 * clamp(strength)).toInt()
        place.set((x - half).toFloat(), (y - half * 0.3).toFloat(), (x + half).toFloat(), (y + half * 0.3).toFloat())
        c.drawBitmap(dot, null, place, soft)
        c.drawBitmap(dot, null, place, soft)
    }

    // --- Le relief d'une flamme ------------------------------------------------------------------

    class Lamp(val sky: DoubleArray, val day: Double, val fx: Double, val fy: Double, val behind: Boolean, val warm: Double, val own: Double)

    /** La lumière d'un lieu sur quelqu'un : `near`, son feu ; `own`, sa propre voix. */
    fun lamp(tone: DoubleArray, hx: Double, hy: Double, near: Double, behind: Boolean, fire: Double, night: Double, own: Double): Lamp {
        val mean = max(0.02, 0.3 * tone[0] + 0.55 * tone[1] + 0.15 * tone[2])
        return Lamp(
            DoubleArray(3) { clamp(tone[it] / mean, 0.55, 1.6) }, clamp((mean - 0.12) / 0.45), hx, hy, behind,
            near * (0.35 + 0.65 * fire) * (0.35 + 0.65 * night), max(own, 0.3 * night),
        )
    }

    private val shade = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.MULTIPLY) }
    private val shine = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD) }
    private val veil = Paint()

    /** Le corps est un volume rond, que le ciel éclaire par le haut et le feu par le côté. */
    fun relief(c: Canvas, l: Lamp, low: Double) {
        val bright = 0.9 + 0.14 * l.day
        val lit = 0.45 * l.own
        val part = 0.22 * (1 - l.own)
        val cy = (246 + low).toFloat()
        fun tint(v: Double): Int {
            val a = l.sky.map { (255 * clamp(mixed(v * bright, 1.04, lit) * mixed(1.0, it, part))).toInt() }
            return OPAQUE or (a[0] shl 16) or (a[1] shl 8) or a[2]
        }
        fun box(p: Paint) = c.drawRect(-60f, -140f, 460f, 400f, p)
        shade.shader = RadialGradient(
            155f, cy - 55, 265f, intArrayOf(tint(1.14), tint(1.06), tint(0.88), tint(0.66), tint(0.54)), floatArrayOf(0f, 0.35f, 0.62f, 0.85f, 1f), Shader.TileMode.CLAMP,
        )
        box(shade)
        veil.shader = LinearGradient(0f, 300f, 0f, BASE.toFloat(), 0, (51 * (1 - l.own)).toInt() shl 24, Shader.TileMode.CLAMP)
        box(veil)
        if (l.behind) {
            shine.shader = RadialGradient(
                (200 - l.fx * 46).toFloat(), (cy + 10 - l.fy * 46).toFloat(), 214f, intArrayOf(0x00ff8f3d, 0x00ff8f3d, 0xccff8f3d.toInt()), floatArrayOf(0f, 0.45f, 1f), Shader.TileMode.CLAMP,
            )
            shine.alpha = (255 * clamp(0.75 * l.warm)).toInt()
        } else {
            shine.shader = RadialGradient(
                (200 + l.fx * 128).toFloat(), (cy + 8 + l.fy * 118).toFloat(), 230f, intArrayOf(0x9eff8f3d.toInt(), 0x42ff8f3d, 0x00ff8f3d), floatArrayOf(0f, 0.45f, 1f), Shader.TileMode.CLAMP,
            )
            shine.alpha = (255 * clamp(l.warm)).toInt()
        }
        box(shine)
        veil.shader = RadialGradient(142f, cy - 72, 74f, intArrayOf(0x2bffffff, 0x12ffffff, 0x00ffffff), floatArrayOf(0f, 0.5f, 1f), Shader.TileMode.CLAMP)
        box(veil)
    }

    // --- Le feu de camp --------------------------------------------------------------------------

    private val tongue = Path()

    fun tongue(c: Canvas, w: Double, h: Double, t: Double, q: Double, color: Int) {
        fun s(k: Double) = sin(t * k + q) * w * 0.13
        fun m(x: Double) = x.toFloat()
        val a = 1 + sin(t * 5.3 + q) * 0.06
        tongue.rewind()
        tongue.moveTo(0f, 4f)
        tongue.cubicTo(m(-w * 0.8), 4f, m(-w * 1.05), m(-h * 0.18), m(-w * 0.86), m(-h * 0.34))
        tongue.quadTo(m(-w * 0.7), m(-h * 0.46), m(-w * 0.62 + s(3.1)), m(-h * 0.6 * (1 + sin(t * 4.1 + q) * 0.12)))
        tongue.quadTo(m(-w * 0.36), m(-h * 0.5), m(-w * 0.32), m(-h * 0.42))
        tongue.quadTo(m(-w * 0.2), m(-h * 0.7), m(s(2.3)), m(-h * a))
        tongue.quadTo(m(w * 0.3), m(-h * 0.72), m(w * 0.3), m(-h * 0.46))
        tongue.quadTo(m(w * 0.46), m(-h * 0.5), m(w * 0.6 + s(3.7)), m(-h * 0.66 * (1 + sin(t * 4.7 + q + 2) * 0.12)))
        tongue.quadTo(m(w * 0.8), m(-h * 0.44), m(w * 0.9), m(-h * 0.3))
        tongue.cubicTo(m(w * 1.04), m(-h * 0.14), m(w * 0.8), 4f, 0f, 4f)
        fill.color = color
        c.drawPath(tongue, fill)
    }

    /**
     * `bed` : le rond à remplir, d'un bord à l'autre ; sans lui, un feu étroit posé sur ses
     * bûches. Mêmes règles que `paintFire` dans `lobby.js`.
     */
    fun fire(c: Canvas, x: Float, y: Float, unit: Double, fire: Double, t: Double, bed: DoubleArray?) {
        val k = unit / 75
        val h = fire * 170
        val w = 20 + fire * 44
        val big = unit * (0.55 + fire * 0.6) * (1 + 0.05 * sin(t * 9) + 0.04 * sin(t * 5.7))
        glow(c, x, (y - h * k * 0.3).toFloat(), 3.4 * big, 2.5 * big, 0xff7a34, 0.1 + fire * 0.34)
        if (fire > 0.09) {
            fun lick(fx: Double, fy: Double, w: Double, h: Double, seed: Double) {
                c.save()
                c.translate(fx.toFloat(), fy.toFloat())
                c.scale(k.toFloat(), k.toFloat())
                tongue(c, w, h, t * (1 + 1 / 9.0), 5 + seed, 0xffff502b.toInt())
                tongue(c, w * 0.68, h * 0.68, t * (1 + 0.68 / 9), 3.4 + seed, 0xffff8f3f.toInt())
                tongue(c, w * 0.36, h * 0.38, t * (1 + 0.36 / 9), 1.8 + seed, 0xffffd98a.toInt())
                c.restore()
            }
            if (bed == null) lick(x.toDouble(), y.toDouble(), w, h, 0.0) else LICKS.forEachIndexed { i, (lx, ly, lw, lh) ->
                lick(x + lx * bed[0] * unit, y - ((bed[1] - bed[2]) / 2 + ly * (bed[1] + bed[2]) / 2) * unit, lw * bed[0] * 56, lh * (0.7 + 2.3 * fire) * 68, i * 1.7)
            }
        }
        // Étincelles, puis braises quand le feu dort.
        val sparks = if (bed == null) 1.0 else bed[0] * 1.8
        val wide = if (bed == null) 1.0 else bed[0] * 1.35
        val deep = if (bed == null) 1.0 else (bed[1] + bed[2]) * 3.6
        for (i in 0 until 14) {
            val life = (t * (0.24 + 0.05 * (i % 4)) + i / 14.0) % 1
            val sx = (i * 37 % 60 - 30) * sparks + sin(t * 1.7 + i) * 12 * life
            val sy = -h * 0.3 - life * (60 + fire * 190)
            val r = (1 - life) * 3.6 * max(0.4, k) * min(0.8, fire) * sin(life * PI)
            if (r > 0.2) glow(c, (x + sx * k).toFloat(), (y + sy * k).toFloat(), r * 2.6, r * 2.6, 0xffb066, 0.9)
            if (i < 9) glow(
                c, (x + (i - 4) * 11 * wide * k).toFloat(), (y + (i * 5 % 4 - 1) * 4 * deep * k).toFloat(), 9 * k, 9 * k, 0xff502b,
                0.25 + 0.45 * (0.5 + 0.5 * sin(t * 1.3 + i * 2.1)),
            )
        }
    }
}

/** Les langues du feu, du fond vers l'avant : leur pied dans le rond (de -1 à 1), et leur taille. Les mêmes que dans `feu.glsl`. */
private val LICKS = listOf(
    doubleArrayOf(-0.46, 0.52, 0.46, 0.62), doubleArrayOf(0.48, 0.5, 0.46, 0.66), doubleArrayOf(0.0, 0.22, 0.62, 1.0), doubleArrayOf(-0.72, -0.02, 0.36, 0.46),
    doubleArrayOf(0.73, -0.04, 0.36, 0.42), doubleArrayOf(-0.34, -0.4, 0.46, 0.56), doubleArrayOf(0.36, -0.44, 0.44, 0.5),
)
