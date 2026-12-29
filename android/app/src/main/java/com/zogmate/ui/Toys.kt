package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Canvas as Board
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import com.zogmate.flame.P
import com.zogmate.flame.clamp
import com.zogmate.game.apart
import com.zogmate.model.tr
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.random.Random

// Les corvées de « Qui a soufflé ? » : une vingtaine de mini-jeux, chacun fini en une dizaine de
// secondes. Mêmes règles et mêmes proportions que `gui/toys.rs`. Le plateau mesure 480 sur 320.

const val BOARD_W = 480
const val BOARD_H = 320
private const val BOARD_INK = 0xff2a1c26.toInt()
const val CHORE_GREEN = 0xff7ed069.toInt()
private const val RED = 0xffff5a52.toInt()
private const val WHITE = -1
private const val CREAM = 0xfff8ead0.toInt()
private const val WOOD = 0xff5a3422.toInt()
private const val TURN = PI * 2
private val TINTS = intArrayOf(0xffff5a35.toInt(), 0xfff4bb45.toInt(), 0xff35ad93.toInt(), 0xff6cb8ff.toInt(), 0xfff08fc0.toInt())
private val SIGNS = intArrayOf(
    0xffff502b.toInt(), 0xffd99a1e.toInt(), 0xff2f9c86.toInt(), 0xff3f86d9.toInt(), 0xffd95a9c.toInt(), 0xff8a5fd0.toInt(), 0xff57a83f.toInt(), 0xffe0483a.toInt(), 0xff4a6a8a.toInt(),
)
private val FAMILIES = listOf(listOf("pomme", "carotte", "pain"), listOf("cle", "scie", "ampoule"), listOf("bonnet", "chaussette", "gant"))
private val THINGS = FAMILIES.flatten()

fun choreHint(gesture: String) = when (gesture) {
    "Viser" -> tr("Frappe quand la braise passe dans la zone verte")
    "Retenir" -> tr("Écoute l'ordre, puis refais-le")
    "Frotter" -> tr("Frotte jusqu'à ce que tout soit propre")
    "Regler" -> tr("Tiens les trois aiguilles dans le vert, toutes en même temps")
    "Remplir" -> tr("Reste appuyé, et lâche entre les deux traits")
    "Ranger" -> tr("Glisse chaque objet dans la caisse de sa famille")
    "Relier" -> tr("Relie les étoiles dans l'ordre du modèle")
    "Onde" -> tr("Tourne les boutons jusqu'à recouvrir l'onde dorée")
    "Brancher" -> tr("Relie les fils de même couleur")
    "Tuyaux" -> tr("Tourne les tuyaux pour amener l'eau à la sortie")
    "Attraper" -> tr("Attrape huit lucioles, sans toucher les guêpes")
    "Crocheter" -> tr("Tourne le cadran, et arrête-toi sur chaque nombre")
    "Peser" -> tr("Pose les bons poids pour équilibrer la balance")
    "Assembler" -> tr("Échange les morceaux pour refaire le dessin")
    "Paires" -> tr("Retourne les cartes deux par deux, et trouve les paires")
    "Horloge" -> tr("Tourne les deux aiguilles jusqu'à la bonne heure")
    "Suivre" -> tr("Garde le doigt appuyé et suis la ligne")
    "Mouliner" -> tr("Tourne la manivelle, et garde l'aiguille dans le vert")
    "Composer" -> tr("Retiens les signes, puis tape-les dans le même ordre")
    "Pointer" -> tr("Garde ta cible au milieu de la lunette")
    else -> tr("Allume tout : chaque lanterne change aussi ses voisines")
}

/** Le fond de cette corvée. */
fun choreGround(gesture: String, look: String) = "corvee-" + when (gesture) {
    "Viser", "Retenir", "Ranger", "Peser", "Horloge", "Suivre" -> "etabli"
    "Frotter" -> when (look) { "lentille" -> "metal"; "vitre" -> "pierre"; "neige" -> "etabli"; else -> "nappe" }
    "Regler", "Onde", "Brancher", "Crocheter", "Mouliner", "Composer" -> "metal"
    "Remplir" -> "nappe"
    "Relier", "Pointer" -> "nuit"
    "Tuyaux", "Allumer" -> "pierre"
    "Attraper" -> "jardin"
    else -> "bureau"
}

/** Le doigt, sur le plateau. */
class Finger {
    var x = -1.0
    var y = -1.0
    var down = false
    var pressed = false
    var moved = 0.0
}

enum class Turn { Go, Done, Missed }

/** De quoi dessiner sur le plateau. */
class Desk(private val brush: Brush, private val objects: Map<String, List<Int>>, private val fine: Double, val play: (String) -> Unit) {
    /** Quelque chose coule en ce moment. */
    var pours = false

    lateinit var g: Board
    var sheet: Bitmap? = null
    var ground: Bitmap? = null
    var picture: Bitmap? = null
    val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
    private val path = Path()
    private val from = Rect()
    private val to = RectF()

    fun ground() {
        val b = ground ?: return g.drawColor(BOARD_INK)
        to.set(0f, 0f, 480f, 320f)
        g.drawBitmap(b, null, to, brush.image)
    }

    fun put(name: String, x: Double, y: Double, k: Double = 1.0, a: Double = 0.0, alpha: Double = 1.0) {
        val b = sheet ?: return
        val at = objects[name] ?: return
        // Un petit téléphone lit la planche deux fois plus petite.
        val s = b.width / 3072.0
        from.set((at[0] * s).toInt(), (at[1] * s).toInt(), ((at[0] + at[2]) * s).toInt(), ((at[1] + at[3]) * s).toInt())
        val w = (at[2] / fine * k / 2).toFloat()
        val h = (at[3] / fine * k / 2).toFloat()
        g.save()
        g.translate(x.toFloat(), y.toFloat())
        if (a != 0.0) g.rotate(Math.toDegrees(a).toFloat())
        to.set(-w, -h, w, h)
        brush.image.alpha = (255 * clamp(alpha)).toInt()
        g.drawBitmap(b, from, to, brush.image)
        brush.image.alpha = 255
        g.restore()
    }

    fun box(x: Double, y: Double, w: Double, h: Double, r: Double, ink: Int) {
        fill.color = ink
        g.drawRoundRect(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat(), r.toFloat(), r.toFloat(), fill)
    }

    fun frame(x: Double, y: Double, w: Double, h: Double, r: Double, ink: Int) {
        line.color = ink
        line.strokeWidth = 3f
        g.drawRoundRect(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat(), r.toFloat(), r.toFloat(), line)
    }

    fun disc(x: Double, y: Double, r: Double, ink: Int) = brush.disc(g, x, y, r, ink)
    fun hoop(x: Double, y: Double, r: Double, w: Double, ink: Int) {
        line.color = ink
        line.strokeWidth = w.toFloat()
        g.drawCircle(x.toFloat(), y.toFloat(), r.toFloat(), line)
    }

    fun wire(points: List<P>, w: Double, ink: Int) {
        if (points.isEmpty()) return
        line.color = ink
        line.strokeWidth = w.toFloat()
        path.rewind()
        points.forEachIndexed { i, p -> if (i == 0) path.moveTo(p.x.toFloat(), p.y.toFloat()) else path.lineTo(p.x.toFloat(), p.y.toFloat()) }
        if (points.size == 1) path.lineTo(points[0].x.toFloat() + 0.01f, points[0].y.toFloat())
        g.drawPath(path, line)
    }

    fun shape(ink: Int, points: List<P>) {
        fill.color = ink
        path.rewind()
        points.forEachIndexed { i, p -> if (i == 0) path.moveTo(p.x.toFloat(), p.y.toFloat()) else path.lineTo(p.x.toFloat(), p.y.toFloat()) }
        path.close()
        g.drawPath(path, fill)
    }

    fun arc(x: Double, y: Double, r: Double, w: Double, part: Double, ink: Int) {
        line.color = ink
        line.strokeWidth = w.toFloat()
        to.set((x - r).toFloat(), (y - r).toFloat(), (x + r).toFloat(), (y + r).toFloat())
        g.drawArc(to, -90f, (360 * part).toFloat(), false, line)
    }

    fun glow(x: Double, y: Double, rx: Double, ry: Double, ink: Int, a: Double) = brush.paint.glow(g, x.toFloat(), y.toFloat(), rx, ry, ink, a)
    fun write(text: String, x: Double, y: Double, size: Double, ink: Int = WHITE, align: Paint.Align = Paint.Align.CENTER) = brush.write(g, text, x, y, size, ink, align)
    fun icon(icon: Icon, x: Double, y: Double, size: Double, ink: Int) = brush.icon(g, icon, x, y, size, ink)

    /** Une plaque sombre pour ce qui s'écrit, et la rangée de points qui dit où l'on en est. */
    fun plate(x: Double, y: Double, w: Double, h: Double) = box(x - w / 2, y - h / 2, w, h, min(14.0, h / 2), 0xd1180f16.toInt())
    fun pips(x: Double, y: Double, done: Int, all: Int) {
        plate(x, y, all * 20.0 + 14, 22.0)
        for (n in 0 until all) disc(x + (n - (all - 1) / 2.0) * 20, y, 6.5, if (n < done) CHORE_GREEN else 0xff5b4654.toInt())
    }

    fun gauge(x: Double, y: Double, w: Double, part: Double) {
        plate(x, y, w + 10, 20.0)
        if (part > 0.01) box(x - w / 2, y - 5, max(10.0, w * clamp(part)), 10.0, 5.0, CHORE_GREEN)
    }

    /** Neuf signes, chacun sa forme et sa couleur. */
    fun sign(n: Int, x: Double, y: Double, r: Double, alpha: Double = 1.0, tint: Int? = null) {
        val ink = faint(tint ?: SIGNS[n], alpha)
        fun poly(vararg all: Double) = shape(ink, all.toList().chunked(2) { (a, b) -> P(x + a * r, y + b * r) })
        when (n) {
            0 -> disc(x, y, r * 0.95, ink)
            1 -> shape(ink, List(10) { val a = it / 10.0 * TURN - PI / 2; val d = if (it % 2 == 1) 0.48 else 1.12; P(x + cos(a) * d * r, y + sin(a) * d * r) })
            2 -> poly(0.0, -1.05, 1.05, 0.85, -1.05, 0.85)
            3 -> box(x - r * 0.88, y - r * 0.88, r * 1.76, r * 1.76, r * 0.2, ink)
            4 -> poly(0.0, -1.15, 0.95, 0.0, 0.0, 1.15, -0.95, 0.0)
            5 -> hoop(x, y, r * 0.72, r * 0.42, ink)
            6 -> {
                box(x - r * 0.26, y - r, r * 0.52, r * 2, r * 0.12, ink)
                box(x - r, y - r * 0.26, r * 2, r * 0.52, r * 0.12, ink)
            }
            7 -> for (d in listOf(-0.68, 0.0, 0.68)) box(x - r * 0.95, y + r * d - r * 0.2, r * 1.9, r * 0.4, r * 0.15, ink)
            else -> poly(-0.95, -0.95, 0.95, -0.95, -0.95, 0.95, 0.95, 0.95)
        }
    }
}

private fun faint(ink: Int, part: Double) = (ink and 0xffffff) or ((255 * clamp(part)).toInt() shl 24)
private fun white(a: Double) = faint(WHITE, a)
private fun between(a: Double, b: Double) = a + (b - a) * Random.nextDouble()
private fun below(n: Int) = Random.nextInt(n)
private fun shuffled(n: Int) = (0 until n).shuffled()
private fun Finger.on(x: Double, y: Double, w: Double, h: Double) = abs(this.x - x) <= w / 2 && abs(this.y - y) <= h / 2
private fun Finger.far(x: Double, y: Double) = hypot(this.x - x, this.y - y)

/** L'écart entre deux angles, du plus court côté. */
private fun veer(a: Double, b: Double): Double {
    val d = (b - a) % TURN
    return if (d > PI) d - TURN else if (d < -PI) d + TURN else d
}

/** Une corvée en cours. `step` dessine, lit le doigt, et dit où l'on en est. */
abstract class Toy {
    abstract fun Desk.step(p: Finger, t: Double, dt: Double): Turn
}

private fun note(n: Int) = "note${min(5, n) + 1}"

fun makeToy(gesture: String, look: String, t: Double, fireAt: P, wide: Double): Toy = when (gesture) {
    "Viser" -> Nail()
    "Retenir" -> Bells(t)
    "Frotter" -> Scrub(look.ifEmpty { "assiette" })
    "Regler" -> Dials()
    "Remplir" -> Jars(look.ifEmpty { "soupe" })
    "Ranger" -> Crates()
    "Relier" -> Stars()
    "Onde" -> Waves()
    "Brancher" -> Wires()
    "Tuyaux" -> Pipes()
    "Attraper" -> Bugs()
    "Crocheter" -> Safe()
    "Peser" -> Scales()
    "Assembler" -> Puzzle(fireAt, wide)
    "Paires" -> Pairs(t)
    "Horloge" -> Clockwork()
    "Suivre" -> Seam()
    "Mouliner" -> Crank(t)
    "Composer" -> Keypad(t)
    "Pointer" -> Scope(look.ifEmpty { "comete" })
    else -> Lanterns()
}

private class Nail : Toy() {
    var hits = 0
    var zone = Random.nextDouble()
    var swing = -9.0
    var fumble = -9.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val wide = 400.0
        val y = 286.0
        val size = 0.19 - 0.025 * hits
        fun x(k: Double) = 60 + k * (wide - 40)
        val low = zone * (1 - size)
        // Elle va et vient, un peu plus vite à chaque clou.
        val k = abs((t * (0.62 + 0.13 * hits)) % 1 * 2 - 1)
        val blow = clamp((t - swing) / 0.16)
        for (n in 0 until 4) put("clou", 84.0 + 104 * n, 146 + 62 * if (n < hits - 1) 1.0 else if (n == hits - 1) blow else 0.0)
        put("planche", 240.0, 216.0)
        val on = min(3, if (blow < 1 && hits > 0) hits - 1 else hits)
        val dip = if (blow < 1 && hits > 0) sin(blow * PI * 0.5) else 0.0
        val shake = if (t - fumble < 0.35) sin((t - fumble) * 60) * 5 * (1 - (t - fumble) / 0.35) else 0.0
        put("marteau", 84 + 104 * on + 50 - 6 * dip, 74 + 62 * dip + shake, a = 0.5 - 0.62 * dip)
        plate(240.0, y, wide, 34.0)
        box(x(low), y - 13, x(low + size) - x(low), 26.0, 7.0, CHORE_GREEN)
        box(x(low + size / 2) - 3, y - 13, 6.0, 26.0, 3.0, 0xffd8ffc8.toInt())
        disc(x(k), y, 20.0, 0x59ff502b)
        disc(x(k), y, 13.0, 0xffff502b.toInt())
        disc(x(k), y, 6.5, GOLD)
        if (!p.pressed || blow < 1) return Turn.Go
        if (k >= low - 0.012 && k <= low + size + 0.012) {
            zone = Random.nextDouble()
            hits++
            swing = t
            play("marteau")
            return if (hits >= 4) Turn.Done else Turn.Go
        }
        hits = max(0, hits - 1)
        fumble = t
        return Turn.Missed
    }
}

private class Bells(t: Double) : Toy() {
    val order = List(5) { below(5) }
    var said = 0
    var from = t + 0.5
    var lit = -1
    var litAt = -9.0
    var tick = -1
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val pace = 0.44
        val step = (t - from) / pace
        val shown = if (step >= 0 && step < 5 && step % 1 < 0.75) order[step.toInt()] else -1
        val mine = t >= from + 5 * pace
        var out = Turn.Go
        // Chaque cloche sonne une fois, même deux fois de suite la même.
        val now = if (shown < 0) -1 else step.toInt()
        if (now >= 0 && now != tick) {
            play("grelot${shown + 1}")
            lit = shown
            litAt = t
        }
        tick = now
        box(22.0, 48.0, 436.0, 16.0, 8.0, WOOD)
        box(22.0, 48.0, 436.0, 6.0, 3.0, 0xff8a5432.toInt())
        for (n in 0 until 5) {
            val x = 64.0 + 88 * n
            val over = mine && p.down && p.on(x, 130.0, 84.0, 150.0)
            val rung = if (lit == n) t - litAt else 9.0
            val sway = if (rung < 0.9) sin(rung * 22) * 0.28 * exp(-rung * 4) else 0.0
            if (rung < 0.35) glow(x, 134.0, 66.0, 72.0, TINTS[n], 0.9 * (1 - rung / 0.35))
            g.save()
            g.translate(x.toFloat(), 62f)
            g.rotate(Math.toDegrees(sway).toFloat())
            put("cloche${n + 1}", 0.0, 62.0, if (over) 1.11 else 1.05, alpha = if (mine || shown == n || rung < 0.4) 1.0 else 0.62)
            g.restore()
            if (mine && p.pressed && p.on(x, 130.0, 84.0, 150.0)) {
                lit = n
                litAt = t
                play("grelot${n + 1}")
                if (order[said] == n) {
                    if (++said >= 5) out = Turn.Done
                } else {
                    said = 0
                    from = t + 0.8
                    out = Turn.Missed
                }
                if (out == Turn.Done) break
            }
        }
        pips(240.0, 262.0, said, 5)
        return out
    }
}

private class Scrub(val kind: String) : Toy() {
    private class Spot(val x: Double, val y: Double, val r: Double, var dirt: Double)
    private val thing = when (kind) { "lentille" -> "lentille"; "vitre" -> "vitre"; "neige" -> "cour"; else -> "assiette" }
    private val spots = ArrayList<Spot>()
    private var rubbed = 0.0
    private var tick = 0
    init {
        val (w, h) = when (kind) { "lentille" -> 206 to 206; "vitre" -> 270 to 220; "neige" -> 312 to 232; else -> 214 to 214 }
        val round = kind == "lentille" || kind == "assiette"
        for (j in 0 until 6) for (i in 0 until 8) {
            val u = (i + 0.5) / 8 - 0.5
            val v = (j + 0.5) / 6 - 0.5
            if (!round || hypot(u, v) < 0.46) spots += Spot(240 + u * w + between(-7.0, 7.0), 160 + v * h + between(-7.0, 7.0), between(21.0, 29.0), if (Random.nextDouble() < 0.18) 2.0 else 1.0)
        }
    }
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        val snow = kind == "neige"
        ground()
        put(thing, 240.0, 160.0)
        for (one in spots) {
            if (p.down && one.dirt > 0 && p.far(one.x, one.y) < 38) {
                one.dirt -= min(0.3, p.moved * 0.011)
                rubbed += p.moved * 0.4
                if (one.dirt <= 0.05) one.dirt = 0.0
            }
            if (one.dirt <= 0) continue
            val k = min(1.0, one.dirt)
            val hard = one.dirt > 1
            val ink = if (snow) (if (hard) 0xcfe0f2 else 0xf4f9ff) else if (hard) 0x4d3b2c else 0x7d6a55
            val alpha = if (snow) 0.45 + 0.5 * k else 0.2 + 0.6 * k
            for (i in 0 until 4) {
                val a = i / 4.0 * TURN + one.r
                disc(one.x + cos(a) * one.r * 0.5, one.y + sin(a) * one.r * 0.42, one.r * (0.5 + 0.1 * (i % 3)) * sqrt(k), faint(ink, alpha * 0.75))
            }
        }
        if (rubbed > 60) {
            rubbed = 0.0
            tick = (tick + 1) % 3
            play("frotte${tick + 1}")
        }
        if (p.x >= 0) {
            if (p.down && !snow) for (i in 0 until 6) disc(p.x + sin(t * 3 + i * 2) * 42, p.y + cos(t * 2.4 + i * 1.7) * 28, 3.0 + i % 3 * 2, white(0.6))
            put(if (snow) "pelle" else "eponge", p.x, p.y, a = if (p.down) sin(t * 16) * 0.12 else 0.0)
        }
        val left = spots.sumOf { it.dirt } / spots.size
        gauge(240.0, 302.0, 180.0, 1 - left)
        return if (left < 0.02) Turn.Done else Turn.Go
    }
}

private class Dials : Toy() {
    val at = DoubleArray(3) { between(0.1, 0.35) }
    val goal = DoubleArray(3) { between(0.45, 0.8) }
    val fall = DoubleArray(3) { between(0.06, 0.1) }
    val spin = DoubleArray(3)
    val good = arrayOfNulls<Boolean>(3)
    var kept = 0.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        var all = 0
        var out = Turn.Go
        for (n in 0 until 3) {
            val x = 96.0 + 144 * n
            val down = p.down && p.on(x, 236.0, 120.0, 110.0)
            fun dot(v: Double, r: Double): P {
                val a = PI * (0.75 + 1.5 * v)
                return P(x + cos(a) * r, 104 + sin(a) * r)
            }
            at[n] = max(0.0, at[n] + (if (down) 0.5 else -fall[n] - 0.03 * sin(t * 2 + n * 2)) * min(dt, 0.05))
            if (down) spin[n] += dt * 3.4
            if (at[n] >= 1) {
                at[n] = 0.15
                out = Turn.Missed
            }
            val right = abs(at[n] - goal[n]) < 0.115
            if (right != good[n]) {
                if (good[n] != null && right) play("cale")
                good[n] = right
            }
            if (right) all++
            box(x - 7, 160.0, 14.0, 60.0, 4.0, 0xff8a5a3a.toInt())
            box(x - 7, 160.0, 5.0, 60.0, 2.0, 0xffd9794a.toInt())
            put("manometre", x, 104.0)
            wire(List(13) { dot(goal[n] - 0.115 + 0.23 * it / 12, 35.0) }, 7.0, if (right) CHORE_GREEN else 0xff58a34a.toInt())
            wire(listOf(dot(at[n], -9.0), dot(at[n], 38.0)), 4.5, 0xffe0483a.toInt())
            disc(x, 104.0, 7.0, 0xff241b2b.toInt())
            put("soupape", x, 236.0, if (down) 1.05 else 1.12, spin[n])
        }
        kept = if (all == 3) kept + dt else max(0.0, kept - dt * 0.7)
        gauge(240.0, 300.0, 200.0, kept / 1.5)
        return if (kept >= 1.5) Turn.Done else out
    }
}

private class Jars(val kind: String) : Toy() {
    val full = DoubleArray(3)
    val goal = DoubleArray(3) { between(0.42, 0.86) }
    var held = -1
    val ok = BooleanArray(3)
    var poured = 0.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val (ink, light) = when (kind) {
            "huile" -> 0xfff2c33d.toInt() to 0xfffff0a0.toInt()
            "chocolat" -> 0xff7a4326.toInt() to 0xffc98a5a.toInt()
            else -> 0xfff08a34.toInt() to 0xffffc27a.toInt()
        }
        val band = 0.055
        var out = Turn.Go
        if (p.pressed) held = (0 until 3).firstOrNull { !ok[it] && p.on(96.0 + 144 * it, 196.0, 130.0, 240.0) } ?: -1
        pours = p.down && held >= 0
        for (n in 0 until 3) {
            val x = 96.0 + 144 * n
            val low = 286.0
            fun y(k: Double) = low - k * 150
            val down = pours && held == n
            if (down) {
                full[n] += min(dt, 0.05) * (0.3 + 0.55 * full[n])
                if (full[n] > 1) {
                    full[n] = 0.0
                    held = -1
                    out = Turn.Missed
                }
            }
            if (held == n && !p.down) {
                held = -1
                if (abs(full[n] - goal[n]) <= band) {
                    ok[n] = true
                    play("plein")
                } else if (full[n] > goal[n]) {
                    full[n] = 0.0
                    out = Turn.Missed
                }
            }
            // Un bocal : son ombre, ce qu'il contient, son verre et ses reflets.
            fill.color = 0x403c1414
            g.drawOval((x - 44).toFloat(), 282f, (x + 52).toFloat(), 302f, fill)
            box(x - 44, 126.0, 88.0, 166.0, 16.0, 0x61ecf6ff)
            if (full[n] > 0.01) {
                val top = y(full[n])
                val wave = if (down) 2.5 else 0.8
                g.save()
                g.clipPath(Path().apply { addRoundRect(RectF((x - 38).toFloat(), 130f, (x + 38).toFloat(), 286f), 12f, 12f, Path.Direction.CW) })
                shape(ink, listOf(P(x - 40, low + 2)) + List(13) { P(x - 40 + it * 80 / 12.0, top + sin(t * 7 + it) * wave) } + P(x + 40, low + 2))
                wire(List(13) { P(x - 40 + it * 80 / 12.0, top + 2 + sin(t * 7 + it) * wave) }, 4.0, light)
                g.restore()
            }
            frame(x - 44, 126.0, 88.0, 166.0, 16.0, white(0.85))
            box(x - 34, 142.0, 8.0, 118.0, 4.0, white(0.55))
            box(x - 50, 118.0, 100.0, 14.0, 7.0, if (ok[n]) CHORE_GREEN else CREAM)
            for (edge in listOf(-band, band)) wire(listOf(P(x - 42, y(goal[n] + edge)), P(x + 42, y(goal[n] + edge))), 3.0, if (ok[n]) CHORE_GREEN else 0xffc2352b.toInt())
            if (down) {
                wire(listOf(P(x - 12, 92.0), P(x - 12, y(full[n]))), 9.0, ink)
                wire(listOf(P(x - 14, 92.0), P(x - 14, y(full[n]))), 2.5, light)
            }
            put("pichet", x + if (down) 40 else 30, if (down) 62.0 else 72.0, 0.9, if (down) -0.62 else 0.0, if (ok[n]) 0.35 else 1.0)
        }
        return if (ok.all { it }) Turn.Done else out
    }
}

private class Crates : Toy() {
    private class One(val n: Int, val hx: Double, val hy: Double) {
        var x = hx
        var y = hy
        var inside = false
    }
    private val list = shuffled(8).let { spots -> shuffled(9).take(8).mapIndexed { i, n -> One(n, 66.0 + 116 * (spots[i] % 4) + between(-14.0, 14.0), 52.0 + 78 * (spots[i] shr 2) + between(-8.0, 8.0)) } }
    private var held: One? = null
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        var out = Turn.Go
        if (p.pressed) held = list.filter { !it.inside && p.far(it.x, it.y) < 44 }.minByOrNull { p.far(it.x, it.y) }?.also { play("prend") }
        fun crate(n: Int) = 88.0 + 152 * n
        for (n in 0 until 3) {
            val over = held != null && p.on(crate(n), 256.0, 146.0, 110.0)
            put("caisse", crate(n), 256.0, if (over) 1.05 else 1.0)
            disc(crate(n), 256.0, 25.0, CREAM)
            hoop(crate(n), 256.0, 25.0, 3.0, if (over) CHORE_GREEN else WOOD)
            put(FAMILIES[n][0], crate(n), 256.0, 0.68)
        }
        held?.takeIf { !p.down }?.let { one ->
            val n = (0 until 3).find { abs(one.x - crate(it)) <= 73 && abs(one.y - 256) <= 58 }
            if (n != null) {
                if (one.n / 3 == n) {
                    one.inside = true
                    play("pose")
                } else out = Turn.Missed
            }
            held = null
        }
        for (o in list) {
            if (o.inside) continue
            if (o === held) {
                o.x = p.x
                o.y = p.y
            } else {
                val k = 1 - exp(-dt * 12)
                o.x += (o.hx - o.x) * k
                o.y += (o.hy - o.y) * k
                put(THINGS[o.n], o.x, o.y)
            }
        }
        held?.let { put(THINGS[it.n], it.x, it.y - 4, 1.25, sin(t * 9) * 0.08) }
        return if (list.all { it.inside }) Turn.Done else out
    }
}

private val SKIES = listOf(
    listOf(0.0, 0.25, 0.2, 0.12, 0.38, 0.28, 0.55, 0.4, 0.62, 0.72, 0.92, 0.82, 1.0, 0.45),
    listOf(0.0, 0.7, 0.18, 0.2, 0.42, 0.62, 0.6, 0.15, 0.8, 0.55, 1.0, 0.1),
    listOf(0.1, 0.0, 0.32, 0.3, 0.5, 0.52, 0.86, 0.4, 1.0, 0.78, 0.6, 1.0, 0.22, 0.86),
    listOf(0.0, 0.5, 0.22, 0.05, 0.5, 0.2, 0.78, 0.0, 1.0, 0.42, 0.7, 0.72, 0.4, 1.0),
)

private class Stars : Toy() {
    private val flip = Random.nextBoolean()
    private val stars = SKIES.random().chunked(2) { (x, y) -> P(70 + 270 * if (flip) 1 - x else x, 62 + 150 * y) }
    private val others = ArrayList<P>().apply {
        while (size < 5) {
            val at = P(between(40.0, 440.0), between(100.0, 232.0))
            if ((stars + this).all { apart(it, at) > 40 }) add(at)
        }
    }
    private var next = 1
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        var out = Turn.Go
        val all = stars + others
        val near = if (p.down || p.pressed) all.indexOfFirst { p.far(it.x, it.y) < 25 } else -1
        if (near >= 0 && near == next) {
            play(note(next - 1))
            next++
        } else if (near >= 0 && p.pressed && near != next - 1) {
            next = max(1, next - 2)
            out = Turn.Missed
        }
        val done = stars.take(next)
        wire(done, 9.0, 0x40ffd58a)
        wire(done, 3.5, 0xffffe9b0.toInt())
        if (p.down && next < stars.size) wire(listOf(done.last(), P(p.x, p.y)), 2.5, 0x80ffe9b0.toInt())
        all.forEachIndexed { n, s ->
            val lit = n < next
            val last = n == next - 1
            val r = 5 + 1.2 * sin(t * 3 + n * 1.7) + if (last) 2 else 0
            glow(s.x, s.y, r * 4.5, r * 4.5, if (lit) 0xffd58a else 0xa9c4ff, if (lit) 0.9 else 0.55)
            disc(s.x, s.y, r, if (lit) 0xfffff3d0.toInt() else 0xffe6eeff.toInt())
            if (last) hoop(s.x, s.y, 13 + 2 * sin(t * 6), 2.5, 0xffffd58a.toInt())
        }
        // Le modèle, sur son carton : le départ y est plus gros.
        fun small(s: P) = P(398 + (s.x - 205) * 0.36, 262 + (s.y - 137) * 0.36)
        box(332.0, 218.0, 132.0, 88.0, 12.0, CREAM)
        frame(332.0, 218.0, 132.0, 88.0, 12.0, 0xffb98a50.toInt())
        wire(stars.map(::small), 2.5, 0xff7a4630.toInt())
        stars.forEachIndexed { n, s -> small(s).let { disc(it.x, it.y, if (n > 0) 4.0 else 6.5, if (n > 0) WOOD else 0xffff502b.toInt()) } }
        return if (next >= stars.size) Turn.Done else out
    }
}

private class Waves : Toy() {
    val goal = DoubleArray(3) { between(0.12, 0.88) }
    val now = DoubleArray(3) { if (goal[it] > 0.5) goal[it] - between(0.3, 0.45) else goal[it] + between(0.3, 0.45) }
    var held = -1
    var from = 0.0
    val ticks = IntArray(3) { -1 }
    var kept = 0.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        put("ecran", 240.0, 104.0)
        val names = listOf(tr("Vitesse"), tr("Hauteur"), tr("Décalage"))
        fun curve(v: DoubleArray) = List(61) { P(66 + 348 * it / 60.0, 104 + (12 + 42 * v[1]) * sin(it / 60.0 * TURN * (1.2 + 3.4 * v[0]) + v[2] * TURN)) }
        for (i in 1 until 8) wire(listOf(P(62 + 44.5 * i, 40.0), P(62 + 44.5 * i, 168.0)), 1.0, 0x215effb4)
        for (i in 0 until 3) wire(listOf(P(62.0, 72.0 + 32 * i), P(418.0, 72.0 + 32 * i)), 1.0, 0x215effb4)
        if (p.pressed) {
            held = (0 until 3).firstOrNull { p.on(96.0 + 144 * it, 236.0, 140.0, 130.0) } ?: -1
            from = p.x - p.y
        }
        if (!p.down) held = -1
        if (held >= 0) {
            val v = p.x - p.y
            now[held] = clamp(now[held] + (v - from) / 260)
            from = v
        }
        val right = abs(now[0] - goal[0]) < 0.035 && abs(now[1] - goal[1]) < 0.07 && abs(now[2] - goal[2]) < 0.05
        val aim = curve(goal)
        val mine = curve(now)
        wire(aim, 7.0, 0x59f2b84b)
        wire(aim, 3.0, 0xfff2b84b.toInt())
        wire(mine, 7.0, faint(if (right) 0x7ed069 else 0x5dffc0, 0.28))
        wire(mine, 3.0, if (right) 0xffc8ffb0.toInt() else 0xff5dffc0.toInt())
        for (n in 0 until 3) {
            val x = 96.0 + 144 * n
            val tick = floor(now[n] * 24).toInt()
            if (ticks[n] >= 0 && ticks[n] != tick) play("cran")
            ticks[n] = tick
            put("bouton", x, 230.0, if (held == n) 1.1 else 1.02, (now[n] - 0.5) * 4.7)
            write(names[n], x, 288.0, 15.0, CREAM)
        }
        kept = if (right) kept + dt else 0.0
        return if (kept > 0.45) Turn.Done else Turn.Go
    }
}

private class Wires : Toy() {
    val left = shuffled(5)
    val right = shuffled(5)
    val done = ArrayList<Int>()
    var held = -1
    var spark: P? = null
    var sparkAt = -9.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        fun y(i: Int) = 44.0 + 58 * i
        fun cable(a: P, b: P, n: Int) {
            val line = List(21) {
                val k = it / 20.0
                val e = k * k * (3 - 2 * k)
                P(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * e + sin(k * PI) * 14)
            }
            wire(line.map { P(it.x + 2, it.y + 5) }, 13.0, 0x47000000)
            wire(line, 13.0, TINTS[n])
            wire(line.map { P(it.x, it.y - 3) }, 3.0, white(0.45))
        }
        var out = Turn.Go
        if (p.pressed) held = (0 until 5).firstOrNull { left[it] !in done && p.on(60.0, y(it), 130.0, 58.0) } ?: -1
        if (p.pressed && held >= 0) play("prend")
        for (i in 0 until 5) {
            put("borne", 36.0, y(i))
            put("borne", 444.0, y(i))
            for ((x, n, side) in listOf(Triple(36.0, left[i], 1), Triple(444.0, right[i], -1))) {
                wire(listOf(P(x, y(i)), P(x + side * 44, y(i))), 13.0, TINTS[n])
                wire(listOf(P(x, y(i) - 3), P(x + side * 44, y(i) - 3)), 3.0, white(0.45))
                disc(x, y(i), 12.0, 0xff1f1722.toInt())
                sign(intArrayOf(0, 2, 3, 4, 1)[n], x, y(i), 6.5, tint = TINTS[n])
            }
        }
        for (n in done) cable(P(80.0, y(left.indexOf(n))), P(400.0, y(right.indexOf(n))), n)
        if (held >= 0) {
            val n = left[held]
            val to = (0 until 5).firstOrNull { p.on(430.0, y(it), 110.0, 58.0) } ?: -1
            cable(P(80.0, y(held)), P(p.x, p.y), n)
            disc(p.x, p.y, 9.0, 0xffe8ad42.toInt())
            if (!p.down) {
                if (to >= 0) {
                    if (right[to] == n) {
                        done += n
                        spark = P(400.0, y(to))
                        sparkAt = t
                        play("etincelle")
                    } else {
                        done.removeLastOrNull()
                        out = Turn.Missed
                    }
                }
                held = -1
            }
        }
        spark?.takeIf { t - sparkAt < 0.3 }?.let { s ->
            val k = (t - sparkAt) / 0.3
            glow(s.x, s.y, 60.0, 60.0, 0xffe9a0, 1 - k)
            for (i in 0 until 8) disc(s.x + cos(i / 8.0 * TURN) * 46 * k, s.y + sin(i / 8.0 * TURN) * 46 * k, 4 * (1 - k), 0xfffff3b0.toInt())
        }
        return if (done.size >= 5) Turn.Done else out
    }
}

private class Pipes : Toy() {
    private class Cell(val bend: Boolean, var turn: Int) {
        var shown = turn.toDouble()
        val opens get() = if (bend) listOf(turn % 4, (turn + 3) % 4) else listOf(turn % 4, (turn + 2) % 4)
    }
    private val sides = listOf(1 to 0, 0 to 1, -1 to 0, 0 to -1)
    private var from = 0
    private var to = 0
    private var cells = emptyList<Cell>()
    private var wet = 0
    private var kept = 0.0

    init {
        do {
            // Un chemin de gauche à droite, puis de quoi le cacher.
            from = below(HIGH)
            val bends = arrayOfNulls<Boolean>(WIDE * HIGH)
            var y = from
            var by = 2
            for (x in 0 until WIDE) {
                var next = below(HIGH)
                if (next == y && Random.nextDouble() < 0.6) next = (y + 1) % HIGH
                while (y != next) {
                    val d = if (next > y) 1 else 3
                    bends[y * WIDE + x] = (d + 2) % 4 != by
                    by = (d + 2) % 4
                    y += sides[d].second
                }
                bends[y * WIDE + x] = by != 2
                by = 2
            }
            to = y
            cells = bends.map { Cell(it ?: (Random.nextDouble() < 0.6), below(4)) }
        } while (flood().second)
    }

    private fun flood(): Pair<Set<Int>, Boolean> {
        val seen = HashSet<Int>()
        val todo = ArrayDeque(listOf(Triple(0, from, 2)))
        var out = false
        while (todo.isNotEmpty()) {
            val (x, y, by) = todo.removeLast()
            if (x == WIDE && y == to && by == 2) {
                out = true
                continue
            }
            if (x < 0 || y < 0 || x >= WIDE || y >= HIGH || y * WIDE + x in seen) continue
            val ways = cells[y * WIDE + x].opens
            if (by !in ways) continue
            seen += y * WIDE + x
            for (d in ways) if (d != by) todo.addLast(Triple(x + sides[d].first, y + sides[d].second, (d + 2) % 4))
        }
        return seen to out
    }

    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        plate(240.0, Y + SIZE * 2, WIDE * SIZE + 16, HIGH * SIZE + 16)
        if (p.pressed) {
            val x = floor((p.x - X) / SIZE).toInt()
            val y = floor((p.y - Y) / SIZE).toInt()
            if (x in 0 until WIDE && y in 0 until HIGH) {
                cells[y * WIDE + x].turn++
                play("cran")
            }
        }
        val (seen, out) = flood()
        fun water(points: List<P>) {
            wire(points, 11.0, 0xff2f8fe0.toInt())
            wire(points, 5.0, 0xff8fdcff.toInt())
        }
        if (seen.size > wet) play("choix")
        wet = seen.size
        for ((side, row) in listOf(-1 to from, 1 to to)) {
            val cy = Y + SIZE * (row + 0.5)
            val x = if (side > 0) 436.0 else 44.0
            put("tuyau_droit", x, cy)
            if (side < 0 || out) water(listOf(P(x - 24, cy), P(x + 24, cy)))
            put("soupape", x + side * 14, cy, 0.5, if (out) t * 2 else 0.0)
        }
        cells.forEachIndexed { i, c ->
            val x = X + SIZE * (i % WIDE + 0.5)
            val y = Y + SIZE * (i / WIDE + 0.5)
            c.shown += (c.turn - c.shown) * (1 - exp(-dt * 22))
            put(if (c.bend) "tuyau_coude" else "tuyau_droit", x, y, a = c.shown * PI / 2)
            if (i !in seen) return@forEachIndexed
            val (a, b) = c.opens.map { sides[it] }
            water(
                if (c.bend) List(9) { val k = it / 8.0; val q = 1 - k; P(x + 24 * (a.first * q * q + b.first * k * k), y + 24 * (a.second * q * q + b.second * k * k)) }
                else listOf(P(x + 24.0 * a.first, y + 24.0 * a.second), P(x + 24.0 * b.first, y + 24.0 * b.second)),
            )
        }
        kept = if (out) kept + dt else 0.0
        return if (kept > 0.35) Turn.Done else Turn.Go
    }

    private companion object {
        const val WIDE = 5
        const val HIGH = 4
        const val SIZE = 66.0
        const val X = 75.0
        const val Y = 28.0
    }
}

private class Bugs : Toy() {
    private class Bug(val bad: Boolean, var seed: Double, val pace: Double) {
        var born = 0.0
        var x = 0.0
        var y = 0.0
    }
    private val bugs = List(9) { Bug(it >= 5, Random.nextDouble() * 40, between(0.75, 1.15)) }
    private var got = 0
    private var puff: P? = null
    private var puffAt = -9.0
    private var stung = false
    private fun at(k: Double, seed: Double) = P(60 + 360 * (0.5 + 0.5 * sin(k * 0.83 + seed * 2.1)), 60 + 190 * (0.5 + 0.5 * sin(k * 1.17 + seed * 3.7 + 1)))
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        var out = Turn.Go
        for (b in bugs) at(t * b.pace, b.seed).let { b.x = it.x; b.y = it.y }
        val hit = if (p.pressed) bugs.filter { t - it.born > 0.4 && p.far(it.x, it.y) < 36 }.minByOrNull { p.far(it.x, it.y) } else null
        if (hit != null) {
            puff = P(hit.x, hit.y)
            puffAt = t
            stung = hit.bad
            if (hit.bad) {
                got = max(0, got - 2)
                out = Turn.Missed
            } else {
                play(note(got))
                got++
                hit.seed += 7.3 + Random.nextDouble() * 9
                hit.born = t
            }
        }
        for (b in bugs) {
            val k = clamp((t - b.born) / 0.4)
            val a = clamp((at(t * b.pace + 0.05, b.seed).x - b.x) * 0.12, -0.6, 0.6)
            if (!b.bad) glow(b.x, b.y, 46.0, 46.0, 0xfff08a, (0.55 + 0.35 * sin(t * 5 + b.seed)) * k)
            put(if (b.bad) "guepe" else "luciole", b.x, b.y + sin(t * 30 + b.seed) * 1.5, 1.15 * k, a)
        }
        puff?.takeIf { t - puffAt < 0.4 }?.let { s ->
            val k = (t - puffAt) / 0.4
            for (i in 0 until 9) disc(s.x + cos(i / 9.0 * TURN) * 44 * k, s.y + sin(i / 9.0 * TURN) * 44 * k, 5 * (1 - k), if (stung) RED else 0xfffff3a0.toInt())
        }
        pips(240.0, 300.0, min(8, got), 8)
        return if (got >= 8) Turn.Done else out
    }
}

private class Safe : Toy() {
    private val code = IntArray(3).also {
        it[0] = below(20) + 6
        it[1] = (it[0] + 20 + below(20)) % 60
        it[2] = (it[1] + 20 + below(20)) % 60
    }
    private var next = 0
    private var turn = 0.0
    private var last: Double? = null
    private var kept = 0.0
    private var tick = 0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val c = 160.0
        val a = atan2(p.y - c, p.x - c)
        last?.takeIf { p.down && !p.pressed }?.let { turn += veer(it, a) * 0.6 }
        last = if (p.down && p.far(c, c) < 190) a else null
        put("cadran", c, c, 1.18, turn)
        for (n in 0 until 6) {
            val q = n / 6.0 * TURN + turn - PI / 2
            write("${n * 10}", c + cos(q) * 82, c + sin(q) * 82, 17.0, CREAM)
        }
        shape(0xffff502b.toInt(), listOf(P(c - 11, 14.0), P(c + 11, 14.0), P(c, 36.0)))
        // Le nombre sous la flèche.
        val now = (((-turn / TURN * 60) % 60) + 60) % 60
        val sharp = Math.round(now).toInt()
        val off = if (next < 3) abs(((now - code[next] + 90) % 60) - 30) else 9.0
        if (sharp != tick) {
            play("cran")
            tick = sharp
        }
        kept = if (off < 0.85) kept + dt else 0.0
        if (kept > 0.5) {
            kept = 0.0
            next++
            play("cale")
        }
        code.forEachIndexed { i, n ->
            val y = 78.0 + 82 * i
            val ok = i < next
            val on = i == next
            plate(386.0, y, 120.0, 66.0)
            if (on) frame(326.0, y - 33, 120.0, 66.0, 14.0, GOLD)
            write("$n", 372.0, y, 34.0, if (ok) CHORE_GREEN else if (on) WHITE else 0xff8d7a88.toInt())
            if (ok) icon(Icon.Check, 420.0, y, 24.0, CHORE_GREEN) else if (on && kept > 0) arc(420.0, y, 10.0, 5.0, kept / 0.5, CHORE_GREEN)
        }
        return if (next >= 3) Turn.Done else Turn.Go
    }
}

private class Scales : Toy() {
    private val all = listOf(1, 2, 3, 5, 7, 11)
    private val load = shuffled(6).take(3).sumOf { all[it] }
    private val on = BooleanArray(6)
    private var tilt = -1.0
    private var kept = 0.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        fun slot(n: Int) = 52.0 + 75 * n
        val sum = all.indices.sumOf { if (on[it]) all[it] else 0 }
        val px = 240.0
        val py = 66.0
        tilt += (clamp((sum - load) * 0.075, -1.0, 1.0) - tilt) * (1 - exp(-dt * 5))
        val lean = tilt * 0.3 + sin(t * 2.2) * 0.008
        fun end(side: Int) = P(px + side * 124 * cos(lean), py + side * 124 * sin(lean))
        put("pied", px, 136.0, 1.05)
        val pans = listOf(-1, 1).map { side ->
            val e = end(side)
            val low = e.y + 84
            wire(listOf(e, P(e.x - 50, low)), 2.5, 0xffc9a05a.toInt())
            wire(listOf(e, P(e.x + 50, low)), 2.5, 0xffc9a05a.toInt())
            if (side < 0) put("sac", e.x, low - 36, 1.02)
            P(e.x, low)
        }
        var tap = p.pressed
        val count = on.count { it }
        val set = on.clone()
        for (n in 0 until 6) {
            val size = 0.62 + 0.035 * all[n]
            val row = (0 until n).count { set[it] }
            val (x, y) = if (set[n]) pans[1].x + (row - (count - 1) / 2.0) * min(34.0, 104.0 / count) to pans[1].y - 22 * size - 4 else slot(n) to 276.0
            if (!set[n]) plate(slot(n), 282.0, 66.0, 62.0)
            put("poids", x, y, if (set[n]) size * 0.85 else size)
            write("${all[n]}", x, y + 6 * size, if (set[n]) 13.0 else 18.0)
            if (tap && p.on(x, y, if (set[n]) 34.0 else 72.0, if (set[n]) 56.0 else 72.0)) {
                on[n] = !set[n]
                tap = false
                play(if (set[n]) "prend" else "pose")
            }
        }
        for (pan in pans) put("plateau", pan.x, pan.y + 8)
        wire(listOf(end(-1), end(1)), 10.0, 0xffa9772a.toInt())
        wire(listOf(end(-1), end(1)), 5.0, 0xfff0c060.toInt())
        disc(px, py, 10.0, 0xffe8ad42.toInt())
        disc(px, py, 4.0, 0xff7a5520.toInt())
        kept = if (sum == load) kept + dt else 0.0
        if (kept > 0) glow(px, py, 60.0, 60.0, CHORE_GREEN, 0.7)
        return if (kept > 0.7) Turn.Done else Turn.Go
    }
}

/** Le dessin à refaire est le grand feu de la carte où l'on joue. */
private class Puzzle(val fire: P, val wide: Double) : Toy() {
    private val order = generateSequence { shuffled(9) }.first { l -> l.withIndex().count { (i, n) -> i == n } <= 1 }.toMutableList()
    private var held = -1
    private val cut = Rect()
    private val to = RectF()
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val size = 88.0
        val x0 = 108.0
        val y0 = 28.0
        fun at(i: Int) = P(x0 + size * (i % 3 + 0.5), y0 + size * (i / 3 + 0.5))
        box(x0 - 9, y0 - 9, 282.0, 282.0, 10.0, 0xfff3e2bd.toInt())
        fun tile(n: Int, x: Double, y: Double, k: Double) {
            val b = picture ?: return
            val unit = b.width / wide
            val sx = (fire.x - 8.25 + 5.5 * (n % 3)) * unit
            val sy = (fire.y - 8.25 + 5.5 * (n / 3)) * unit
            cut.set(sx.toInt(), sy.toInt(), (sx + 5.5 * unit).toInt(), (sy + 5.5 * unit).toInt())
            val half = (size * k / 2 - 1).toFloat()
            to.set(x.toFloat() - half, y.toFloat() - half, x.toFloat() + half, y.toFloat() + half)
            g.drawBitmap(b, cut, to, null)
        }
        val over = (0 until 9).firstOrNull { val c = at(it); p.on(c.x, c.y, size, size) } ?: -1
        if (p.pressed && over >= 0) {
            held = over
            play("prend")
        }
        order.forEachIndexed { i, n ->
            val c = at(i)
            if (i != held) tile(n, c.x, c.y, 1.0)
            if (i == over && held >= 0 && i != held) frame(c.x - 43, c.y - 43, 86.0, 86.0, 4.0, GOLD)
        }
        if (held >= 0) {
            if (p.down) {
                box(p.x - 50, p.y - 46, 100.0, 104.0, 14.0, 0x66000000)
                tile(order[held], p.x, p.y, 1.08)
            } else {
                if (over >= 0 && over != held) {
                    order[over] = order[held].also { order[held] = order[over] }
                    play("carte")
                }
                held = -1
            }
        }
        return if (held < 0 && order.withIndex().all { (i, n) -> i == n }) Turn.Done else Turn.Go
    }
}

private class Pairs(val from: Double) : Toy() {
    private val cards = shuffled(9).take(5).let { kinds -> shuffled(10).map { kinds[it shr 1] } }
    private val found = ArrayList<Int>()
    private val open = ArrayList<Int>()
    private var wait = 0.0
    private val turn = DoubleArray(10) { 1.0 }
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val show = t - from < 1.5
        if (open.size == 2 && t > wait) {
            if (cards[open[0]] != cards[open[1]]) play("carte")
            open.clear()
        }
        cards.forEachIndexed { i, n ->
            val x = 72.0 + 84 * (i % 5)
            val y = 94.0 + 132 * (i / 5)
            val won = i in found
            val up = show || won || i in open
            if (p.pressed && !up && open.size < 2 && p.on(x, y, 82.0, 124.0)) {
                open += i
                play("carte")
                if (open.size == 2) {
                    if (cards[open[0]] == cards[open[1]]) {
                        found += open
                        open.clear()
                        play(note(found.size / 2))
                    } else wait = t + 0.75
                }
            }
            turn[i] += ((if (up) 1 else -1) - turn[i]) * (1 - exp(-dt * 14))
            val k = turn[i]
            val w = max(0.06, abs(k))
            g.save()
            g.translate(x.toFloat(), y.toFloat())
            box(-36 * w + 3, -50.0, 72 * w, 112.0, 10.0, 0x4d000000)
            g.scale(w.toFloat(), 1f)
            if (k > 0) {
                box(-36.0, -56.0, 72.0, 112.0, 10.0, 0xfffbf0d9.toInt())
                frame(-32.0, -52.0, 64.0, 104.0, 7.0, if (won) CHORE_GREEN else 0xffe2c48e.toInt())
                put(THINGS[n], 0.0, 0.0, 1.02)
            } else {
                box(-36.0, -56.0, 72.0, 112.0, 10.0, 0xffb53a34.toInt())
                frame(-31.0, -51.0, 62.0, 102.0, 7.0, 0xfff2b84b.toInt())
                for ((dx, dy) in listOf(0 to -26, -14 to 0, 14 to 0, 0 to 26)) disc(dx.toDouble(), dy.toDouble(), 7.0, 0xfff2b84b.toInt())
                disc(0.0, 0.0, 6.0, 0xfffbf0d9.toInt())
            }
            g.restore()
        }
        return if (found.size >= 10) Turn.Done else Turn.Go
    }
}

private class Clockwork : Toy() {
    private val h = below(12)
    private val m = below(12) * 5
    private val text = "${(if (h == 0) 12 else h) + if (h != 0 && Random.nextBoolean()) 12 else 0} h ${m.toString().padStart(2, '0')}"
    private val hands = doubleArrayOf(((h + 4 + below(5)) % 12) / 12.0 * TURN, ((m / 5 + 3 + below(6)) % 12) / 12.0 * TURN)
    private var held = -1
    private var tick = 0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        put("horloge", 162.0, 160.0, 1.12)
        val cx = 162.0
        val cy = 160.0
        val a = (atan2(p.x - cx, cy - p.y) + TURN) % TURN
        fun tip(q: Double, r: Double) = P(cx + sin(q) * r, cy - cos(q) * r)
        // On prend l'aiguille la plus proche du doigt.
        if (p.pressed && p.far(cx, cy) < 160) {
            val d = hands.mapIndexed { n, q -> listOf(0.4, 0.7, 1.0).minOf { k -> tip(q, (if (n == 1) 96 else 62) * k).let { p.far(it.x, it.y) } } }
            held = if (d[0] < d[1]) 0 else 1
            play("prend")
        }
        if (!p.down) held = -1
        if (held == 1) hands[1] = (Math.round(a / TURN * 60) % 60) / 60.0 * TURN else if (held == 0) hands[0] = a
        val now = if (held < 0) tick else Math.round(hands[held] / TURN * 60).toInt()
        if (now != tick) {
            play("cran")
            tick = now
        }
        val right = listOf(abs(veer(hands[0], (h + m / 60.0) / 12 * TURN)) < 0.13, abs(veer(hands[1], m / 60.0 * TURN)) < 0.06)
        for ((n, r, w) in listOf(Triple(0, 62.0, 11.0), Triple(1, 96.0, 7.0))) {
            val line = listOf(tip(hands[n], -14.0), tip(hands[n], r))
            wire(line.map { P(it.x + 2, it.y + 4) }, w, 0x403c1e0a)
            wire(line, w, if (held == n) 0xffff502b.toInt() else BOARD_INK)
        }
        disc(cx, cy, 10.0, 0xffe8ad42.toInt())
        disc(cx, cy, 4.0, 0xff7a5520.toInt())
        plate(386.0, 120.0, 156.0, 76.0)
        write(text, 386.0, 122.0, 34.0, 0xffffe0a0.toInt())
        listOf(tr("Petite aiguille"), tr("Grande aiguille")).forEachIndexed { n, name ->
            plate(386.0, 192.0 + 34 * n, 156.0, 28.0)
            disc(324.0, 192.0 + 34 * n, 6.0, if (right[n]) CHORE_GREEN else 0xff5b4654.toInt())
            write(name, 338.0, 192.0 + 34 * n, 14.0, CREAM, Paint.Align.LEFT)
        }
        return if (right.all { it } && held < 0) Turn.Done else Turn.Go
    }
}

private class Seam : Toy() {
    private val a = Random.nextDouble() * TURN
    private val b = Random.nextDouble() * TURN
    private var k = 0.0
    private var slip = -9.0
    private var tick = 0
    private fun at(k: Double) = P(44 + 392 * k, 160 + 44 * sin(k * 7.2 + a) + 26 * sin(k * 15 + b))
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        put("tissu", 240.0, 160.0, 1.06)
        var out = Turn.Go
        val here = at(k)
        val finger = P(p.x, p.y)
        fun slips() {
            slip = t
            k = max(0.0, k - 0.16)
            out = Turn.Missed
        }
        if (p.down && t - slip > 0.5) {
            // Un doigt cache ce qu'il suit : il a un peu plus de marge qu'une souris.
            if (apart(here, finger) < 52) {
                var best = k
                var d = apart(here, finger)
                var q = k
                while (q <= min(1.0, k + 0.09)) {
                    val e = apart(at(q), finger)
                    if (e < d) {
                        d = e
                        best = q
                    }
                    q += 0.004
                }
                if (d > 23 && k > 0.01) slips() else if (d <= 23) k = best
            } else if (k > 0.01 && !p.pressed) slips()
        }
        var q = k
        while (q <= 1) {
            at(q).let { disc(it.x, it.y, 3.0, white(0.75)) }
            q += 0.022
        }
        wire(List(60) { at(k * it / 59) }, 2.5, 0x80141e3c.toInt())
        q = 0.0
        while (q + 0.018 < k) {
            val x = at(q)
            val y = at(q + 0.018)
            wire(listOf(P(x.x, x.y + 2), P(y.x, y.y + 2)), 6.0, 0x59141e3c)
            wire(listOf(x, y), 6.0, 0xffffd04a.toInt())
            q += 0.03
        }
        at(1.0).let { disc(it.x, it.y, 9.0, CHORE_GREEN) }
        at(0.0).let { disc(it.x, it.y, 6.0, 0xffffd04a.toInt()) }
        val step = floor(k / 0.06).toInt()
        if (step > tick) play("cran")
        tick = step
        val now = at(k)
        if (!p.down) hoop(now.x, now.y, 15 + 3 * sin(t * 5), 3.0, WHITE)
        put("aiguille", now.x + 32, now.y - 32, 0.95, if (p.down) sin(t * 18) * 0.12 else 0.0)
        return if (k >= 0.985) Turn.Done else out
    }
}

private class Crank(val seed: Double) : Toy() {
    private var turn = 0.0
    private var last: Double? = null
    private var pace = 0.0
    private var kept = 0.0
    private var tick = 0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val cx = 156.0
        val cy = 166.0
        val a = atan2(p.y - cy, p.x - cx)
        var by = 0.0
        last?.takeIf { p.down && !p.pressed }?.let {
            by = veer(it, a)
            turn += by
        }
        last = if (p.down && p.far(cx, cy) < 200) a else null
        if (dt > 0) pace += (abs(by) / dt / TURN - pace) * (1 - exp(-dt * 5))
        val goal = 1.35 + 0.45 * sin((t - seed) * 0.8)
        val right = abs(pace - goal) < 0.42
        fun spot(v: Double, r: Double): P {
            val q = PI * (0.75 + 1.5 * clamp(v / 2.8))
            return P(382 + cos(q) * r, 128 + sin(q) * r)
        }
        kept = clamp(kept + if (right) dt else -dt * 0.35, 0.0, 4.0)
        val step = floor(turn / 0.8).toInt()
        if (step != tick) {
            play("cran")
            tick = step
        }
        disc(cx, cy + 4, 116.0, 0x40000000)
        disc(cx, cy, 112.0, 0xff333c4b.toInt())
        hoop(cx, cy, 104.0, 5.0, if (right) CHORE_GREEN else 0xff59657a.toInt())
        put("manivelle", cx, cy, a = turn)
        put("manometre", 382.0, 128.0, 1.3)
        wire(List(13) { spot(goal - 0.42 + 0.84 * it / 12, 45.0) }, 9.0, if (right) CHORE_GREEN else 0xff58a34a.toInt())
        wire(listOf(spot(pace, -12.0), spot(pace, 48.0)), 5.0, 0xffe0483a.toInt())
        disc(382.0, 128.0, 9.0, 0xff241b2b.toInt())
        gauge(382.0, 250.0, 130.0, kept / 3.8)
        return if (kept >= 3.8) Turn.Done else Turn.Go
    }
}

private class Keypad(t: Double) : Toy() {
    private val code = shuffled(9).take(5)
    private val keys = shuffled(9)
    private var said = 0
    private var until = t + 2.6
    private var lit = -1
    private var litAt = -9.0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        val show = t < until
        var out = Turn.Go
        box(84.0, 14.0, 312.0, 74.0, 14.0, 0xff141f22.toInt())
        frame(84.0, 14.0, 312.0, 74.0, 14.0, 0xff7a8296.toInt())
        for (n in 0 until 5) {
            val x = 128.0 + 56 * n
            if (show || n < said) sign(code[n], x, 51.0, 17.0, if (show) 1.0 else 0.9) else box(x - 14, 64.0, 28.0, 5.0, 2.0, 0xff41595a.toInt())
        }
        if (show) box(96.0, 80.0, 288 * clamp((until - t) / 2.6), 4.0, 2.0, GOLD)
        keys.forEachIndexed { i, n ->
            val x = 240.0 + 84 * (i % 3 - 1)
            val y = 132.0 + 72 * (i / 3)
            val over = !show && p.on(x, y, 82.0, 70.0)
            val hot = lit == i && t - litAt < 0.15
            put("touche", x, y + if (hot || (over && p.down)) 3 else 0, 0.98, alpha = if (show) 0.55 else 1.0)
            sign(n, x, y - 2 + if (hot) 3 else 0, 15.0, if (show) 0.4 else 1.0)
            if (!over || !p.pressed || out != Turn.Go) return@forEachIndexed
            lit = i
            litAt = t
            if (code[said] == n) {
                play("bip")
                if (++said >= 5) out = Turn.Done
            } else {
                said = 0
                until = t + 2.6
                out = Turn.Missed
            }
            if (out == Turn.Done) said = 4
        }
        return out
    }
}

private class Scope(val kind: String) : Toy() {
    private val seed = Random.nextDouble() * 40
    private var ax = 240.0
    private var ay = 160.0
    private var kept = 0.0
    private var time = 0.0
    private var tick = 0
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        time += min(dt, 0.05)
        val q = time * 0.62 + seed
        fun spot(q: Double) = P(
            240 + 150 * sin(q) + 34 * sin(q * 2.7 + 1),
            if (kind == "comete") 140 + 72 * sin(q * 1.6 + 2) + 18 * sin(q * 4.1) else 196 + 26 * sin(q * 1.9) + 8 * sin(q * 5),
        )
        val (x, y) = spot(q)
        if (kind == "bateau") {
            fill.color = 0xff16335c.toInt()
            g.drawRect(0f, 216f, 480f, 320f, fill)
            for (i in 0 until 5) wire(List(25) { P(it * 20.0, 222 + 20 * i + 3 * sin(it * 1.3 + t * 2 + i)) }, 2.5, faint(0x7cc4ff, 0.4 - 0.06 * i))
        }
        if (kind != "comete") {
            glow(x, y, 70.0, 50.0, 0xffd58a, 0.35)
            put(kind, x, y + sin(t * 5) * 1.5, 0.72)
            if (kind == "train") for (i in 0 until 5) {
                val k = (t * 0.9 + i / 5.0) % 1
                disc(x - 20 + 40 * k, y - 26 - 34 * k, 4 + 9 * k, faint(0xe6ecff, 0.4 * (1 - k)))
            }
        } else {
            for (i in 9 downTo 1) spot(q - i * 0.055).let { disc(it.x, it.y, 9 - i * 0.75, faint(0x8fd0ff, 0.4 - i * 0.035)) }
            glow(x, y, 44.0, 44.0, 0xbfe8ff, 1.0)
            disc(x, y, 8.0, WHITE)
        }
        val k = 1 - exp(-dt * 4.5)
        if (p.x >= 0) {
            ax += (p.x - ax) * k
            ay += (p.y - ay) * k
        }
        val right = hypot(ax - x, ay - y) < 27
        kept = clamp(kept + if (right) dt else -dt * 0.4, 0.0, 4.0)
        val step = floor(kept / 0.55).toInt()
        if (step > tick) play("cran")
        tick = step
        hoop(ax, ay, 420.0, 600.0, 0xe60c0812.toInt())
        put("viseur", ax, ay, 0.86)
        hoop(ax, ay, 27.0, 3.0, if (right) CHORE_GREEN else white(0.8))
        for ((dx, dy) in listOf(1 to 0, 0 to 1, -1 to 0, 0 to -1)) wire(listOf(P(ax + dx * 34, ay + dy * 34), P(ax + dx * 58, ay + dy * 58)), 3.0, if (right) CHORE_GREEN else white(0.6))
        gauge(240.0, 302.0, 200.0, kept / 3.6)
        return if (kept >= 3.6) Turn.Done else Turn.Go
    }
}

private class Lanterns : Toy() {
    private val on = BooleanArray(5) { true }
    private fun flip(i: Int) = listOf(i - 1, i, i + 1).forEach { if (it in 0 until 5) on[it] = !on[it] }
    init {
        do {
            on.fill(true)
            shuffled(5).take(2 + below(2)).forEach(::flip)
        } while (on.all { it })
    }
    override fun Desk.step(p: Finger, t: Double, dt: Double): Turn {
        ground()
        wire(listOf(P(0.0, 54.0), P(120.0, 66.0), P(240.0, 70.0), P(360.0, 66.0), P(480.0, 54.0)), 6.0, BOARD_INK)
        for (n in 0 until 5) {
            val x = 64.0 + 88 * n
            val over = p.on(x, 150.0, 86.0, 200.0)
            if (on[n]) glow(x, 156.0, 90.0, 96.0, 0xffc85a, 0.65 + 0.08 * sin(t * 9 + n * 2))
            put(if (on[n]) "lanterne_allumee" else "lanterne_eteinte", x, 136.0, if (over && p.down) 1.12 else 1.05)
        }
        if (p.pressed) (0 until 5).find { p.on(64.0 + 88 * it, 150.0, 86.0, 200.0) }?.let {
            flip(it)
            play("etincelle")
        }
        pips(240.0, 268.0, on.count { it }, 5)
        return if (on.all { it }) Turn.Done else Turn.Go
    }
}
