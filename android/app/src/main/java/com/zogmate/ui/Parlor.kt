package com.zogmate.ui

import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import kotlinx.coroutines.delay
import com.zogmate.game.warning
import com.zogmate.game.pokerTurn
import com.zogmate.game.owed
import com.zogmate.game.offers
import com.zogmate.game.Wish
import android.graphics.Bitmap
import android.graphics.Canvas as Board
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.flame.P
import com.zogmate.flame.clamp
import com.zogmate.flame.mixed
import com.zogmate.game.HIDDEN
import com.zogmate.game.ROOMS
import com.zogmate.game.Seat
import com.zogmate.game.roomImage
import com.zogmate.game.settleBench
import com.zogmate.game.Hand
import com.zogmate.game.Kind
import com.zogmate.game.Play
import com.zogmate.game.PlayedHand
import com.zogmate.game.PokerView
import com.zogmate.game.Stage
import com.zogmate.game.Status
import com.zogmate.game.Table
import com.zogmate.game.amount
import com.zogmate.game.left
import com.zogmate.game.mayThrow
import com.zogmate.model.Lang
import com.zogmate.model.Right
import com.zogmate.model.may
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/** Hauteur du tapis, relevé des cartes posées, et du milieu d'une flamme à son pied. */
private const val FELT = 1.33
private const val TILT = 0.22
private const val FOOT = 0.98
private const val CELL_W = 240
private const val CELL_H = 340
private const val CARD_HIGH = CELL_H.toDouble() / CELL_W
private const val PLATE = 0xe6171012.toInt()
private const val EMBER = 0xffff502b.toInt()
private const val DEALER = 5
private const val OPAQUE = 0xff000000.toInt()

/** Rayon d'un spectateur sur les gradins, plus petit que celui d'un joueur. */
private const val GUEST = 0.5
private val CHIPS = listOf(1000 to 4, 500 to 1, 100 to 0, 50 to 3, 10 to 2)

private val HANDS get() = listOf(
    tr("Carte haute"), tr("Paire"), tr("Double paire"), tr("Brelan"), tr("Suite"), tr("Couleur"), tr("Full"), tr("Carré"), tr("Quinte flush"), tr("Quinte flush royale"),
)
private val HEIGHTS get() = "2 3 4 5 6 7 8 9 10 ${if (Lang.english) "J Q K" else "V D R"} A".split(' ')
fun cardName(c: Int) = if (c == HIDDEN) tr("Carte cachée") else "${HEIGHTS[c shr 2]} ${"♠♥♦♣"[c % 4]}"

/** Où s'assoient les autres, selon leur nombre : toujours en face et bien répartis. */
private val SEATING = listOf(
    listOf(), listOf(4), listOf(3, 5), listOf(2, 4, 6), listOf(2, 3, 5, 6), listOf(2, 3, 4, 5, 6), listOf(1, 2, 3, 5, 6, 7), listOf(1, 2, 3, 4, 5, 6, 7), listOf(0, 1, 2, 3, 4, 5, 6, 7),
)

private class P3(val x: Double, val y: Double, val z: Double)

private class Place(o: JsonObject) {
    val seat = o.getValue("siege").numbers().let { P3(it[0], it[1], it[2]) }
    val cards = o.getValue("cartes").numbers().let { P(it[0], it[1]) }
    val bet = o.getValue("mise").numbers().let { P(it[0], it[1]) }
    val button = o.getValue("bouton").numbers().let { P(it[0], it[1]) }
}

private class Hall(o: JsonObject) {
    val size = o.getValue("taille").numbers()
    val view = o.getValue("vue").jsonArray.map { it.numbers() }
    val fire = o.getValue("feu").numbers().let { P3(it[0], it[1], it[2]) }
    val lamps = o.getValue("lueurs").jsonArray.map { l -> l.numbers().let { P3(it[0], it[1], it[2]) } }
    val places = o.getValue("places").jsonArray.map { Place(it.jsonObject) }
    val board = o.getValue("tableau").numbers()
    val pot = o.getValue("pot").numbers().let { P(it[0], it[1]) }
    val deck = o.getValue("paquet").numbers().let { P3(it[0], it[1], it[2]) }
    val table = o.getValue("table").numbers()
    val useful = o.getValue("utile").numbers()
}

/** Ce qu'une salle a à elle : son feu, ses lueurs, leur couleur et celle de l'ombre du bas. */
private class Look(o: JsonObject?, hall: Hall) {
    private fun ink(o: JsonObject?, key: String, usual: Int) = o?.get(key)?.let { it.jsonPrimitive.content.drop(1).toInt(16) } ?: usual
    val fire = o?.get("feu")?.numbers()?.let { P3(it[0], it[1], it[2]) } ?: hall.fire
    val lamps = o?.get("lueurs")?.jsonArray?.map { l -> l.numbers().let { P3(it[0], it[1], it[2]) } } ?: hall.lamps
    val halo = ink(o, "halo", 0xffb866)
    val dusk = ink(o, "ombre", 0x241216)
}

/** Les gradins d'un côté ; ceux de l'autre en sont le reflet. Les meilleures places d'abord. */
private class Tiers(o: JsonObject) {
    val frame = o.getValue("cadre").numbers()
    val seats = o.getValue("places").jsonArray.map { it.numbers() }.flatMapIndexed { i, (x, y, z) -> listOf(i * 2 to P3(x, y, z), i * 2 + 1 to P3(-x, y, z)) }.sortedByDescending { it.second.y }
}

/** La salle posée dans la zone : elle la couvre, sans jamais couper les joueurs. */
private class Sight(val hall: Hall, w: Double, h: Double) {
    val ratio = hall.size[0] / hall.size[1]
    val wide = listOf(max(w, h * ratio), w / hall.useful[0], h / hall.useful[1] * ratio).min()
    val high = wide / ratio
    val left = (w - wide) * 0.5
    val top = min(0.0, h - high) * 0.6
    fun at(p: P3): P {
        val (u, v, k) = hall.view.map { it[0] * p.x + it[1] * p.y + it[2] * p.z + it[3] }
        return P(left + u / k * wide, top + v / k * high)
    }
    fun felt(p: P) = at(P3(p.x, p.y, FELT))
    fun unit(p: P3) = at(P3(p.x + 0.5, p.y, p.z)).x - at(P3(p.x - 0.5, p.y, p.z)).x

    /** Le bourrelet de la table : le tour commence et finit au milieu du bord, devant moi. */
    val rail by lazy {
        val (a, b, z) = hall.table
        val r = min(a, b) - 0.36
        val long = abs(a - b)
        Rail((0..240).map { n ->
            val angle = n / 240.0 * PI * 2 - PI / 2
            val side = if (n % 240 == 0) 0 else if (cos(angle) < 0) -1 else 1
            at(P3(r * cos(angle) + if (a > b) long * side else 0.0, r * sin(angle) + if (a > b) 0.0 else long * (if (sin(angle) < 0) -1 else 1), z + 0.06))
        })
    }

    /** Le contour de la table : elle se repeint devant ceux qui sont assis derrière. */
    val edge = Path().apply {
        val (a, b, z) = hall.table
        val r = min(a, b)
        val long = abs(a - b)
        for (n in 0 until 96) {
            val s = sin(n / 96.0 * PI * 2)
            val c = cos(n / 96.0 * PI * 2)
            val p = at(P3(r * c + if (a > b) long * (if (c < 0) -1 else 1) else 0.0, r * s + if (a > b) 0.0 else long * (if (s < 0) -1 else 1), z))
            if (n == 0) moveTo(p.x.toFloat(), p.y.toFloat()) else lineTo(p.x.toFloat(), p.y.toFloat())
        }
        close()
    }
}

// --- Cartes et jetons ------------------------------------------------------------------------------------

private fun cell(c: Int): Pair<Int, Int> {
    if (c == HIDDEN) return 12 to 4
    val rank = c shr 2
    val suit = c % 4
    return if (Lang.english && rank in 9..11) suit * 3 + rank - 9 to 4 else rank to suit
}

/** `to` donne l'endroit de chaque point, de -0,5 à 0,5 sur la largeur et la hauteur. */
private fun Brush.card(g: Board, sheet: Bitmap?, c: Int, lit: Boolean, to: (Double, Double) -> P) {
    val a = to(-0.5, -0.5)
    val b = to(0.5, -0.5)
    val d = to(-0.5, 0.5)
    val e = to(0.5, 0.5)
    val o = to(0.0, 0.0)
    val xx = (b.x - a.x + e.x - d.x) / 2
    val xy = (b.y - a.y + e.y - d.y) / 2
    val yx = (d.x - a.x + e.x - b.x) / 2
    val yy = (d.y - a.y + e.y - b.y) / 2
    fun put(dy: Double) {
        g.save()
        g.concat(
            Matrix().apply {
                setValues(floatArrayOf(xx.toFloat(), (yx / CARD_HIGH).toFloat(), o.x.toFloat(), xy.toFloat(), (yy / CARD_HIGH).toFloat(), (o.y + dy).toFloat(), 0f, 0f, 1f))
            },
        )
    }
    fun shape(grow: Double, ink: Int, dy: Double = 0.0) {
        put(dy)
        fill.color = ink
        val w = ((1 + grow) / 2).toFloat()
        val h = ((CARD_HIGH + grow) / 2).toFloat()
        val r = (0.142 + grow / 2).toFloat()
        g.drawRoundRect(-w, -h, w, h, r, r, fill)
        g.restore()
    }
    shape(0.03, 0x4f000000, yy * 0.045)
    if (lit) shape(0.13, GOLD)
    if (sheet == null) return shape(0.0, 0xfffff6e9.toInt())
    val (col, row) = cell(c)
    val cw = sheet.width / 13
    val ch = sheet.height / 6
    val w = (240.0 / 230 / 2).toFloat()
    val h = (CARD_HIGH * 240 / 230 / 2).toFloat()
    put(0.0)
    g.drawBitmap(sheet, Rect(col * cw, row * ch, (col + 1) * cw, (row + 1) * ch), RectF(-w, -h, w, h), image)
    g.restore()
}

fun Brush.held(g: Board, sheet: Bitmap?, cx: Double, cy: Double, w: Double, angle: Double, c: Int, lit: Boolean) {
    val s = sin(angle)
    val k = cos(angle)
    card(g, sheet, c, lit) { u, v ->
        val x = u * w
        val y = v * w * CARD_HIGH
        P(cx + x * k - y * s, cy + x * s + y * k)
    }
}

/** Posée sur la table, un peu relevée vers nous par `tilt`. */
private fun Brush.laid(g: Board, sheet: Bitmap?, view: Sight, at: P3, w: Double, angle: Double, tilt: Double, c: Int, lit: Boolean) {
    val s = sin(angle)
    val k = cos(angle)
    val h = w * CARD_HIGH
    card(g, sheet, c, lit) { u, v ->
        val dx = u * w * k - v * h * s
        val dy = u * w * s + v * h * k
        view.at(P3(at.x + dx, at.y - dy * cos(tilt), at.z + (h / 2 - dy) * sin(tilt)))
    }
}

private fun Brush.chip(g: Board, chips: Bitmap?, x: Double, y: Double, r: Double, which: Int) {
    val b = chips ?: return
    val w = b.width / 6
    g.drawBitmap(b, Rect(which * w, 0, (which + 1) * w, b.height), RectF((x - r * 1.06).toFloat(), (y - r * 0.795).toFloat(), (x + r * 1.06).toFloat(), (y + r * 0.795).toFloat()), image)
}

/** Les jetons qui font cette somme : des piles d'au plus cinq, trois au plus. */
private fun piles(sum: Long): List<List<Int>> {
    var n = sum
    val all = ArrayList<Int>()
    for ((value, which) in CHIPS) {
        repeat(min(9L, n / value).toInt()) { all += which }
        n %= value
    }
    if (all.isEmpty()) all += 2
    return all.chunked(5).take(3)
}

fun Brush.stacks(g: Board, chips: Bitmap?, x: Double, y: Double, r: Double, n: Long) {
    val all = piles(n)
    val wide = r * 2.08
    all.forEachIndexed { i, pile ->
        val px = x - wide * (all.size - 1) / 2 + i * wide
        fill.color = 0x45000000
        g.drawOval((px + r * 0.18 - r * 1.15).toFloat(), (y + r * 0.22 - r * 0.7).toFloat(), (px + r * 0.18 + r * 1.15).toFloat(), (y + r * 0.92).toFloat(), fill)
        // Une pile faite à la main n'est jamais bien droite.
        pile.forEachIndexed { k, which -> chip(g, chips, px + ((k * 7 + i * 3) % 5 - 2) * r * 0.025, y - k * r * 0.245, r, which) }
    }
}

// --- La table ------------------------------------------------------------------------------------------------

private class Chair(val seat: Int, val place: Int, val r: Double, val x: Double, val y: Double, val out: Boolean, val asleep: Boolean) {
    val far = place in 3..5
    var looks = P(0.0, 0.0)
}

private class Parlor3(val brush: Brush) {
    /** Depuis quand on voit cette carte ou cette mise. */
    private val seen = HashMap<String, Long>()
    private val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 5f }
    private var number = -1

    /** Les spectateurs, chacun à sa place sur les gradins. */
    private val bench = ArrayList<Long?>()

    fun seen(key: String, secs: Double, calm: Boolean): Double {
        if (calm) return 1.0
        val now = SystemClock.uptimeMillis()
        return 1 - (1 - clamp((now - seen.getOrPut(key) { now }) / secs / 1000)).pow(3)
    }

    private fun said(c: Board, w: Double, x: Double, y: Double, h: Hand, v: PokerView, low: Double = 0.0, top: Double = w) {
        val quiet = 0xd9171012.toInt()
        fun tag(text: String, back: Int, ink: Int) = brush.tag(c, w, x, y, text, 13.0, back, ink, 18.0, low, top)
        if (h.won > 0) return tag((if (h.rank != null && v.best.isNotEmpty()) HANDS[h.rank] + "  " else "") + "+" + amount(h.won), GOLD, DARK)
        if (v.over && h.rank != null && h.status != Status.Folded) return tag(HANDS[h.rank], quiet, -1)
        if (h.last == null || h.status == Status.Out || v.over) return
        h.raised?.let { return tag(tr("Relance à {}", amount(it)), EMBER, DARK) }
        when (h.move) {
            "Fold" -> tag(tr("Se couche"), quiet, -1)
            "Check" -> tag(tr("Parole"), quiet, -1)
            "Call" -> tag(tr("Suit"), quiet, -1)
        }
    }

    private val fuse = Fuse(brush)

    private fun bet(c: Board, w: Double, view: Sight, chips: Bitmap?, at: P, n: Long, big: Boolean) {
        val unit = view.unit(P3(0.0, 0.0, FELT))
        val k = if (big) 1.15 else 1.0
        val r = clamp(unit * 0.19, 6.5, 17.0) * k
        val size = clamp(unit * 0.2, 12.0, 17.0) * k
        fun tag(x: Double, y: Double) = brush.tag(c, w, x, y, amount(n), size, 0xd1171012.toInt(), -1)
        if (!big) {
            brush.stacks(c, chips, at.x, at.y, r, n)
            return tag(at.x, at.y + r * 0.75 + size * 0.75)
        }
        // Le pot écrit sa somme à côté : dessous, il y a les cartes.
        val half = (brush.measure(amount(n), size) + size) / 2
        brush.stacks(c, chips, at.x - half - 2, at.y, r, n)
        tag(at.x + piles(n).size * r * 1.04 + 2, at.y - r * 0.2)
    }

    fun paint(
        scope: DrawScope, c: Board, w: Double, h: Double, state: State, p: Play, t: Table, v: PokerView, hall: Hall, look: Look, tiers: Tiers?, tall: Boolean, time: Double, calm: Boolean, levels: Map<Long, Float>,
        ground: Bitmap?, light: Bitmap?, stands: Bitmap?, cards: Bitmap?, chips: Bitmap?, foot: Double, spots: Spots,
    ) {
        if (number != v.number) {
            seen.clear()
            number = v.number
        }
        val me = t.me?.takeIf { it in v.hands.indices }
        val narrow = w < 640
        val view = Sight(hall, w, h - foot * if (tall) 0.75 else 0.25)
        val left = if (t.total > 0) p.left().toDouble() / t.total else 0.0
        c.drawColor(OPAQUE or look.dusk)
        // Le feu éclaire toute la pièce, et vacille.
        val warm = 0.62 + 0.12 * sin(time * 9.1) * sin(time * 3.3) + 0.08 * sin(time * 5.7)
        fun warmed() = light?.let { brush.shine(c, it, view.left, view.top, view.wide, view.high, warm) }
        if (ground != null) {
            brush.put(c, ground, view.left, view.top, view.wide, view.high)
            val f = view.at(look.fire)
            brush.paint.fire(c, f.x.toFloat(), f.y.toFloat(), view.unit(look.fire), 0.62, time, null)
            warmed()
            // Après le feu : son éclat ne connaît pas les gradins, et y dessinerait ce qu'ils cachent.
            if (stands != null && tiers != null) {
                val (x0, y0, x1, y1) = tiers.frame
                val y = view.top + y0 * view.high
                val wide = (x1 - x0) * view.wide
                brush.put(c, stands, view.left + x0 * view.wide, y, wide, (y1 - y0) * view.high)
                c.save()
                c.translate((view.left + (1 - x0) * view.wide).toFloat(), 0f)
                c.scale(-1f, 1f)
                brush.put(c, stands, 0.0, y, wide, (y1 - y0) * view.high)
                c.restore()
            }
            look.lamps.forEachIndexed { n, l ->
                val q = view.at(l)
                val size = view.unit(l) * 0.55
                brush.paint.glow(c, q.x.toFloat(), q.y.toFloat(), size, size, look.halo, 0.3 + 0.1 * sin(time * 2.3 + n * 1.7))
            }
        }
        val count = v.hands.size
        val places = SEATING.getOrNull(count - if (me != null) 1 else 0) ?: SEATING[8]
        val first = if (me == null) 0 else me + 1
        val pot = view.felt(hall.pot)
        val chairs = places.mapIndexed { k, place ->
            val at = hall.places[place].seat
            val seat = (first + k) % count
            val hand = v.hands[seat]
            val q = view.at(at)
            // Assis de l'autre côté : la table cache ses pieds.
            val r = clamp(view.unit(at) * 0.72, 17.0, 90.0)
            Chair(seat, place, r, q.x, q.y - r * FOOT, hand.out, hand.out || hand.away)
        }
        // On regarde celui qui joue, ou le tapis quand c'est son tour.
        for (one in chairs) one.looks = chairs.find { it.seat == v.turn && it !== one }?.let { P(it.x, it.y) } ?: pot
        // Ma flamme, à gauche de mes cartes.
        val mw = min(clamp(h * 0.118, 58.0, 96.0), max(58.0, w * 0.2))
        val high = mw * CARD_HIGH
        val mx = w / 2
        val my = h - foot - high / 2 + 2
        val mr = mw * if (narrow) 0.38 else 0.46
        val self = me?.let { Chair(it, -1, mr, mx - mw * 1.05 - mr - 12, my + if (narrow) high / 2 - mr else high * 0.12, false, v.hands[it].away).also { s -> s.looks = pot } }
        val fire = view.at(look.fire)
        spots.all.clear()
        // Les spectateurs, derrière tous les joueurs.
        settleBench(bench, p.stands)
        if (ground != null) for ((n, at) in tiers?.seats.orEmpty()) {
            val guest = bench.getOrNull(n)?.let { state.server?.people?.get(it) } ?: continue
            val foot = view.at(at)
            val r = view.unit(at) * GUEST * (0.05 + 0.95 * seen("gradin ${guest.id}", 0.4, calm))
            brush.flame(scope, state, Seat(guest.identity, guest.nickname), foot.x, foot.y, r / 0.42, chairs.find { it.seat == v.turn }?.let { P(it.x, it.y) } ?: pot, fire, time, levels)
        }
        fun flame(one: Chair) {
            if (v.over && v.hands[one.seat].won > 0) brush.paint.glow(c, one.x.toFloat(), one.y.toFloat(), one.r * 3.2, one.r * 3.2, 0xffb45c, 0.55)
            if (v.turn == one.seat) {
                val r = (one.r * 1.28).toFloat()
                pen.color = 0x80000000.toInt()
                c.drawCircle(one.x.toFloat(), one.y.toFloat(), r, pen)
                pen.color = if (left < 0.25) 0xffff5a52.toInt() else GOLD
                c.drawArc(one.x.toFloat() - r, one.y.toFloat() - r, one.x.toFloat() + r, one.y.toFloat() + r, -90f, (360 * clamp(left)).toFloat(), false, pen)
            }
            brush.flame(scope, state, t, one.seat, one.x, one.y + one.r * FOOT, one.r / 0.42, one.looks, fire, time, levels, one.asleep, jolt = p.jolt(t.seats[one.seat].identity, calm))
            val d = scope.density
            spots.all[one.seat] = Spot((one.x * d).toFloat(), (one.y * d).toFloat(), (one.r * d).toFloat(), one.place >= 0)
        }
        for (one in chairs) if (one.far) flame(one)
        if (ground != null) {
            c.save()
            c.clipPath(view.edge)
            brush.put(c, ground, view.left, view.top, view.wide, view.high)
            warmed()
            c.restore()
        }
        if (Local.prefs.value.pokerFuse && t.pokerTurn && !p.paused && p.left() > 0 && t.total > 0)
            fuse.paint(c, view.rail, view.unit(P3(0.0, -3.0, FELT)), hall.table[0] > hall.table[1], min(p.left(), t.total.toLong()), t.total.toLong(), time, calm)
        for (one in chairs) if (!one.far) flame(one)

        // Les cartes des autres, puis celles de la table.
        val (cw, gap, line) = hall.board
        fun flight(to: P3, k: Double) = P3(mixed(hall.deck.x, to.x, k), mixed(hall.deck.y, to.y, k), mixed(hall.deck.z, to.z, k) + sin(k * PI) * 0.8)
        for (one in chairs) {
            val hand = v.hands[one.seat]
            // Éliminé à l'instant : ses cartes restent le temps de voir pourquoi.
            if (one.out && !(v.over && hand.status == Status.Out)) continue
            val cardW = cw * if (hand.open) 0.94 else 0.66
            val at = hall.places[one.place].cards
            hand.cards.forEachIndexed { n, face ->
                val side = n * 2 - 1
                val k = seen("${v.number} main ${one.seat} $n", 0.36, calm)
                brush.laid(
                    c, cards, view, flight(P3(at.x + side * cardW * (if (hand.open) 0.42 else 0.3), at.y, FELT + n * 0.02), k), cardW, -side * 0.09 + (1 - k) * 1.2,
                    if (hand.open) 0.4 else TILT, face, v.over && hand.won > 0 && face in v.best,
                )
            }
        }
        v.board.forEachIndexed { n, face ->
            val k = seen("${v.number} tableau $n", 0.38, calm)
            val best = v.over && face in v.best
            brush.laid(c, cards, view, flight(P3((n - 2) * (cw + gap), line, FELT + if (best) 0.16 else 0.0), k), cw, (1 - k) * 0.9, TILT, face, best)
        }
        if (v.pot > 0 && !v.over) bet(c, w, view, chips, pot, v.pot, true)
        // Les mises glissent du joueur vers le tapis, ou du pot vers le gagnant.
        for ((i, n) in chairs.map { it.seat to it.place } + listOfNotNull(me?.let { it to 0 })) {
            val hand = v.hands[i]
            val place = hall.places[n]
            if (v.button == i) view.felt(place.button).let { brush.chip(c, chips, it.x, it.y, clamp(view.unit(P3(0.0, 0.0, FELT)) * 0.18, 7.0, 16.0), DEALER) }
            val won = hand.won > 0
            val sum = if (won) hand.won else if (v.over) 0 else hand.bet
            if (sum <= 0) continue
            val from = if (won) pot else view.felt(place.cards)
            val to = if (won) view.felt(place.cards) else view.felt(place.bet)
            val k = seen("${v.number} jetons ${v.board.size} $i ${if (won) "gain" else sum}", if (won) 0.9 else 0.34, calm)
            // Le gain rejoint son joueur, puis laisse voir les cartes.
            if (!won || k < 0.99) bet(c, w, view, chips, P(mixed(from.x, to.x, k), mixed(from.y, to.y, k)), sum, won)
        }
        val tags = chairs.map { plate(c, w, it, p, t, v, tall) }
        tags.forEach { it() }
        if (self != null) mine(c, w, h, view, look.dusk, foot, self, p, t, v, mx, my, mw, high, cards, chips, calm) { flame(self) }
    }

    private fun outText(p: Play, i: Int) = if (p.coming(i) > 0) tr("Prochain coup") else if (!p.cash && p.felt?.entries?.getOrNull(i) == 0) tr("Arrive") else if (p.cash) tr("Sans jetons") else tr("Éliminé")

    /** Son nom et ses jetons ; rend de quoi écrire, par-dessus, ce qu'il vient de faire. */
    private fun plate(c: Board, w: Double, one: Chair, p: Play, t: Table, v: PokerView, tall: Boolean): () -> Unit {
        val h = v.hands[one.seat]
        val turn = v.turn == one.seat
        val size = clamp(one.r * 0.38, 12.0, 15.0)
        val wide = size * 7.2
        val high = size * 2.9
        val x = clamp(one.x, wide / 2 + 4, w - wide / 2 - 4)
        // En face, il est au-dessus de la flamme : la table est dessous.
        val y = max(4 + high / 2 + size * 1.9, one.y + if (one.far) -(one.r * 1.45 + high / 2) else one.r * 1.02 + high / 2)
        brush.fill.color = if (turn) GOLD else PLATE
        c.drawRoundRect((x - wide / 2).toFloat(), (y - high / 2).toFloat(), (x + wide / 2).toFloat(), (y + high / 2).toFloat(), size.toFloat(), size.toFloat(), brush.fill)
        val a = if (one.out && !turn) 0x8cffffff.toInt() else -1
        fun line(text: String, ink: Int, dy: Double) = brush.write(c, text, x, y + dy, size, if (turn) DARK else ink and a, most = wide - size)
        line(t.name(one.seat), -1, -size * 0.5)
        line(if (h.status == Status.Out) outText(p, one.seat) else if (h.away) tr("Absent") else if (h.status == Status.AllIn && h.chips == 0L) tr("Tapis") else amount(h.chips), GOLD, size * 0.64)
        // Dans la salle en hauteur, le voisin du dessus est trop près : on l'écrit à côté.
        val (low, top) = when {
            one.place == 3 -> 0.0 to x + wide / 2
            one.place == 5 -> x - wide / 2 to w
            !tall -> 0.0 to w
            one.place < 3 -> 0.0 to one.x - one.r * 1.1
            else -> one.x + one.r * 1.1 to w
        }
        return { if (one.far) said(c, w, x, y - high / 2 - size * 0.95, h, v, low, top) else if (tall) said(c, w, one.x, one.y - one.r * 0.2, h, v) else said(c, w, one.x, one.y - one.r * 1.5, h, v) }
    }

    /** Mes deux cartes, en main, devant la table. */
    private fun mine(
        c: Board, w: Double, h: Double, view: Sight, dusk: Int, foot: Double, self: Chair, p: Play, t: Table, v: PokerView, x: Double, y: Double, mw: Double, high: Double, cards: Bitmap?, chips: Bitmap?, calm: Boolean, flame: () -> Unit,
    ) {
        val hand = v.hands[self.seat]
        val gone = hand.status == Status.Folded || (hand.status == Status.Out && !v.over)
        // Le bas s'assombrit sous mes boutons.
        val low = min(h, view.top + view.high)
        val rise = min(h - foot, low) - 70
        brush.fill.color = -1
        brush.fill.shader = LinearGradient(0f, rise.toFloat(), 0f, low.toFloat(), dusk, dusk or if (low < h) OPAQUE else 0xdb000000.toInt(), Shader.TileMode.CLAMP)
        c.drawRect(0f, rise.toFloat(), w.toFloat(), h.toFloat(), brush.fill)
        brush.fill.shader = null
        val from = view.at(view.hall.deck)
        hand.cards.forEachIndexed { n, face ->
            val side = n * 2 - 1
            val k = seen("${v.number} main ${self.seat} $n", 0.4, calm)
            brush.held(
                c, cards, mixed(from.x, x + side * mw * 0.47, k), mixed(from.y, y + if (gone) mw * 0.2 else 0.0, k), mw * (0.5 + 0.5 * k), side * 0.07 + 1 - k, face, v.over && hand.won > 0 && face in v.best,
            )
        }
        if (hand.status == Status.Folded && hand.cards.isNotEmpty()) {
            brush.fill.color = dusk or 0xa8000000.toInt()
            c.drawRoundRect((x - mw * 1.06).toFloat(), (y + mw * 0.2 - high * 0.54).toFloat(), (x + mw * 1.06).toFloat(), (y + mw * 0.2 + high * 0.54).toFloat(), (mw * 0.16).toFloat(), (mw * 0.16).toFloat(), brush.fill)
        }
        flame()
        // Mes jetons, et ce que valent mes cartes.
        val left = x + mw * 1.05 + 10
        val rank = hand.rank?.let { HANDS[it] } ?: ""
        val top = y + if (w < 640) high / 2 - (if (rank.isEmpty()) 16 else 38) else high * 0.02
        val text = if (hand.status == Status.Out) outText(p, self.seat) else if (hand.status == Status.AllIn && hand.chips == 0L) tr("Tapis") else amount(hand.chips)
        val big = if (w < 420) 17.0 else 20.0
        val small = if (w < 420) 13.0 else 14.0
        val wide = min(w - left - 4, max(brush.measure(text, big) + 34, if (rank.isEmpty()) 0.0 else brush.measure(rank, small)) + 24)
        brush.fill.color = 0xd1171012.toInt()
        c.drawRoundRect(left.toFloat(), (top - 18).toFloat(), (left + wide).toFloat(), (top + if (rank.isEmpty()) 16 else 38).toFloat(), 14f, 14f, brush.fill)
        brush.chip(c, chips, left + 21, top, 12.0, 0)
        if (rank.isNotEmpty()) brush.write(c, rank, left + 10, top + 24, small, GOLD, Paint.Align.LEFT, most = wide - 16)
        brush.write(c, text, left + 38, top, big, -1, Paint.Align.LEFT, most = wide - 44)
        if (hand.won > 0) said(c, w, x, y - high * 0.5 - 18, hand, v)
    }
}

@Composable
fun Parlor(state: State, p: Play, t: Table, v: PokerView) {
    val calm = calm(state)
    val plan = gamePlan("salle") ?: return
    val cards = gameImage("cartes")
    val chips = gameImage("jetons")
    val clock = gameClock(calm)
    val brush = rememberBrush()
    val painter = remember(t.id) { Parlor3(brush) }
    val levels = LocalLevels.current
    val spots = LocalSpots.current
    val me = t.me?.takeIf { it in v.hands.indices }
    var aim by remember { mutableStateOf<Int?>(null) }
    val enters = t.me == null && !p.far && p.felt?.rebuy == "Open"
    val throws = p.mayThrow(state.server!!) && state.server.may(Right.REACT)
    val others = gamePlan("salles")
    val rows = gamePlan("gradins")
    BoxWithConstraints(Modifier.fillMaxSize().background(Color(DARK))) {
        val tall = maxWidth < maxHeight * 1.25f
        val size = if (tall) "haut" else "large"
        val name = roomImage("salle", p.room, size)
        val hall = remember(tall) { Hall(plan.getValue(size).jsonObject) }
        val look = remember(hall, p.room) { Look(others?.get(ROOMS.getOrElse(p.room) { "" })?.jsonObject, hall) }
        val tiers = remember(tall) { rows?.get(size)?.let { Tiers(it.jsonObject) } }
        val stands = gameImage(roomImage("gradins", p.room, size))
        val ground = gameImage(name)
        val light = gameImage("$name-feu")
        val foot = if (enters) 84.0 else if (me == null) 10.0 else if (maxWidth < 780.dp) 158.0 else 84.0
        val said = listOf(listOf(Kind.Poker.title), me?.let { v.hands[it].cards }.orEmpty().map(::cardName), v.board.map(::cardName), listOf("${tr("Pot")} ${amount(v.pot)}")).filter { it.isNotEmpty() }.joinToString(". ") { it.joinToString(", ") }
        Canvas(
            Modifier.fillMaxSize().semantics { contentDescription = said }.pointerInput(throws, t.seats.size) {
                if (throws) detectTapGestures { o -> aim = p.targets().find { i -> spots.all[i]?.let { hypot(it.x - o.x, it.y - o.y) < it.r } == true } }
            },
        ) { inDp { c, w, h -> painter.paint(this, c, w, h, state, p, t, v, hall, look, tiers, tall, clock.value, calm, levels.value, ground, light, stands, cards, chips, foot, spots) } }
        if (me != null) Moves(state, p, t, v, me, maxWidth < 780.dp)
        else if (enters) Box(Modifier.align(Alignment.BottomCenter).padding(14.dp)) { Enter(state, t) }
    }
    aim?.let { ReactSheet(state, p, t, it) { aim = null } }
}

@Composable
private fun BoxScope.Moves(state: State, p: Play, t: Table, v: PokerView, me: Int, narrow: Boolean) {
    val games = LocalStore.current.games
    val h = v.hands[me]
    val felt = p.felt
    fun play(what: String) = games.act("Play", JsonPrimitive(what))
    Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        @Composable
        fun note(text: String) = Txt(text, Modifier.padding(bottom = 14.dp), Type.label, Color.White, align = TextAlign.Center)
        Countdown(p, t)
        when {
            felt?.mayShow == true -> Button(tr("Montrer ma main"), { games.act("Show") }, main = true)
            felt?.leaving == true -> note(tr("Tu quittes la table à la fin du coup."))
            h.status == Status.Out -> when {
                p.coming(me) > 0 -> note(tr("Tu joues au prochain coup."))
                felt?.rebuy == "Asked" -> note(tr("On dépose ta mise…"))
                p.cash || (felt?.rebuy == "Open" && t.stake > 0) -> BuyIn(state, p, t)
                felt?.rebuy == "Open" -> Button(tr("Se recaver"), { games.act("Rebuy") }, main = true)
                else -> note(tr("Tu es éliminé. Tu peux regarder la suite."))
            }
            felt?.lastCall == true -> note(tr("On attend une dernière recave avant de finir."))
            h.away -> Button(tr("Je suis de retour"), { play("Check") }, main = true)
            v.turn != me && v.offers(me).isNotEmpty() -> Premoves(p, v, me, narrow)
            v.turn != me -> if (v.turn != null) note(tr("C'est à {} de jouer", t.name(v.turn))) else if (h.status == Status.Folded) note(tr("Tu t'es couché."))
            p.confirm -> {
                note(tr("Parole est gratuite : te coucher quand même ?"))
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
                    val each = if (narrow) Modifier.weight(1f) else Modifier
                    Act(tr("Me coucher"), each) { play("Fold") }
                    Act(tr("Parole"), each, true) { play("Check") }
                    Act(tr("Autre choix"), each) { games.reconsider() }
                }
            }
            else -> {
                val (least, most) = v.raise
                var to by remember(v.number, v.board.size, v.call, least) { mutableLongStateOf(least) }
                val raises = most > 0
                if (raises && narrow) Raise(v, h, least, most, to) { to = it }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
                    val each = if (narrow) Modifier.weight(1f) else Modifier
                    Act(tr("Se coucher"), each) { play("Fold") }
                    Act(if (v.call == 0L) tr("Parole") else if (v.call >= h.chips) tr("Suivre à tapis : {}", amount(v.call)) else tr("Suivre {}", amount(v.call)), each, true) { play(if (v.call > 0) "Call" else "Check") }
                    if (raises) {
                        Act(if (to == most) tr("Tapis") else if (v.call == 0L && h.bet == 0L) tr("Miser") else tr("Relancer"), each) { games.act("Play", JsonObject(mapOf("Raise" to JsonPrimitive(to)))) }
                        if (!narrow) Box(Modifier.widthIn(max = 420.dp)) { Raise(v, h, least, most, to) { to = it } }
                    }
                }
            }
        }
    }
}

/** Les secondes qui me restent, quand elles se comptent. */
@Composable
private fun Countdown(p: Play, t: Table) {
    if (!t.pokerTurn || p.paused) return
    var left by remember { mutableLongStateOf(p.left()) }
    LaunchedEffect(p.at) {
        while (true) {
            left = p.left()
            delay(100)
        }
    }
    if (left !in 1..t.warning) return
    // La mèche les montre déjà autour de la table : il reste à les dire.
    if (Local.prefs.collectAsState().value.pokerFuse) return Box(Modifier.size(1.dp).semantics { liveRegion = LiveRegionMode.Assertive; contentDescription = tr("Plus que {} s", (left + 999) / 1000) })
    Txt(
        tr("Plus que {} s", (left + 999) / 1000), Modifier.clip(Pill).background(Color(GOLD)).padding(horizontal = 16.dp, vertical = 7.dp).semantics { liveRegion = LiveRegionMode.Assertive },
        Type.label, Color(DARK),
    )
}

/** Mon coup choisi pendant que les autres jouent : il part tout seul à mon tour, s'il vaut encore. */
@Composable
private fun Premoves(p: Play, v: PokerView, me: Int, narrow: Boolean) {
    val games = LocalStore.current.games
    val owed = v.owed(me)
    Txt(tr("Choisis ton coup d'avance"), style = Type.tinyBold, color = Color(0xd9ffffff))
    val offers = v.offers(me)
    for (row in if (narrow) offers.chunked(2) else listOf(offers)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
        for (wish in row) {
            val on = p.premove?.wish == wish
            Row(
                (if (narrow) Modifier.weight(1f) else Modifier).clip(Pill).background(if (on) Color(GOLD) else Color(0xe63a2226)).selectable(on, role = Role.Checkbox) { games.premove(wish) }
                    .heightIn(min = 44.dp).padding(horizontal = 14.dp),
                Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
            ) {
                val ink = if (on) Color(DARK) else Color.White
                if (on) Glyph(Icon.Check, size = 18.dp, tint = ink)
                Txt(
                    when (wish) {
                        Wish.Fold -> tr("Se coucher")
                        Wish.Follow -> if (owed == 0L) tr("Parole") else if (owed >= v.hands[me].chips) tr("Tapis") else tr("Suivre {}", amount(owed))
                        Wish.Any -> tr("Suivre toute mise")
                        Wish.Raise -> if (owed == 0L && v.hands[me].bet == 0L) tr("Mise min") else tr("Relance min")
                    }, style = Type.tinyBold, color = ink, lines = 1,
                )
            }
        }
    }
}

@Composable
private fun Act(text: String, modifier: Modifier, main: Boolean = false, go: () -> Unit) = Box(
    modifier.clip(Pill).background(if (main) pal.accent else Color(0xff3a2226)).clickable(role = Role.Button, onClick = go).heightIn(min = 50.dp).padding(horizontal = 12.dp, vertical = 5.dp), Alignment.Center,
) { Txt(text, style = Type.label, color = if (main) pal.ink else Color.White, align = TextAlign.Center) }

/** Choisir sa relance : la glissière avance d'une grosse blinde à la fois. */
@Composable
private fun Raise(v: PokerView, h: Hand, least: Long, most: Long, to: Long, set: (Long) -> Unit) {
    val step = max(1L, v.blinds[1])
    Row(Modifier.clip(Pill).background(Color(0xe6171012)).padding(horizontal = 6.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
        RoundButton(Icon.Minimize, tr("Un jeton de moins"), { set((to - 1).coerceIn(least, most)) }, size = 40.dp, tint = Color.White, enabled = to > least)
        Txt(amount(to), Modifier.widthIn(min = 44.dp), Type.label, Color(GOLD), align = TextAlign.Center)
        RoundButton(Icon.Add, tr("Un jeton de plus"), { set((to + 1).coerceIn(least, most)) }, size = 40.dp, tint = Color.White, enabled = to < most)
        Slider(
            to.toFloat(), { set(if (it >= most) most else (it.toLong() / step * step).coerceIn(least, most)) }, Modifier.weight(1f).semantics { contentDescription = tr("Relance") }, valueRange = least.toFloat()..max(least + 1, most).toFloat(),
            colors = SliderDefaults.colors(thumbColor = Color(GOLD), activeTrackColor = Color(GOLD), inactiveTrackColor = Color(0xff4a3034)),
        )
        for ((label, sum) in listOf(tr("Pot") to v.pot + v.call * 2 + h.bet, tr("Tapis") to most)) {
            val at = sum.coerceIn(least, most)
            Box(Modifier.clip(Pill).background(if (at == to) Color(GOLD) else Color(0xff3a2226)).clickable { set(at) }.heightIn(min = 40.dp).padding(horizontal = 12.dp), Alignment.Center) {
                Txt(label, style = Type.tinyBold, color = if (at == to) Color(DARK) else Color.White)
            }
        }
    }
}

// --- L'historique des mains --------------------------------------------------------------------------------------

@Composable
private fun Written(c: Int, lit: Boolean = false) = Box(
    Modifier.clip(RoundedCornerShape(6.dp)).background(if (c == HIDDEN) Color(0xff8a2a3a) else Color(0xfffff6e9)).border(2.dp, if (lit) Color(GOLD) else Color.Transparent, RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
) { Txt(if (c == HIDDEN) "   " else cardName(c), style = Type.tinyBold, color = if (c % 4 == 1 || c % 4 == 2) Color(0xffc42336) else Color(DARK)) }

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun HandsSheet(p: Play, close: () -> Unit) = Sheet(close) {
    SheetTitle(tr("Historique des mains"), if (p.hands.isEmpty()) tr("Les coups joués s'affichent ici.") else "")
    for (h in p.hands.asReversed()) HandCard(h)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HandCard(h: PlayedHand) = Column(
    Modifier.padding(bottom = 12.dp).fillMaxWidth().clip(Round).background(pal.raised).padding(14.dp), Arrangement.spacedBy(8.dp),
) {
    val rank = { r: Int? -> r?.let { HANDS[it] } ?: "" }
    Txt("${h.at}  ${tr("Main {}, blindes {} / {}", h.number, h.blinds[0], h.blinds[1])}", style = Type.tinyBold, color = pal.strong)
    @Composable
    fun group(name: String, won: Long, cards: List<Int>, best: List<Int>, under: String) = Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Txt(if (won > 0) "$name ${tr("gagne {}", amount(won))}" else name, style = Type.tiny, color = if (won > 0) pal.greenText else pal.dim)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) { for (c in cards) Written(c, c in best) }
        if (under.isNotEmpty()) Txt(under, style = Type.tiny)
    }
    val won = h.shown.filter { it.won > 0 }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (h.board.isNotEmpty()) group(tr("Table"), 0, h.board, h.best, "")
        for (s in won) group(if (s.mine) tr("Toi") else s.name, s.won, s.cards, h.best, if (s.open) rank(s.rank) else tr("Sans montrer"))
        if (h.mine.isNotEmpty() && won.none { it.mine }) group(tr("Tes cartes"), 0, h.mine, emptyList(), rank(h.rank))
    }
    @Composable
    fun street(name: String, cards: List<Int>, said: List<Triple<String, String, Boolean>>) = FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Txt(name, style = Type.tinyBold, color = pal.dim)
        for (c in cards) Written(c)
        for ((who, text, hot) in said) Txt("$who $text", style = Type.tiny, color = if (hot) pal.accentText else pal.text)
    }
    var name = tr("Préflop")
    var cards = emptyList<Int>()
    var said = ArrayList<Triple<String, String, Boolean>>()
    for (l in h.lines) {
        if (l.street.isNotEmpty()) {
            if (said.isNotEmpty() || cards.isNotEmpty()) street(name, cards, said)
            name = l.street
            cards = l.cards
            said = ArrayList()
        } else said += Triple(l.who, l.text, l.hot)
    }
    if (said.isNotEmpty() || cards.isNotEmpty()) street(name, cards, said)
    for (s in h.shown.filter { it.won == 0L }) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Txt("${s.name} ${rank(s.rank)}", style = Type.tiny)
        for (c in s.cards) Written(c)
    }
}

// --- Les règles de la partie ---------------------------------------------------------------------------------------

private val BLINDS = listOf(
    10 to 20, 15 to 30, 25 to 50, 50 to 100, 75 to 150, 100 to 200, 150 to 300, 200 to 400, 300 to 600, 500 to 1000, 750 to 1500, 1000 to 2000, 2000 to 4000, 4000 to 8000,
)

@Composable
fun PokerRules(p: Play, t: Table, close: () -> Unit) = Sheet(close) {
    SheetTitle(tr("Règles de la partie"))
    @Composable
    fun facts(title: String, rows: List<Triple<String, String, Boolean>>) = Section(title) {
        for ((k, v, on) in rows) Row(Modifier.fillMaxWidth().clip(Round).background(if (on) pal.raised else Color.Transparent).padding(horizontal = 12.dp, vertical = 7.dp)) {
            Txt(k, Modifier.weight(1f), Type.small)
            Txt(v, style = Type.small, color = pal.strong)
        }
    }
    fun row(k: String, v: String, on: Boolean = false) = Triple(k, v, on)
    val house = p.felt?.house
    val time = row(tr("Temps pour jouer"), "${t.number("seconds")} s")
    if (p.cash) {
        val cash = house!!.cash
        facts(tr("Cashgame"), listOf(row(tr("Blindes, fixes"), "$cash / ${cash * 2}"), row(tr("Pour s'asseoir"), tr("{} à {} Sparks", amount(cash * 40), amount(cash * 400))), row(tr("Valeur d'un jeton"), tr("1 Spark")), time))
        Dim(tr("Chacun arrive, se recave et repart quand il veut, avec ses jetons. Arriver en cours de partie coûte une grosse blinde."), Modifier.padding(horizontal = 12.dp))
        val nets = p.felt.nets.mapNotNull { n -> t.seats.find { it.identity == n[0].jsonPrimitive.contentOrNull }?.let { it.name to (n[1].jsonPrimitive.longOrNull ?: 0) } }.sortedByDescending { it.second }
        if (nets.isNotEmpty()) facts(tr("Depuis son arrivée"), nets.map { (name, n) -> row(name, (if (n > 0) "+" else "−") + amount(abs(n))) })
    } else {
        val rebuy = house?.rebuy ?: 0
        val won = if (t.stake > 0) p.prizes.mapIndexed { i, n -> row(if (i == 0) tr("Pour le vainqueur") else tr("Pour la place {}", i + 1), tr("{} Sparks", amount(n))) } +
            row(tr("Mise de chacun"), tr("{} Sparks", amount(t.stake))) else listOf(row(tr("Mise"), tr("Gratuit")))
        facts(tr("Ce qu'on gagne"), won + listOf(row(tr("Jetons de départ"), amount(1500)), row(tr("Recave"), if (rebuy > 0) tr("Jusqu'au niveau {}", rebuy) else tr("Non")), time))
        Dim(
            if (t.stake > 0 && t.places > 1) tr("Les derniers en jeu se partagent le pot : {}. Il y a toujours moins de gagnants que de joueurs.", splitText(t.places))
            else tr("Le dernier en jeu emporte tout."), Modifier.padding(horizontal = 12.dp))
        val level = if (t.stage == Stage.Poker) min(p.felt?.level ?: 0, BLINDS.lastIndex) else -1
        facts(tr("Blindes"), listOf(row(tr("Elles montent toutes les"), tr("{} min", t.number("level")))) + BLINDS.mapIndexed { i, (a, b) -> row(tr("Niveau {}", i + 1), "${amount(a.toLong())} / ${amount(b.toLong())}", i == level) })
    }
}
