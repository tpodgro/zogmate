package com.zogmate.flame

import com.zogmate.model.Mood
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

// Les objets en vrai volume : une pipe, une sucette, une corne. Des tubes, des boules et des
// plaques, coupés en facettes que la lumière nuance une à une. Mêmes règles que `solidParts`,
// dans `skin.js` ; le catalogue les décrit (`solides`).

internal class V(val x: Double, val y: Double, val z: Double) {
    operator fun minus(o: V) = V(x - o.x, y - o.y, z - o.z)
    operator fun times(k: Double) = V(x * k, y * k, z * k)
    operator fun plus(o: V) = V(x + o.x, y + o.y, z + o.z)
    fun dot(o: V) = x * o.x + y * o.y + z * o.z
    fun cross(o: V) = V(y * o.z - z * o.y, z * o.x - x * o.z, x * o.y - y * o.x)
    val long get() = sqrt(x * x + y * y + z * z)
    fun unit() = long.let { d -> if (d == 0.0) this else V(x / d, y / d, z / d) }
}

private class Facet(val points: List<V>, val normal: V)
private class Carved(val part: SolidPart, val faces: List<Facet>)

private val SHINE = V(-0.45, -0.75, 0.55).unit()
private val GLINT = V(SHINE.x, SHINE.y, SHINE.z + 1).unit()
private val made = HashMap<String, List<Carved>>()

private fun carved(closet: Wardrobe, slot: String, n: Int) = synchronized(made) {
    made.getOrPut("$slot$n") { closet.solids(slot, n).map { Carved(it, facets(it)) } }
}

/** Un côté qui n'est pas dans l'axe `w`, pour tourner autour. */
private fun aside(w: V) = w.cross(if (abs(w.y) < 0.9) V(0.0, 1.0, 0.0) else V(1.0, 0.0, 0.0)).unit()

private fun facets(p: SolidPart): List<Facet> {
    val d = p.numbers
    // Plus c'est gros, plus il faut de facettes pour paraître rond.
    val big = when (p.kind) {
        "boule" -> maxOf(d[3], d[4], d[5])
        "tube" -> d.filterIndexed { i, _ -> i % 4 == 3 }.max()
        "tour" -> d.drop(6).filterIndexed { i, _ -> i % 2 == 1 }.max()
        else -> 0.0
    }
    val around = if (big < 5) 8 else if (big < 14) 14 else if (big < 40) 22 else 32
    val faces = mutableListOf<List<V>>()
    fun ring(c: V, u: V, v: V, r: Double) = List(around) { val a = it.toDouble() / around * TAU; c + u * (cos(a) * r) + v * (sin(a) * r) }
    // Des anneaux qui se suivent, et le côté où regarde leur dehors.
    fun strung(rings: List<List<V>>) {
        for (i in 0 until rings.lastIndex) for (j in 0 until around) {
            val k = (j + 1) % around
            faces.add(listOf(rings[i][j], rings[i][k], rings[i + 1][k], rings[i + 1][j]))
        }
    }
    when (p.kind) {
        // Des centres et leur rayon.
        "tube" -> {
            val at = List(d.size / 4) { V(d[it * 4], d[it * 4 + 1], d[it * 4 + 2]) }
            fun way(i: Int) = (at[minOf(at.lastIndex, i + 1)] - at[max(0, i - 1)]).unit()
            var u = aside(way(0))
            val rings = at.mapIndexed { i, c ->
                val w = way(i)
                u = (u - w * u.dot(w)).unit()
                ring(c, u, w.cross(u), d[i * 4 + 3])
            }
            strung(rings)
            if ('o' !in p.flags) { faces.add(rings.first().reversed()); faces.add(rings.last()) }
        }
        // Un profil qui tourne autour d'un axe : un départ, une direction, puis hauteur et rayon.
        "tour" -> {
            val from = V(d[0], d[1], d[2])
            val w = V(d[3], d[4], d[5]).unit()
            val u = aside(w)
            val v = w.cross(u)
            strung(List((d.size - 6) / 2) { ring(from + w * d[6 + it * 2], u, v, d[7 + it * 2]) })
        }
        "boule" -> {
            val co = cos(d[6] * RAD)
            val si = sin(d[6] * RAD)
            val rows = around / 2
            strung(List(rows + 1) { i ->
                val e = PI * i / rows
                List(around) { j ->
                    val h = j.toDouble() / around * TAU
                    val a = sin(e) * cos(h) * d[3]
                    val b = sin(e) * sin(h) * d[4]
                    V(d[0] + a * co - b * si, d[1] + a * si + b * co, d[2] - cos(e) * d[5])
                }
            })
        }
        // Un contour épais, entre deux profondeurs.
        "plaque" -> {
            var front = List((d.size - 2) / 2) { V(d[2 + it * 2], d[3 + it * 2], d[1]) }
            if (front.indices.sumOf { i -> val a = front[i]; val b = front[(i + 1) % front.size]; a.x * b.y - b.x * a.y } < 0) front = front.reversed()
            val rear = front.map { V(it.x, it.y, d[0]) }
            faces.add(front)
            faces.add(rear.reversed())
            for (i in front.indices) { val k = (i + 1) % front.size; faces.add(listOf(front[i], rear[i], rear[k], front[k])) }
        }
    }
    return faces.mapNotNull { points ->
        var n = V(0.0, 0.0, 0.0)
        for (i in points.indices) {
            val a = points[i]
            val b = points[(i + 1) % points.size]
            n += V((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y))
        }
        if (n.long < 1e-3) null else Facet(points, n.unit())
    }
}

private val still = Tie(Hold.Still)

internal fun solidParts(form: Form, depth: Depth, mood: Mood, now: Now, gaze: P, blink: Boolean, facing: Double): List<Stroke> {
    val closet = form.closet ?: return emptyList()
    val drawn = form.wears("bouche") - 13
    val list = listOf("bouche" to drawn, "tete" to form.wears("tete"), "parure" to form.wears("parure"), "parure" to form.wears("parure2"))
        .filter { (slot, n) -> n > 0 && (carved(closet, slot, n).isNotEmpty() || slot == "bouche" && closet.jets(n).isNotEmpty()) }
    if (list.isEmpty()) return emptyList()
    val t = now.t
    val pose = now.pose
    val loud = if (mood == Mood.Talking) now.level else 0.0
    val cry = if (mood == Mood.Talking) now.shout else 0.0
    val stage = Stage(form, now)
    val look = gaze.x * 0.24 * max(0.0, cos(facing))
    val pitch = gaze.y * 0.16 * max(0.0, cos(facing))
    val all = mutableListOf<Pair<Double, Stroke>>()
    for ((slot, n) in list) {
        val mouth = slot == "bouche"
        var ox = 0.0
        var oy = 0.0
        var oz = 0.0
        var turn = facing + look
        var closed = true
        when (slot) {
            "bouche" -> {
                if (mood == Mood.Away) continue
                var spot: P? = null
                flameFace(form, mood, now, gaze, blink, true) { at, shut -> spot = at; closed = shut }
                val at = spot ?: continue
                ox = at.x - FLAME_X
                oy = at.y + sqrt(max(0.05, 1 - ((at.y - stage.middle) / 150).pow(2))) * sin(pitch) * 150
                oz = (if (form.mouthInBeard()) stage.beard(ox / BODY, P(at.x, oy)) else stage.skin.face(at.x, oy)) * BODY
            }
            "tete" -> oy = pose.sag * 250 - loud * 5 - cry * (8 + 22 * abs(sin(t * 13))) - now.shock * 24
            else -> turn = facing
        }
        val c = cos(turn)
        val s = sin(turn)
        fun spin(v: V) = V(v.x * c + v.z * s, v.y, v.z * c - v.x * s)
        if (mouth) {
            // Un jet passe d'un bloc devant ou derrière : on n'en coupe pas le feu en deux.
            val front = spin(V(ox, 0.0, oz + 40)).z
            if ((front < 0) == (depth == Depth.Behind)) jets(closet.jets(n), t, loud + cry, { q -> spin(V(ox + q.x, oy + q.y, oz + q.z)).let { V(FLAME_X + it.x, it.y, it.z) } }) { ink, alpha, points ->
                all += front to Stroke(ink, alpha, 0.0, points, tie = still)
            }
        }
        for (made in carved(closet, slot, n)) {
            val flags = made.part.flags
            if (('r' in flags && !closed) || ('g' in flags && closed)) continue
            val drop = if ('j' in flags && !closed) 12.0 else 0.0
            val glow = 'l' in flags
            val dip = if ('p' in flags) 0.3 else 0.0
            val big = if (mouth) 1.0 else stage.wide
            val v = made.part.life ?: DoubleArray(9)
            val wave = clamp(t) * sin(t * v[3] + v[4])
            val co = cos(v[2] * wave)
            val si = sin(v[2] * wave)
            val size = 1 + v[5] * wave
            // Un tour complet, sans fin, autour de la verticale de son milieu : un globe, une lune.
            val cr = cos(v[6] * t)
            val sr = sin(v[6] * t)
            fun put(p: V): V {
                val x = v[0] + (p.x - v[0]) * cr + p.z * sr
                val z = p.z * cr - (p.x - v[0]) * sr
                val a = (x - v[0]) * size
                val b = (p.y - v[1]) * size
                val q = spin(V(ox + (v[0] + a * co - b * si + v[7] * wave) * big, oy + v[1] + a * si + b * co + v[8] * wave + drop, oz + z * (if (mouth) size else big)))
                return V(FLAME_X + q.x, q.y + q.z * dip, q.z)
            }
            fun push(points: List<P>, z: Double, ink: Int, alpha: Double = 1.0, width: Double = 0.0, seam: Boolean = false, closing: Boolean = true) {
                if ((z < 0) == (depth == Depth.Behind)) all += z to Stroke(ink, alpha, width, points, closed = closing, tie = still, seam = seam)
            }
            val d = made.part.numbers
            val color = made.part.color
            if (made.part.kind == "bulle") {
                // Une bulle se voit toujours de face : un voile, un liseré, un reflet.
                val m = put(V(d[0], d[1], d[2]))
                val r = d[3]
                fun disc(a: Double, b: Double, q: Double) = List(20) { P(a + cos(it / 20.0 * TAU) * q, b + sin(it / 20.0 * TAU) * q) }
                push(disc(m.x, m.y, r), m.z, color, 0.35)
                push(disc(m.x, m.y, r), m.z + 0.01, 0xe6f8ff, 0.9, 1.8)
                push(disc(m.x - r * 0.35, m.y - r * 0.4, r * 0.26), m.z + 0.02, 0xffffff, 0.95)
                push(disc(m.x + r * 0.4, m.y + r * 0.42, r * 0.12), m.z + 0.02, 0xffffff, 0.6)
                continue
            }
            if (made.part.kind == "gomme") {
                val lip = put(V(d[0], d[1], d[2]))
                val middle = put(V(d[3], d[4], d[5]))
                var i = 0
                gumShapes(P(lip.x, lip.y), P(middle.x, middle.y), d[6], now.gum, mood == Mood.Talking, t) { points, ink, alpha, width ->
                    push(points, middle.z + i++ * 0.01, ink, alpha, width, closing = width == 0.0)
                }
                continue
            }
            if (made.part.kind == "trait") {
                // Un trait posé sur une boule : on n'en voit que ce qui est de ce côté.
                val far = put(V(d[1], d[2], d[3])).z
                var run = mutableListOf<V>()
                fun end() {
                    if (run.size > 1) push(run.map { P(it.x, it.y) }, run.maxOf { it.z } + 6, color, width = d[0], closing = false)
                    run = mutableListOf()
                }
                for (i in 4 until d.size - 2 step 3) { val p = put(V(d[i], d[i + 1], d[i + 2])); if (p.z >= far) run.add(p) else end() }
                end()
                continue
            }
            for (f in made.faces) {
                val m = f.normal
                val mx = m.x * cr + m.z * sr
                val a = spin(V(mx * co - m.y * si, mx * si + m.y * co, m.z * cr - m.x * sr))
                if (a.z - a.y * dip <= 0) continue
                val on = f.points.map(::put)
                val z = on.sumOf { it.z } / on.size
                if ((z < 0) != (depth == Depth.Behind)) continue
                val lit = 0.56 + 0.56 * max(0.0, a.dot(SHINE)) + 0.1 * (1 - a.z)
                val shiny = max(0.0, a.dot(GLINT)).pow(26) * made.part.gloss
                var ink = color
                if (!glow) {
                    ink = if (lit < 1) blend(0, color, lit) else blend(color, 0xffffff, (lit - 1) * 1.2)
                    if (shiny > 0.01) ink = blend(ink, 0xffffff, shiny)
                }
                push(on.map { P(it.x, it.y) }, z, ink, seam = true)
            }
        }
    }
    return all.sortedBy { it.first }.map { it.second }
}
