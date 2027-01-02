package com.zogmate.flame

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

// Du feu ou de l'eau qui jaillit d'une bouche, calculé à chaque image. Mêmes règles que `jets`,
// dans `skin.js` ; le catalogue les décrit (`jets`).

/** Une encre : sa couleur, son reflet, puis sa part du grain, son âge limite et son opacité. */
internal class JetInk(val color: Int, val shine: Int, val part: Double, val until: Double, val alpha: Double)
internal class Jet(val sheet: Boolean, val inks: List<JetInk>, val d: DoubleArray)

/** `put` place un point, avec sa profondeur ; `voice` pousse le jet. `show` reçoit les formes, de la première à la dernière peinte. */
internal fun jets(all: List<Jet>, t: Double, voice: Double, put: (V) -> V, show: (Int, Double, List<P>) -> Unit) {
    for (jet in all) if (jet.sheet) sheet(jet, max(0.0, t), voice, put, show) else grains(jet, max(0.0, t), voice, put, show)
}

private fun along(d: DoubleArray, i: Int, s: Double): V {
    val a = (1 - s) * (1 - s)
    val b = 2 * s * (1 - s)
    val c = s * s
    fun at(k: Int) = a * d[i + k] + b * d[i + 3 + k] + c * d[i + 6 + k]
    return V(at(0), at(1), at(2))
}

/** Un hasard régulier, le même partout. */
internal fun loose(seed: Int, by: Double) = seed * by % 1

private class Grain(val age: Double, val seed: Int, val size: Double, val aim: Double, val stretch: Double, val at: (Double) -> V)

private fun grains(jet: Jet, t: Double, voice: Double, put: (V) -> V, show: (Int, Double, List<P>) -> Unit) {
    val d = jet.d
    val n = d[0].toInt()
    val life = d[1]
    val r0 = d[11]; val r1 = d[12]; val peak = d[13]; val r2 = d[14]
    val near = d[15]; val far = d[16]; val rise = d[17]; val point = d[18]; val rush = d[19]
    val reach = d[20]; val grow = d[21]; val puff = d[22]; val puffs = d[23]; val swirl = d[24]
    val star = d[25] != 0.0; val single = d[26] != 0.0; val fade = d[27] != 0.0
    val all = List(n) { i ->
        val turn = t / life + i.toDouble() / n
        val age = turn % 1
        val seed = (i + turn.toInt() * n) % 997
        val a = loose(seed, 0.618034)
        val b = loose(seed, 0.754878)
        val c = loose(seed, 0.56984)
        fun at(s: Double, tight: Double): V {
            val p = along(d, 2, s)
            val wide = mixed(near, far, s) * tight
            val away = wide * (2 * a - 1) * (1 + reach * voice)
            val up = wide * (2 * c - 1) * rise
            val go = 1 + reach * voice * s
            return V(d[2] + (p.x - d[2]) * go + away, d[3] + (p.y - d[3]) * go + up + swirl * s * sin(s * 8 - t * 6 + b * TAU), p.z + up)
        }
        val k = if (age < peak) age / peak else (age - peak) / (1 - peak)
        val size = (if (age < peak) mixed(r0, r1, k * k * (3 - 2 * k)) else mixed(r1, r2, k)) * (1 + grow * voice) * (0.75 + 0.5 * b) *
            (1 - puff * (0.5 + 0.5 * sin((t - age * life) * puffs)))
        val s = age.pow(rush)
        val from = at(s, 1.0)
        val to = at(s + 0.04, 1.0)
        val p = put(from)
        val q = put(to)
        val long = (to - from).long.let { if (it == 0.0) 1.0 else it }
        val aim = atan2(q.y - p.y, q.x - p.x) + (if (point < 0) PI else 0.0)
        Grain(age, seed, size, if (star) a + t else aim, abs(point) * min(1.0, age * 3) * min(1.0, hypot(q.x - p.x, q.y - p.y) / long)) { put(at(s, it)) }
    }
    fun one(ink: JetInk, g: Grain) {
        // Une encre s'éteint en rapetissant.
        val r = g.size * ink.part * clamp((ink.until - g.age) * 6)
        if (r < 0.7) return
        val p = g.at(min(1.0, ink.part))
        val c = cos(g.aim)
        val s = sin(g.aim)
        // Une petite goutte se contente de moins de points.
        val count = if (star) 8 else if (r < 7) 10 else 18
        show(ink.color, ink.alpha * (if (fade) 1 - g.age * g.age else 1.0), List(count) { i ->
            val e = i.toDouble() / count * TAU
            if (star) {
                val q = if (i % 2 == 1) r * 0.26 else r
                P(p.x + cos(e + c * 0.3) * q, p.y + sin(e + c * 0.3) * q)
            } else {
                val ahead = max(0.0, cos(e))
                val x = cos(e) * r * (1 + g.stretch * ahead * ahead)
                val y = sin(e) * r * (1 - 0.5 * min(1.0, g.stretch) * ahead)
                P(p.x + x * c - y * s, p.y + x * s + y * c)
            }
        })
    }
    if (single) for (g in all) one(jet.inks[g.seed % jet.inks.size], g) else for (ink in jet.inks) for (g in all) one(ink, g)
}

private const val ROWS = 12

private fun sheet(jet: Jet, t: Double, voice: Double, put: (V) -> V, show: (Int, Double, List<P>) -> Unit) {
    val d = jet.d
    val top = d[9]; val low = d[10]; val wave = d[11]; val quick = d[12]; val bulge = d[13]; val grow = d[14]
    val runs = d[15].toInt(); val long = d[16]; val life = d[17]
    val bands = jet.inks.drop(1)
    val n = bands.size
    fun at(j: Double, s: Double, more: Double): P {
        val k = 2 * j / n - 1
        val p = along(d, 0, s)
        val half = (mixed(top, low, s * s) + more) * (1 + grow * voice * (0.4 + 0.6 * s))
        return put(V(p.x + k * half + wave * s * sin(s * 7 - t * quick + j * 0.9), p.y, p.z + bulge * (1 - k * k))).let { P(it.x, it.y) }
    }
    // D'un bord à l'autre, entre deux hauteurs.
    fun strip(from: (Double) -> Double, to: (Double) -> Double, a: Double, b: Double, more: Double = 0.0): List<P> {
        fun side(j: (Double) -> Double, back: Boolean) = List(ROWS + 1) { val k = (if (back) ROWS - it else it) / ROWS.toDouble(); at(j(k), mixed(a, b, k), more) }
        return side(from, false) + side(to, true)
    }
    show(jet.inks[0].color, 1.0, strip({ 0.0 }, { n.toDouble() }, 0.0, 1.0, 2.6))
    // Chaque bande passe un peu sous la suivante : aucun joint ne s'ouvre.
    bands.forEachIndexed { j, ink -> show(ink.color, 1.0, strip({ j.toDouble() }, { min(n.toDouble(), j + 1.3) }, 0.0, 1.0)) }
    bands.forEachIndexed { j, ink ->
        for (i in 0 until runs) {
            val head = (t / life + loose(j * 5 + i * 3 + 1, 0.618034) + i.toDouble() / runs) % 1 * (1 + long)
            val a = max(0.0, head - long).pow(1.4)
            val b = min(1.0, head).pow(1.4)
            fun thin(k: Double) = 0.24 * sin(PI * clamp(k * 0.92 + 0.04))
            show(ink.shine, 0.9, strip({ j + 0.5 - thin(it) }, { j + 0.5 + thin(it) }, a, b))
        }
    }
}
