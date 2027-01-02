package com.zogmate.flame

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sign
import kotlin.math.sin
import kotlin.math.sqrt

// Les couches vives d'un accessoire : du feu, une lueur qui court, un reflet qui passe, un éclair.
// Leurs formes se calculent à chaque image, autour de leur dessin. Mêmes règles que `vivid`, dans
// `skin.js` ; `vive`, dans `tools/gen-accessoires.py`, les décrit.

/** Une encre : sa couleur, puis ses nombres. */
class VividInk(val color: String, val numbers: DoubleArray)

/** `inside` : ses grains restent dans le dessin, qui est alors sans creux. */
class Vivid(val kind: String, val inks: List<VividInk>, val d: DoubleArray, val inside: Boolean) {
    private val names = inks.associate { rgb(it.color) to it.color }
    private val jet = if (kind != "grains") null else Jet(false, inks.map { JetInk(rgb(it.color), 0, it.numbers[0], it.numbers[1], it.numbers[2]) }, d)

    /** Ses formes à cet instant, de la première à la dernière peinte : couleur, opacité, trait, points. */
    internal fun shapes(points: List<P>, loop: Boolean, t: Double, level: Double, show: (String, Double, Double, List<P>) -> Unit) {
        fun full(color: String, alpha: Double, made: List<P>) { if (made.size > 2) show(color, alpha, 0.0, made) }
        when (kind) {
            "grains" -> jets(listOf(jet!!), t, level, { it }) { ink, alpha, made -> full(names.getValue(ink), alpha, if (inside) clipped(made, points) else made) }
            "filet" -> runner(points, loop, t, ::full)
            "reflet" -> gleam(points, t, ::full)
            "eclair" -> bolt(points, t, show)
        }
    }

    /** Où en est ce qui revient sans fin et ne dure qu'une part du temps ; rien s'il dort. */
    private fun turn(t: Double, late: Double, busy: Double) = ((t / d[0] + late) % 1 / busy).takeIf { it < 1 }

    /** Une lueur qui court : sa durée, sa longueur (en part du chemin), sa largeur, son retard, la part du temps où elle court. */
    private fun runner(points: List<P>, loop: Boolean, t: Double, show: (String, Double, List<P>) -> Unit) {
        val long = d[1]; val wide = d[2]; val busy = d[4]
        val turn = turn(t, d[3], busy) ?: return
        val path = if (loop) points + points.first() else points
        if (path.size < 2) return
        val far = DoubleArray(path.size)
        for (i in 1 until path.size) far[i] = far[i - 1] + hypot(path[i].x - path[i - 1].x, path[i].y - path[i - 1].y)
        fun at(s: Double): P {
            val go = (if (loop) (s + 1) % 1 else clamp(s)) * far.last()
            var i = 1
            while (i < far.size - 1 && far[i] < go) i++
            val step = far[i] - far[i - 1]
            val k = if (step > 0) (go - far[i - 1]) / step else 0.0
            return P(mixed(path[i - 1].x, path[i].x, k), mixed(path[i - 1].y, path[i].y, k))
        }
        // Sur une boucle, elle ne s'arrête jamais ; sinon, elle entre par un bout et sort par l'autre.
        val head = if (loop && busy >= 1) turn else turn * (1 + long)
        val line = List(PARTS + 1) { at(head - long * (1 - it / PARTS.toDouble())) }
        val soft = if (loop && busy < 1) sin(turn * PI) else 1.0
        for (ink in inks) {
            fun edge(i: Int, side: Int): P {
                val a = line[max(0, i - 1)]
                val b = line[min(PARTS, i + 1)]
                val n = hypot(b.x - a.x, b.y - a.y).let { if (it == 0.0) 1.0 else it }
                val k = i / PARTS.toDouble()
                val end = max(0.0, k * 6 - 5)
                val r = wide / 2 * ink.numbers[0] * min(1.0, k * 1.25) * sqrt(max(0.0, 1 - end * end)) * side
                return P(line[i].x - (b.y - a.y) / n * r, line[i].y + (b.x - a.x) / n * r)
            }
            show(ink.color, ink.numbers[1] * soft, List(PARTS + 1) { edge(it, 1) } + List(PARTS + 1) { edge(PARTS - it, -1) })
        }
    }

    /** Un reflet qui traverse : sa durée, la part du temps où il passe, son angle, son retard. Une encre : opacité, décalage, largeur. */
    private fun gleam(points: List<P>, t: Double, show: (String, Double, List<P>) -> Unit) {
        val turn = turn(t, d[3], d[1]) ?: return
        val c = cos(d[2])
        val s = sin(d[2])
        fun along(p: P) = p.x * c + p.y * s
        val room = inks.maxOf { abs(it.numbers[1]) + it.numbers[2] }
        val middle = mixed(points.minOf(::along) - room, points.maxOf(::along) + room, turn * turn * (3 - 2 * turn))
        for (ink in inks) {
            val from = middle + ink.numbers[1] - ink.numbers[2] / 2
            show(ink.color, ink.numbers[0], halved(halved(points) { along(it) - from }) { from + ink.numbers[2] - along(it) })
        }
    }

    /** Un éclair, d'un bout à l'autre : sa durée, la part du temps où on le voit, ses écarts, ses coudes, son retard. */
    private fun bolt(points: List<P>, t: Double, show: (String, Double, Double, List<P>) -> Unit) {
        val turn = turn(t, d[4], d[1]) ?: return
        // Il change de chemin plusieurs fois par seconde.
        val beat = (floor((t / d[0] + d[4]) * 97) % 991 + floor(t * 14) % 997).toInt()
        val a = points.first()
        val b = points.last()
        val n = hypot(b.x - a.x, b.y - a.y).let { if (it == 0.0) 1.0 else it }
        val bends = d[3].toInt()
        val line = List(bends + 1) { i ->
            val off = if (i % bends == 0) 0.0 else (loose(beat * 7 + i * 13 + 1, 0.618034) * 2 - 1) * d[2]
            P(mixed(a.x, b.x, i / bends.toDouble()) - (b.y - a.y) / n * off, mixed(a.y, b.y, i / bends.toDouble()) + (b.x - a.x) / n * off)
        }
        val power = (1 - turn * turn) * (0.7 + 0.3 * loose(beat + 3, 0.754878))
        for (ink in inks) show(ink.color, ink.numbers[0] * power, ink.numbers[1], line)
    }
}

private const val PARTS = 12

/** La part d'une forme d'un côté d'une droite : là où `side` est positif. */
private fun halved(points: List<P>, side: (P) -> Double): List<P> {
    val out = ArrayList<P>(points.size + 2)
    points.forEachIndexed { i, p ->
        val q = points[(i + 1) % points.size]
        val a = side(p)
        val b = side(q)
        if (a >= 0) out.add(p)
        if ((a >= 0) != (b >= 0)) (a / (a - b)).let { out.add(P(mixed(p.x, q.x, it), mixed(p.y, q.y, it))) }
    }
    return out
}

/** Une forme, coupée au bord d'une autre, sans creux. */
internal fun clipped(points: List<P>, edge: List<P>): List<P> {
    fun next(i: Int) = edge[(i + 1) % edge.size]
    val turn = sign(edge.indices.sumOf { edge[it].x * next(it).y - next(it).x * edge[it].y })
    var left = points
    edge.forEachIndexed { i, a ->
        val b = next(i)
        val side = { p: P -> turn * ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) }
        if (left.any { side(it) < 0 }) left = halved(left, side)
    }
    return left
}

/** Ces couches à cet instant : une couche vive y laisse la place à ce qu'elle donne à peindre. */
internal fun List<Layer>.vivid(t: Double, phase: Double, level: Double): List<Layer> {
    if (none { it.vif != null }) return this
    val time = if (t > 0) t + phase else 0.0
    val out = ArrayList<Layer>()
    for (l in this) {
        if (l.vif == null) { out.add(l); continue }
        l.vif.shapes(l.points, 'o' in l.flags, time, level) { color, alpha, width, points -> out.add(Layer(l.flags, color, alpha * l.alpha, width, points, l.life, l.axe, l.motif)) }
    }
    return out
}
