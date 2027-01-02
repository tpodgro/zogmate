package com.zogmate.flame

import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

// Le chewing-gum : une bulle rose qui éclate dès qu'on parle, puis se regonfle une fois le
// silence revenu. Mêmes règles que `gumShapes`, dans `skin.js`.

private const val POP = 0.75
private const val REST = 0.9
private const val BLOW = 2.4

/** Où en est une bulle : sa taille, et depuis quand elle éclate (rien : elle tient). */
data class Gum(val size: Double = 1.0, val burst: Double? = null)

/** La bulle de quelqu'un, suivie d'une image à l'autre. */
class Chewing {
    var gum = Gum()
        private set
    private var quiet = 0.0

    fun step(talking: Boolean, dt: Double): Gum {
        quiet = if (talking) 0.0 else quiet + dt
        val burst = gum.burst
        gum = when {
            burst != null -> if (burst + dt >= POP) Gum(0.0) else gum.copy(burst = burst + dt)
            talking -> if (gum.size > 0.25) gum.copy(burst = 0.0) else Gum(0.0)
            gum.size < 1 && quiet > REST -> Gum(min(1.0, gum.size + dt / BLOW))
            else -> gum
        }
        return gum
    }
}

/**
 * Ses formes, du fond vers l'avant : points, couleur, opacité, et épaisseur d'un trait. `lip` : où
 * elle tient aux lèvres ; `middle` et `full` : son milieu et son rayon, bien gonflée. Sans suivi,
 * elle est entière, et absente d'une bouche qui parle.
 */
internal fun gumShapes(lip: P, middle: P, full: Double, gum: Gum?, talking: Boolean, t: Double, add: (List<P>, Int, Double, Double) -> Unit) {
    val (size, burst) = gum ?: Gum()
    val on = clamp(t)
    fun round(n: Int, x: Double, y: Double, far: (Double) -> P) = List(n) { val a = it.toDouble() / n * TAU; val r = far(a); P(x + cos(a) * r.x, y + sin(a) * r.y) }
    if (burst == null && (talking || size < 0.02)) return
    // Elle grossit par bouffées.
    val puff = if (size >= 1) 1.0 else clamp(size + 0.035 * sin(size * 5 * TAU))
    val grown = sqrt(puff)
    val r = full * (0.16 + 0.84 * grown) * (if (burst == null) 1.0 else 1 + 2.4 * min(burst, 0.05))
    val x = mixed(lip.x, middle.x, grown)
    val y = mixed(lip.y, middle.y, grown)
    if (burst == null || burst < 0.05) {
        // La gomme plissée qui la tient aux lèvres.
        val dx = x - lip.x
        val dy = y - lip.y
        val far = hypot(dx, dy).let { if (it == 0.0) 1.0 else it }
        val u = -dy / far
        val v = dx / far
        val neck = min(10.0, r * 0.55)
        val wide = r * 0.72
        add(listOf(P(lip.x + u * neck, lip.y + v * neck), P(x + u * wide, y + v * wide), P(x - u * wide, y - v * wide), P(lip.x - u * neck, lip.y - v * neck)), 0xd9487f, 1.0, 0.0)
        add(round(16, lip.x, lip.y) { P(neck * 1.25, neck * 0.72) }, 0xd9487f, 1.0, 0.0)
        for (k in listOf(-0.5, 0.0, 0.5)) add(listOf(P(lip.x + u * neck * k, lip.y + v * neck * k), P(x + u * wide * k, y + v * wide * k)), 0xffa3c8, 0.8, 1.6)
        // Une membrane molle : son bord est épais et foncé, son milieu, fin, laisse passer le jour.
        val soft = on * 0.022
        val w = 1 + soft * sin(t * 2.3)
        val h = 1 - soft * sin(t * 2.3 + 0.5)
        fun disc(k: Double, a: Double, b: Double) = round(36, x + a * r, y + b * r) { P(r * k * w, r * k * h) }
        add(disc(1.0, 0.0, 0.0), 0xe0558f, 1.0, 0.0)
        for (i in 0 until 9) { val k = i / 8.0; add(disc(0.955 - 0.6 * k, -0.17 * k, -0.19 * k), blend(0xf277a8, 0xffb9d5, k), 1.0, 0.0) }
        // Le jour qui la traverse, en bas ; puis ses reflets, doux comme sur de la gomme.
        fun band(from: Int, to: Int, out: Double, thick: Double): List<P> {
            fun arc(q: Int) = List(11) {
                val k = it / 10.0
                val a = (from + (to - from) * k) * RAD
                val z = out + q * thick * sin(k * PI)
                P(x + cos(a) * r * z * w, y + sin(a) * r * z * h)
            }
            return arc(1) + arc(-1).reversed()
        }
        add(band(8, 92, 0.79, 0.09), 0xffd0e2, 0.45, 0.0)
        add(band(182, 286, 0.6, 0.2), 0xffe3ee, 0.45, 0.0)
        add(band(204, 256, 0.64, 0.08), 0xffffff, 0.85, 0.0)
        // Les plis de la gomme étirée, du côté des lèvres.
        val to = atan2(-dy, -dx)
        for ((turn, deep) in listOf(-0.62 to 0.84, -0.3 to 0.76, 0.02 to 0.8, 0.34 to 0.74, 0.66 to 0.85)) add(
            listOf(0.97, (0.97 + deep) / 2, deep).mapIndexed { i, q -> val a = to + turn * (1 - 0.08 * i); P(x + cos(a) * r * q, y + sin(a) * r * q) }, 0xd9487f, 0.55, 1.8,
        )
        return
    }
    val k = clamp((burst - 0.05) / (POP - 0.05))
    fun chance(i: Int, n: Int) = (sin(i * 12.9898 + n * 78.233) * 43758.5453).let { it - floor(it) }
    // La peau déchirée : elle claque autour de la bouche, pend, puis rentre entre les lèvres.
    val hung = (1 - clamp((k - 0.28) / 0.72)).pow(1.5)
    val sx = mixed(lip.x, x, hung)
    val sy = mixed(lip.y, y, hung)
    fun skin(q: Double) = round(56, sx, sy) { a ->
        val z = r * q * (0.05 + 0.95 * hung) * (1 + 0.2 * cos(a * 7 + 0.9 * sin(a * 2)) + 0.13 * sin(a * 4 + 1) + 0.07 * sin(a * 3))
        P(z * 1.08, z * (if (sin(a) > 0) 1 + 0.3 * k else 0.85))
    }
    add(skin(1.0), 0xd9487f, 1.0, 0.0)
    add(skin(0.91), 0xff8fbb, 1.0, 0.0)
    add(skin(0.55), 0xffb3d1, 0.7, 0.0)
    // Ses lambeaux volent et retombent ; un éclat s'ouvre autour.
    val time = burst - 0.05
    for (i in 0 until 12) {
        val a = (i + 0.7 * chance(i, 1)) / 12 * TAU
        val speed = r * (2.9 + 2.4 * chance(i, 2))
        val big = r * (0.09 + 0.1 * chance(i, 4)) * (1 - k * k)
        if (big <= 0.3) continue
        val vx = cos(a) * speed
        val vy = sin(a) * speed - r
        val px = x + cos(a) * r * 0.8 + vx * time * (1 - 0.35 * k)
        val py = y + sin(a) * r * 0.8 + vy * time * (1 - 0.35 * k) + r * 5 * time * time
        val way = atan2(vy + r * 10 * time, vx)
        fun drop(q: Double) = round(12, 0.0, 0.0) { P(big * q * (1.7 - 0.7 * k), big * q) }.map { P(px + it.x * cos(way) - it.y * sin(way), py + it.x * sin(way) + it.y * cos(way)) }
        add(drop(1.0), 0xd9487f, 1.0, 0.0)
        add(drop(0.72), if (i % 3 != 0) 0xff8fbb else 0xffc4dc, 1.0, 0.0)
    }
    val snap = clamp(time / 0.24)
    if (snap < 1) for (i in 0 until 10) {
        val a = (i + 0.5) / 10 * TAU
        val from = r * (1.2 + 0.75 * snap)
        val to = r * (1.42 + 0.95 * snap.pow(0.6))
        add(listOf(P(x + cos(a) * from, y + sin(a) * from), P(x + cos(a) * to, y + sin(a) * to)), 0xfff0f7, 1 - snap, 3.2 * (1 - 0.6 * snap))
    }
}
