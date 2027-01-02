package com.zogmate.game

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.zogmate.flame.P
import com.zogmate.flame.clamp
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import com.zogmate.ui.Icon
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sign
import kotlin.math.sin

private const val SPEED = 4.4
private const val GIRTH = 0.3
private const val SIGHT = 7.0
private const val KEEN_SIGHT = 8.5
private const val DIM_SIGHT = 2.6
private const val REACH = 1.5
private const val BREATH = 1.7
private const val NOTICE = 2.6

/** Se rallumer : la corvée de la bourrasque, qui n'est pas dans ma liste. */
const val LANTERN = -2

fun apart(a: P, b: P) = hypot(a.x - b.x, a.y - b.y)

/** Le nom des cartes, dans l'ordre du protocole. */
val NIGHT_PLACES = listOf("refuge", "phare", "gare")
fun nightPlaceName(file: String) = when (file) {
    "phare" -> tr("Le phare")
    "gare" -> tr("La gare de nuit")
    else -> tr("Le refuge")
}
val Table.nightPlace get() = NIGHT_PLACES.getOrElse(number("blowers") shr 4) { "refuge" }
fun blowersFor(blowers: Int, players: Int) =
    ((blowers and 15).takeIf { it > 0 } ?: if (players >= 8) 2 else 1).coerceIn(1, max(1, (players - 1) / 3))
fun choresEach(n: Int) = if (n == 0) 10 else n
fun breathFor(n: Int, players: Int) = if (n > 0) n else if (players <= 6) 75 else if (players <= 8) 60 else 50

class Chore(val at: P, val name: String, val move: String, val ground: String)
class Flue(val at: P, val net: Int)
class Room(val x: Double, val y: Double, val w: Double, val h: Double, val name: String, val bed: String, val floor: String)

/** Une carte : ses murs et ce qu'on y trouve. Mêmes calculs que `chart.rs`. */
class Chart(o: JsonObject) {
    private fun point(a: JsonArray) = P(a[0].jsonPrimitive.double, a[1].jsonPrimitive.double)
    private fun JsonObject.n(k: String) = getValue(k).jsonPrimitive.double
    private fun JsonObject.s(k: String) = get(k)?.jsonPrimitive?.contentOrNull ?: ""

    private val cells = o.getValue("cases").jsonArray.map { it.jsonPrimitive.content }
    val wide = o.getValue("taille").jsonArray[0].jsonPrimitive.int
    val high = o.getValue("taille").jsonArray[1].jsonPrimitive.int
    val chores = o.getValue("corvees").jsonArray.map { it.jsonObject }.map { Chore(P(it.n("x"), it.n("y")), it.s("nom"), it.s("geste"), it.s("decor")) }
    val flues = o.getValue("cheminees").jsonArray.map { it.jsonObject }.map { Flue(P(it.n("x"), it.n("y")), it.n("reseau").toInt()) }
    val rooms = o.getValue("pieces").jsonArray.map { it.jsonObject }.map { Room(it.n("x"), it.n("y"), it.n("w"), it.n("h"), it.s("nom"), it.s("fond"), it.s("pas")) }
    val shutters = o.getValue("volets").jsonArray.map { point(it.jsonArray) }
    val lantern = point(o.getValue("lanterne").jsonArray)
    val bell = point(o.getValue("cloche").jsonArray)
    val fire = point(o.getValue("feu").jsonArray)

    fun cell(x: Int, y: Int) = cells.getOrNull(y)?.getOrNull(x) ?: '#'
    fun room(p: P) = rooms.find { p.x >= it.x && p.x < it.x + it.w && p.y >= it.y && p.y < it.y + it.h }
    fun roomAt(p: P) = room(p)?.let { tr(it.name) } ?: ""

    fun stands(x: Double, y: Double): Boolean {
        for (cy in floor(y - GIRTH).toInt()..floor(y + GIRTH).toInt()) for (cx in floor(x - GIRTH).toInt()..floor(x + GIRTH).toInt()) {
            if (cell(cx, cy) != '.' && hypot(clamp(x, cx.toDouble(), cx + 1.0) - x, clamp(y, cy.toDouble(), cy + 1.0) - y) < GIRTH) return false
        }
        return true
    }

    /** Avance en glissant le long de ce qui bloque, et contourne les coins. */
    fun walk(from: P, bx: Double, by: Double): P {
        val steps = max(1, ceil(hypot(bx, by) / 0.1).toInt())
        val dx = bx / steps
        val dy = by / steps
        val long = hypot(dx, dy)
        val h = abs(dx) > 1e-4
        val v = abs(dy) > 1e-4
        val tries = mutableListOf(P(dx, dy))
        if (h) tries += P(dx, 0.0)
        if (v) tries += P(0.0, dy)
        if (h && !v) tries += listOf(P(dx * 0.5, long * 0.7), P(dx * 0.5, -long * 0.7))
        if (v && !h) tries += listOf(P(long * 0.7, dy * 0.5), P(-long * 0.7, dy * 0.5))
        var at = from
        repeat(steps) {
            val open = tries.find { stands(at.x + it.x, at.y + it.y) } ?: return at
            at = P(at.x + open.x, at.y + open.y)
        }
        return at
    }

    /** Longueur libre avant un mur, et si ce mur est au-dessus : on en voit alors la façade. */
    private fun ray(p: P, dx: Double, dy: Double, most: Double): Pair<Double, Boolean> {
        var cx = floor(p.x).toInt()
        var cy = floor(p.y).toInt()
        fun first(v: Double, d: Double) = if (abs(d) < 1e-6) Double.POSITIVE_INFINITY else (if (d > 0) floor(v) + 1 - v else v - floor(v)) / abs(d)
        fun each(d: Double) = if (abs(d) < 1e-6) Double.POSITIVE_INFINITY else 1 / abs(d)
        var tx = first(p.x, dx)
        var ty = first(p.y, dy)
        while (true) {
            val t = min(tx, ty)
            val side = tx < ty
            if (t >= most) return most to false
            if (side) {
                cx += sign(dx).toInt()
                tx += each(dx)
            } else {
                cy += sign(dy).toInt()
                ty += each(dy)
            }
            if (cell(cx, cy) == '#') return t to (!side && dy < 0)
        }
    }

    fun sees(a: P, b: P, most: Double): Boolean {
        val long = apart(a, b)
        return long <= most && (long < 0.01 || ray(a, (b.x - a.x) / long, (b.y - a.y) / long, long).first >= long)
    }

    /** Ce que ma lumière atteint, en cases : un contour autour de moi. */
    fun lit(at: P, sight: Double): List<P> {
        val angles = ArrayList<Double>(300)
        for (n in 0 until 160) angles += n / 160.0 * PI * 2
        for (cy in ceil(at.y - sight).toInt()..floor(at.y + sight).toInt()) for (cx in ceil(at.x - sight).toInt()..floor(at.x + sight).toInt()) {
            var walls = 0
            for (dy in -1..0) for (dx in -1..0) if (cell(cx + dx, cy + dy) == '#') walls++
            if (walls != 1 && walls != 3) continue
            val a = (atan2(cy - at.y, cx - at.x) + PI * 2) % (PI * 2)
            angles += listOf(a - 0.0006, a, a + 0.0006)
        }
        angles.sort()
        return angles.map { a ->
            val dx = cos(a)
            val dy = sin(a)
            val (free, above) = ray(at, dx, dy, sight)
            val end = min(sight, free + if (above) min(sight, 1.02 / max(0.12, abs(dy))) else 0.12)
            P(at.x + dx * end, at.y + dy * end)
        }
    }
}

/** Quelqu'un que je vois bouger. */
class Walker(var at: P, val to: P)

/** Ce que je peux faire ici et maintenant. */
class Deed(val icon: Icon, val label: String, val tint: Tint, val wait: Int = 0, val go: (() -> Unit)?) {
    enum class Tint { Gold, Orange, Danger }
}

/** Mes pas dans la nuit, et ce que j'y vois. */
class Night(private val dealer: Dealer) {
    var chart: Chart? = null
    private var leap: Int? = null
    var at = P(0.0, 0.0)
        private set
    private var sent: Pair<Int, Int>? = null
    private var sentAt = 0L
    var heading = P(0.0, 1.0)
        private set
    var moving = false
        private set
    var others: Map<Int, Walker> = emptyMap()
        private set
    var ashes: List<Pair<Int, P>> = emptyList()
        private set
    var sight = 0.0
        private set
    val placed get() = leap != null

    /** Où mon doigt veut aller, depuis moi, en points d'écran. */
    var goal: P? = null

    /** La corvée ouverte, et le plan. */
    var doing by mutableStateOf<Int?>(null)
    var map by mutableStateOf(false)

    /** Qui je m'apprête à désigner. */
    var choice by mutableStateOf<Int?>(null)

    /** La corvée ouverte fait couler quelque chose. */
    var pours = false

    fun stop() {
        goal = null
        moving = false
        close()
    }

    fun close() {
        pours = false
        if (doing != null) {
            doing = null
            dealer.effect("ferme")
        }
    }

    fun openChore(n: Int) {
        close()
        map = false
        doing = n
        dealer.effect("ouvre")
    }

    fun toggleMap() {
        map = !map
        dealer.effect("plan")
        if (map) close()
    }

    fun forget() {
        leap = null
        sent = null
        others = emptyMap()
        ashes = emptyList()
        sight = 0.0
        goal = null
        doing = null
        map = false
        choice = null
        dealer.beds(emptyMap())
    }

    fun steps(o: JsonObject) {
        fun spot(a: JsonArray) = P(a[0].jsonPrimitive.int / 100.0, a[1].jsonPrimitive.int / 100.0)
        val n = o["leap"]!!.jsonPrimitive.int
        if (leap != n) {
            leap = n
            at = spot(o["me"]!!.jsonArray)
            sent = null
        }
        val before = others
        others = o["seen"]!!.jsonArray.map { it.jsonArray }.associate { p ->
            val i = p[0].jsonPrimitive.int
            val to = spot(p[1].jsonArray)
            i to Walker(before[i]?.at?.takeIf { apart(it, to) < 2.5 } ?: to, to)
        }
        ashes = o["ashes"]!!.jsonArray.map { it.jsonArray }.map { p -> p[0].jsonPrimitive.int to spot(p[1].jsonArray) }
    }

    /** La veillée a changé : ce qui n'a plus lieu d'être se ferme. */
    fun follow(v: NightView, before: NightView?, t: Table) {
        if (before?.phase != v.phase) {
            doing = null
            map = false
            choice = null
            goal = null
            if (v.phase != NightPhase.Night) dealer.beds(emptyMap())
        }
        val open = doing ?: return
        if (v.gone(t.me) && before?.gone(t.me) == false) doing = null
        else if (open == LANTERN && v.trouble != "Gust") close()
        else if (open != LANTERN && (open to false) !in v.mine) close()
    }

    /** Fait passer `dt` secondes. `unit` : une case, en points d'écran. */
    fun step(v: NightView, me: Int?, unit: Double, dt: Double, paused: Boolean) {
        val chart = chart ?: return
        val k = 1 - exp(-dt * 14)
        for (o in others.values) o.at = P(o.at.x + (o.to.x - o.at.x) * k, o.at.y + (o.to.y - o.at.y) * k)
        val far = if (v.blows(me)) KEEN_SIGHT else if (v.trouble == "Gust") DIM_SIGHT else SIGHT
        sight = if (sight > 0) sight + (far - sight) * (1 - exp(-dt * 5)) else far
        if (me == null || paused) {
            moving = false
            return
        }
        val by = goal?.takeIf { hypot(it.x, it.y) > unit * 0.25 }
        moving = by != null && v.flue == null && leap != null
        if (moving && by != null) {
            close()
            val long = hypot(by.x, by.y)
            heading = P(by.x / long, by.y / long)
            val sx = heading.x * SPEED * dt
            val sy = heading.y * SPEED * dt
            at = if (v.gone(me)) P(clamp(at.x + sx, 0.5, chart.wide - 0.5), clamp(at.y + sy, 0.5, chart.high - 0.5)) else chart.walk(at, sx, sy)
        }
        val spot = Math.round(at.x * 100).toInt() to Math.round(at.y * 100).toInt()
        val now = SystemClock.elapsedRealtime()
        val n = leap ?: return
        if (sent == null || (now - sentAt >= 90 && spot != sent)) {
            sent = spot
            sentAt = now
            dealer.night("Walk", buildJsonObject {
                put("at", buildJsonArray { add(JsonPrimitive(spot.first)); add(JsonPrimitive(spot.second)) })
                put("leap", n)
            })
        }
    }

    fun deeds(v: NightView, me: Int, age: Long): List<Deed> {
        val c = chart ?: return emptyList()
        val ghost = v.gone(me)
        val near = { p: P -> apart(at, p) <= REACH }
        val secs = { ms: Long -> ceil(max(0L, ms - age) / 1000.0).toInt() }
        v.flue?.let { mine ->
            val net = c.flues[mine].net
            return listOf(Deed(Icon.Leave, tr("Sortir"), Deed.Tint.Gold) { dealer.night("Flue", JsonNull) }) + c.flues.indices
                .filter { it != mine && c.flues[it].net == net }
                .map { i -> Deed(Icon.Home, c.roomAt(c.flues[i].at), Deed.Tint.Danger) { dealer.night("Flue", JsonPrimitive(i)) } }
        }
        val out = ArrayList<Deed>()
        val shutter = c.shutters.indexOfFirst(near)
        val storm = v.trouble == "Storm"
        val chore = v.mine.filter { !it.second }.map { it.first to apart(at, c.chores[it.first].at) }.filter { it.second <= REACH }.minByOrNull { it.second }
        out += when {
            storm && !ghost && shutter >= 0 -> if (v.held[shutter]) Deed(Icon.Bolt, tr("Lâcher"), Deed.Tint.Gold) { dealer.night("Hold", JsonNull) }
            else Deed(Icon.Bolt, tr("Tenir le volet"), Deed.Tint.Gold) { dealer.night("Hold", JsonPrimitive(shutter)) }
            v.trouble == "Gust" && !ghost && near(c.lantern) -> Deed(Icon.Sun, tr("Rallumer"), Deed.Tint.Gold) { openChore(LANTERN) }
            chore != null -> Deed(Icon.Tool, tr("Corvée"), Deed.Tint.Gold) { openChore(chore.first) }
            v.bell && !storm && !ghost && near(c.bell) -> Deed(Icon.Megaphone, tr("Sonner"), Deed.Tint.Gold) { dealer.night("Bell") }
            else -> Deed(Icon.Tool, tr("Agir"), Deed.Tint.Gold, go = null)
        }
        if (ghost) return out
        val ash = ashes.find { c.sees(at, it.second, NOTICE) }
        out += Deed(Icon.Megaphone, tr("Signaler"), Deed.Tint.Orange, go = ash?.let { { dealer.night("Report", JsonPrimitive(it.first)) } })
        if (!v.blows(me)) return out
        val prey = others.entries.filter { (i, o) -> !v.blows(i) && !v.gone(i) && c.sees(at, o.at, BREATH) }.minByOrNull { apart(at, it.value.at) }
        val flue = c.flues.indexOfFirst { near(it.at) }
        out += Deed(Icon.Skull, tr("Souffler"), Deed.Tint.Danger, secs(v.breath), prey?.let { { dealer.night("Blow", JsonPrimitive(it.key)) } })
        out += Deed(Icon.Home, tr("Cheminée"), Deed.Tint.Danger, go = if (flue >= 0) ({ dealer.night("Flue", JsonPrimitive(flue)) }) else null)
        for ((trick, icon, label) in listOf(Triple("Gust", Icon.Snow, tr("Bourrasque")), Triple("Storm", Icon.Bolt, tr("Tempête")))) {
            out += Deed(icon, label, Deed.Tint.Danger, secs(v.trick), if (v.trouble != null) null else ({ dealer.night("Trick", JsonPrimitive(trick)) }))
        }
        return out
    }
}
