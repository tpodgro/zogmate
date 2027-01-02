package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Canvas as Board
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush as Shade
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import com.zogmate.app.State
import com.zogmate.flame.P
import com.zogmate.flame.clamp
import com.zogmate.flame.mixed
import com.zogmate.game.Dealer
import com.zogmate.game.DrawView
import com.zogmate.game.Kind
import com.zogmate.game.Play
import com.zogmate.game.Table
import com.zogmate.game.amount
import com.zogmate.game.nightPlace
import com.zogmate.game.roomImage
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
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

private const val PLUM = 0xff241019.toInt()
private val PAINTS = intArrayOf(0xffff502b.toInt(), 0xfff2b84b.toInt(), 0xff2f9c86.toInt())
private val CONFETTI = intArrayOf(0xffff502b.toInt(), 0xfff2b84b.toInt(), 0xff2f9c86.toInt(), 0xff7cc4ff.toInt(), 0xfff08fc0.toInt(), 0xfffff3df.toInt())

/** Les noms s'écrivent au pied des marches. */
private const val NAMES = 0.772

fun JsonElement.numbers() = jsonArray.map { it.jsonPrimitive.double }
private fun JsonElement.spot() = numbers().let { P(it[0], it[1]) }

/** L'image posée dans la zone. `at` : un point de l'image, de 0 à 1. */
class Placed(val left: Double, val top: Double, val wide: Double, val high: Double) {
    fun at(u: Double, v: Double) = P(left + u * wide, top + v * high)
    fun at(p: P) = at(p.x, p.y)
}

/** Le podium entre le titre et ce qui est écrit dessous, sans jamais couper les gagnants. */
private fun podiumView(w: Double, h: Double, plan: JsonObject): Placed {
    val (iw, ih) = plan.getValue("taille").numbers()
    val ratio = iw / ih
    val high = listOf(max(h, w / ratio), w / 0.5 / ratio, max(150.0, h - 216) / 0.5, max(150.0, h - 146) / NAMES).min()
    val wide = high * ratio
    return Placed((w - wide) / 2, min(0.0, h - 146 - high * NAMES), wide, high)
}

/** L'atelier : à l'étroit, on s'approche des trois feuilles. */
private fun atelierView(w: Double, h: Double, plan: JsonObject): Placed {
    val (iw, ih) = plan.getValue("taille").numbers()
    val ratio = iw / ih
    val wide = max(w, h * ratio) * mixed(1.27, 1.0, clamp((w - 420) / 240))
    return Placed((w - wide) / 2, 0.0, wide, wide / ratio)
}

private fun Brush.decor(c: Board, w: Double, h: Double, view: Placed, plan: JsonObject, time: Double, ground: Bitmap?, light: Bitmap?) {
    c.drawColor(PLUM)
    if (ground == null) return
    put(c, ground, view.left, view.top, view.wide, view.high)
    if (light != null) shine(c, light, view.left, view.top, view.wide, view.high, 0.45 + 0.12 * sin(time * 7.3) * sin(time * 2.9))
    plan.getValue("ampoules").jsonArray.forEachIndexed { n, at ->
        val p = view.at(at.spot())
        paint.glow(c, p.x.toFloat(), p.y.toFloat(), view.wide * 0.019, view.wide * 0.019, 0xffc070, 0.35 + 0.3 * max(0.0, sin(time * 3.1 - n * 0.9)))
    }
    // Là où l'image s'arrête avant la zone, elle se fond dans le noir.
    fun fade(x0: Double, y0: Double, x1: Double, y1: Double) {
        fill.shader = LinearGradient(x0.toFloat(), y0.toFloat(), x1.toFloat(), y1.toFloat(), PLUM, PLUM and 0xffffff, Shader.TileMode.CLAMP)
        fill.color = -1
        val flat = y0 == y1
        c.drawRect(min(x0, x1).toFloat(), if (flat) 0f else min(y0, y1).toFloat(), if (flat) max(x0, x1).toFloat() else w.toFloat(), if (flat) h.toFloat() else max(y0, y1).toFloat(), fill)
        fill.shader = null
    }
    val right = view.left + view.wide
    val low = view.top + view.high
    val soft = view.wide * 0.08
    if (view.left > 0.5) {
        fade(view.left - 1, 0.0, view.left + soft, 0.0)
        fade(right + 1, 0.0, right - soft, 0.0)
    }
    if (low < h - 0.5) fade(0.0, low + 1, 0.0, low - soft)
}

// --- La fin ---------------------------------------------------------------------------------------------

@Composable
fun Podium(state: State, p: Play, t: Table) {
    val order = t.over
    val calm = calm(state)
    val plan = gamePlan("podium") ?: return
    val ground = gameImage("podium")
    val light = gameImage("podium-feu")
    val clock = gameClock(calm)
    val brush = rememberBrush()
    val levels = LocalLevels.current
    val spots = LocalSpots.current
    val born = remember(t.id, ground != null) { clock.value }
    val games = LocalStore.current.games
    BoxWithConstraints(Modifier.fillMaxSize().background(Color(PLUM))) {
        val view = podiumView(maxWidth.value.toDouble(), maxHeight.value.toDouble(), plan)
        val steps = plan.getValue("marches").jsonArray.map { it.numbers() }
        Canvas(Modifier.fillMaxSize()) {
            inDp { c, w, h ->
                val time = clock.value
                val age = if (ground == null) 0.0 else time - born
                brush.decor(c, w, h, view, plan, time, ground, light)
                val unit = steps[0][2] * view.wide
                val glow = view.at(steps[0][0], 0.42)
                if (order.isNotEmpty()) brush.paint.glow(c, glow.x.toFloat(), glow.y.toFloat(), unit * 3.2, unit * 3.2, 0xffb45c, 0.4)
                // Le troisième arrive d'abord, le premier en dernier.
                for (n in listOf(1, 2, 0)) {
                    val seat = order.getOrNull(n) ?: continue
                    val k = if (calm) 1.0 else clamp((age - 0.25 * (2 - n)) / 0.55)
                    if (k <= 0) continue
                    val at = view.at(steps[n][0], steps[n][1])
                    val hop = if (calm || k < 1 || n > 0) 0.0 else abs(sin(time * 3.4)) * unit * 0.16
                    val y = at.y - (1 - k * k) * unit * 5 - hop
                    val size = unit * doubleArrayOf(3.7, 3.0, 2.75)[n]
                    brush.flame(
                        this, state, t, seat, at.x, y, size, if (n > 0) view.at(0.5, 0.36) else P(w / 2, h * 2), view.at(0.5, 1.0), time, levels.value,
                        asleep = !t.seats[seat].here, voice = if (n > 0 || calm) null else 0.3 + 0.25 * sin(time * 5), jolt = p.jolt(t.seats[seat].identity, calm),
                    )
                    spots.all[seat] = Spot((at.x * density).toFloat(), ((y - size * 0.41) * density).toFloat(), (size * 0.42 * density).toFloat())
                }
                if (!calm) {
                    // Les confettis tombent sans fin, plus nombreux au début.
                    val piece = clamp(unit * 0.13, 4.0, 9.0)
                    for (i in 0 until if (age > 7) 46 else 90) {
                        val a = i * 0.61803 % 1
                        val b = i * 0.41421 % 1
                        val fall = time * (0.07 + b * 0.07) + a * 7 + b
                        c.save()
                        c.translate((((b * 7.3 + a) % 1) * w + sin(time * 1.3 + i) * 14).toFloat(), ((fall % 1) * (h + 40) - 20).toFloat())
                        c.rotate(Math.toDegrees(time * (1 + b * 2) + i).toFloat())
                        c.scale(1f, cos(time * (2 + a * 3) + i).toFloat())
                        brush.fill.color = CONFETTI[i % CONFETTI.size]
                        c.drawRect((-piece / 2).toFloat(), (-piece / 3).toFloat(), (piece / 2).toFloat(), (piece / 3).toFloat(), brush.fill)
                        c.restore()
                    }
                }
            }
        }
        if (order.isEmpty()) return@BoxWithConstraints
        val gains = p.gains()
        val tied = t.kind == Kind.Draw && gains.size > 1
        Column(
            Modifier.fillMaxWidth().background(Shade.verticalGradient(listOf(Color(0xe6241019), Color(0x00241019)))).padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 34.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Txt(
                if (tied) { if (t.me in gains) tr("Égalité ! Tu partages le pot.") else tr("Égalité ! {} joueurs se partagent le pot.", gains.size) }
                else if (order[0] == t.me) tr("Tu gagnes la partie !") else tr("{} gagne la partie !", t.name(order[0])), Modifier.semantics { heading(); liveRegion = LiveRegionMode.Polite },
                titleOf(t.kind, Type.title), Color.White, align = TextAlign.Center,
            )
            potText(LocalStore.current.purse, p, t)?.let { Txt(it, style = Type.label, color = Color(GOLD)) }
        }
        val wide = min((steps[2][0] - steps[1][0]) * view.wide / 2 - 6, 190.0)
        order.take(3).forEachIndexed { n, i ->
            val at = view.at(steps[n][0], NAMES)
            Column(
                Modifier.offset((clamp(at.x, wide / 2, maxWidth.value - wide / 2) - wide / 2).dp, at.y.dp).width(wide.dp).clip(RoundedCornerShape(14.dp)).background(Color(0xe0171012)).padding(6.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Txt(t.name(i), style = Type.small, color = Color.White, lines = 1)
                if (t.kind == Kind.Draw) Txt(tr("{} points", t.seats[i].score), style = Type.tinyBold, color = Color(GOLD), lines = 1)
                // Un seul gagnant : le pot, sous le titre, dit déjà tout.
                else gains[i]?.takeIf { gains.size > 1 }?.let { Txt(tr("{} Sparks", amount(it)), style = Type.tinyBold, color = Color(GOLD), lines = 1) }
            }
        }
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(Shade.verticalGradient(listOf(Color(0x00241019), Color(0xe6241019)))).padding(start = 16.dp, end = 16.dp, top = 26.dp, bottom = 16.dp),
            Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally,
        ) {
            if (order.size > 3) Txt(
                order.drop(3).withIndex().joinToString("   ") { (n, i) -> "${n + 4}. ${t.name(i)}" + if (t.kind == Kind.Draw) " (${t.seats[i].score})" else gains[i]?.takeIf { gains.size > 1 }?.let { " (${tr("{} Sparks", amount(it))})" }.orEmpty() },
                style = Type.small, color = Color.White, align = TextAlign.Center, lines = 3,
            )
            if (p.hosting(state.me.identity)) Button(tr("Rejouer"), { games.act("Again") }, Modifier.widthIn(max = 360.dp).fillMaxWidth(), Icon.Refresh, true)
            else Txt(tr("Le gérant de la partie peut en relancer une."), style = Type.small, color = Color.White, align = TextAlign.Center)
        }
    }
}

// --- L'atelier ---------------------------------------------------------------------------------------------

/** Une feuille : `u` de gauche à droite et `v` de haut en bas, de 0 à 1. */
private fun Placed.on(sheet: List<P>, u: Double, v: Double) =
    at(mixed(mixed(sheet[0].x, sheet[1].x, u), mixed(sheet[3].x, sheet[2].x, u), v), mixed(mixed(sheet[0].y, sheet[1].y, u), mixed(sheet[3].y, sheet[2].y, u), v))

/** Le choix du mot, sur trois feuilles de l'atelier. */
@Composable
fun Atelier(state: State, p: Play, t: Table, d: DrawView, modifier: Modifier) {
    val calm = calm(state)
    val plan = gamePlan("atelier") ?: return
    val ground = gameImage("atelier")
    val light = gameImage("atelier-feu")
    val clock = gameClock(calm)
    val brush = rememberBrush()
    val levels = LocalLevels.current
    val spots = LocalSpots.current
    val games = LocalStore.current.games
    val mine = t.me == d.artist
    var hot by remember(d.round, d.artist) { mutableStateOf<Int?>(null) }
    BoxWithConstraints(modifier.background(Color(PLUM))) {
        val view = atelierView(maxWidth.value.toDouble(), maxHeight.value.toDouble(), plan)
        val sheets = plan.getValue("feuilles").jsonArray.map { s -> s.jsonArray.map { it.spot() } }
        val (px, py, pu) = plan.getValue("place").numbers()
        Canvas(Modifier.fillMaxSize()) {
            inDp { c, w, h ->
                val time = clock.value
                brush.decor(c, w, h, view, plan, time, ground, light)
                var looks = if (mine) view.at(0.5, 0.3) else view.at(0.5 + 0.3 * sin(time * 0.9), 0.33)
                sheets.forEachIndexed { n, sheet ->
                    if (hot == n) {
                        looks = view.on(sheet, 0.5, 0.5)
                        // La peinture monte depuis le bas de la feuille.
                        val path = Path()
                        for (i in 0..24) view.on(sheet, i / 24.0, 0.15 + 0.018 * sin(i * 0.8 + time * 4 + n)).let { if (i == 0) path.moveTo(it.x.toFloat(), it.y.toFloat()) else path.lineTo(it.x.toFloat(), it.y.toFloat()) }
                        for (u in listOf(1.0, 0.0)) view.on(sheet, u, 1.0).let { path.lineTo(it.x.toFloat(), it.y.toFloat()) }
                        brush.fill.color = PAINTS[n]
                        c.drawPath(path, brush.fill)
                    }
                    if (!mine) {
                        val at = view.on(sheet, 0.5, 0.5)
                        c.save()
                        c.translate(at.x.toFloat(), at.y.toFloat())
                        c.rotate(if (calm) 0f else Math.toDegrees(sin(time * 2 + n * 2) * 0.08).toFloat())
                        brush.write(c, "?", 0.0, 0.0, view.wide * 0.1, PAINTS[n])
                        c.restore()
                    }
                }
                val at = view.at(px, py)
                val size = pu * view.wide * 3.9
                brush.flame(this, state, t, d.artist, at.x, at.y, size, looks, view.at(0.5, 1.0), time, levels.value, !t.seats[d.artist].here, jolt = p.jolt(t.seats[d.artist].identity, calm))
                spots.all[d.artist] = Spot((at.x * density).toFloat(), ((at.y - size * 0.41) * density).toFloat(), (size * 0.42 * density).toFloat())
            }
        }
        val title = if (mine) tr("À toi de dessiner ! Choisis ton mot") else tr("{} choisit un mot", t.name(d.artist))
        Txt(
            title, Modifier.align(Alignment.TopCenter).padding(top = 8.dp).clip(Pill).background(Color(0xc7241019)).padding(horizontal = 14.dp, vertical = 4.dp).semantics { liveRegion = LiveRegionMode.Polite },
            titleOf(Kind.Draw, Type.label), Color.White, 1,
        )
        if (mine) d.choices.take(3).forEachIndexed { n, word ->
            val sheet = sheets[n]
            val a = view.on(sheet, 0.0, 0.0)
            val b = view.on(sheet, 1.0, 0.0)
            val e = view.on(sheet, 0.0, 1.0)
            val mid = view.on(sheet, 0.5, 0.5)
            val wide = hypot(b.x - a.x, b.y - a.y)
            val high = hypot(e.x - a.x, e.y - a.y)
            // Le plus grand possible, sans couper un mot.
            val words = word.split(Regex("\\s+"))
            var size = clamp(wide * 0.17, 13.0, 34.0)
            while (size > 9 && (words.maxOf { brush.measure(it, size) } > wide * 0.86 || kotlin.math.ceil(brush.measure(word, size) / (wide * 0.8)) * size * 1.15 > high * 0.66)) size -= 1
            val sp = with(androidx.compose.ui.platform.LocalDensity.current) { size.dp.toSp() }
            Box(
                Modifier.offset((mid.x - wide / 2).dp, (mid.y - high / 2).dp).width(wide.dp).height(high.dp).rotate(Math.toDegrees(atan2(b.y - a.y, b.x - a.x)).toFloat())
                    .clickable(role = Role.Button) { hot = n; games.act("Pick", n) }.semantics { contentDescription = word }.padding(4.dp),
                Alignment.Center,
            ) { Txt(word, style = Type.title.copy(fontSize = sp, lineHeight = sp * 1.15f), color = Color(DARK), align = TextAlign.Center) }
        }
    }
}

// --- Le dessin de chaque jeu ------------------------------------------------------------------------------

@Composable
fun GameArt(kind: Kind, modifier: Modifier, t: Table? = null, room: Int = 0) {
    val mini = gameImage(
        when (kind) {
            Kind.Draw -> "atelier"
            Kind.Poker -> roomImage("salle", room, "mini")
            Kind.Refuge -> "${t?.nightPlace ?: "refuge"}-mini"
            Kind.Wolves -> "village-mini"
        },
    )
    val cards = if (kind == Kind.Poker) gameImage("cartes") else null
    val chips = if (kind == Kind.Poker) gameImage("jetons") else null
    val roles = if (kind == Kind.Wolves) gameImage("village-roles") else null
    val brush = rememberBrush()
    val veil = LocalStyle.current.colors.rail
    Canvas(modifier) {
        inDp { c, w, h ->
            c.drawColor(DARK)
            mini?.let {
                val k = max(w / it.width, h / it.height)
                brush.put(c, it, (w - it.width * k) / 2, (h - it.height * k) * 0.5, it.width * k, it.height * k, if (kind == Kind.Draw) 0.35 else 0.75)
            }
            if (kind == Kind.Draw) c.drawColor((veil.value shr 32).toInt() and 0xffffff or 0x33000000)
            c.translate((w / 2).toFloat(), (h / 2).toFloat())
            val k = min(h / 150, w / 300).toFloat()
            c.scale(k, k)
            when (kind) {
                Kind.Poker -> if (cards != null) {
                    c.translate(0f, 14f)
                    for ((x, y, angle, card) in listOf(listOf(-50.0, 8.0, -0.22, 45.0), listOf(50.0, 8.0, 0.22, 43.0), listOf(0.0, -4.0, 0.0, 48.0))) brush.held(c, cards, x, y, 68.0, angle, card.toInt(), false)
                    if (chips != null) for ((x, n) in listOf(-122.0 to 1660L, 122.0 to 780L)) brush.stacks(c, chips, x, 34.0, 13.0, n)
                }
                Kind.Refuge -> for ((x, y, ink) in listOf(Triple(-74.0, 18.0, 0xfff2b84b.toInt()), Triple(-34.0, 34.0, 0xff2f9c86.toInt()), Triple(32.0, 32.0, 0xff7cc4ff.toInt()), Triple(80.0, 14.0, 0xff2a1a2e.toInt()))) {
                    val dark = x == 80.0
                    val r = if (dark) 23.0 else 19.0
                    c.save()
                    c.translate(x.toFloat(), (y + r).toFloat())
                    brush.paint.tongue(c, r * 0.95, r * 2.7, 1.0, x, ink)
                    c.restore()
                    for (side in listOf(-1, 1)) brush.disc(c, x + side * r * 0.36, y + r * 0.12, r * 0.14, if (dark) 0xffff5a52.toInt() else DARK)
                }
                Kind.Wolves -> roles?.let { all ->
                    for ((role, x, angle) in listOf(Triple(2, -62f, -7f), Triple(3, 62f, 7f), Triple(1, 0f, 0f))) {
                        c.save()
                        c.translate(x, 4f)
                        c.rotate(angle)
                        val cw = all.width / 4
                        val ch = all.height / 2
                        c.drawBitmap(all, Rect(role * cw, 0, (role + 1) * cw, ch), RectF(-42f, -60f, 42f, 60f), brush.image)
                        c.restore()
                    }
                }
                Kind.Draw -> {
                    brush.fill.color = 0x66000000
                    c.drawRoundRect(-90f, -53f, 100f, 65f, 12f, 12f, brush.fill)
                    brush.fill.color = -1
                    c.drawRoundRect(-95f, -59f, 95f, 59f, 12f, 12f, brush.fill)
                    val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND; strokeWidth = 5f }
                    fun stroke(color: Int, draw: Path.() -> Unit) {
                        pen.color = color
                        c.drawPath(Path().apply(draw), pen)
                    }
                    brush.icon(c, Icon.Fire, 0.0, 11.0, 68.0, GOLD)
                    stroke(0xffff502b.toInt()) {
                        moveTo(0f, -52f); cubicTo(8f, -34f, 34f, -18f, 35f, 10f); cubicTo(36f, 32f, 20f, 42f, 0f, 42f); cubicTo(-20f, 42f, -36f, 32f, -35f, 10f); cubicTo(-34f, -18f, -8f, -34f, 0f, -52f); close()
                    }
                    stroke(DARK) { moveTo(-11f, 6f); lineTo(-11f, 13f); moveTo(11f, 6f); lineTo(11f, 13f); moveTo(-8f, 24f); lineTo(0f, 29f); lineTo(8f, 24f) }
                    stroke(0xff1f6fd6.toInt()) { moveTo(-78f, 40f); lineTo(-66f, 34f); lineTo(-56f, 42f); lineTo(-44f, 35f) }
                    stroke(0xff2f8f4e.toInt()) { moveTo(52f, -34f); lineTo(62f, -44f); lineTo(72f, -34f); lineTo(82f, -44f) }
                }
            }
        }
    }
}

// --- Les réactions et les objets lancés --------------------------------------------------------------------------

private fun part(t: Double, from: Double, to: Double) = clamp((t - from) / (to - from))
private fun glide(k: Double) = 1 - (1 - clamp(k)).pow(3)
private fun bounce(k: Double): Double {
    val b = clamp(k) - 1
    return max(0.0, 1 + 2.4 * b.pow(3) + 1.4 * b * b)
}
private fun chance(n: Int): Double {
    val v = sin(n * 12.9898 + 4.1) * 43758.547
    return v - floor(v)
}
private val SPLATS = mapOf("🍅" to (0xffe23b2e to 0xffb3211c), "🥚" to (0xfffff6e0 to 0xffffc233), "🥧" to (0xffffeccb to 0xffd99a55), "💩" to (0xff7a4a2b to 0xff5a3420))
private val PETALS = mapOf("🌹" to "🌸", "💋" to "💖", "🍺" to "✨")

/** Les bulles au-dessus des flammes, et ce qui vole de l'une à l'autre. */
@Composable
fun Flights(state: State, p: Play, t: Table) {
    if (p.cheers.isEmpty() && p.tosses.isEmpty()) return
    val calm = calm(state)
    val clock = gameClock(false, 60)
    val brush = rememberBrush()
    val spots = LocalSpots.current
    val said = p.cheers.values.lastOrNull()?.let { tr("{} réagit : {}", it.name, it.emoji) } ?: ""
    Canvas(Modifier.fillMaxSize().zIndex(4f).semantics { liveRegion = LiveRegionMode.Polite; contentDescription = said }) {
        clock.value
        val now = android.os.SystemClock.elapsedRealtime()
        inDp { c, w, h ->
            fun spot(identity: String): Spot? {
                val seat = t.seats.indexOfFirst { it.identity == identity }
                val s = spots.all[seat] ?: return null
                val x = s.x / density
                val y = s.y / density
                return if (x < 0 || y < 0 || x > w || y > h) null else Spot(x, y, s.r / density, s.beside)
            }
            var line = 0
            for (one in p.tosses) {
                val from = t.seats.find { it.identity == one.from } ?: continue
                val to = t.seats.find { it.identity == one.to } ?: continue
                val age = (now - one.at) / 1000.0
                val at = spot(one.to)
                // Sa flamme n'est pas à l'écran : on dit qui lance quoi sur qui.
                if (at == null) {
                    brush.tag(c, w, w / 2, 25.0 + 40 * line++, "${one.item}  ${from.name} → ${to.name}", 14.0, 0xd9171012.toInt(), -1)
                    continue
                }
                val r = at.r.toDouble()
                val side = clamp(r * 1.35, 28.0, 76.0)
                val x = at.x.toDouble()
                val y = at.y + r * when (one.item) { "🍌" -> -0.85; "🪣" -> -1.3; else -> -0.1 }
                if (calm) {
                    brush.emoji(c, one.item, x, y, side, 0.0)
                    continue
                }
                val start = spot(one.from)?.let { P(it.x.toDouble(), it.y.toDouble()) } ?: P(w / 2, 0.0)
                val way = if (x < start.x) -1 else 1
                val flight = Dealer.TOSS_FLIGHT / 1000.0
                if (age >= flight) {
                    brush.land(c, one.item, at, x, y, side, way, age - flight)
                    continue
                }
                val k = age / flight
                val up = clamp(hypot(x - start.x, y - start.y) * 0.3, 30.0, 140.0)
                brush.emoji(c, one.item, mixed(start.x, x, k), mixed(start.y, y, k) - sin(k * PI) * up, side * (0.6 + 0.4 * k), (k - 1) * PI * 2 * way)
            }
            for (one in p.cheers.values) {
                val age = (now - one.at) / 1000.0
                val grown = if (calm) 1.0 else bounce(age / 0.25) * (1 - part(age, 2.75, 3.0))
                val at = spot(one.identity)
                if (at == null) {
                    brush.tag(c, w, w / 2, 25.0 + 40 * line++, "${one.emoji}  ${one.name}", 14.0, 0xd9171012.toInt(), -1)
                    continue
                }
                val half = clamp(at.r * 0.62, 15.0, 30.0)
                val dx = if (at.beside) at.r * 0.8 + half * 0.5 else 0.0
                val dy = if (at.beside) -at.r * 0.75 - half * 0.3 else -at.r * 1.05 - half * 0.75
                val x = clamp(at.x + dx, half + 3, w - half - 3)
                val y = max(half + 3, at.y + dy)
                val toward = atan2(at.y - y, at.x - x)
                brush.disc(c, x + cos(toward) * half * 1.05, y + sin(toward) * half * 1.05, half * 0.22 * grown, -1)
                brush.disc(c, x, y, half * grown, -1)
                brush.emoji(c, one.emoji, x, y, half * 1.45 * grown, 0.0)
            }
        }
    }
}

private fun Brush.emoji(c: Board, e: String, x: Double, y: Double, side: Double, turn: Double) {
    if (side < 1) return
    c.save()
    c.translate(x.toFloat(), y.toFloat())
    c.rotate(Math.toDegrees(turn).toFloat())
    write(c, e, 0.0, 0.0, side * 0.84, -1)
    c.restore()
}

/** Ce qu'on voit `t` secondes après le choc. */
private fun Brush.land(c: Board, item: String, at: Spot, x: Double, y: Double, side: Double, way: Int, t: Double) {
    val r = at.r.toDouble()
    val cx = at.x.toDouble()
    val cy = at.y.toDouble()
    val after = 1.9
    val leaves = 1 - part(t, after - 0.35, after).pow(2)
    val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    fun line(x0: Double, y0: Double, x1: Double, y1: Double, wide: Double, ink: Int) {
        pen.color = ink
        pen.strokeWidth = wide.toFloat()
        c.drawLine(x0.toFloat(), y0.toFloat(), x1.toFloat(), y1.toFloat(), pen)
    }
    fun knock() {
        val k = part(t, 0.0, 0.3)
        if (k >= 1) return
        for (n in 0 until 7) {
            val a = PI * 2 * n / 7 - PI / 2
            val from = r * (0.5 + 0.5 * k)
            line(x + cos(a) * from, y + sin(a) * from, x + cos(a) * (from + r * 0.3), y + sin(a) * (from + r * 0.3), r * 0.1 * (1 - k), GOLD)
        }
    }
    fun white(a: Double) = ((255 * a).toInt() shl 24) or 0xffffff
    val splat = SPLATS[item]
    val petal = PETALS[item]
    when {
        splat != null -> {
            val main = splat.first.toInt()
            val grown = bounce(t / 0.2) * leaves
            for (n in 0 until 9) {
                val k = part(t, 0.0, 0.5)
                val a = PI * 2 * (n + chance(n)) / 9
                val far = r * (0.6 + 0.9 * chance(n + 20)) * glide(k)
                disc(c, x + cos(a) * far, y + sin(a) * far + r * 0.9 * k * k, r * 0.13 * (1 - k), main)
            }
            for (n in 0 until 4) {
                val px = x + (n - 1.5) * r * 0.27
                val from = y + r * 0.2
                val to = from + (r * 0.15 + r * (0.35 + 0.55 * chance(n + 7)) * glide(part(t, 0.15, 1.5))) * grown
                line(px, from, px, to, r * 0.22 * grown, main)
                disc(c, px, to, r * 0.13 * grown, main)
            }
            for (n in 0 until 8) {
                val a = PI * 2 * n / 8 + 0.3
                disc(c, x + cos(a) * r * 0.42 * grown, y + sin(a) * r * 0.42 * grown, r * (0.16 + 0.13 * chance(n + 40)) * grown, main)
            }
            disc(c, x, y, r * 0.47 * grown, main)
            disc(c, x + r * 0.05, y + r * 0.03, r * 0.24 * grown, splat.second.toInt())
            disc(c, x - r * 0.2, y - r * 0.24, r * 0.07 * grown, white(0.55))
        }
        petal != null -> {
            emoji(c, item, x, y, side * 0.92 * (1 + 0.09 * max(0.0, sin(t * 9))) * leaves, 0.0)
            for (n in 0 until 6) {
                val k = (t - n * 0.16) / 0.95
                if (k in 0.0..1.0) emoji(c, petal, cx + r * ((n - 2.5) * 0.36 + 0.12 * sin(k * 7 + n)), cy - r * (0.35 + 1.3 * k), side * 0.42 * sin(k * PI), 0.0)
            }
        }
        item == "🍌" -> {
            knock()
            val u = part(t, 1.1, after).pow(2)
            emoji(c, item, x + way * r * 1.2 * u, y + r * 1.9 * u, side * leaves, sin(t * 9) * 0.3 * exp(-t * 2.5) + way * u * 2.2)
        }
        item == "🪣" -> {
            for (n in 0 until 22) {
                val k = (t - 0.12 - n * 0.045) / 0.45
                if (k in 0.0..1.0) disc(c, x + way * r * 0.2 + (chance(n) - 0.5) * r * (0.5 + k), y + r * (0.25 + 2 * k * k), r * (0.09 + 0.1 * chance(n + 9)), 0xff4db4f5.toInt())
            }
            for (n in 0 until 7) {
                val k = (t - 0.5 - n * 0.09) / 0.8
                if (k in 0.0..1.0) disc(c, cx + (chance(n + 60) - 0.5) * r * 1.5, cy - r * (0.2 + 1.3 * k), r * (0.14 + 0.26 * k), white(0.4 * (1 - k)))
            }
            emoji(c, item, x, y, side * (1 - part(t, 1.2, 1.5)), way * 2.5 * glide(t / 0.3))
        }
        item == "💣" -> {
            for (n in 0 until 9) {
                val k = glide(t / 1.3)
                val a = PI * 2 * (n + 0.6 * chance(n)) / 9
                val far = r * (0.3 + 0.95 * k)
                val grey = (70 + 60 * chance(n + 3)).toInt()
                val ink = ((255 * 0.75 * (1 - part(t, 0.4, 1.6))).toInt() shl 24) or (grey shl 16) or (grey shl 8) or grey
                disc(c, cx + cos(a) * far, cy + sin(a) * far - r * 0.6 * part(t, 0.0, 1.6), r * (0.25 + 0.25 * k), ink)
            }
            val flash = 1 - part(t, 0.0, 0.22)
            disc(c, cx, cy, r * (1 + 0.9 * (1 - flash)), ((255 * 0.8 * flash).toInt() shl 24) or 0xffe08a)
            emoji(c, "💥", cx, cy, r * 2.3 * bounce(t / 0.2) * (1 - part(t, 0.4, 0.65)), 0.0)
        }
        else -> {
            knock()
            emoji(c, item, x - way * r * 2 * t, y + r * (-3.4 * t + 5.2 * t * t), side * (1 - part(t, 0.7, 1.0)), -way * t * 9)
        }
    }
}
