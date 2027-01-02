package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Canvas as Board
import android.graphics.Color as Ink
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.animation.core.withInfiniteAnimationFrameNanos
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.flame.P
import com.zogmate.flame.clamp
import com.zogmate.game.Chart
import com.zogmate.game.Deed
import com.zogmate.game.LANTERN
import com.zogmate.game.Murmur
import com.zogmate.game.Night
import com.zogmate.game.NightPhase
import com.zogmate.game.NightView
import com.zogmate.game.Play
import com.zogmate.game.Table
import com.zogmate.game.age
import com.zogmate.game.nightPlace
import com.zogmate.model.tr
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.double
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

// « Qui a soufflé ? » : la nuit vue d'en haut, puis la réunion autour du feu. Mêmes proportions
// que `gui/refuge.rs`.

private val Dusk = Color(0xff140c13)
private val Plate = Color(0xe6150e12)
private val Danger = Color(0xffff5a52)
private const val DANGER = 0xffff5a52.toInt()
private val FLUES = listOf(Color(0xff7cc4ff), Color(0xfff08fc0), Color(0xff7ed069))

/** Corvées écrites dans la liste. */
private const val LISTED = 6

/** Le vent, le feu et les pas, tant que la partie est sous mes yeux. */
@Composable
fun NightSounds(p: Play, t: Table) {
    val games = LocalStore.current.games
    val murmur = remember { Murmur(games) }
    val now by rememberUpdatedState(p to t)
    LaunchedEffect(Unit) {
        var last = 0L
        while (true) withInfiniteAnimationFrameNanos { at ->
            if (at - last < 40_000_000) return@withInfiniteAnimationFrameNanos
            last = at
            murmur.tick(now.first, now.second, seconds(at))
        }
    }
    DisposableEffect(Unit) { onDispose { murmur.hush() } }
}

private fun seconds(nanos: Long) = nanos / 1e9 % 10_000

@Composable
fun Refuge(state: State, p: Play, t: Table, v: NightView) = Box(Modifier.fillMaxSize().background(Dusk)) {
    if (v.phase == NightPhase.Night) return@Box Outdoors(state, p, t, v)
    gameImage("${t.nightPlace}-mini")?.let { Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    Box(Modifier.fillMaxSize().background(Dusk.copy(alpha = 0.72f)))
    when (v.phase) {
        NightPhase.Roles -> Roles(state, t, v)
        NightPhase.Over -> Dawn(state, p, t, v)
        else -> Meeting(state, t, v)
    }
}

// --- La nuit ------------------------------------------------------------------------------------------

@Composable
private fun BoxScope.Outdoors(state: State, p: Play, t: Table, v: NightView) {
    val games = LocalStore.current.games
    val night = games.night
    val calm = calm(state)
    val place = t.nightPlace
    val plan = gamePlan(place)
    val chart = remember(plan) { plan?.let(::Chart)?.also { night.chart = it } } ?: return
    val ground = gameImage(place)
    val brush = rememberBrush()
    val levels = LocalLevels.current
    val view = remember { NightPaint(brush) }
    val frame = remember { mutableDoubleStateOf(0.0) }
    var deeds by remember { mutableStateOf(emptyList<Deed>()) }
    var walked by rememberSaveable(t.id) { mutableStateOf(false) }
    val me = t.me
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth
        val w = maxWidth.value.toDouble()
        val h = maxHeight.value.toDouble()
        // Qui regarde voit tout le refuge.
        val unit = if (me == null) min(w / chart.wide, h / chart.high) else max(max(min(w, h) / 13.5, max(w, h) / 24), 34.0)
        val span by rememberUpdatedState(unit)
        val now by rememberUpdatedState(Triple(p, t, v))
        fun go(dt: Double) {
            val (play, table, view) = now
            night.step(view, table.me, span, dt, play.paused)
            if (night.moving) walked = true
            val next = if (table.me == null || night.doing != null) emptyList() else night.deeds(view, table.me, play.age())
            if (!next.same(deeds)) deeds = next
        }
        LaunchedEffect(v, night.doing, p.paused) { go(0.0) }
        LaunchedEffect(chart) {
            var last = 0L
            while (true) withInfiniteAnimationFrameNanos { at ->
                go(if (last == 0L) 0.0 else clamp((at - last) / 1e9, 0.0, 0.1))
                last = at
                frame.doubleValue = seconds(at)
            }
        }
        val hint = tr("Garde le doigt appuyé là où tu veux aller")
        Canvas(
            Modifier.fillMaxSize().semantics { contentDescription = hint }.pointerInput(me) {
                if (me == null) return@pointerInput
                awaitEachGesture {
                    val down = awaitFirstDown()
                    fun aim(at: Offset) { night.goal = P((at.x - size.width / 2.0) / density, (at.y - size.height / 2.0) / density) }
                    down.consume()
                    night.close()
                    if (night.map) night.toggleMap()
                    aim(down.position)
                    try {
                        while (true) {
                            val one = awaitPointerEvent().changes.find { it.id == down.id } ?: break
                            if (!one.pressed) break
                            one.consume()
                            aim(one.position)
                        }
                    } finally {
                        night.goal = null
                    }
                }
            },
        ) {
            val time = frame.doubleValue
            inDp { c, _, _ -> view.paint(this, c, w, h, unit, state, t, v, night, chart, ground, if (calm) 0.0 else time, levels.value) }
        }
        if (me == null) return@BoxWithConstraints
        val blower = v.blows(me)
        if (!night.map) Tasks(v, chart, blower, wide >= 600.dp)
        Alerts(p, v, chart, blower, v.gone(me), if (walked || night.map || night.doing != null) null else hint)
        if (night.map) Map(place, v, chart, night, blower, w, h, frame)
        RoundButton(Icon.Place, tr("Le plan"), { night.toggleMap() }, Modifier.align(Alignment.TopEnd).padding(10.dp).clip(CircleShape).background(Plate), size = 48.dp, tint = Color.White)
        if (night.doing == null) Deeds(deeds, wide) { d ->
            // La même chose, telle qu'elle est à l'instant.
            val go = night.deeds(v, me, p.age()).find { it.icon == d.icon && it.label == d.label }?.takeIf { it.wait == 0 }?.go
            if (go != null) go() else games.effect("desole")
        }
        night.doing?.let { n ->
            val chore = if (n == LANTERN) null else chart.chores[n]
            ChoreCard(chore?.let { tr(it.name) } ?: tr("Rallumer les lanternes"), chore?.move ?: "Allumer", chore?.ground ?: "", ground, chart, w, h, Modifier.align(Alignment.Center), { night.close() }) {
                night.close()
                if (n == LANTERN) games.night("Relight") else games.night("Chore", kotlinx.serialization.json.JsonPrimitive(n))
            }
        }
    }
}

private fun List<Deed>.same(o: List<Deed>) =
    size == o.size && indices.all { this[it].icon == o[it].icon && this[it].label == o[it].label && this[it].wait == o[it].wait && (this[it].go == null) == (o[it].go == null) }

@Composable
private fun Tasks(v: NightView, chart: Chart, blower: Boolean, wide: Boolean) = Column(Modifier.padding(12.dp).width(if (wide) 250.dp else 156.dp), Arrangement.spacedBy(7.dp)) {
    val left = v.mine.count { !it.second }
    Box(Modifier.fillMaxWidth().height(20.dp).clip(Pill).background(Plate).padding(3.dp)) {
        Box(Modifier.fillMaxWidth(max(0.03f, v.done.toFloat() / max(1, v.total))).height(14.dp).clip(Pill).background(Color(0xffff502b)))
    }
    if (!wide) {
        Box(Modifier.clip(Round).background(Plate).padding(horizontal = 11.dp, vertical = 5.dp)) { Txt(tr("Tes corvées : {}", left), style = Type.tinyBold, color = if (blower) Danger else Color.White) }
        return@Column
    }
    Column(Modifier.fillMaxWidth().clip(Round).background(Plate).padding(horizontal = 12.dp, vertical = 8.dp), Arrangement.spacedBy(3.dp)) {
        Txt(if (blower) tr("Fais semblant, sans te faire voir :") else tr("Tes corvées :"), style = Type.tinyBold, color = if (blower) Danger else LocalStyle.current.gold)
        // Ce qui reste à faire d'abord ; le reste se compte.
        val todo = v.mine.sortedBy { it.second }
        for ((n, done) in todo.take(LISTED)) chart.chores.getOrNull(n)?.let { chore ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Txt("${tr(chore.name)} · ${chart.roomAt(chore.at)}", Modifier.weight(1f), Type.tiny, if (done) Color(CHORE_GREEN) else Color.White, 1)
                if (done) Glyph(Icon.Check, size = 15.dp, tint = Color(CHORE_GREEN))
            }
        }
        val more = todo.drop(LISTED).count { !it.second }
        if (more > 0) Txt(tr("et {} autres", more), style = Type.tiny, color = Color.White)
    }
}

@Composable
private fun BoxScope.Alerts(p: Play, v: NightView, chart: Chart, blower: Boolean, ghost: Boolean, hint: String?) = Column(
    Modifier.align(Alignment.TopCenter).padding(start = 14.dp, end = 14.dp, top = 76.dp).widthIn(max = 620.dp).semantics { liveRegion = LiveRegionMode.Polite }, Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally,
) {
    @Composable
    fun line(text: String, hot: Boolean = false) = Box(Modifier.clip(RoundedCornerShape(14.dp)).background(if (hot) Danger else Plate).padding(horizontal = 14.dp, vertical = 6.dp)) {
        Txt(text, style = Type.small.copy(fontWeight = Type.label.fontWeight), color = if (hot) Color(DARK) else Color.White, align = TextAlign.Center)
    }
    if (ghost) line(tr("Tu es éteint : finis tes corvées. Seules les flammes éteintes t'entendent."))
    if (v.trouble == "Gust") line(if (blower) tr("Bourrasque : les flammes n'y voient plus rien") else tr("Bourrasque ! Rallume les lanternes : {}", chart.roomAt(chart.lantern)), true)
    if (v.trouble == "Storm") {
        beat()
        val secs = (max(0, v.storm - p.age()) + 999) / 1000
        line(tr("Tempête ! Tenez les deux volets en même temps ({}, {}) : {} s", chart.roomAt(chart.shutters[0]), chart.roomAt(chart.shutters[1]), secs), true)
    }
    if (hint != null) line(hint)
}

@Composable
private fun BoxScope.Deeds(list: List<Deed>, wide: Dp, go: (Deed) -> Unit) {
    val each = 84.dp
    val cols = max(1, ((wide - 12.dp) / each).toInt())
    Column(Modifier.align(Alignment.BottomEnd).padding(horizontal = 6.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp), Alignment.End) {
        for (row in list.chunked(cols).reversed()) Row(verticalAlignment = Alignment.Bottom) {
            for (d in row.reversed()) {
                val on = d.go != null && d.wait == 0
                val back = if (!on) Color(0xd9150e12) else when (d.tint) {
                    Deed.Tint.Gold -> LocalStyle.current.gold
                    Deed.Tint.Orange -> Color(0xffff502b)
                    Deed.Tint.Danger -> Danger
                }
                Column(
                    Modifier.width(each).clip(Round).semantics(mergeDescendants = true) { if (d.wait > 0) contentDescription = "${d.label}, ${d.wait} s" }.clickable(on, role = Role.Button) { go(d) },
                    Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
                ) {
                    Box(Modifier.size(66.dp).clip(CircleShape).background(back).border(3.dp, Color(0xcc140c13), CircleShape), Alignment.Center) {
                        if (d.wait > 0) Txt("${d.wait}", style = Type.head, color = Color.White) else Glyph(d.icon, size = 31.dp, tint = if (on) Color(DARK) else Color.White.copy(alpha = 0.5f))
                    }
                    Box(Modifier.clip(Pill).background(Color(0xbf150e12)).padding(horizontal = 5.dp, vertical = 1.dp)) {
                        Txt(d.label, style = Type.tinyBold, color = Color.White.copy(alpha = if (on) 1f else 0.6f), lines = 1)
                    }
                }
            }
        }
    }
}

/** Le plan, par-dessus. */
@Composable
private fun BoxScope.Map(place: String, v: NightView, chart: Chart, night: Night, blower: Boolean, w: Double, h: Double, frame: androidx.compose.runtime.State<Double>) {
    val image = gameImage(place)
    val brush = rememberBrush()
    val gold = LocalStyle.current.gold
    Column(Modifier.align(Alignment.Center), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        val wide = min(w - 20, (h - 130) * chart.wide / chart.high)
        Canvas(Modifier.width(wide.dp).aspectRatio(chart.wide.toFloat() / chart.high).clip(Round).background(Dusk).border(4.dp, gold, Round)) {
            frame.value
            inDp { c, cw, ch ->
                val k = cw / chart.wide
                image?.let { brush.put(c, it, 0.0, 0.0, cw, ch) }
                c.drawColor(0x61140c13)
                fun dot(at: P, r: Double, ink: Int) {
                    brush.disc(c, at.x * k, at.y * k, r + 2, 0xff140c13.toInt())
                    brush.disc(c, at.x * k, at.y * k, r, ink)
                }
                for (r in chart.rooms) brush.write(c, tr(r.name), (r.x + r.w / 2) * k, (r.y + r.h - 0.9) * k, clamp(k * 1.25, 9.5, 16.0), Ink.WHITE)
                for ((n, done) in v.mine) if (!done) dot(chart.chores[n].at, 5.0, GOLD)
                if (blower) for (f in chart.flues) dot(f.at, 3.5, FLUES[f.net].value.shr(32).toInt())
                if (v.trouble == "Gust") dot(chart.lantern, 7.5, DANGER)
                if (v.trouble == "Storm") for (at in chart.shutters) dot(at, 7.5, DANGER)
                dot(night.at, 7.5, Ink.WHITE)
            }
        }
        Box(Modifier.padding(horizontal = 12.dp).clip(RoundedCornerShape(14.dp)).background(Plate).padding(horizontal = 14.dp, vertical = 6.dp)) {
            Txt(if (blower) tr("En blanc, toi. Les cheminées de même couleur communiquent.") else tr("En blanc, toi. En jaune, tes corvées."), style = Type.small, color = Color.White, align = TextAlign.Center)
        }
    }
}

/** La nuit, peinte à la main. */
private class NightPaint(private val brush: Brush) {
    private var veil: Bitmap? = null
    private val shade = Paint(Paint.ANTI_ALIAS_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_OUT) }
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 1.5f; color = 0xff140c13.toInt() }
    private val path = Path()
    private val box = RectF()

    private class One(val seat: Int, val at: P, val by: P, val moving: Boolean)

    fun paint(
        scope: DrawScope, g: Board, w: Double, h: Double, unit: Double, state: State, t: Table, v: NightView, night: Night, chart: Chart,
        ground: Bitmap?, time: Double, levels: kotlin.collections.Map<Long, Float>,
    ) {
        val me = t.me
        val ghost = v.gone(me)
        val eye = if (me == null) P(chart.wide / 2.0, chart.high / 2.0) else night.at
        fun see(at: P) = P(w / 2 + (at.x - eye.x) * unit, h / 2 + (at.y - eye.y) * unit)
        val corner = see(P(0.0, 0.0))
        g.drawColor(0xff140c13.toInt())
        ground?.let { brush.put(g, it, corner.x, corner.y, chart.wide * unit, chart.high * unit) }
        // Le grand feu grandit avec les corvées.
        val part = v.done.toDouble() / max(1, v.total)
        val fire = see(chart.fire)
        val size = 0.7 + 0.5 * part
        brush.paint.glow(g, fire.x.toFloat(), fire.y.toFloat(), 5.4 * unit * size, 4.2 * unit * size, 0xff502b, 0.35 + 0.2 * part)
        brush.paint.fire(g, fire.x.toFloat(), (fire.y + 0.15 * unit).toFloat(), unit * 1.15, 0.28 + 0.5 * part, time, null)
        if (me != null) marks(g, ::see, unit, v, chart, ghost, time)
        for ((seat, at) in night.ashes) if (seat in t.seats.indices) ashes(g, see(at), unit, brush.color(state.server, t, seat), time)
        if (me != null && !ghost) dark(g, w, h, ::see, unit, night, chart)
        walkers(scope, g, w, ::see, unit, state, t, v, night, chart, ghost, fire, time, levels)
        if (me != null) guides(g, w, h, ::see, v, chart)
    }

    /** Ce qui m'attend : corvées, lanternes et volets. */
    private fun marks(g: Board, see: (P) -> P, unit: Double, v: NightView, chart: Chart, ghost: Boolean, time: Double) {
        val beat = 0.5 + 0.5 * sin(time * 3.2)
        fun mark(at: P, ink: Int, icon: Icon) {
            val p = see(at)
            val r = unit * (0.42 + 0.05 * beat) * 1.6
            val up = p.y - unit * (0.95 + 0.06 * beat)
            brush.paint.glow(g, p.x.toFloat(), p.y.toFloat(), r, r * 0.79, ink, 0.55)
            brush.disc(g, p.x, up, unit * 0.3, ink)
            brush.icon(g, icon, p.x, up, unit * 0.36, DARK)
        }
        for ((n, done) in v.mine) if (!done) mark(chart.chores[n].at, GOLD, Icon.Tool)
        if (ghost) return
        if (v.trouble == "Gust") mark(chart.lantern, DANGER, Icon.Sun)
        if (v.trouble == "Storm") chart.shutters.forEachIndexed { i, at -> mark(at, if (v.held[i]) CHORE_GREEN else DANGER, Icon.Bolt) }
    }

    /** Un tas de cendres, et des braises à la couleur de celui qui brûlait là. */
    private fun ashes(g: Board, p: P, unit: Double, color: Int, time: Double) {
        fun one(dx: Double, dy: Double, r: Double, ink: Int) = brush.disc(g, p.x + dx * unit, p.y + dy * unit, r * unit, ink)
        one(0.0, 0.0, 0.34, 0xff4a434c.toInt())
        one(-0.3, 0.07, 0.2, 0xff37313a.toInt())
        one(0.3, 0.08, 0.22, 0xff37313a.toInt())
        one(0.05, -0.14, 0.22, 0xff6b626d.toInt())
        one(-0.16, 0.02, 0.08, color)
        one(0.12, -0.08, 0.1, color)
        one(0.24, 0.1, 0.06, color)
        if (time > 0) for (n in 0 until 3) {
            val k = (time * 0.45 + n / 3.0) % 1
            one(sin((time + n * 2) * 1.6) * 0.12, -(0.2 + k * 0.9), 0.08 + 0.14 * k, Ink.argb((69 * (1 - k)).toInt(), 255, 255, 255))
        }
    }

    /** La nuit autour de moi : elle s'arrête où porte ma lumière, et derrière les murs. */
    private fun dark(g: Board, w: Double, h: Double, see: (P) -> P, unit: Double, night: Night, chart: Chart) {
        val k = 0.5
        val vw = kotlin.math.ceil(w * k).toInt()
        val vh = kotlin.math.ceil(h * k).toInt()
        val b = veil?.takeIf { it.width == vw && it.height == vh } ?: Bitmap.createBitmap(vw, vh, Bitmap.Config.ARGB_8888).also { veil = it }
        b.eraseColor(0xed140c13.toInt())
        val c = Board(b)
        c.scale(k.toFloat(), k.toFloat())
        val p = see(night.at)
        val r = max(1.0, night.sight * unit)
        val stops = FloatArray(9) { (0.55 + 0.45 * it / 8).toFloat() }
        val inks = IntArray(9) { val q = it / 8.0; ((1 - q * q * (3 - 2 * q)) * 255).toInt() shl 24 }
        shade.shader = RadialGradient(p.x.toFloat(), p.y.toFloat(), r.toFloat(), inks, stops, Shader.TileMode.CLAMP)
        path.rewind()
        chart.lit(night.at, night.sight).forEachIndexed { i, at -> see(at).let { if (i == 0) path.moveTo(it.x.toFloat(), it.y.toFloat()) else path.lineTo(it.x.toFloat(), it.y.toFloat()) } }
        path.close()
        c.drawPath(path, shade)
        box.set(0f, 0f, (vw / k).toFloat(), (vh / k).toFloat())
        g.drawBitmap(b, null, box, brush.image)
    }

    /** Les flammes, de la plus lointaine à la plus proche. */
    private fun walkers(
        scope: DrawScope, g: Board, w: Double, see: (P) -> P, unit: Double, state: State, t: Table, v: NightView, night: Night, chart: Chart, ghost: Boolean, fire: P, time: Double,
        levels: kotlin.collections.Map<Long, Float>,
    ) {
        val me = t.me
        val size = 1.45 * unit
        val list = night.others.map { (seat, o) -> P(o.to.x - o.at.x, o.to.y - o.at.y).let { One(seat, o.at, it, hypot(it.x, it.y) > 0.06) } }.toMutableList()
        if (me != null && night.placed) {
            if (v.flue != null) {
                // Deux yeux dans le noir du foyer.
                val f = chart.flues[v.flue].at
                val p = see(P(f.x, floor(f.y) - 0.2))
                for (side in listOf(-1, 1)) brush.disc(g, p.x + side * 0.14 * unit, p.y, unit * 0.07, GOLD)
            } else list += One(me, night.at, night.heading, night.moving)
        }
        for (o in list.sortedBy { it.at.y }) {
            val seat = t.seats.getOrNull(o.seat) ?: continue
            val p = see(o.at)
            if (v.gone(o.seat) || (ghost && o.seat == me)) smoke(g, p, size, brush.color(state.server, t, o.seat), time + o.seat)
            else {
                val hop = if (o.moving && time > 0) abs(sin(time * 11 + o.seat)) * size * 0.07 else 0.0
                val long = hypot(o.by.x, o.by.y * 0.7)
                val looks = if (long > 0.01) P(p.x + o.by.x / long * size * 3, p.y - size * 0.4 + o.by.y * 0.7 / long * size * 3) else P(p.x, p.y + size * 2)
                brush.flame(scope, state, t, o.seat, p.x, p.y - hop, size, looks, fire, time, levels)
            }
            brush.tag(g, w, p.x, p.y + unit * 0.3, seat.name, 12.5, 0xc2150e12.toInt(), if (v.blows(o.seat)) DANGER else Ink.WHITE, 12.0, most = max(24.0, unit * 3))
        }
    }

    /** Une flamme éteinte : une volute pâle, avec ses yeux. */
    private fun smoke(g: Board, p: P, size: Double, color: Int, time: Double) {
        val sway = sin(time * 1.7) * size * 0.04
        fun mix(shift: Int, to: Int) = ((color shr shift and 255) * 0.35 + to * 0.65).toInt()
        g.save()
        g.translate((p.x + sway).toFloat(), p.y.toFloat())
        brush.paint.tongue(g, size * 0.32, size * 0.95, time, 5.0, Ink.argb(115, mix(16, 0xdd), mix(8, 0xe4), mix(0, 0xf2)))
        g.restore()
        for (side in listOf(-1, 1)) brush.disc(g, p.x + sway + side * size * 0.12, p.y - size * 0.36, size * 0.045, 0xb3141518.toInt())
    }

    /** Des flèches au bord de l'écran vers ce qui m'attend plus loin. */
    private fun guides(g: Board, w: Double, h: Double, see: (P) -> P, v: NightView, chart: Chart) {
        fun point(at: P, ink: Int, big: Float) {
            val p = see(at)
            val dx = p.x - w / 2
            val dy = p.y - h / 2
            val k = min((w / 2 - 30) / max(1e-3, abs(dx)), (h / 2 - 34) / max(1e-3, abs(dy)))
            if (k >= 1) return
            g.save()
            g.translate((w / 2 + dx * k).toFloat(), (h / 2 + dy * k).toFloat())
            g.rotate((atan2(dy, dx) * 180 / PI).toFloat())
            path.rewind()
            path.moveTo(big, 0f)
            path.lineTo(-big * 0.6f, big * 0.75f)
            path.lineTo(-big * 0.6f, -big * 0.75f)
            path.close()
            brush.fill.color = ink
            g.drawPath(path, brush.fill)
            g.drawPath(path, line)
            g.restore()
        }
        for ((n, done) in v.mine) if (!done) point(chart.chores[n].at, 0xbfffb45c.toInt(), 8f)
        if (v.trouble == "Gust") point(chart.lantern, DANGER, 14f)
        if (v.trouble == "Storm") for (at in chart.shutters) point(at, DANGER, 14f)
    }
}

// --- Une corvée -----------------------------------------------------------------------------------------

@Composable
private fun ChoreCard(title: String, gesture: String, look: String, picture: Bitmap?, chart: Chart, w: Double, h: Double, modifier: Modifier, close: () -> Unit, finish: () -> Unit) {
    val games = LocalStore.current.games
    val brush = rememberBrush()
    val plan = gamePlan("corvees") ?: return
    val sheet = gameImage("corvees")
    val ground = gameImage(choreGround(gesture, look))
    val desk = remember(title) {
        Desk(brush, plan.getValue("objets").jsonObject.mapValues { (_, v) -> v.numbers().map { it.toInt() } }, plan.getValue("finesse").jsonPrimitive.double) { games.effect(it) }
    }
    val toy = remember(title) { makeToy(gesture, look, 0.0, chart.fire, chart.wide.toDouble()) }
    val finger = remember(title) { Finger() }
    val clock = remember(title) { mutableDoubleStateOf(0.0) }
    val touched = remember(title) { mutableIntStateOf(0) }
    val end = remember(title) { doubleArrayOf(-1.0, -1.0, 0.0) }
    val done by rememberUpdatedState(finish)
    LaunchedEffect(title, sheet != null) {
        if (sheet == null) return@LaunchedEffect
        var last = 0L
        while (true) {
            val over = withInfiniteAnimationFrameNanos { at ->
                if (last > 0) clock.doubleValue += min(0.1, (at - last) / 1e9)
                last = at
                end[1] >= 0 && clock.doubleValue - end[1] > 0.55
            }
            games.night.pours = desk.pours && end[1] < 0
            if (over) return@LaunchedEffect done()
        }
    }
    val hint = choreHint(gesture)
    val wide = min(660.0, min(w - 16, max(280.0, (h - 120) * 1.5)))
    Column(
        modifier.width(wide.dp).clip(Big).background(Color(0xff33222b)).border(3.dp, LocalStyle.current.gold, Big).pointerInput(Unit) { awaitEachGesture { awaitFirstDown().consume() } }
            .padding(start = 12.dp, end = 12.dp, top = 6.dp, bottom = 12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Txt(title, Modifier.weight(1f).semantics { heading() }, Type.head, Color.White)
            RoundButton(Icon.Close, tr("Fermer"), close, size = 44.dp, tint = Color(0xffc9b8b0))
        }
        Txt(hint, Modifier.padding(bottom = 8.dp), Type.small, Color(0xffc9b8b0))
        Canvas(
            Modifier.fillMaxWidth().aspectRatio(BOARD_W.toFloat() / BOARD_H).clip(Round).background(Color(0xff1f141b)).semantics { contentDescription = hint }.pointerInput(title) {
                awaitEachGesture {
                    fun at(o: Offset) {
                        val x = o.x * BOARD_W.toDouble() / size.width
                        val y = o.y * BOARD_H.toDouble() / size.height
                        if (finger.x >= 0) finger.moved += hypot(x - finger.x, y - finger.y)
                        finger.x = x
                        finger.y = y
                        touched.intValue++
                    }
                    val down = awaitFirstDown()
                    down.consume()
                    finger.x = -1.0
                    at(down.position)
                    finger.down = true
                    finger.pressed = true
                    try {
                        while (true) {
                            val one = awaitPointerEvent().changes.find { it.id == down.id } ?: break
                            if (!one.pressed) break
                            one.consume()
                            at(one.position)
                        }
                    } finally {
                        finger.down = false
                    }
                }
            },
        ) {
            val t = clock.doubleValue
            touched.intValue
            inDp { c, cw, _ ->
                val k = (cw / BOARD_W).toFloat()
                c.scale(k, k)
                desk.g = c
                desk.sheet = sheet
                desk.ground = ground
                desk.picture = picture
                val over = end[1] >= 0
                val said = with(toy) { desk.step(if (over) Finger() else finger, t, if (over) 0.0 else t - end[2]) }
                end[2] = t
                finger.pressed = false
                finger.moved = 0.0
                if (said == Turn.Missed && !over) {
                    end[0] = t
                    games.effect("rate")
                }
                if (said == Turn.Done && !over) {
                    end[1] = t
                    games.effect("corvee")
                }
                if (end[0] >= 0 && t - end[0] < 0.35) desk.frame(3.0, 3.0, BOARD_W - 6.0, BOARD_H - 6.0, 15.0, Ink.argb((255 * (1 - (t - end[0]) / 0.35)).toInt(), 255, 90, 82))
                if (end[1] >= 0) {
                    val q = clamp((t - end[1]) / 0.3)
                    val size = max(0.05, if (q < 1) 1 + 0.3 * sin(q * PI) - (1 - q) * (1 - q) else 1.0)
                    c.drawColor(Ink.argb((191 * q).toInt(), 31, 20, 27))
                    desk.disc(BOARD_W / 2.0, BOARD_H / 2.0, 60 * size, CHORE_GREEN)
                    desk.icon(Icon.Check, BOARD_W / 2.0, BOARD_H / 2.0, 74 * size, DARK)
                }
            }
        }
    }
}

// --- Autour du feu ----------------------------------------------------------------------------------------

@Composable
private fun Page(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxSize().padding(horizontal = 14.dp, vertical = 16.dp), Arrangement.spacedBy(9.dp), Alignment.CenterHorizontally, content,
)

@Composable
private fun Heading(text: String, color: Color = Color.White) =
    Txt(text, Modifier.semantics { heading(); liveRegion = LiveRegionMode.Polite }, Type.title, color, align = TextAlign.Center)

@Composable
private fun Below(text: String) = Txt(text, style = Type.small, color = Color.White, align = TextAlign.Center)

@Composable
private fun Note(text: String) = Box(Modifier.widthIn(max = 560.dp).clip(RoundedCornerShape(14.dp)).background(Plate).padding(horizontal = 16.dp, vertical = 8.dp)) { Below(text) }

/** Une rangée de flammes, chacune sur son nom. */
@Composable
private fun Faces(state: State, t: Table, v: NightView, who: List<Int>, modifier: Modifier) = Crowd(who, modifier) { i, high ->
    val out = v.phase == NightPhase.Over && v.gone(i)
    Column(Modifier.fillMaxWidth().height(high), horizontalAlignment = Alignment.CenterHorizontally) {
        Face(state, t, i, out, Modifier.weight(1f))
        Box(Modifier.padding(top = 4.dp).clip(Pill).background(Plate).padding(horizontal = 9.dp, vertical = 2.dp)) {
            Txt(t.name(i), style = Type.tinyBold, color = if (v.blows(i)) Danger else Color.White.copy(alpha = if (out) 0.55f else 1f), lines = 1)
        }
    }
}

/** La flamme d'une place, ou ses cendres. */
@Composable
private fun Face(state: State, t: Table, i: Int, out: Boolean, modifier: Modifier) = BoxWithConstraints(modifier.fillMaxWidth(), Alignment.BottomCenter) {
    val size = minOf(maxWidth, maxHeight)
    SeatFlame(state, t, i, size, if (out) Modifier.alpha(0.3f) else Modifier, asleep = out)
}

@Composable
private fun Roles(state: State, t: Table, v: NightView) = Page {
    val blower = v.blows(t.me)
    Heading(if (t.me == null) tr("La nuit tombe") else if (blower) tr("Tu es Souffleur") else tr("Tu es une flamme"), if (blower) Danger else LocalStyle.current.gold)
    Note(
        when {
            t.me == null -> tr("Tu regardes cette partie.")
            blower -> tr("Éteins les autres sans te faire voir. Les cheminées te cachent.")
            v.count == 1 -> tr("Un Souffleur se cache parmi vous. Fais tes corvées et ouvre l'œil.")
            else -> tr("{} Souffleurs se cachent parmi vous. Fais tes corvées et ouvre l'œil.", v.count)
        },
    )
    Below(voiceHint(t.setup["voices"]?.jsonPrimitive?.content))
    // Les Souffleurs se reconnaissent ; une flamme voit tout le monde.
    Faces(state, t, v, if (blower) v.blowers else t.seats.indices.toList(), Modifier.weight(1f).padding(top = 8.dp))
}

@Composable
private fun Meeting(state: State, t: Table, v: NightView) = Page {
    val games = LocalStore.current.games
    val night = games.night
    val me = t.me
    val verdict = v.phase == NightPhase.Verdict
    val voted = me != null && me in v.voted
    val out = me == null || v.gone(me)
    val may = !verdict && !voted && !out
    val name = { i: Int? -> t.name(i) }
    Heading(
        when {
            verdict && v.chased == null -> tr("Personne n'est chassé")
            verdict && v.wasBlower == null -> tr("{} quitte le refuge", name(v.chased))
            verdict -> if (v.wasBlower == true) tr("{} soufflait !", name(v.chased)) else tr("{} ne soufflait pas…", name(v.chased))
            v.found != null -> tr("{} a trouvé les cendres de {}", name(v.caller), name(v.found))
            else -> tr("{} a sonné la cloche", name(v.caller))
        },
    )
    Below(
        when {
            verdict -> tr("Les voix de chacun sont sous les noms")
            me == null -> tr("Tu regardes cette partie.")
            out -> tr("Tu es éteint : tu écoutes, mais tu ne votes plus.")
            voted -> tr("Tu as voté. On attend les autres.")
            else -> tr("Qui a soufflé ? Parlez-en, puis choisis quelqu'un.")
        },
    )
    Crowd(t.seats.indices.toList(), Modifier.weight(1f)) { i, high ->
        val dead = v.gone(i) && v.chased != i
        val on = night.choice == i || v.chased == i
        val box = Modifier.fillMaxWidth().height(high).clip(Round).background(Color(if (dead) 0x8c33222b else 0xf533222b)).border(3.dp, if (on) Color(0xffff502b) else Color.Transparent, Round)
        Box(if (may && !dead) box.selectable(on, role = Role.RadioButton) { night.choice = i; games.effect("choix") } else box) {
            Column(Modifier.fillMaxSize().padding(horizontal = 7.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Face(state, t, i, dead, Modifier.weight(1f))
                Txt(t.name(i), Modifier.padding(top = 4.dp), Type.label, if (v.blows(i)) Danger else Color.White.copy(alpha = if (dead) 0.5f else 1f), 1)
                Row(Modifier.height(22.dp), Arrangement.spacedBy((-4).dp), Alignment.CenterVertically) {
                    if (verdict) for (b in v.ballots) { if (b.getOrNull(1) == i) b[0]?.let { SeatFlame(state, t, it, 22.dp, aim = false) } }
                    else Txt(if (dead) tr("Éteint") else if (i in v.voted) tr("A voté") else "", style = Type.tiny, color = if (dead) Color.White.copy(alpha = 0.5f) else Color(CHORE_GREEN))
                }
            }
            if (v.caller == i && !verdict) Glyph(Icon.Megaphone, Modifier.align(Alignment.TopEnd).padding(9.dp), 17.dp, LocalStyle.current.gold)
        }
    }
    if (may) Row(Modifier.widthIn(max = 480.dp).fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
        Button(tr("Personne"), { games.night("Vote", kotlinx.serialization.json.JsonNull) }, Modifier.weight(1f))
        Button(if (night.choice == null) tr("Choisis quelqu'un") else tr("Chasser {}", name(night.choice)), { games.night("Vote", kotlinx.serialization.json.JsonPrimitive(night.choice)) }, Modifier.weight(1.6f), main = true, enabled = night.choice != null)
    }
}

// --- Le matin -----------------------------------------------------------------------------------------------

@Composable
private fun Dawn(state: State, p: Play, t: Table, v: NightView) = Page {
    val games = LocalStore.current.games
    val gold = LocalStyle.current.gold
    val won = v.ending == "Chores" || v.ending == "Chased"
    Heading(if (won) tr("Les flammes gagnent !") else tr("Les Souffleurs gagnent !"), if (won) gold else Danger)
    Note(
        when (v.ending) {
            "Chores" -> tr("Toutes les corvées sont faites : le grand feu tiendra jusqu'au matin.")
            "Chased" -> tr("Plus aucun Souffleur dans le refuge.")
            "Outnumbered" -> tr("Il ne reste plus assez de flammes pour leur résister.")
            else -> tr("Personne n'a tenu les volets : la tempête a éteint le grand feu.")
        } + potText(LocalStore.current.purse, p, t)?.let { " $it" }.orEmpty(),
    )
    // Les gagnants d'abord.
    val (blowers, flames) = t.seats.indices.partition { v.blows(it) }
    val rows = listOf(Triple(tr("Souffleurs"), Danger, blowers), Triple(tr("Flammes"), gold, flames)).let { if (won) it.reversed() else it }
    for ((label, ink, who) in rows) if (who.isNotEmpty()) {
        Txt(label, Modifier.semantics { heading() }, Type.label, ink)
        Faces(state, t, v, who, Modifier.weight(if (who.size > 4) 1.7f else 1f))
    }
    if (p.hosting(state.me.identity)) Button(tr("Rejouer"), { games.act("Again") }, Modifier.widthIn(max = 300.dp).fillMaxWidth(), main = true, icon = Icon.Refresh)
    else Below(tr("Le gérant de la partie peut en relancer une."))
}

/** Les règles, pour qui n'y a jamais joué. */
@Composable
fun RefugeRules() = Fold(tr("Comment jouer")) {
    for (text in listOf(
        tr("Les flammes gagnent en finissant toutes les corvées, ou en chassant tous les Souffleurs."),
        tr("Les Souffleurs gagnent quand ils sont aussi nombreux que les flammes, ou si la tempête éteint le grand feu."),
        tr("Tu trouves des cendres ? Signale-les : tout le monde se réunit, parle et vote. La cloche près du feu réunit aussi, une fois par personne."),
        tr("Une flamme éteinte finit ses corvées, mais les autres ne l'entendent plus."),
        tr("On se déplace en gardant le doigt appuyé là où l'on veut aller."),
    )) Txt(text, style = Type.small)
}
