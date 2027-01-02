package com.zogmate.flame

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan

// Le corps d'une flamme. Même géométrie que `flame.rs` et `lobby.js` : une identité
// donne la même flamme partout. Repère de 400 de côté.

data class P(val x: Double, val y: Double)

internal const val BASE = 368.0
internal const val MIDDLE = 199.0
internal const val RAD = PI / 180
internal const val TAU = PI * 2
internal fun mixed(a: Double, b: Double, k: Double) = a + (b - a) * k
internal fun clamp(x: Double, a: Double = 0.0, b: Double = 1.0) = max(a, min(b, x))
internal fun rgb(hex: String) = hex.removePrefix("#").let { h ->
    (if (h.length == 3) h.map { "$it$it" }.joinToString("") else h.take(6)).toInt(16)
}

internal fun blend(a: Int, b: Int, k: Double): Int {
    val f = clamp(k)
    return intArrayOf(16, 8, 0).fold(0) { n, at ->
        val v = (a shr at) and 255
        val w = (b shr at) and 255
        n or (Math.round(v + (w - v) * f).toInt() shl at)
    }
}

/** Les familles, dans l'ordre où elles voyagent. Trois places sans objet portent la couleur de la barbe. */
val SLOTS = listOf(
    "yeux", "bouche", "lunettes", "tete", "parure", "outil", "meches", "matiere", "barbe", "coupe", "", "", "", "tatouage", "maquillage",
)
const val BEARD_COLOR = 10

/** Après les familles, une seconde place : une autre parure, l'outil de l'autre main, le tatouage du dos. */
val SECOND = mapOf("parure" to 15, "outil" to 16, "tatouage" to 17)
private val SECOND_NAMES = mapOf("parure" to "parure2", "outil" to "outil2", "tatouage" to "dos")

/** La famille des objets d'une place, ou -1 si aucun objet ne s'y met. */
fun familyAt(place: Int): Int =
    if (place in SLOTS.indices) place.takeIf { SLOTS[it].isNotEmpty() } ?: -1 else SECOND.entries.find { it.value == place }?.let { SLOTS.indexOf(it.key) } ?: -1

/** Une tenue telle qu'un serveur d'avant le protocole 48 l'accepte. */
fun olderSkin(skin: List<Int>) = skin.take(SLOTS.size).dropLastWhile { it == 0 }

/** Mèches `[x, y du bout, angle, demi-ouverture, rayon]`, creux entre elles, largeur. */
private class Hair(val wide: Double, val locks: List<DoubleArray>, val dips: List<P>)

private fun lock(vararg v: Int) = DoubleArray(5) { v[it].toDouble() }
private fun dip(x: Int, y: Int) = P(x.toDouble(), y.toDouble())
private val HAIRS = listOf(
    Hair(1.0, listOf(lock(170, 27, -35, 30, 11), lock(278, 61, -10, 28, 13)), listOf(dip(244, 88))),
    Hair(1.0, listOf(lock(112, 66, -34, 22, 11), lock(212, 2, 12, 20, 12), lock(300, 88, 34, 24, 11)), listOf(dip(148, 112), dip(262, 116))),
    Hair(1.02, listOf(lock(112, 98, -30, 26, 10), lock(262, 26, 62, 24, 12)), listOf(dip(138, 122))),
    Hair(0.95, listOf(lock(186, -14, -22, 17, 11)), emptyList()),
    Hair(1.03, listOf(lock(84, 108, -34, 24, 10), lock(150, 24, -26, 20, 12), lock(236, 62, -8, 24, 12), lock(312, 102, 26, 24, 10)), listOf(dip(110, 134), dip(204, 110), dip(282, 124))),
    Hair(1.0, listOf(lock(122, 10, -36, 21, 12), lock(284, 46, 30, 24, 12)), listOf(dip(214, 122))),
    Hair(1.0, listOf(lock(104, 42, -66, 22, 12), lock(218, 58, -52, 22, 12), lock(300, 98, -34, 24, 11)), listOf(dip(190, 96), dip(276, 122))),
    Hair(1.05, listOf(lock(74, 130, -42, 24, 9), lock(122, 72, -30, 22, 11), lock(192, -4, -16, 19, 12), lock(266, 48, 8, 22, 12), lock(326, 114, 36, 24, 10)), listOf(dip(98, 146), dip(154, 110), dip(238, 98), dip(300, 136))),
    Hair(0.88, listOf(lock(212, -22, 24, 16, 10), lock(270, 96, 28, 26, 10)), listOf(dip(250, 116))),
    Hair(1.08, listOf(lock(140, 60, -38, 28, 13), lock(244, 84, 20, 30, 12)), listOf(dip(204, 110))),
)

val SHAPE_NAMES = listOf("Trident", "Vague", "Goutte", "Couronne", "Fourche", "Balayée", "Brasier", "Bougie", "Braise")

/** Ceux qu'une identité peut donner d'office : les plus gais. */
private val GIVEN = intArrayOf(1, 2, 3, 4, 5, 7, 9, 10, 1, 7)

/** Ce qui ne change pas chez quelqu'un. */
class Form(
    val wide: Double,
    val mirror: Boolean,
    val phase: Double,
    internal val locks: List<DoubleArray>,
    internal val dips: List<P>,
    val face: Int,
    val worn: Map<String, Int>,
    /** Couleur choisie pour la barbe, ou rien. */
    val beard: Int?,
    val closet: Wardrobe?,
) {
    /** Sa peau au repos, mesurée la première fois qu'on la voit en volume. */
    internal val hull by lazy { hullOf(this) }

    fun wears(slot: String) = if (closet == null) 0 else worn[slot] ?: 0
}

/** Une pose par humeur : mèche la plus haute, les autres, retombées, tassement, repos. */
data class Pose(val tall: Double, val others: Double, val fold: Double, val sag: Double, val lively: Double) {
    companion object {
        val CALM = Pose(1.0, 1.0, 0.0, 0.0, 1.0)
        val MUTE = Pose(0.8, 0.66, 0.05, 0.02, 0.7)
        val DEAF = Pose(0.62, 0.62, 1.0, 0.03, 0.3)
        val AWAY = Pose(0.42, 0.0, 0.9, 0.13, 0.5)
    }
}

/**
 * L'instant : `t` en secondes (0 : immobile), `level` la voix de 0 à 1, `life` ce qui en est
 * allumé. `lean` penche les mèches, `shock` les hérisse.
 */
data class Now(
    val t: Double = 0.0, val level: Double = 0.0, val pose: Pose = Pose.CALM, val shout: Double = 0.0,
    val life: Double = 1.0, val lean: Double = 0.0, val shock: Double = 0.0,
    /** Sa bulle de chewing-gum, si quelqu'un la suit. */
    val gum: Gum? = null,
)

/** `choice` : silhouette et visage, quatre bits chacun, zéro sans choix. */
fun flameForm(key: String, choice: Int, skin: List<Int>, closet: Wardrobe?): Form {
    var h = 2166136261u
    key.codePoints().forEach { h = (h xor it.toUInt()) * 16777619u }
    fun next(): Double {
        h = (h xor (h shr 15)) * 2246822519u
        h = h xor (h shr 13)
        return h.toDouble() / 4294967296.0
    }
    next()
    val shape = choice and 15
    val wanted = choice shr 4
    val hair = HAIRS[if (shape in 1 until HAIRS.size) shape else 1 + floor(next() * 9).toInt() % 9]
    fun around(v: Double, by: Double) = v + (next() - 0.5) * by
    var wide = hair.wide * (1 + (next() - 0.5) * 0.05)
    val mirror = next() < 0.5
    val phase = next() * TAU
    var locks = hair.locks.map { (x, y, a, o, r) -> doubleArrayOf(around(x, 14.0), around(y, 20.0), around(a, 12.0), o, r) }
    var dips = hair.dips.map { P(around(it.x, 6.0), around(it.y, 10.0)) }
    val face = if (wanted in 1..FACES.size) wanted else GIVEN[floor(next() * GIVEN.size).toInt() % GIVEN.size]

    val worn = if (closet == null) mutableMapOf() else SLOTS.mapIndexed { i, slot ->
        slot to (skin.getOrNull(i)?.takeIf { it in 1..slotSize(slot, closet) } ?: 0)
    }.toMap().toMutableMap()
    if (closet != null) {
        for ((slot, place) in SECOND) {
            val n = skin.getOrNull(place) ?: 0
            worn[SECOND_NAMES.getValue(slot)] = if (n in 1..slotSize(slot, closet) && closet.pairs(slot, worn[slot] ?: 0, n)) n else 0
        }
        closet.cutting(worn["coupe"] ?: 0)?.let { wide = it.wide; locks = it.locks; dips = it.dips }
        withLocks(locks, dips, worn["meches"] ?: 0).let { locks = it.first; dips = it.second }
        if ((worn["tete"] ?: 0) in closet.covering) {
            // Un chapeau qui couvre la tête range les mèches dessous, au ras du crâne.
            locks = locks.map { it.copyOf().also { l -> l[1] = max(l[1], skull(l[0])) } }
            dips = dips.map { P(it.x, max(it.y, skull(it.x) + 8)) }
        }
    }
    val own = (0..2).map { skin.getOrNull(BEARD_COLOR + it)?.coerceIn(0, 255) ?: 0 }
    val beard = if (own.any { it > 0 }) (own[0] shl 16) or (own[1] shl 8) or own[2] else null
    return Form(wide, mirror, phase, locks, dips, face, worn, beard, closet)
}

private fun slotSize(slot: String, closet: Wardrobe) = when (slot) {
    "yeux" -> 18 + closet.count(slot)
    "bouche" -> 13 + closet.count(slot)
    "meches" -> 5
    else -> closet.count(slot)
}

private fun skull(x: Double) = 122 + 94 * (1 - sqrt(1 - clamp(abs(x - MIDDLE) / 143, 0.0, 0.96).pow(2)))

/** Le même caractère de silhouette, avec le nombre de mèches voulu. */
private fun withLocks(locks: List<DoubleArray>, dips: List<P>, n: Int): Pair<List<DoubleArray>, List<P>> {
    if (n == 0 || n == locks.size) return locks to dips
    val last = locks.lastIndex
    fun at(x: Double): DoubleArray {
        fun out(l: DoubleArray, far: Double) = doubleArrayOf(l[1] + far * 0.9, l[2] + clamp((x - l[0]) * 0.4, -34.0, 34.0), l[4])
        if (x <= locks[0][0]) return out(locks[0], locks[0][0] - x)
        if (x >= locks[last][0]) return out(locks[last], x - locks[last][0])
        val i = locks.indexOfFirst { it[0] > x }
        val a = locks[i - 1]
        val b = locks[i]
        val k = (x - a[0]) / (b[0] - a[0])
        return doubleArrayOf(mixed(a[1], b[1], k), mixed(a[2], b[2], k), mixed(a[4], b[4], k))
    }
    val (from, to, open) = listOf(
        Triple(0.0, 0.0, 17.0), Triple(132.0, 274.0, 26.0), Triple(106.0, 302.0, 22.0),
        Triple(84.0, 314.0, 21.0), Triple(72.0, 328.0, 21.0),
    )[n.coerceIn(1, 5) - 1]
    val made = if (n == 1) {
        val top = locks.minBy { it[1] }
        listOf(doubleArrayOf(mixed(top[0], MIDDLE, 0.55), min(20.0, top[1]) - 8, clamp(top[2], -26.0, 26.0), open, top[4]))
    } else {
        List(n) { i ->
            val x = mixed(from, to, i / (n - 1.0))
            val (y, a, r) = at(x)
            doubleArrayOf(x, clamp(y + (if (i % 2 == n % 2) 0.0 else 12.0), -20.0, 126.0), clamp(a, -60.0, 60.0), open, r)
        }
    }
    return made to made.drop(1).mapIndexed { i, b ->
        P((made[i][0] + b[0]) / 2, clamp(max(made[i][1], b[1]) + 40, 94.0, 142.0))
    }
}


/** Un contour : un départ, puis des courbes de trois points. */
class Curve(val from: P, val steps: List<Triple<P, P, P>>)

internal class Tip(
    val x: Double, val y: Double, val a: Double, val o: Double, val r: Double,
    val s: Double, val h: Double, val tall: Double, val f: Double, val q: Double,
)

/** L'onde qui monte de la base vers les pointes : lente au repos, rapide avec la voix. */
private fun swell(form: Form, now: Now, y: Double, q: Double) = clamp(now.t) * (
    now.pose.lively * (0.62 * sin(now.t * 2.3 + y * 0.017 + q + form.phase) + 0.38 * sin(now.t * 3.7 + y * 0.029 + q * 1.7)) +
        (now.level + now.shout * 0.45) * 1.25 * sin(now.t * 9.4 + y * 0.024 + q * 1.3 + form.phase)
    )

/** La demi-largeur du corps, à gauche puis à droite de x = 200. */
internal fun flameSides(form: Form, now: Now, solid: Boolean = false): Pair<Double, Double> {
    val g = form.wide * (1 + now.pose.sag * 0.4)
    if (solid) return 146 * g to 146 * g
    val y = 232 + now.pose.sag * 120
    return 200 - MIDDLE + 143 * g - 3 * swell(form, now, y, 0.0) to MIDDLE - 200 + 143 * g + 3 * swell(form, now, y, 3.0)
}

/** Ce qui porte le corps : ses mèches, le haut du crâne et la largeur du moment. */
internal class Bones(val tips: List<Tip>, val roof: Double, val wide: Double)

/** Le corps, puis les flammèches qui s'en détachent quand on parle fort. */
fun flameCurves(form: Form, now: Now): List<Curve> = flameBody(form, now).first

internal fun flameBody(form: Form, now: Now): Pair<List<Curve>, Bones> {
    val t = now.t
    val pose = now.pose
    val l = now.level + now.shout * 0.45
    val shock = now.shock + now.shout * (0.55 + 0.35 * sin(t * 21))
    val on = clamp(t)
    val v = clamp(now.life)
    val body = 1 - (1 - clamp(v / 0.62)).pow(2)
    val lean = now.lean
    val wake = on * pose.lively
    fun wave(y: Double, q: Double) = swell(form, now, y, q)
    val y0 = mixed(352.0, 232 + pose.sag * 120, body)
    val roof = mixed(346.0, 128 + pose.sag * 330, body)
    val g = form.wide * mixed(0.42, 1.0, body) * (1 + pose.sag * 0.4)
    val left = P(MIDDLE - 143 * g + wave(y0, 0.0) * 3, y0 + 4 + wave(y0, 2.0) * 4)
    val right = P(MIDDLE + 143 * g + wave(y0, 3.0) * 3, y0 - 6 + wave(y0, 5.0) * 4)
    fun high(y: Double, h: Double) = roof - (128 - y) * h * body
    // Sans mèche, le dessus du corps est un dôme : hauteur et pente à cet endroit.
    fun dome(x: Double): P {
        val e = clamp((x - MIDDLE) / (143 * g), -0.96, 0.96)
        return P((1 - sqrt(1 - e * e)) * (y0 - roof) * 0.9, asin(e) * (y0 - roof) / max(60.0, 143 * g) / RAD * 0.8)
    }
    val top = form.locks.indices.minBy { form.locks[it][1] }
    val tips = form.locks.mapIndexed { i, (x, y, a, o, r) ->
        val side = (x - MIDDLE) / 143
        val q = form.phase + i * 2.4
        val beat = 1.05 + 0.17 * ((i * 5 + 3) % 4)
        val f = (t / beat + i * 0.37 + form.phase) % 1
        // Chaque mèche a son rythme : elle grimpe, lâche une flammèche, retombe.
        val rise = if (f < 0.6) sin(f / 0.6 * PI / 2) else cos((f - 0.6) / 0.4 * PI / 2)
        val reach = min(1.0, 100 / max(1.0, 128 - y))
        val breath = wake * (0.09 * sin(t * 1.9 + q) + 0.06 * sin(t * 3.1 + q * 2.1)) +
            on * l * reach * (0.12 + 0.62 * rise * (0.55 + 0.45 * sin(t * 4.3 + q).pow(2)))
        val grown = clamp((v - 0.42 - i * 0.06) / 0.42)
        val h = max(0.0, ((if (i == top) pose.tall else pose.others) + breath * mixed(0.5, 1.0, pose.lively) + shock * 0.4) * grown)
        val tall = max(0.0, (128 - y) * h)
        val s = clamp(h * 1.55)
        val b = wave(y, i * 2.1)
        val px = MIDDLE + (x - MIDDLE) * g * mixed(0.84, 1.0, s) + b * (4 + tall * 0.105) * mixed(0.4, 1.0, s) +
            lean * tall * 0.6 + pose.fold * s * side * 26 + shock * side * 34
        val z = dome(px)
        val fall = if (side == 0.0) 0.4 else side
        Tip(
            px, high(y, h) + pose.fold * s * abs(side) * 14 + z.x * (1 - s),
            mixed(z.y, a + wave(y - 60, i * 2.1) * (13 + l * 9) + lean * 30 + pose.fold * fall * 70, s),
            mixed(86.0, o, s), r * mixed(0.6, 1.0, s), s, h, tall, f, q,
        )
    }
    class Dip(val x: Double, val y: Double, val s: Double, val slope: Double)
    val dips = form.dips.mapIndexed { i, p ->
        val a = tips[i]
        val b = tips[i + 1]
        val s = min(a.s, b.s)
        val x = MIDDLE + (p.x - MIDDLE) * g * mixed(0.84, 1.0, s) + wave(p.y, i * 2.1 + 1) * (5 + l * 5) + lean * 8
        val z = dome(x)
        Dip(
            clamp(x, min(a.x, b.x) + 6, max(a.x, b.x) - 6),
            z.x * (1 - s) + max(
                high(p.y, min(1.05, (a.h + b.h) / 2)) + l * 20 * on + wave(p.y, i + 4.0) * 4,
                max(a.y - dome(a.x).x * (1 - a.s), b.y - dome(b.x).x * (1 - b.s)) + 16 * s,
            ),
            s, z.y * RAD,
        )
    }
    fun dir(x: Double, y: Double): P {
        val d = hypot(x, y).let { if (it == 0.0) 1.0 else it }
        return P(x / d, y / d)
    }
    fun half(a: P, b: P) = P((a.x + b.x) / 2, (a.y + b.y) / 2)
    val steps = mutableListOf<Triple<P, P, P>>()
    // Un bord : une courbe coupée en deux, dont le milieu suit l'onde.
    fun edge(p0: P, a: P, b: P, to: P, q: Double) {
        val d = hypot(to.x - p0.x, to.y - p0.y)
        val p1 = P(p0.x + a.x * d * 0.45, p0.y + a.y * d * 0.45)
        val p2 = P(to.x - b.x * d * 0.42, to.y - b.y * d * 0.42)
        val m1 = half(p0, p1)
        val m = half(p1, p2)
        val m3 = half(p2, to)
        val q1 = half(m1, m)
        val q2 = half(m, m3)
        val mid = half(q1, q2)
        val z = dir(q2.x - q1.x, q2.y - q1.y)
        val by = min(8.0, d * 0.05) * wave(mid.y, q)
        val turn = wave(mid.y + 50, q) * 0.09 * clamp(d / 60)
        val nx = -z.y * by
        val ny = z.x * by
        fun bend(r: P, s: Int): P {
            val w = s * turn * hypot(r.x - mid.x, r.y - mid.y)
            return P(r.x + nx - z.y * w, r.y + ny + z.x * w)
        }
        steps.add(Triple(m1, bend(q1, -1), P(mid.x + nx, mid.y + ny)))
        steps.add(Triple(bend(q2, 1), m3, to))
    }
    val foot = P(MIDDLE - 3, BASE)
    steps.add(Triple(P(MIDDLE - 3 - 86 * g, BASE), P(left.x, mixed(BASE, left.y, 0.42)), left))
    var from = left
    var along = P(0.0, -1.0)
    tips.forEachIndexed { i, m ->
        fun u(a: Double) = P(sin(a * RAD), -cos(a * RAD))
        val u1 = u(m.a + m.o)
        val u2 = u(m.a - m.o)
        val a1 = P(m.x - cos((m.a + m.o) * RAD) * m.r, m.y + m.r - sin((m.a + m.o) * RAD) * m.r)
        val a2 = P(m.x + cos((m.a - m.o) * RAD) * m.r, m.y + m.r + sin((m.a - m.o) * RAD) * m.r)
        val q = m.r * 4 / 3 * tan((180 - 2 * m.o) / 4 * RAD)
        val n = dips.getOrNull(i)
        edge(from, along, u1, a1, i * 2.1)
        steps.add(Triple(P(a1.x + u1.x * q, a1.y + u1.y * q), P(a2.x + u2.x * q, a2.y + u2.y * q), a2))
        val into = if (n != null) dir(mixed(cos(n.slope), 0.28, n.s), mixed(sin(n.slope), 0.96, n.s)) else P(0.0, 1.0)
        edge(a2, P(-u2.x, -u2.y), into, if (n != null) P(n.x, n.y) else right, i * 2.1 + 0.8)
        if (n != null) {
            from = P(n.x, n.y)
            along = dir(mixed(cos(n.slope), 0.62, n.s), mixed(sin(n.slope), -0.78, n.s))
        }
    }
    steps.add(Triple(P(right.x, mixed(right.y, BASE, 0.6)), P(MIDDLE - 3 + 88 * g, BASE), foot))
    val out = mutableListOf(Curve(foot, steps))
    // Flammèches : le bout se détache, monte et s'éteint.
    val strong = clamp((l - 0.42) * 2.4) * on * v
    if (strong > 0.02 || (v < 1 && v > 0.55)) tips.forEachIndexed { i, m ->
        if ((m.tall < 34 && v == 1.0) || m.f < 0.5) return@forEachIndexed
        val a = (m.f - 0.5) / 0.5
        val c = (form.locks[i][0] - MIDDLE) / 143
        val s = sin(min(1.0, a * 4) * PI / 2) * (1 - a).pow(0.8) * (15 + min(14.0, m.tall * 0.1)) * max(strong, if (v < 1) 0.7 else 0.0)
        if (s < 1) return@forEachIndexed
        val x = m.x + sin(m.a * RAD) * 10 + sin(a * 6 + m.q) * 10 * a + c * a * 16 + lean * 40 * a
        val y = m.y + 8 - a * 92
        val w = wave(y, i.toDouble()) * s * 0.35
        out.add(
            Curve(
                P(x + w, y - s * 2),
                listOf(
                    Triple(P(x + s * 0.2 + w * 0.6, y - s * 1.05), P(x + s * 0.95, y - s * 0.6), P(x + s * 0.95, y + s * 0.1)),
                    Triple(P(x + s * 0.95, y + s * 0.7), P(x + s * 0.5, y + s), P(x, y + s)),
                    Triple(P(x - s * 0.5, y + s), P(x - s * 0.95, y + s * 0.7), P(x - s * 0.95, y + s * 0.1)),
                    Triple(P(x - s * 0.95, y - s * 0.6), P(x - s * 0.2 + w * 0.6, y - s * 1.05), P(x + w, y - s * 2)),
                ),
            ),
        )
    }
    val bones = Bones(tips, roof, g)
    if (!form.mirror) return out to bones
    fun flip(p: P) = P(398 - p.x, p.y)
    return out.map { c -> Curve(flip(c.from), c.steps.map { Triple(flip(it.first), flip(it.second), flip(it.third)) }) } to bones
}
