package com.zogmate.scene

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import com.zogmate.flame.P
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/** Durée de chaque animation de poke, dans l'ordre de `pokes.rs`. */
private val LASTS = longArrayOf(770, 900, 1000, 950, 1200, 1700, 1700, 1300, 1900)

/** Un bond, en part de la taille ; la hauteur de la fusée ; le moment où la foudre tombe. */
const val HOP = 0.3
private const val HIGH = 6.5
private const val STRUCK = 0.12

private fun part(a: Double, from: Double, to: Double) = ((a - from) / (to - from)).coerceIn(0.0, 1.0)
private fun smooth(k: Double) = k * k * (3 - 2 * k)
private fun arc(k: Double) = 4 * k * (1 - k)
private fun rocket(a: Double) = HIGH * (part(a, 0.15, 0.45).pow(2) - part(a, 0.6, 0.88).pow(2))

/** Une étincelle : place depuis le pied, rayon, couleur et force. */
class Dot(val x: Double, val y: Double, val r: Double, val color: Int, val force: Double)

/** Ce qu'un poke fait à une flamme : mêmes mouvements que `startle.rs`. */
class Startle(val style: Int = 0, val a: Double = 0.0) {
    var shock = 0.0
    var lean = 0.0
    var hop = 0.0
    var shift = 0.0
    var wide = 1.0
    var tall = 1.0
    var roll = 0.0
    var spin = 0.0

    private fun move() = apply {
        val left = 1 - a
        when (style) {
            1 -> {
                val force = min(1.0, a * 8) * left
                shift = sin(a * 62) * 0.045 * force
                roll = sin(a * 62 + 1) * 0.09 * force
                shock = 0.6 * force
            }
            2 -> {
                spin = 4 * PI * smooth(a)
                hop = 0.7 * arc(a)
            }
            3 -> {
                hop = 1.7 * arc(part(a, 0.0, 0.82))
                roll = 2 * PI * smooth(part(a, 0.08, 0.76))
                tall = 1 - 0.22 * sin(part(a, 0.82, 1.0) * PI)
                wide = 2 - tall
            }
            4 -> {
                val k = part(a, 0.42, 1.0)
                val flat = part(a, 0.0, 0.1).pow(2) * cos(k * 5 * PI) * (1 - k).pow(4)
                tall = 1 - 0.68 * flat
                wide = 1 + 0.62 * flat
                shock = 0.7 * arc(k) * (1 - k)
            }
            5 -> {
                val air = listOf(0.0, 0.16, 0.32).sumOf { smooth(part(a, it, it + 0.12)) } / 3
                val k = part(a, 0.62, 1.0)
                val sway = min(1.0, k * 6) * (1 - k)
                wide = 1 + 0.55 * air * (1 - k).pow(2)
                tall = 1 + 0.4 * air * (1 - k).pow(2)
                hop = 0.6 * smooth(part(a, 0.3, 0.6)) * (1 - k) + 1.2 * arc(k) * (1 - k)
                shift = sin(k * 22) * 0.16 * sway
                roll = sin(k * 22 + 1) * 0.4 * sway
            }
            6 -> {
                val flight = part(a, 0.15, 0.2) * (1 - part(a, 0.45, 0.6))
                hop = rocket(a)
                tall = 1 - 0.25 * part(a, 0.0, 0.15) * (1 - part(a, 0.15, 0.2)) + 0.14 * flight - 0.3 * sin(part(a, 0.88, 1.0) * PI)
                wide = 2 - tall
                shift = sin(a * 95) * 0.02 * flight
                shock = 0.8 * flight
            }
            7 -> {
                val force = if (a < STRUCK) 0.0 else (1 - (a - STRUCK) / (1 - STRUCK)).pow(2)
                shock = force.pow(0.5)
                shift = sin(a * 90) * 0.06 * force
                tall = 1 - 0.32 * force.pow(3)
                wide = 1 + 0.22 * force.pow(3)
            }
            8 -> {
                hop = 0.6 * arc((part(a, 0.0, 0.8) * 4) % 1)
                shock = 0.5 * arc(a)
            }
            else -> {
                shock = sin(min(1.0, a * 3.4) * PI / 2) * left.pow(1.6)
                lean = sin(a * 30) * 0.7 * left.pow(2)
                hop = if (a < 0.6) arc(a / 0.6) else 0.2 * arc((a - 0.6) / 0.4)
            }
        }
    }

    /** Ce qui jaillit : la traînée de la fusée, l'impact de la foudre, les gerbes. */
    fun dots(): List<Dot> = buildList {
        if (style == 6) for (i in 0 until 26) {
            val born = 0.15 + i * 0.012
            val k = (a - born) / 0.26
            if (k >= 0 && k < 1) add(
                Dot(
                    sin(i * 2.4) * (0.05 + 0.16 * k), 0.02 + 0.22 * k - min(HIGH, rocket(born)) * HOP, 0.045 + 0.05 * k,
                    if (k < 0.35) GOLD else 0xffb8b2ac.toInt(), 0.85 * (1 - k),
                ),
            )
        }
        if (style == 7) {
            val k = (a - STRUCK) / 0.4
            val far = 0.3 + 0.55 * (1 - (1 - k).pow(2))
            if (k >= 0 && k < 1) for (i in 0 until 10) {
                val w = i * PI / 5 + 0.3
                add(Dot(cos(w) * far, sin(w) * far * 0.8 - 0.5, 0.036 * (1 - 0.5 * k), GOLD, 1 - k))
            }
        }
        if (style == 8) for (burst in BURSTS) {
            val k = (a - burst.force) / 0.5
            val full = 0.46 * (1 - (1 - k).pow(3))
            if (k >= 0 && k < 1) for (i in 0 until 18) {
                val w = i * 2 * PI / 9 + burst.force * 9
                val far = if (i < 9) full else full * 0.55
                add(Dot(burst.x + cos(w) * far, burst.y + sin(w) * far + 0.22 * k * k, 0.042 * (1 - 0.6 * k), burst.color, 1 - k * k))
            }
        }
    }

    /** Force de l'éclair, de 0 à 1 : il clignote. */
    val bolt: Double
        get() {
            val k = (a - 0.05) / 0.25
            if (style != 7 || k < 0 || k >= 1) return 0.0
            return (1 - k * k) * (if ((k * 5).toInt() == 1) 0.3 else 1.0)
        }

    companion object {
        private const val GOLD = 0xffffd166.toInt()
        private val BURSTS = listOf(
            Dot(-0.5, -1.15, 0.0, GOLD, 0.1), Dot(0.5, -1.25, 0.0, 0xffff6fa3.toInt(), 0.28), Dot(0.0, -1.45, 0.0, 0xff6fc3ff.toInt(), 0.46),
        )
        val REST = Startle()

        /** L'animation commencée à `since`, ou rien si elle est finie. */
        fun at(style: Int, since: Long, now: Long): Startle? {
            val a = (now - since).toDouble() / (LASTS.getOrNull(style) ?: LASTS[0])
            return if (a >= 1) null else Startle(style, a.coerceAtLeast(0.0)).move()
        }
    }
}

private val BOLT = listOf(P(0.22, -2.4), P(-0.06, -1.95), P(0.16, -1.85), P(-0.12, -1.4), P(0.1, -1.3), P(0.0, -0.82))

/** La foudre, pendant qu'elle tombe. */
fun drawBolt(c: Canvas, fill: Paint, x: Float, y: Float, size: Double, force: Double) {
    val path = Path()
    for ((i, p) in BOLT.withIndex()) {
        val px = (x + p.x * size).toFloat()
        val py = (y + p.y * size).toFloat()
        if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
    }
    fill.style = Paint.Style.STROKE
    for ((wide, color, part) in listOf(Triple(0.13, 0xffffd166, 0.35), Triple(0.05, 0xfffff6d6, 1.0))) {
        fill.color = color.toInt()
        fill.alpha = (255 * force * part).toInt()
        fill.strokeWidth = (wide * size).toFloat()
        c.drawPath(path, fill)
    }
    fill.style = Paint.Style.FILL
}
