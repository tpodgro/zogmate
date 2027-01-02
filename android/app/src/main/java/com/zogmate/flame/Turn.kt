package com.zogmate.flame

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round
import kotlin.math.sign
import kotlin.math.sin
import kotlin.math.sqrt

// Où va chaque dessin quand une flamme en volume tourne : dans sa peau, sur son dos, dans sa
// main. Mêmes règles que `scene.js`. Le rayon du corps vaut 1, y monte et z vient vers nous.

internal const val BODY = 143.0
internal const val FLAME_X = 199.0

/** Le corps et les mèches en volume, comme `flamme.glsl` les attend. */
internal class Volume(
    val tips: FloatArray, val bends: FloatArray, val roots: FloatArray, val count: Int, val body: DoubleArray,
    val floor: Double, val yaw: Double, val middle: Double, val around: DoubleArray,
)

internal fun flameVolume(form: Form, now: Now, gaze: P = P(0.0, 0.0), back: Boolean = false, spin: Double = 0.0): Volume {
    val bones = flameBody(form, now).second
    val tall = BASE - bones.roof
    val middle = bones.roof + tall * 0.4917
    val wide = bones.wide
    val mirror = if (form.mirror) -1 else 1
    val facing = spin + (if (back) PI else 0.0)
    val yaw = facing + gaze.x * 0.24 * max(0.0, cos(facing))
    val c = cos(yaw)
    val s = sin(yaw)
    val count = min(5, bones.tips.size)
    val thick = doubleArrayOf(0.84, 0.84, 0.6, 0.45, 0.39, 0.35)[count]
    val floor = (middle - BASE) / BODY
    val tips = FloatArray(20)
    val bends = FloatArray(20)
    val roots = FloatArray(20)
    val around = doubleArrayOf(-1.2, floor - 0.05, 1.2, 1.0)
    fun FloatArray.put(i: Int, x: Double, y: Double, z: Double, w: Double) {
        this[i * 4] = (x * c + z * s).toFloat(); this[i * 4 + 1] = y.toFloat(); this[i * 4 + 2] = (z * c - x * s).toFloat(); this[i * 4 + 3] = w.toFloat()
    }
    bones.tips.take(5).forEachIndexed { i, m ->
        // Une mèche sur deux part un peu en arrière.
        val z = if (count == 1) 0.0 else if (i % 2 == 1) -0.22 else 0.2
        val a = (m.x - FLAME_X) / BODY * mirror
        val b = (middle - m.y) / BODY
        val si = sin(m.a * RAD * mirror)
        val co = cos(m.a * RAD * mirror)
        val rx = a * 0.66
        val ry = min(0.3, b * 0.3)
        val long = hypot(a - rx, b - ry)
        val tx = a - si * 0.07
        val ty = b - co * 0.085
        tips.put(i, tx, ty, z * 1.3, 0.085 * m.s)
        bends.put(i, tx - si * long * 0.42, ty - co * long * 0.42, z, thick * wide * (0.35 + 0.65 * m.s))
        roots.put(i, rx, ry, z * 0.7, m.s)
        val far = abs(tips[i * 4].toDouble()) + 0.3
        around[0] = min(around[0], -far); around[2] = max(around[2], far); around[3] = max(around[3], b + 0.2)
    }
    val body = doubleArrayOf(wide, tall * (if (count > 1) 0.44 else 0.5) / BODY, 0.94 * wide)
    return Volume(tips, bends, roots, count, body, floor + 0.02, yaw, middle, around)
}

private const val ROWS = 40
private const val COLS = 16

/** Une hauteur de la peau : où elle commence et finit, et sa profondeur devant puis derrière. */
internal class Row(val mid: Double, val half: Double, val front: DoubleArray, val rear: DoubleArray)
/** `foot` : son bord du bas, de la hauteur la plus large au pied : milieu, demi-largeur, hauteur. */
internal class Hull(
    val rows: List<Row>, val soft: List<Row>, val low: Double, val high: Double, val wide: Double, val tall: Double, val foot: List<V>,
)

/** La peau d'une flamme au repos : la même surface que `flamme.glsl`. */
internal fun hullOf(form: Form): Hull {
    val rest = Now(0.0)
    val v = flameVolume(form, rest)
    val (bx, by, bz) = v.body
    fun smin(a: Double, b: Double, k: Double) = (max(k - abs(a - b), 0.0) / k).let { h -> min(a, b) - h * h * k * 0.25 }
    class Lock(val a: V, val m: V, val n: V, val l: V, val r0: Double, val r1: Double) { val ll = l.dot(l) }
    fun FloatArray.at(i: Int) = V(this[i * 4].toDouble(), this[i * 4 + 1].toDouble(), this[i * 4 + 2].toDouble())
    val locks = (0 until v.count).filter { v.roots[it * 4 + 3] >= 0.02f }.map { i ->
        val a = v.roots.at(i)
        val b = v.bends.at(i)
        val c = v.tips.at(i)
        val m = b - a
        Lock(a, m, c - b - m, c - a, v.bends[i * 4 + 3].toDouble(), v.tips[i * 4 + 3].toDouble())
    }
    fun lock(o: Lock, x: Double, y: Double, z: Double): Double {
        val qx = x - o.a.x
        val qy = y - o.a.y
        val qz = z - o.a.z
        var t = clamp((qx * o.l.x + qy * o.l.y + qz * o.l.z) / o.ll)
        var ex = 0.0
        var ey = 0.0
        var ez = 0.0
        for (i in 0 until 4) {
            ex = 2 * o.m.x * t + o.n.x * t * t - qx
            ey = 2 * o.m.y * t + o.n.y * t * t - qy
            ez = 2 * o.m.z * t + o.n.z * t * t - qz
            if (i == 3) break
            val dx = 2 * (o.m.x + o.n.x * t)
            val dy = 2 * (o.m.y + o.n.y * t)
            val dz = 2 * (o.m.z + o.n.z * t)
            t = clamp(t - (ex * dx + ey * dy + ez * dz) / (dx * dx + dy * dy + dz * dz + abs(2 * (ex * o.n.x + ey * o.n.y + ez * o.n.z)) + 1e-4))
        }
        val s = 1 - t * t
        return (sqrt(ex * ex + ey * ey + ez * ez) - o.r1 - (o.r0 - o.r1) * s * mixed(s, 1.0, 0.35)) * 0.8
    }
    fun len(x: Double, y: Double, z: Double) = sqrt(x * x + y * y + z * z)
    fun map(x: Double, y: Double, z: Double): Double {
        val k0 = len(x / bx, y / by, z / bz)
        val k1 = len(x / (bx * bx), y / (by * by), z / (bz * bz))
        var d = k0 * (k0 - 1) / max(k1, 1e-3)
        for (o in locks) d = smin(d, lock(o, x, y, z), 0.24)
        val f = v.floor - y
        val h = max(0.22 - abs(d - f), 0.0) / 0.22
        return max(d, f) + h * h * 0.055
    }
    // Un rayon, de face ou de dos : la profondeur de la peau, ou rien s'il passe à côté.
    fun ray(x: Double, y: Double, way: Int): Double? {
        var z = 1.4
        for (i in 0 until 28) {
            if (z <= -1.2) break
            val d = map(x, y, z * way)
            if (d < 0.008) return z * way
            z -= d
        }
        return null
    }
    val low = v.floor + 0.012
    val high = v.around[3] - 0.16
    fun angle(i: Int) = sin((i / COLS.toDouble() - 0.5) * PI)
    fun edge(from: Double, y: Double): Double? {
        val step = -sign(from) * 0.08
        var x = from
        while (abs(x) <= abs(from) + 0.01 && ray(x, y, 1) == null) x += step
        if (abs(x) > abs(from) + 0.01) return null
        var out = x - step
        repeat(5) { val half = (x + out) / 2; if (ray(half, y, 1) == null) out = half else x = half }
        return x
    }
    val rows = mutableListOf<Row>()
    for (j in 0..ROWS) {
        val y = mixed(low, high, j / ROWS.toDouble())
        val west = edge(v.around[0], y)
        val east = edge(v.around[2], y)
        if (west == null || east == null) {
            rows += rows.lastOrNull() ?: Row(0.0, 0.01, DoubleArray(COLS + 1), DoubleArray(COLS + 1))
            continue
        }
        val mid = (west + east) / 2
        val half = max(0.01, (east - west) / 2)
        fun at(way: Int) = DoubleArray(COLS + 1) { ray(mid + half * 0.998 * angle(it), y, way) ?: 0.0 }
        val front = at(1)
        val rear = at(-1)
        // Sur les côtés, le devant rejoint le dos : aucun joint ne s'ouvre entre un motif et sa suite.
        for (i in intArrayOf(0, COLS)) {
            front[i] = (front[i] + rear[i]) / 2
            rear[i] = front[i]
        }
        rows += Row(mid, half, front, rear)
    }
    // Tout en bas, le pied s'arrondit et un rayon passe à côté : il n'y a plus de peau.
    val bare = rows.indexOfFirst { it.half > 0.01 }
    val foot = if (bare < 0) emptyList() else {
        var widest = bare
        for (j in bare..ROWS / 2) if (rows[j].half >= rows[widest].half) widest = j
        (widest downTo bare).map { V(rows[it].mid, rows[it].half, mixed(low, high, it / ROWS.toDouble())) }
    }
    // Un dessin du visage garde sa forme sur les côtés et sous la bouche : la même peau, aux
    // pentes adoucies. Seuls ses bords s'en écartent, et la vue les arrête à ceux de la flamme.
    val roof = flameBody(form, rest).second.roof
    val level = clamp(((roof + (BASE - roof) * 0.4917 - 292) / BODY - low) / (high - low)) * ROWS
    val soft = rows.mapIndexed { j, r ->
        fun eased(z: DoubleArray, way: Int): DoubleArray {
            val out = DoubleArray(z.size) { z[it] * way }
            if (j < level) {
                val j0 = floor(level).toInt()
                val k = level - j0
                fun of(row: Row) = if (way > 0) row.front else row.rear
                val a = of(rows[j0])
                val b = of(rows[min(ROWS, j0 + 1)])
                for (i in out.indices) out[i] = mixed(mixed(a[i], b[i], k) * way, out[i], 0.15)
            }
            for (side in intArrayOf(1, -1)) {
                var i = COLS / 2 + side
                while (i in 0..COLS) {
                    out[i] = max(out[i], out[i - side] - 1.15 * r.half * abs(angle(i) - angle(i - side)))
                    i += side
                }
            }
            return DoubleArray(out.size) { out[it] * way }
        }
        Row(r.mid, r.half, eased(r.front, 1), eased(r.rear, -1))
    }
    return Hull(rows, soft, low, high, bx, by, foot)
}

/** Une forme placée. `open` : un trait coupé, qu'on ne referme pas ; `faded` : ce qu'elle a d'effacé. */
internal class Placed(val points: List<P>, val open: Boolean = false, val faded: Double = 0.0)

/** Ce que s'efface une forme vue par la tranche, au bord de la flamme : il n'en resterait qu'un filet. */
private fun fading(shown: Double) = 1 - clamp((shown - 0.012) / 0.05)

/** `from`, ses points avant de tourner. Large à l'origine, et vue par la tranche : elle s'efface. */
private fun thinned(points: List<P>, from: List<P>): Double {
    fun across(all: List<P>) = all.maxOf { it.x } - all.minOf { it.x }
    val own = across(from)
    return if (own > 14) 1 - clamp((across(points) / own - 0.05) / 0.11) else 0.0
}

/** Des points serrés : une longue ligne droite doit pouvoir suivre une surface ronde. */
private fun dense(points: List<P>, closed: Boolean): List<P> {
    val out = ArrayList<P>(points.size * 2)
    for (i in points.indices) {
        val a = points[i]
        out += a
        if (i == points.lastIndex && !closed) break
        val b = points[(i + 1) % points.size]
        val cuts = min(30, floor(hypot(b.x - a.x, b.y - a.y) / 13).toInt())
        for (k in 1..cuts) { val q = k / (cuts + 1.0); out += P(mixed(a.x, b.x, q), mixed(a.y, b.y, q)) }
    }
    return out
}

/** Garde d'une forme ce qui est devant (`rear` : derrière) le milieu de la flamme. Un trait coupé donne plusieurs morceaux. */
private fun halves(points: List<V>, stroke: Boolean, rear: Boolean): List<List<V>> {
    fun deep(p: V) = if (rear) 0.02 - p.z else p.z + 0.02
    fun cut(a: V, b: V) = (deep(a) / (deep(a) - deep(b))).let { k -> V(mixed(a.x, b.x, k), mixed(a.y, b.y, k), 0.0) }
    if (points.all { deep(it) < 0.045 }) return emptyList()
    if (points.all { deep(it) >= 0 }) return listOf(points)
    if (stroke) {
        val out = mutableListOf<List<V>>()
        var run: MutableList<V>? = null
        points.forEachIndexed { i, p ->
            val before = points.getOrNull(i - 1)
            val on = deep(p) >= 0
            if (before != null && on != (deep(before) >= 0)) {
                val x = cut(before, p)
                if (on) run = mutableListOf(x) else { run?.let { it += x; out += it }; run = null }
            }
            if (on) (run ?: mutableListOf<V>().also { run = it }) += p
        }
        run?.let { out += it }
        return out
    }
    val out = mutableListOf<V>()
    points.forEachIndexed { i, p ->
        val before = points[(if (i == 0) points.size else i) - 1]
        if ((deep(p) >= 0) != (deep(before) >= 0)) out += cut(before, p)
        if (deep(p) >= 0) out += p
    }
    return listOf(out)
}

/** La peau à cet instant : une forme posée dessus en suit les creux et s'arrête à son bord. */
internal class Skin(form: Form, private val middle: Double, wide: Double, tall: Double) {
    private val hull = form.hull
    private val kx = wide / hull.wide
    private val ky = tall / hull.tall
    private val seen = HashMap<Pair<Double, Double>, List<P>>()

    private fun edges(c: Double, s: Double) = seen.getOrPut(c to s) {
        hull.rows.map { r ->
            var a = 9.0
            var b = -9.0
            for (i in 0..COLS) {
                val x = (r.mid + r.half * sin((i / COLS.toDouble() - 0.5) * PI)) * c
                a = min(a, min(x + r.front[i] * s, x + r.rear[i] * s))
                b = max(b, max(x + r.front[i] * s, x + r.rear[i] * s))
            }
            P(a, b)
        }
    }

    private class Spot(val e: Double, val x: Double, val z: Double, val slide: Double, val sink: Double, val j: Int, val k: Double)

    /** Profondeur en un point, et sa pente ; `from` : 1 devant, -1 derrière, vu de dos. */
    private fun probe(a: Double, b: Double, from: Int, rows: List<Row>): Spot {
        val r = clamp(((middle - b) / BODY / ky - hull.low) / (hull.high - hull.low), 0.0, 0.99999) * ROWS
        val j = floor(r).toInt()
        val k = r - j
        val low = rows[j]
        val up = rows[j + 1]
        val mid = mixed(low.mid, up.mid, k) * from
        val half = mixed(low.half, up.half, k)
        val e = clamp(((a - FLAME_X) / BODY / kx - mid) / half, -1.0, 1.0)
        val g = (asin(e) / PI + 0.5) * COLS
        val i = min(COLS - 1, floor(g).toInt())
        fun z(row: Row, col: Int) = if (from > 0) row.front[col] else -row.rear[COLS - col]
        val z0 = mixed(z(low, i), z(up, i), k)
        val z1 = mixed(z(low, i + 1), z(up, i + 1), k)
        return Spot(e, mid + half * e, mixed(z0, z1, g - i), sqrt(max(0.0, 1 - e * e)) * half * PI / COLS, z1 - z0, j, k)
    }

    fun depth(a: Double, b: Double) = probe(a, b, 1, hull.rows).z * kx
    fun face(a: Double, b: Double) = probe(a, b, 1, hull.soft).z * kx

    /**
     * Le pied est plus rond que le dessin : ce qui en dépasse vers le bas va au plus près sur
     * son bord, au lieu de se pincer vers le milieu.
     */
    private fun footed(p: P, from: Int): P {
        val foot = hull.foot
        val x = (p.x - FLAME_X) / BODY / kx
        val y = (middle - p.y) / BODY / ky
        if (foot.isEmpty() || y >= foot[0].z) return p
        val side = if (x < foot[0].x * from) -1 else 1
        fun edge(f: V) = P(f.x * from + side * f.y, f.z)
        for (i in 1 until foot.size) {
            val a = edge(foot[i - 1])
            val b = edge(foot[i])
            if (y >= b.y && y <= a.y && (mixed(b.x, a.x, (y - b.y) / (a.y - b.y)) - x) * side >= 0) return p
        }
        // Le dessous est plat, puis le bord remonte.
        val last = foot.last()
        var best = P(last.x * from, last.z)
        var far = Double.MAX_VALUE
        fun near(a: P, b: P) {
            val dx = b.x - a.x
            val dy = b.y - a.y
            val k = clamp(((x - a.x) * dx + (y - a.y) * dy) / max(1e-9, dx * dx + dy * dy))
            val on = P(a.x + dx * k, a.y + dy * k)
            val d = (on.x - x) * (on.x - x) + (on.y - y) * (on.y - y)
            if (d < far) { best = on; far = d }
        }
        near(best, edge(last))
        for (i in 1 until foot.size) near(edge(foot[i - 1]), edge(foot[i]))
        return P(FLAME_X + best.x * kx * BODY, middle - best.y * ky * BODY)
    }

    /** La hauteur du dessin où la flamme touche le sol. */
    val ground = hull.foot.lastOrNull()?.let { middle - it.z * ky * BODY } ?: Double.MAX_VALUE

    /** Un trait s'arrête au bord ; un aplat le longe. */
    fun lay(points: List<P>, turn: Double, from: Int, width: Double, closed: Boolean, real: Boolean = false): List<Placed> {
        val c = cos(turn)
        val s = sin(turn)
        val sides = edges(c * from, s * from)
        val thin = width / 2 / BODY / kx
        val rows = if (real) hull.rows else hull.soft
        class Put(val at: P, val on: Boolean, val inner: Double)
        val put = dense(if (width > 0 && closed) points + points.first() else points, width == 0.0).map { at ->
            val q = footed(at, from)
            val p = probe(q.x, q.y, from, rows)
            val on = p.slide * c + p.sink * s > 1e-3
            val west = mixed(sides[p.j].x, sides[p.j + 1].x, p.k)
            val east = mixed(sides[p.j].y, sides[p.j + 1].y, p.k)
            val slim = min(thin, max(0.0, east - west) / 2)
            val left = west + slim
            val right = east - slim
            val x = if (on) clamp(p.x * c + p.z * s, left, right) else if (if (abs(s) < 0.06 && c > 0) p.e >= 0 else s >= 0) right else left
            Put(P(FLAME_X + x * kx * BODY, q.y), on, if (on) min(x - left, right - x) else 0.0)
        }
        // Pas de filet au bord.
        if (width == 0.0) return put.maxOf { it.inner }.let { shown ->
            if (shown > 0.012) listOf(Placed(put.map { it.at }, faded = fading(shown))) else emptyList()
        }
        val runs = mutableListOf<MutableList<Put>>()
        put.forEachIndexed { i, p ->
            if (!p.on) return@forEachIndexed
            if (i == 0 || !put[i - 1].on) runs += mutableListOf<Put>()
            runs.last() += p
        }
        return runs.filter { r -> r.size > 1 && r.any { it.inner > 0.02 } }.map { r -> Placed(r.map { it.at }, true, fading(r.maxOf { it.inner })) }
    }

    /** Un petit motif garde sa forme : il suit la peau par `heart`, à peine tassé sur les côtés. */
    fun pin(points: List<P>, heart: P, turn: Double, from: Int): List<Placed> {
        val c = cos(turn)
        val s = sin(turn)
        val own = footed(heart, from)
        val p = probe(own.x, own.y, from, hull.rows)
        val sides = edges(c * from, s * from)
        val face = (p.slide * c + p.sink * s) / max(1e-6, hypot(p.slide, p.sink))
        // Au bout d'une mèche, la peau n'a plus de pente à mesurer.
        if (!(face > 0.12)) return emptyList()
        fun held(q: P): P {
            val r = probe(FLAME_X, q.y, from, hull.rows)
            fun at(v: Double) = FLAME_X + v * kx * BODY
            return P(clamp(q.x, at(mixed(sides[r.j].x, sides[r.j + 1].x, r.k)), at(mixed(sides[r.j].y, sides[r.j + 1].y, r.k))), q.y)
        }
        val x = FLAME_X + (p.x * c + p.z * s) * kx * BODY
        val core = held(P(x, min(ground, own.y)))
        return listOf(Placed(points.map { o ->
            val q = P(x + (o.x - heart.x) * min(1.0, face * 1.25), min(ground, o.y + own.y - heart.y))
            fun part(k: Double) = P(mixed(core.x, q.x, k), mixed(core.y, q.y, k))
            fun inside(r: P) = held(r).x == r.x
            if (inside(q)) q else {
                // Passé le bord, il se resserre vers son milieu au lieu de s'étaler le long.
                var on = 0.0
                var off = 1.0
                repeat(7) { val k = (on + off) / 2; if (inside(part(k))) on = k else off = k }
                held(part(on))
            }
        }))
    }
}

/** Le corps à cet instant, et sa peau. */
internal class Stage(form: Form, now: Now) {
    private val bones = flameBody(form, now).second
    val wide = bones.wide
    val middle = bones.roof + (BASE - bones.roof) * 0.4917
    val skin = Skin(form, middle, wide, (BASE - bones.roof) * (if (form.locks.size > 1) 0.44 else 0.5) / BODY)

    /** La profondeur d'une barbe : elle suit la joue, puis pend devant. */
    fun beard(x: Double, p: P): Double {
        val down = clamp((p.y - middle - 20) / 60)
        val hang = clamp((p.y - 345) / 50)
        val round = 0.95 * wide * sqrt(max(0.0, 1 - (x / wide / 1.02).let { it * it }))
        return mixed(skin.depth(p.x, p.y) + 0.015, mixed(round, 0.55 * wide + round * 0.42, hang), down * down * (3 - 2 * down))
    }
}

/** Un objet épais ne devient jamais une ligne : de profil, il se retourne d'un geste. */
private fun flip(cos: Double, least: Double): Double {
    val far = abs(cos)
    val k = clamp(far / 0.1)
    return max(far, least) * (0.6 + 0.4 * k * k * (3 - 2 * k)) * (if (cos < 0) -1 else 1)
}

/** Sa main gauche et ce qu'elle tient : à droite de face, à gauche de dos, devant entre les deux. */
private fun handTurn(points: List<P>, cos: Double, sin: Double): List<P> {
    val x = 200 + HAND * cos - 7 * (1 - cos) + HAND_NEAR * sin
    val wide = flip(cos, 0.62)
    return points.map { P(x + (it.x - 200 - HAND) * wide, it.y) }
}

private fun mirrored(points: List<P>) = points.map { P(400 - it.x, it.y) }

/** Où va une forme quand la tête tourne : rien si elle est passée de l'autre côté. `rear` : on peint ce qui passe derrière. */
internal class Turner(form: Form, now: Now, gaze: P, back: Boolean, private val spin: Double, private val rear: Boolean) {
    private val stage = Stage(form, now)
    private val middle = stage.middle
    private val wide = stage.wide
    private val skin = stage.skin
    private val facing = spin + (if (back) PI else 0.0)
    private val cos = cos(facing)
    private val sin = sin(facing)
    private val look = gaze.x * 0.24 * max(0.0, cos)
    private val pitch = gaze.y * 0.16 * max(0.0, cos)
    private val yaw = facing + look
    private val c = cos(yaw)
    private val s = sin(yaw)

    /**
     * Tourné de `turn`, à la profondeur `deep`. Passé de l'autre côté, un point s'arrête au bord
     * par où il est sorti, et un trait se coupe. Il faut en voir au moins `least`.
     */
    private fun around(points: List<P>, turn: Double, width: Double, closed: Boolean, deep: (Double) -> Double, least: Double = 0.0): List<Placed> {
        var seen = false
        val q = turn - TAU * round(turn / TAU)
        val co = cos(q)
        val si = sin(q)
        val out = dense(if (width > 0 && closed) points + points.first() else points, width == 0.0).map { p ->
            val x = (p.x - 200) / R
            val z = sqrt(max(0.0, deep(x)))
            val near = z * co - x * si
            if (near > least) seen = true
            val at = if (near < 0 && width == 0.0) hypot(x, z) * sign(q + kotlin.math.atan2(x, z)) else x * co + z * si
            V(200 + at * R, p.y, near)
        }
        if (!seen) return emptyList()
        if (width > 0) return halves(out, true, false).map { r -> Placed(r.map { P(it.x, it.y) }, true) }
        return out.map { P(it.x, it.y) }.let { listOf(Placed(it, faded = thinned(it, points))) }
    }

    private fun nod(p: P): P {
        val x = (p.x - 200) / R
        val y = (p.y - middle) / R
        return P(200 + (x * cos(look) + 0.35 * sin(look)) * R, middle + (y * cos(pitch) + (0.35 * cos(look) - x * sin(look)) * sin(pitch)) * R)
    }

    /** Le visage se penche un peu, sans quitter la peau. */
    private fun leans(points: List<P>) = if (pitch == 0.0) points else points.map { p ->
        val x = (p.x - 200) / R
        val y = (p.y - middle) / R
        P(p.x, middle + (y * cos(pitch) + sqrt(max(0.05, 1 - x * x - y * y)) * sin(pitch)) * R)
    }

    /** Des points qui ont leur propre profondeur, en rayons de flamme, puis ce qu'on en voit. */
    private fun spun(points: List<P>, width: Double, closed: Boolean, deep: (Double, P) -> Double, more: (P) -> Double = { 0.0 }): List<Placed> {
        val all = dense(if (width > 0 && closed) points + points.first() else points, width == 0.0).map { p ->
            val x = (p.x - FLAME_X) / BODY
            val z = deep(x, p)
            V(FLAME_X + (x * c + z * s) * BODY + more(p), p.y, z * c - x * s)
        }
        return halves(all, width > 0, rear).map { r -> Placed(r.map { P(it.x, it.y) }, width > 0) }
    }

    /** Une monture : presque plate devant, puis ses branches filent le long de la tête. Un verre (`flat`) reste plat, même large. */
    private fun glass(x: Double, flat: Boolean): Double {
        val far = abs(x)
        return if (far < 0.84 || flat) 0.05 + 0.93 * wide * sqrt(max(0.0, 1 - (0.78 * x) * (0.78 * x))) else mixed(0.05 + 0.93 * wide * 0.755, 0.0, clamp((far - 0.84) / 0.13))
    }

    /** Le pied de la flamme est plus haut en volume qu'à plat : une barbe remonte avec lui. */
    private val rise = max(0.0, BASE - skin.ground)

    fun place(shape: List<P>, tie: Tie, width: Double, closed: Boolean): List<Placed> {
        fun one(p: List<P>) = listOf(Placed(p))
        val motif = tie.motif
        val points = if (tie.hold == Hold.Beard) shape.map { P(it.x, it.y - rise * clamp((it.y - 300) / 40)) } else shape
        val side = tie.side
        val axe = tie.axe
        val kind = axe?.get(0)?.toInt() ?: -1
        val hold = tie.hold
        when (hold) {
            Hold.Still -> return one(points)
            Hold.Hand -> return one(handTurn(points, cos, sin))
            Hold.OtherHand -> return one(mirrored(handTurn(mirrored(points), cos, -sin)))
            Hold.Hide -> return if (motif != null) skin.pin(points, motif, yaw, 1) + skin.pin(points, motif, yaw + PI, -1)
            else skin.lay(points, yaw, 1, width, closed, true) + skin.lay(points, yaw + PI, -1, width, closed, true)
            else -> {}
        }
        if (kind == 0) {
            // Un objet à part entière, tenu par un point : il tourne autour de la flamme sans s'aplatir.
            val at = (if (tie.twin) -1 else 1) * axe!![1]
            val (co, si) = if (hold == Hold.Rigid) cos to sin else c to s
            val z = axe[2] * co - at * si
            if (axe[4] == 0.0 && rear != z < 0) return emptyList()
            val x = at * co + axe[2] * si
            val thin = flip(co, axe[3])
            val moved = points.map { P(200 + x * R + (it.x - 200 - at * R) * thin, it.y + (z - axe[2]) * axe[5]) }
            return one(if (hold == Hold.Rigid) moved.map(::nod) else moved)
        }
        if (motif != null && (kind == 5 || hold == Hold.Ball)) {
            // Un petit motif du visage se penche avec lui, sans se déformer.
            val heart = leans(listOf(motif))[0]
            val down = heart.y - motif.y
            return skin.pin(points.map { P(it.x, it.y + down) }, heart, if (side < 0) yaw + PI else yaw, if (side < 0) -1 else 1)
        }
        if (kind == 5 || hold == Hold.Ball) {
            return skin.lay(if (kind == 5) points else leans(points), if (side < 0) yaw + PI else yaw, if (side < 0) -1 else 1, width, closed)
        }
        if (hold == Hold.Glass && motif != null) {
            // Un éclat ou une aile, à côté de la monture : d'un bloc.
            val own = leans(listOf(motif))[0].x
            val x = (own - FLAME_X) / BODY
            val z = glass(x, tie.lens)
            if (rear != (z * c < x * s)) return emptyList()
            val thin = hypot(c, 0.8 * s * clamp((abs(x) - 0.7) / 0.27))
            return one(leans(points).map { P(FLAME_X + (x * c + z * s) * BODY + (it.x - own) * thin, it.y) })
        }
        if (hold == Hold.Glass) return spun(leans(points), width, closed, { x, _ -> glass(x, tie.lens) })
        if (hold == Hold.Lips) return spun(leans(points), width, closed, stage::beard)
        if (hold == Hold.Beard) {
            // Une mèche étroite est ronde : de profil, elle garde de l'épaisseur.
            val own = (tie.from + tie.to) / 2
            val round = 0.7 * (1 - clamp((tie.to - tie.from - 60) / 90))
            val thick = sqrt(c * c + (round * s) * (round * s)) * (if (c < 0) -1 else 1) - c
            return spun(points, width, closed, stage::beard) { p -> (p.x - own) * thick * clamp((p.y - 330) / 20) }
        }
        // Une aile part en arrière, une cape tombe autour du corps : de profil, on les voit encore.
        if (kind == 1) return points.map { p ->
            val x = (p.x - 200) / R
            val way = sign(x)
            val far = if (axe!![3] == 1.0) 0.45 + abs(x) * 0.91 else abs(x)
            val own = x - (if (axe[3] == 2.0) 0.42 * way * min(1.0, 1.2 * abs(sin)) else 0.0)
            if (axe[3] == 0.0 && x != 0.0) {
                // Une queue est ronde : elle garde de l'épaisseur.
                val thin = cos - axe[2] * way * sin
                P(200 + (x * max(0.24, abs(thin)) * (if (thin < 0) -1 else 1) - axe[1] * sin) * R, p.y)
            } else P(200 + (own * cos - (axe[1] + axe[2] * far) * sin) * R, p.y)
        }.let { listOf(Placed(it, faded = thinned(it, points))) }
        if (kind == 2) return one(points.map { p ->
            val x = (p.x - 200) / R
            P(200 + (x * cos - (0.3 + sqrt(max(0.02, 1.05 - x * x * 0.55))) * sin * 0.8) * R, p.y)
        })
        if (hold == Hold.Back) return one(points.map { P(200 + (it.x - 200) * max(0.34, abs(cos)) - 93 * sin, it.y) })
        if (side == 3) return one(points.map { P(200 + (it.x - 200) * cos + 38 * sin, it.y) })
        val from = if (side < 0) facing + PI else facing
        if (hold == Hold.Suit) return if (side == 0 || spin == 0.0) one(points) else around(points, from, width, closed, { 0.5 - it * it })
        if (hold == Hold.Neck) return if (side == 0 || spin == 0.0) one(points) else around(points, from, width, closed, { 0.74 - it * it })
        // Un chapeau est rond : de profil, il est à peine plus étroit. Ce qui penche d'un côté passe de l'autre.
        if (side != 0) return (if (spin != 0.0) around(points, from, width, closed, { 0.42 - it * it }, 0.12) else one(points)).map { Placed(it.points.map(::nod), it.open, it.faded) }
        val slim = 0.95 + 0.05 * abs(cos)
        return one(points.map { p ->
            val m = tie.midline?.let { midline(it, p.y) } ?: 0.0
            nod(P(200 + (p.x - 200 - m) * slim + m * cos, p.y))
        })
    }

    private companion object { const val R = 150.0 }
}

private fun midline(row: DoubleArray, y: Double): Double {
    val n = row.size - 2
    val k = clamp((y - row[0]) / row[1], 0.0, max(0.0, n - 1.001))
    val i = floor(k).toInt()
    return mixed(row[2 + i], row[2 + min(n - 1, i + 1)], k - i)
}

/** Un tour, en radians, ramené à une face (`true` : de dos) et ce qui l'en sépare. */
internal fun faceOf(turn: Double): Pair<Boolean, Double> {
    val angle = (turn + PI).mod(TAU) - PI
    val back = abs(angle) > PI / 2
    val spin = if (back) angle - PI * sign(angle) else angle
    // Bien de face ou bien de dos, malgré les arrondis.
    return back to if (abs(spin) < 1e-4) 0.0 else spin
}
