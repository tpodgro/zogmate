package com.zogmate.flame

import com.zogmate.model.Mood
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/** Une forme pleine, ou un trait si `width` compte. `tool` : un morceau de la planche d'outils. */
class Stroke internal constructor(
    val color: Int,
    val alpha: Double,
    val width: Double,
    val points: List<P>,
    val closed: Boolean = width == 0.0,
    val tool: Wardrobe.Picture? = null,
    /** Dans la peau, ou une facette de pierre taillée : à plat, elle s'arrête au bord de la flamme. */
    val cut: Boolean = false,
    /** Comment elle tourne avec une flamme en volume. */
    internal val tie: Tie? = null,
    /** Une face d'un objet en volume : sans joint avec ses voisines. */
    val seam: Boolean = false,
)

/**
 * Comment la tête emporte une forme : posée sur la peau, tenue à la main, au cou… `side` : 1,
 * devant seulement ; -1, dans le dos seulement ; 2, devant mais dessinée vue de dos ; 3, sous le
 * menton. Mêmes règles que `turnHead`, dans `scene.js`.
 */
internal class Tie(
    val hold: Hold, val side: Int = 0, val axe: DoubleArray? = null, val twin: Boolean = false,
    /** Le point par lequel la peau tient un petit motif : il tourne d'un bloc. */
    val motif: P? = null,
    /** Un verre de lunettes : il reste plat. */
    val lens: Boolean = false,
    val from: Double = 0.0, val to: Double = 0.0, val midline: DoubleArray? = null,
)

internal enum class Hold { Still, Hide, Ball, Glass, Rigid, Beard, Lips, Back, Suit, Neck, Hand, OtherHand }

/** Un œil : rayon (0 : il rit, fermé), part cachée par la paupière puis par la joue, pente, pupille. */
internal class Eye(val r: Double, val lid: Double, val cheek: Double, val tilt: Double, val pupil: Double)

private fun eye(r: Int, lid: Double = 0.0, cheek: Double = 0.0, tilt: Int = 0, pupil: Int = 20) =
    Eye(r.toDouble(), lid, cheek, tilt.toDouble(), pupil.toDouble())

private val LAUGH = eye(0, pupil = 0)
private val ROUND = eye(42)
private val SLY = eye(44, 0.28, 0.18, 2, 19)
private val SHY = eye(39, pupil = 23)
private val WOW = eye(45, pupil = 14)
private val COOL = eye(46, 0.37, 0.0, -5, 22)
private val BITE = eye(43, 0.12, 0.0, 0, 18)
private val DREAM = eye(43, 0.36, 0.0, 6, 20)
private val GRUMPY = eye(43, 0.3, 0.0, -11, 18)
private val SINGLE = eye(56, pupil = 26)

/** Une bouche : demi-largeur, sourire, travers, ouverture au repos, et son détail. */
internal class Look(val name: String, val eyes: List<Eye>, val mouth: DoubleArray, val extra: String = "")

private fun mouth(w: Int, smile: Double, skew: Double = 0.0, open: Double = 0.0) = doubleArrayOf(w.toDouble(), smile, skew, open)

internal val FACES = listOf(
    Look("Joyeux", listOf(ROUND, ROUND), mouth(36, 1.0)),
    Look("Rieur", listOf(LAUGH, LAUGH), mouth(40, 0.9, 0.0, 0.55)),
    Look("Malicieux", listOf(SLY, SLY), mouth(34, 0.7, 1.0)),
    Look("Timide", listOf(SHY, SHY), mouth(15, 0.9), "blush"),
    Look("Étonné", listOf(WOW, WOW), mouth(13, 0.0, 0.0, 0.5)),
    Look("Blasé", listOf(COOL, COOL), mouth(26, 0.1, 0.7)),
    Look("Taquin", listOf(ROUND, LAUGH), mouth(34, 0.9), "tongue"),
    Look("Cyclope", listOf(SINGLE), mouth(32, 0.9), "one"),
    Look("Croqueur", listOf(BITE, BITE), mouth(42, 0.8), "fangs"),
    Look("Rêveur", listOf(DREAM, DREAM), mouth(20, 0.8)),
    Look("Grognon", listOf(GRUMPY, GRUMPY), mouth(28, -0.8)),
)
val FACE_NAMES = FACES.map { it.name }

/** Les yeux qu'on peut choisir : deux yeux de [FACES], ou un dessin à part. */
private val EYES: List<Any> = listOf(
    listOf(ROUND, ROUND), listOf(LAUGH, LAUGH), listOf(SLY, SLY), listOf(SHY, SHY), listOf(WOW, WOW),
    listOf(COOL, COOL), listOf(DREAM, DREAM), listOf(GRUMPY, GRUMPY), listOf(ROUND, LAUGH),
    "pearl", "heart", "star", "sparkle", "spiral", "cat", "lash", listOf(ROUND, ROUND), listOf(BITE, BITE),
)
private const val CYCLOPS = 17
private val MOUTHS: List<Pair<DoubleArray, String>> = listOf(
    mouth(36, 1.0) to "", mouth(40, 0.9, 0.0, 0.55) to "", mouth(34, 0.7, 1.0) to "", mouth(15, 0.9) to "",
    mouth(13, 0.0, 0.0, 0.5) to "", mouth(26, 0.1, 0.7) to "", mouth(34, 0.9) to "tongue", mouth(42, 0.8) to "fangs",
    mouth(28, -0.8) to "", mouth(30, 0.6) to "cat", mouth(36, 0.9) to "rabbit", mouth(45, 0.9, 0.0, 0.5) to "grin",
    mouth(30, 0.4) to "lips",
)

internal const val INK = 0x141518
private const val WHITE = 0xffffff
private const val TONGUE = 0xff6f61
private const val RED = 0xe2264d

internal fun Form.oneEyed() =
    wears("yeux").let { if (it > 0) it == CYCLOPS else FACES[face - 1].extra == "one" }

private fun List<P>.moved(put: (P) -> P) = map(put)
private fun twinkle(has: (Char) -> Boolean, x: Double, t: Double) =
    if (has('c')) 1 - clamp(t) * 0.35 * (1 + sin(t * 3.1 + x)) else 1.0

/** Une couche vit autour d'un point : elle se balance, gonfle, tourne ou glisse. */
private fun Layer.alive(t: Double, phase: Double, level: Double, points: List<P> = this.points): List<P> {
    val v = life
    if (v == null || t <= 0) return points
    val on = clamp(t)
    val wave = on * sin(t * v[3] + phase + v[4])
    val angle = v[2] * wave * (1 + level) + v[6] * t
    val size = 1 + v[5] * wave
    val c = cos(angle) * size
    val s = sin(angle) * size
    // Une aile se referme et se rouvre, un poisson se retourne.
    val thin = if (v.size < 20) 1.0 else 1 - on * v[17] * (0.5 - 0.5 * sin(t * v[18] + phase + v[19]))
    val made = points.map { val x = (it.x - v[0]) * thin; P(v[0] + x * c - (it.y - v[1]) * s + v[7] * wave, v[1] + x * s + (it.y - v[1]) * c + v[8] * wave) }
    if (v.size < 17) return made
    // Une houle la parcourt : ce qui est loin de son ancre bouge plus.
    val power = on * (1 + 0.6 * level)
    return points.mapIndexed { i, p ->
        val far = if (v[16] > 0) hypot(p.x - v[14], p.y - v[15]) / v[16] else if (v[16] < 0) abs(p.y - v[15]) / -v[16] else 1.0
        val k = power * clamp(far) * sin(v[11] * p.x + v[12] * p.y - v[13] * t + phase)
        P(made[i].x + v[9] * k, made[i].y + v[10] * k)
    }
}

/** Ce que l'ouverture d'une barbe montre : la peau de la flamme. */
private const val SKIN = -1
private val LIPS = Tie(Hold.Lips, 1)

/** Sa barbe couvre-t-elle sa bouche ? */
internal fun Form.mouthInBeard() = closet != null && wears("barbe") in closet.bearded

/** Le même trait, à la couleur de la flamme s'il en montre la peau. */
internal fun Stroke.onSkin(form: Form, flame: Int) =
    if (color != SKIN) this else Stroke(form.colorAt(flame, points.sumOf { it.y } / points.size), alpha, width, points, tie = tie)

/** Le visage d'un instant. `gaze` : où il regarde, de -1 à 1. */
fun flameFace(
    form: Form, mood: Mood, now: Now, gaze: P = P(0.0, 0.0), blink: Boolean = false, solid: Boolean = false,
    /** Reçoit où est la bouche, et si elle est fermée. */
    mouthAt: ((P, Boolean) -> Unit)? = null,
): List<Stroke> {
    val t = now.t
    val pose = now.pose
    val look = FACES[form.face - 1]
    val closet = form.closet
    val eyesWorn = form.wears("yeux")
    val mouthWorn = form.wears("bouche")
    val own = mouthWorn - MOUTHS.size
    val chosen = when {
        mouthWorn == 0 || closet == null -> null
        own <= 0 -> MOUTHS[mouthWorn - 1]
        else -> closet.mouth(own)
    }
    val on = clamp(t)
    val extra = chosen?.second ?: look.extra
    val talking = mood == Mood.Talking
    val away = mood == Mood.Away
    val shout = if (talking) now.shout else 0.0
    val level = if (talking) clamp(now.level) else 0.0
    val one = form.oneEyed()
    val my0 = pose.sag * 150
    val parts = mutableListOf<Stroke>()
    val bearded = form.mouthInBeard()
    var tie: Tie? = null // Au milieu d'une barbe, la bouche la suit au lieu de la peau.
    fun add(color: Int, width: Double, points: List<P>, alpha: Double = 1.0) {
        if (points.isNotEmpty()) parts.add(Stroke(color, alpha, width, points.map { P(it.x, it.y + my0) }, tie = tie))
    }
    fun layers(slot: String, n: Int, keep: ((Char) -> Boolean) -> Boolean, put: (has: (Char) -> Boolean, pts: List<P>, l: Layer) -> Pair<List<P>, Double>) {
        for (l in closet?.layers(slot, n).orEmpty().vivid(t, 0.0, 0.0)) {
            val has = { f: Char -> f in l.flags }
            if (!keep(has)) continue
            val (pts, alpha) = put(has, l.alive(t, 0.0, 0.0), l)
            add(rgb(l.color), l.width, if (l.width > 0 && has('o')) pts + pts.first() else pts, l.alpha * alpha)
        }
    }
    val high = 246 - 14 * shout
    fun arc(c: Double, w: Double, from: Double, by: Double) = List(11) { i ->
        val k = i / 10.0
        P(c - w + 2 * w * k, from + 4 * by * k * (1 - k))
    }

    val glasses = form.wears("lunettes")
    val clear = glasses > 0 && closet?.layers("lunettes", glasses)?.find { 'v' in it.flags && it.width == 0.0 }?.let { it.alpha < 0.3 } == true
    val hides = glasses > 0 && !clear
    val hidden = closet != null && glasses in closet.hiding
    val hiddenLeft = hidden || (closet != null && glasses in closet.hidingLeft)
    val choice: Any = if (eyesWorn in 1..EYES.size) EYES[eyesWorn - 1] else if (eyesWorn > 0) eyesWorn - EYES.size else look.eyes
    val count = if (one) (if (hides && !away) 0 else 1) else 2
    for (i in 0 until count) {
        val s = if (i == 1 || one) 1.0 else -1.0
        val c = if (one) 200.0 else 200 + s * 62
        if (!one && (if (i == 0) hiddenLeft else hidden)) continue
        if (away) {
            add(INK, 15.0, arc(c, 40.0, high + 6, 20.0))
            continue
        }
        if (mood == Mood.Deaf) {
            add(INK, 16.0, listOf(P(c + s * 34, high - 24), P(c - s * 24, high), P(c + s * 34, high + 24)))
            continue
        }
        val big = 1 + 0.05 * level + 0.1 * shout
        val shut = if (blink) 0.12 else 1.0
        if (!one && choice is Int) {
            layers("yeux", choice, { true }) { has, pts, l ->
                val size = big * (if (has('g')) 1 + 0.18 * level - 0.3 * shout else 1.0)
                val side = if (has('m')) s else 1.0
                val fall = if (has('y')) (t * 0.45 + (if (s > 0) 0.5 else 0.0)) % 1 else 0.0
                val ox = if (has('p')) gaze.x * 9 else 0.0
                val oy = if (has('p')) gaze.y * 9 else 0.0
                val alpha = twinkle(has, l.points.first().x, t) * (if (has('y')) mixed(1.0, sin(min(1.0, fall * 1.15) * PI), on) else 1.0)
                pts.moved { P(c + it.x * side * size + ox, high + (it.y * size + oy) * shut + on * fall * 34) } to alpha
            }
            continue
        }
        if (!one && choice is String) {
            drawnEye(choice, ::add, c, high, s, gaze, t, level, shout, blink)
            if (choice != "lash") continue
        }
        @Suppress("UNCHECKED_CAST")
        val e = when {
            one -> SINGLE
            choice is List<*> -> (choice as List<Eye>).let { it.getOrNull(i) ?: it[0] }
            else -> ROUND
        }
        if (e.r == 0.0) {
            add(INK, 16.0, arc(c, 36.0, high + 12, -26 - 10 * shout))
            continue
        }
        val wide = (if (talking) 0.45 - 0.2 * level else 1.0) * (1 - shout)
        val r = e.r * big
        val lid = e.lid * wide
        val cheek = e.cheek * wide
        fun ball(q: Double, ox: Double, oy: Double, edge: Double) = List(28) { n ->
            val a = n / 28.0 * TAU
            val px = ox + cos(a) * q
            var py = oy + sin(a) * q
            if (lid > 0) py = max(py, -r + 2 * r * lid + e.tilt * wide * px / r * s + edge)
            if (cheek > 0) py = min(py, r - 2 * r * cheek - edge)
            P(c + px, high + py * shut)
        }
        add(INK, 0.0, ball(r, 0.0, 0.0, 0.0))
        val pupil = e.pupil * (1 - 0.45 * shout)
        val far = max(0.0, r - pupil - 5)
        add(
            WHITE, 0.0,
            ball(
                pupil, gaze.x * far + sin(t * 41) * 3 * shout,
                gaze.y * far * (1 - lid - cheek) + r * lid * 0.9 - r * cheek * 0.9 + cos(t * 37) * 3 * shout,
                if (blink) 60.0 else 0.0,
            ),
        )
    }
    if (look.extra == "blush" && !away) for (s in listOf(-1, 1)) {
        add(0xff4a5e, 0.0, List(20) { P(200 + s * 98 + cos(it / 20.0 * TAU) * 20, 298 + sin(it / 20.0 * TAU) * 12) }, 0.38)
    }

    // La bouche.
    val m = chosen?.first ?: look.mouth
    var w = m[0]
    var smile = m[1] * min(1.0, m[0] / 32) // Un petit sourire reste un sourire, pas un V.
    var skew = m[2]
    var open = m[3]
    var my = if (one) 320.0 else 313.0
    if (bearded) tie = LIPS
    // Les poils s'ouvrent autour d'elle : on la voit sur une barbe de toutes les couleurs.
    fun parting(up: (Double) -> Double, down: (Double) -> Double, wide: Double) {
        if (bearded) add(SKIN, 0.0, List(36) {
            val k = cos(it / 36.0 * TAU)
            val s = sin(it / 36.0 * TAU)
            P(200 + k * (wide + 15), (if (s < 0) up(k) else down(k)) + s * 14)
        })
    }
    if (mood == Mood.Mute) {
        // Un pansement posé un peu de travers.
        fun plaster(ox: Double, oy: Double, w: Double, h: Double, r: Double) = List(24) { i ->
            val c = i / 6
            val q = (c - 1 + i % 6 / 5.0) * PI / 2
            val x = (if (c < 2) 1 else -1) * (w - r) + cos(q) * r
            val y = (if (c % 3 != 0) 1 else -1) * (h - r) + sin(q) * r
            P(200 + ox + x * cos(-0.1) - y * sin(-0.1), my + 5 + oy + x * sin(-0.1) + y * cos(-0.1))
        }
        add(INK, 0.0, plaster(0.0, 0.0, 47.0, 21.0, 13.0))
        add(0xffe3cf, 0.0, plaster(0.0, 0.0, 42.0, 16.0, 9.0))
        add(0xf3b99b, 0.0, plaster(0.0, 0.0, 15.0, 16.0, 2.0))
        for (x in listOf(-28.0, 28.0)) for (y in listOf(-6.0, 6.0)) add(INK, 0.0, plaster(x, y - x * 0.1, 2.7, 2.7, 2.7))
        return parts
    }
    if (mood == Mood.Deaf) {
        parting({ my + 5 }, { my + 5 }, 32.0)
        add(INK, 10.0, List(17) { P(168.0 + 4 * it, my + 5 + 6 * sin(it / 16.0 * TAU * 1.5 + t * 3)) })
        return parts
    }
    // Une voix ne fait pas que s'ouvrir : elle s'arrondit et s'étire aussi.
    val beat = 0.5 + 0.5 * sin(t * 13 + form.phase)
    val vowel = 0.5 + 0.5 * sin(t * 5.3 + form.phase * 2)
    val rest = open
    if (away) {
        val breath = 0.5 + 0.5 * sin(t * 1.6)
        w = 8 + 3 * breath; smile = 0.0; skew = 0.0; open = 0.28 + 0.16 * breath
    } else if (talking) {
        val said = 0.16 + level.pow(0.8) * (0.42 + 0.5 * beat)
        w = mixed(mixed(max(26.0, w), 42.0, 0.5) * (1 - 0.38 * vowel * level), 60.0, shout)
        smile = mixed(smile * 0.8, 0.35, shout)
        skew *= 1 - shout
        open = max(said, rest * 0.6)
    }
    val tall = mixed(open * 54, 66 + 6 * sin(t * 27), shout) * (if (one) 0.8 else 1.0)
    my -= 6 * shout
    fun middle(k: Double) = my + smile * (9 - 20 * k * k) - skew * k * 7 + (1 - abs(k)) * 0.5
    fun bulge(k: Double) = sqrt(max(0.0, 1 - k * k))
    val part = 0.42 - 0.27 * max(0.0, smile)
    fun top(k: Double) = middle(k) - tall * part * bulge(k)
    fun low(k: Double) = middle(k) + tall * (1 - part) * bulge(k)
    // Des lèvres épousent les bords de la bouche ouverte. Au-delà du coin, tout suit d'un bloc.
    fun lip(upper: Boolean, p: P): P {
        val from = m[0] + 8
        val k = clamp(p.x / from, -1.0)
        return P(200 + k * (w + 11) + p.x - k * from, if (upper) top(k) + p.y * 0.8 else low(k) - 3 * bulge(k) + p.y * 0.75)
    }
    // Une bouche du catalogue : ce qu'elle ajoute, sous la bouche puis par-dessus.
    fun extras(under: Boolean) {
        if (own <= 0 || away) return
        layers("bouche", own, { has -> !(solid && has('3')) && !has('t') && has('u') == under && !has(if (tall < (if (extra == "grin") 40 else 5)) 'g' else 'r') }) { has, pts, l ->
            if (tall >= 5 && (has('h') || has('i'))) {
                val about = l.life?.let { P(it[0], it[1]) }
                val held = about?.let { lip(has('h'), it) }
                return@layers pts.moved { if (held != null) P(held.x + it.x - about.x, held.y + it.y - about.y) else lip(has('h'), it) } to twinkle(has, l.points.first().x, t)
            }
            val pulse = if (has('b')) 1 + on * 0.06 * sin(t * 2.6) else 1.0
            val down = if (has('j') && tall >= 5) tall * 0.55 else 0.0
            pts.moved { P(200 + it.x * pulse, my + it.y * pulse + down) } to twinkle(has, l.points.first().x, t)
        }
        // À plat, sa bulle et son jet ; en volume, `solidParts` les peint.
        if (under || solid || closet == null) return
        closet.solids("bouche", own).find { it.kind == "gomme" }?.numbers?.let { d ->
            gumShapes(P(200 + d[0], my + d[1]), P(200 + d[3], my + d[4]), d[6], now.gum, talking, t) { pts, ink, alpha, width -> add(ink, width, pts, alpha) }
        }
        jets(closet.jets(own), t, level + shout, { V(200 + it.x, my + it.y, 0.0) }) { ink, alpha, pts -> add(ink, 0.0, pts, alpha) }
    }
    fun line(f: (Double) -> Double, wide: Double, back: Boolean = false) = List(17) { i ->
        val k = (i / 8.0 - 1) * (if (back) -1 else 1)
        P(200 + k * wide, f(k))
    }
    // Un contour : le bord du haut, puis celui du bas à rebours.
    fun shape(up: (Double) -> Double, down: (Double) -> Double, wide: Double) = line(up, wide) + line(down, wide, true).subList(1, 16)
    fun onTeeth(wide: Double, gum: (Double) -> Double, end: (Double) -> Double) {
        if (own <= 0) return
        layers("bouche", own, { has -> has('t') }) { has, pts, l ->
            pts.moved { val k = it.x / 45; P(200 + k * wide, gum(k) + max(0.0, end(k) - gum(k)) * it.y / 10) } to twinkle(has, l.points.first().x, t)
        }
    }
    fun poly(vararg v: Double) = v.toList().chunked(2).map { (a, b) -> P(a, b) }
    mouthAt?.invoke(P(200.0, my + my0), tall < 5)
    parting(::top, ::low, w)
    extras(true)
    if (tall < 5) {
        when (extra) {
            "cat" -> {
                add(TONGUE, 0.0, poly(190.0, my - 17, 210.0, my - 17, 200.0, my - 7))
                add(INK, 9.0, List(25) { val k = it / 12.0 - 1; P(200 + k * w, my + 13 * abs(sin(k * PI)) - 3 * abs(k)) })
            }
            "lips" -> {
                add(RED, 0.0, shape({ k -> middle(k) - 13 * bulge(k) * (1 - 0.45 * exp(-(k / 0.17).pow(2))) }, { k -> middle(k) + 15 * bulge(k) }, w + 6))
                add(INK, 4.5, line(::middle, w * 0.9))
            }
            else -> {
                if (extra == "tongue") {
                    val c = 200 + w * 0.35
                    val top = middle(0.35)
                    add(TONGUE, 0.0, poly(c - 13, top, c + 13, top) + List(11) { P(c + cos(it / 10.0 * PI) * 13, top + 9 + sin(it / 10.0 * PI) * 13) })
                }
                if (extra != "blank") add(INK, 10.0, line(::middle, w))
                if (extra == "fangs") for (k in listOf(-0.55, 0.55)) {
                    val a = 200 + k * w
                    val b = middle(k) + 2
                    add(WHITE, 0.0, poly(a - 7.5, b, a + 7.5, b, a, b + 17))
                }
                if (extra == "rabbit") {
                    val b = middle(0.0) + 1
                    add(INK, 0.0, poly(183.0, b, 217.0, b, 215.0, b + 25, 185.0, b + 25))
                    for (a in listOf(187.0, 201.5)) add(WHITE, 0.0, poly(a, b + 2, a + 11.5, b + 2, a + 11.5, b + 21, a, b + 21))
                }
            }
        }
        extras(false)
        return parts
    }
    if (extra == "lips") add(RED, 0.0, shape({ k -> top(k) - 9 * bulge(k) }, { k -> low(k) + 11 * bulge(k) }, w + 14))
    add(INK, 0.0, shape(::top, ::low, w + 5))
    if (away || tall < 16) {
        extras(false)
        return parts
    }
    if (extra == "grin" && tall < 40) {
        fun upper(k: Double) = top(k * 0.86) + 4.5
        fun under(k: Double) = max(upper(k), low(k * 0.86) - 4.5)
        add(WHITE, 0.0, shape(::upper, ::under, w * 0.9))
        add(INK, 3.0, line({ k -> (upper(k) + under(k)) / 2 }, w * 0.86))
        for (k in listOf(-0.5, 0.0, 0.5)) add(INK, 3.0, poly(200 + k * w * 0.9, upper(k), 200 + k * w * 0.9, under(k)))
        onTeeth(w * 0.9, ::upper) { k -> (upper(k) + under(k)) / 2 - 1.5 }
        extras(false)
        return parts
    }
    // La langue, posée au fond.
    fun deep(k: Double) = low(k * 0.74) - 4.5
    fun back(k: Double) = min(deep(k), max(deep(0.0) - tall * 0.36 * bulge(k), top(k * 0.74) + 4))
    add(TONGUE, 0.0, shape(::back, ::deep, w * 0.74))
    // Les dents : deux crocs, ou une rangée quand la bouche est grande.
    if (extra == "fangs") {
        for (k in listOf(-0.5, 0.5)) {
            val a = 200 + k * w
            val b = top(k) + 3
            add(WHITE, 0.0, poly(a - 8, b, a + 8, b, a, b + min(20.0, tall * 0.36)))
        }
    } else if (extra == "rabbit") {
        val b = top(0.0) + 4
        val h = min(24.0, tall * 0.42)
        for (a in listOf(186.0, 201.0)) add(WHITE, 0.0, poly(a, b, a + 13, b, a + 13, b + h, a, b + h))
    } else if (tall > 30) {
        val h = min(13.0, (tall - 30) * 0.5)
        fun row(k: Double) = top(k * 0.8) + 4.5
        fun under(k: Double) = row(k) + h * sqrt(bulge(k))
        add(WHITE, 0.0, shape(::row, ::under, w * 0.8))
        onTeeth(w * 0.8, ::row, ::under)
    }
    extras(false)
    return parts
}

private fun drawnEye(
    kind: String, add: (Int, Double, List<P>, Double) -> Unit, c: Double, high: Double, s: Double,
    gaze: P, t: Double, level: Double, shout: Double, blink: Boolean,
) {
    val big = 1 + 0.05 * level + 0.1 * shout
    val shut = if (blink) 0.12 else 1.0
    fun put(points: List<P>) = points.map { P(c + it.x * big, high + it.y * big * shut) }
    fun oval(rx: Double, ry: Double, ox: Double = 0.0, oy: Double = 0.0, n: Int = 28) =
        put(List(n) { P(ox + cos(it / n.toDouble() * TAU) * rx, oy + sin(it / n.toDouble() * TAU) * ry) })
    fun fill(color: Int, points: List<P>) = add(color, 0.0, points, 1.0)
    val x = gaze.x
    val y = gaze.y
    when (kind) {
        "heart" -> {
            val beat = 1 + 0.07 * sin(t * 5)
            fun heart(r: Double) = put(List(32) {
                val a = it / 32.0 * TAU
                P(sin(a).pow(3) * r * beat, -(13 * cos(a) - 5 * cos(2 * a) - 2 * cos(3 * a) - cos(4 * a)) / 16 * r * beat + r * 0.05)
            })
            fill(INK, heart(52.0)); fill(RED, heart(40.0)); fill(WHITE, oval(8.0, 6.0, -17 + x * 4, -15 + y * 4, 14))
        }
        "star" -> {
            fun star(r: Double) = put(List(10) {
                val a = it / 10.0 * TAU - TAU / 4 + 0.1 * sin(t * 2)
                val q = if (it % 2 == 1) r * 0.56 else r
                P(cos(a) * q + x * 3, sin(a) * q + 3 + y * 3)
            })
            fill(INK, star(60.0)); fill(0xffd34f, star(43.0))
        }
        "cat" -> {
            fill(INK, oval(45.0, 45.0)); fill(0xa8e05f, oval(37.0, 37.0, n = 27))
            fill(INK, oval(7 + 9 * level + 8 * shout, 30.0, x * 16, y * 5, 20)); fill(WHITE, oval(7.0, 6.0, -14.0, -17.0, 14))
        }
        "spiral" -> {
            fill(INK, oval(45.0, 45.0, n = 27)); fill(WHITE, oval(38.0, 38.0, n = 27))
            add(INK, 6.0, put(List(34) {
                val k = it / 33.0
                val a = k * TAU * 2.3 - t * 2.4 * s
                P(cos(a) * (2 + 29 * k), sin(a) * (2 + 29 * k))
            }), 1.0)
        }
        "sparkle" -> {
            fill(INK, oval(46.0, 46.0, n = 27)); fill(WHITE, oval(16.0, 17.0, -13 + x * 7, -14 + y * 7, 18))
            fill(WHITE, oval(8.0, 8.0, 15 + x * 7, 14 + y * 7, 14)); fill(WHITE, oval(4.0, 4.0, 19 + x * 7, -13 + y * 7, 10))
        }
        "pearl" -> {
            fill(INK, oval(22.0, 23.0, x * 12, y * 10, 26)); fill(WHITE, oval(6.5, 6.5, x * 12 - 7, y * 10 - 8, 14))
        }
        else -> if (!blink) for (a in listOf(-0.35, -0.75, -1.15)) {
            add(INK, 9.0, put(listOf(P(cos(a) * 40 * s, sin(a) * 40), P(cos(a + 0.12) * 60 * s, sin(a + 0.12) * 60))), 1.0)
        }
    }
}

/** Trois Z qui montent en grandissant au-dessus d'un dormeur. */
fun snores(now: Now): List<Stroke> {
    val there = clamp((now.pose.sag - 0.04) / 0.09)
    if (there <= 0) return emptyList()
    return (0..2).flatMap { i ->
        val f = (now.t * 0.2 + 0.2 + i / 3.0) % 1
        val sway = f * 6 + i
        val x = 270 + 78 * f + 5 * sin(sway)
        val y = 160 - 140 * f
        val a = 0.14 + 0.12 * cos(sway)
        val shown = there * clamp(f * 6) * clamp((1 - f) * 8)
        val h = (10 + 14 * f) * shown
        val width = (6 + 5 * f) * shown
        val points = listOf(P(-0.85, -1.0), P(0.85, -1.0), P(-0.85, 1.0), P(0.85, 1.0))
            .map { P(x + (it.x * cos(a) - it.y * sin(a)) * h, y + (it.x * sin(a) + it.y * cos(a)) * h) }
        if (width <= 0) emptyList() else listOf(Stroke(INK, 1.0, width * 2, points), Stroke(0xcfd8ff, 1.0, width, points))
    }
}

private fun lightness(c: Int) = (0.299 * ((c shr 16) and 255) + 0.587 * ((c shr 8) and 255) + 0.114 * (c and 255)) / 255

/** Un poil teint garde l'écart de clarté qu'il avait avec la première couche. */
private fun hairInk(color: Int, base: Int, chosen: Int): Int {
    val own = lightness(chosen)
    var by = lightness(color) - lightness(base)
    if (own < 0.22) by = abs(by) else if (own > 0.8) by = min(by, -0.5 * by) * 0.5
    return if (by < 0) blend(chosen, 0, -by * 1.4) else blend(chosen, WHITE, by)
}

/** Couleur du corps à la hauteur `y` : une matière teinte ses pointes et son pied. */
fun Form.colorAt(color: Int, y: Double): Int {
    val m = closet?.tint(wears("matiere")) ?: return color
    fun soft(k: Double) = k * k * (3 - 2 * k)
    val up = blend(blend(color, m.body, m.strong), m.tip, m.tipStrong * soft(clamp((250 - y) / 210)))
    return blend(up, m.foot, m.footStrong * soft(clamp((y - 225) / 125)))
}

enum class Depth { Behind, Under, Over }

/**
 * Ce qu'un point d'une barbe suit du visage : tout au milieu, rien au bord du corps, qui se
 * resserre vers le bas. `x` : 1 au plus large du corps.
 */
private fun beardLoose(x: Double, y: Double) = 1 - min(1.0, x * x / max(0.45, 1 - clamp((y - 236) / 132).pow(2)))

/** Où est sa main, de face puis de dos : à droite, puis à gauche. */
private const val HAND_BACK = 386

/** En volume : de combien sa main est de côté, et vers l'avant. */
internal const val HAND = 134.0
internal const val HAND_NEAR = 70.0

/** Les accessoires d'un instant, vus de face ou de dos (`back`). Même dessin que `skin.js`. */
fun skinParts(form: Form, depth: Depth, mood: Mood, now: Now, color: Int, gaze: P = P(0.0, 0.0), blink: Boolean = false, back: Boolean = false, spin: Double = 0.0, solid: Boolean = false): List<Stroke> {
    val facing = spin + (if (back) PI else 0.0)
    val closet = form.closet ?: return emptyList()
    val t = now.t
    val pose = now.pose
    val talking = mood == Mood.Talking
    val shout = if (talking) now.shout else 0.0
    val level = if (talking) clamp(now.level) else 0.0
    val on = clamp(t)
    val out = mutableListOf<Stroke>()
    val wide = form.wide * (1 + pose.sag * 0.4)
    fun wave(speed: Double) = sin(t * speed + form.phase)
    // Une barbe suit les bords du corps, et une cravate passe devant celle qui la cacherait.
    val beard = form.wears("barbe")
    val above = beard > 0 && !back && closet.layers("barbe", beard).any { 'i' in it.flags }
    val sides = flameSides(form, Now(t, now.level, pose, now.shout), solid)
    // Deux parures se peignent de la plus loin à la plus proche ; de dos, la barbe est devant la cravate.
    val trims = listOf("parure", "parure2").map { Triple("parure", form.wears(it), false) }.sortedBy { closet.spot("parure", it.second) }
    val chin = listOf(Triple("barbe", beard, false))
    // Un costume couvre la poitrine : vue de dos, la barbe pend devant lui, donc derrière son tissu.
    val dressed = solid && trims.any { (slot, n) -> n > 0 && closet.layers(slot, n).any { 'z' in it.flags } }
    val order = listOf(
        Triple("matiere", form.wears("matiere"), false), Triple("tatouage", form.wears("tatouage"), false), Triple("tatouage", form.wears("dos"), true),
        Triple("maquillage", form.wears("maquillage"), false),
    ) + (if (back && depth == Depth.Behind && !dressed) trims + chin else chin + trims) + listOf(
        Triple("lunettes", form.wears("lunettes"), false), Triple("tete", form.wears("tete"), false),
        Triple("outil", form.wears("outil"), false), Triple("outil", form.wears("outil2"), true),
    )
    for ((slot, n, other) in order) {
        if (n == 0) continue
        var layers = closet.layers(slot, n)
        var dx = 0.0
        var dy = 0.0
        var angle = 0.0
        var about = P(200.0, 170.0)
        var size = 1.0
        var held = P(0.0, 0.0)
        var early = false
        var orbits = false
        var hold = if (slot == "matiere") Hold.Hide else if (slot == "lunettes" && solid) Hold.Glass else Hold.Ball
        when (slot) {
            "tete" -> {
                hold = Hold.Rigid
                // Un chapeau suit la tête, frémit avec la voix et saute quand on crie.
                dy = pose.sag * 250 - level * 5 - shout * (8 + 22 * abs(sin(t * 13)))
                angle = on * (0.026 * wave(1.7) + 0.03 * level * wave(9.4)) + 0.07 * shout * sin(t * 21)
            }
            "outil" -> {
                val g = closet.gesture(n)
                fun wave(speed: Double) = sin(t * speed + form.phase + (if (other) 1.9 else 0.0))
                about = P(334.0, 318.0)
                angle = on * (g[0] * wave(g[1]) * (1 + level) + g[2] * max(0.0, wave(g[3])).pow(6) + 0.04 * level * sin(t * 8)) + 0.08 * shout * sin(t * 25)
                // Deux outils s'écartent un peu : on voit encore ses yeux.
                dx = 134 * (wide - 1) + (if (form.wears("outil") > 0 && form.wears("outil2") > 0) 8 else 0) + on * g[4] * wave(g[6] / 2)
                dy = pose.sag * 60 - on * g[5] * wave(g[6]) - 10 * shout
                val orbit = g.getOrElse(7) { 0.0 }
                if (orbit > 0) {
                    // Il tourne autour de la flamme, et passe derrière elle.
                    orbits = true
                    val a = 0.5 + t * 1.1 + (if (other) PI else 0.0)
                    val near = sin(a)
                    dx = 200 + orbit * wide * cos(a) - about.x
                    dy += 262 + 62 * near - about.y
                    size = 0.72 + 0.12 * near
                    early = near < 0
                    angle = -0.35
                }
                held = P(dx, dy)
            }
            "matiere" -> {}
            else -> {
                dy = pose.sag * 150 - (if (slot == "lunettes" || slot == "maquillage") 2 * level + 14 * shout else 4 * level + 12 * shout)
                if (slot == "lunettes" && form.oneEyed() && layers.any { 'v' in it.flags }) {
                    layers = layers.filter { 'v' in it.flags }.map { Layer(it.flags.replace("m", ""), it.color, it.alpha, it.width, it.points, it.life, it.axe, it.motif, it.vif) }
                    dx += 62
                    size = 1.14
                    about = P(138.0, 246.0)
                }
            }
        }
        val c = cos(angle) * size
        val s = sin(angle) * size
        fun turned(p: P): P {
            val a = p.x - about.x
            val b = p.y - about.y
            return P(about.x + a * c - b * s + dx, about.y + a * s + b * c + dy)
        }
        // Le second outil est dans l'autre main : c'est le reflet du premier. De dos, les deux changent de côté.
        val reflected = slot == "outil" && other && !orbits
        if (slot == "outil") hold = if (orbits) Hold.Still else if (other) Hold.OtherHand else Hold.Hand
        /** En volume, sa main est-elle derrière la flamme, à cette profondeur ? */
        fun hand(deep: Double) = if (deep * cos(facing) - (if (reflected) -HAND else HAND) * sin(facing) < 0) Depth.Behind else Depth.Over
        fun handed(p: P): P = when {
            solid -> if (reflected) P(400 - p.x, p.y) else p
            slot != "outil" || orbits -> p
            reflected -> P(if (back) 400 - HAND_BACK + p.x else 400 - p.x, p.y)
            else -> P(if (back) HAND_BACK - p.x else p.x, p.y)
        }
        if (slot == "outil") {
            val pic = closet.picture(n)
            val at = if (orbits) (if (early) Depth.Behind else Depth.Over) else if (solid) hand(if ('b' in pic.flags) -HAND_NEAR else HAND_NEAR) else if (('b' in pic.flags) != back) Depth.Behind else Depth.Over
            if (at == depth) {
                val (x, y, w, h) = pic.at
                val corners = listOf(P(x, y), P(x + w, y), P(x + w, y + h), P(x, y + h)).map { handed(turned(it)) }
                out.add(Stroke(WHITE, 1.0, 0.0, corners, tool = pic, tie = Tie(hold)))
            }
        }
        val hair = if (slot == "barbe" && form.beard != null) layers.find { 'w' in it.flags } else null
        for (l in layers.vivid(t, form.phase, level)) {
            val has = { f: Char -> f in l.flags }
            // En volume, un vrai objet remplace ce dessin, ou `flamme.glsl` le fait lui-même.
            if (solid && has('3')) continue
            val axe = l.axe.takeIf { solid }
            val kind = axe?.get(0)?.toInt() ?: -1
            // Un tatouage est sur le visage ou dans le dos, jamais des deux côtés à la fois.
            if (slot == "tatouage" && has(if (other) 'f' else 'q')) continue
            val far = (slot == "barbe" || has('i')) && (has('b') || (back && depth == Depth.Behind))
            val shaped = solid && (slot == "lunettes" || slot == "barbe" || (kind == 0 && axe!![4] == 0.0) || kind == 6)
            // Un costume dépasse sous la tête, et tourne avec le corps.
            val suit = has('z')
            val held3 = when {
                slot == "outil" -> hold
                has('s') -> if (has('k')) Hold.Back else if (suit) Hold.Suit else Hold.Neck
                slot == "barbe" || kind == 6 -> Hold.Beard
                else -> hold
            }
            val skinned = solid && (shaped || kind == 5 || held3 == Hold.Ball || held3 == Hold.Hide)
            val time = when {
                shaped && depth == Depth.Behind -> Depth.Behind
                far && !has('b') -> Depth.Behind
                slot == "outil" && !orbits -> if (solid) hand(HAND_NEAR) else if (back) Depth.Behind else Depth.Over
                early || (has('b') && !(back && has('k')) && !(above && has('i'))) -> Depth.Behind
                has('u') || slot == "matiere" || slot == "tatouage" || slot == "maquillage" -> Depth.Under
                else -> Depth.Over
            }
            // Pendant un demi-tour, ce qui est devant glisse hors de vue pendant que le dos arrive.
            val passing = solid && spin != 0.0 && (!has('b') || suit) && !has('k')
            if (time != depth || (!far && !skinned && has(if (back) 'f' else 'q') && !passing)) continue
            // Ce qui pend sous le menton, et le chapeau, se retournent avec elle.
            val flipped = back && !solid && slot != "outil" && (far || (slot == "tete" && !has('s') && !has('b') && !has('f') && !has('q')))
            // Le Cyclope ne maquille qu'un œil, au milieu ; ses joues et son front, comme les autres.
            val lone = slot == "maquillage" && has('v') && form.oneEyed()
            val fixed = has('s') && slot != "outil"
            val broad = when {
                has('k') -> 1 + (wide - 1) * 0.4 // Des ailes ne grandissent qu'un peu.
                fixed || slot == "tete" || slot == "matiere" || slot == "tatouage" -> wide
                else -> 1.0
            }
            val flap = if (has('a')) 1 + on * (0.13 * wave(2.6) + 0.06 * level * sin(t * 9)) else 1.0
            val hover = if (has('d')) on * 6 * wave(1.7) else 0.0
            val first = l.points.first()
            val climb = if (has('r')) (t * 0.32 + first.x * 0.137 + first.y * 0.071).mod(1.0) else 0.0
            val rise = on * climb * 64
            val whirl = t * 1.3
            val spark = if (has('e')) on * max(0.0, sin(t * 0.9 + first.x * 0.11 + first.y * 0.07)).pow(16) else 1.0
            if (spark < 0.02) continue
            val alpha = l.alpha * (if (has('c')) 1 - on * 0.35 * (1 + sin(t * 3.1 + first.x)) else 1.0) *
                (if (has('r')) mixed(1.0, sin(climb * PI), on) else 1.0) * (if (has('n')) 1 - 0.75 * shout else 1.0)
            val side = if (far) 3 else if (has('b') && !suit) (if (has('q')) 2 else 0) else if (has('f')) 1 else if (has('q')) -1 else 0
            // Il s'efface en passant de l'autre côté.
            val seen = when {
                !solid || skinned -> 1.0
                far && !has('b') -> clamp(-3 * cos(facing))
                abs(side) == 1 && !has('k') -> clamp((1 + side * cos(facing)) * 3)
                else -> 1.0
            }
            val middle = if (slot == "outil") about.x else 200.0
            val squash = 1 - 1.375 * pose.sag
            val drop = if (has('j')) 16 * shout else 0.0
            fun put(p: P): P {
                if (lone) return P(200 + (p.x - 138) * 1.14 + dx, 246 + (p.y - 246) * 1.14 + dy)
                var a = middle + (p.x - middle) * (if (slot != "barbe") broad * flap else (if (p.x < 200) sides.first else sides.second) / 143)
                var b = p.y + hover - rise
                // Des yeux dessinés sur des lunettes regardent, clignent et dorment.
                if (has('y')) b = 248 + (b - 248) * (if (blink) 0.12 else 1 - 0.92 * clamp((pose.sag - 0.04) / 0.09))
                if (has('p')) { a += gaze.x * 8; b += gaze.y * 6 }
                if (fixed) return P(a, b + drop)
                // Une barbe pend du menton : le bas se balance, et ne quitte pas le sol.
                // Son milieu suit le visage ; ses bords restent sur ceux du corps.
                if (slot == "barbe") {
                    val near = beardLoose((p.x - 200) / 143, p.y)
                    val low = pose.sag * 150
                    return P(a + dx * near + on * max(0.0, b - 300) * 0.05 * wave(1.7) * (1 + level), b + (low + (dy - low) * near) * clamp((380 - b) / 60))
                }
                if (slot == "matiere") return P(a, BASE - (BASE - b) * squash)
                // Un tatouage est dans la peau : il s'affaisse avec le corps, et son milieu suit le visage.
                if (slot == "tatouage") {
                    val near = beardLoose((p.x - 200) / 143, p.y)
                    return P(a + dx * near, BASE - (BASE - b) * squash + (dy - pose.sag * 150) * near)
                }
                if (has('h')) return P(a + held.x, b + held.y)
                if (has('t')) {
                    val x = a - about.x
                    val y = b - about.y
                    return turned(P(about.x + x * cos(whirl) - y * sin(whirl), about.y + (x * sin(whirl) + y * cos(whirl)) * 0.5))
                }
                return turned(P(a, b))
            }
            var points = l.alive(t, form.phase, level)
            if (has('e')) {
                val cx = points.sumOf { it.x } / points.size
                val cy = points.sumOf { it.y } / points.size
                val co = cos(spark) * spark
                val si = sin(spark) * spark
                points = points.map { P(cx + (it.x - cx) * co - (it.y - cy) * si, cy + (it.x - cx) * si + (it.y - cy) * co) }
            }
            // Un petit motif qui se déplace emmène le point qui le tient.
            val heart = l.motif?.let { l.alive(t, form.phase, level, listOf(it))[0] }
            fun add(pts: List<P>, twin: Boolean = false) {
                val placed = pts.map { handed(put(it)) }.let { l -> if (flipped) l.map { P(400 - it.x, it.y) } else l }
                val ink = when {
                    l.color == "F" -> form.colorAt(color, placed.sumOf { it.y } / placed.size)
                    hair != null && has('w') && hair.color != "F" -> hairInk(rgb(l.color), rgb(hair.color), form.beard ?: 0)
                    else -> rgb(l.color)
                }
                val tie = if (!solid) null else Tie(
                    held3, side, axe, twin, heart?.let { handed(put(if (twin) P(400 - it.x, it.y) else it)) }, has('v'), pts.minOf { it.x }, pts.maxOf { it.x }, if (slot == "tete") closet.midline(n) else null,
                )
                val inked = has('x') || slot == "matiere" || slot == "tatouage" || slot == "maquillage"
                out.add(Stroke(ink, alpha * seen, l.width, placed, closed = l.width == 0.0 || has('o'), cut = inked, tie = tie))
            }
            add(points)
            if (has('m') && !lone) add(points.map { P(400 - it.x, it.y) }, true)
        }
    }
    if (solid && depth != Depth.Under) out += solidParts(form, depth, mood, now, gaze, blink, facing)
    return out
}
