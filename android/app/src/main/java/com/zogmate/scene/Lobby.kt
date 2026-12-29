package com.zogmate.scene

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.os.SystemClock
import android.text.TextPaint
import android.text.TextUtils
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.nativeCanvas
import com.zogmate.app.Voices
import com.zogmate.flame.BASE
import com.zogmate.flame.Closet
import com.zogmate.flame.Form
import com.zogmate.flame.Now
import com.zogmate.flame.P
import com.zogmate.flame.Pose
import com.zogmate.flame.blend
import com.zogmate.flame.clamp
import com.zogmate.flame.drawBody
import com.zogmate.flame.flameForm
import com.zogmate.flame.mixed
import com.zogmate.model.Mood
import com.zogmate.model.Server
import com.zogmate.model.tr
import com.zogmate.ui.Icon
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.random.Random

private const val KEEP_TOP = 0.13
private const val KEEP_BOTTOM = 0.86
private const val PAN_FAR = 0.35
private const val PAN = 0.72
private const val PAN_FRONT = 1.3

private fun ease(v: Double, to: Double, rate: Double, dt: Double) = v + (to - v) * (1 - exp(-dt * rate))

/** Quelqu'un dans la scène : tout ce qui bouge chez lui. */
class Sitter(var seat: Int) {
    var gone = false
    var life = 0.0
    var level = 0.0
    var smooth = 0.0
    var near = 0.0
    var spoke = -100_000L
    var pose = Pose.CALM
    var gaze = P(0.0, 0.0)
    var lean = 0.0
    var blink = 2 + Random.nextDouble() * 4
    var at: DoubleArray? = null
    lateinit var form: Form
    var name = ""
    var color = 0
    var mood = Mood.Calm
    var volume = 1.0

    /** Le contour de sa flamme à l'écran, pour la toucher. */
    val box = RectF()

    // Un cri : bien plus fort que d'habitude chez cette personne, car chacun a son micro.
    private var usual = 0.58
    private var held = 0.0
    var cry = 0.0

    fun hear(voice: Double?, dt: Double) {
        held = ease(held, voice ?: 0.0, 11.0, dt)
        val goal = clamp(max((held - 0.82) / 0.07, min((held - usual - 0.18) / 0.1, (held - 0.5) / 0.08)))
        cry = ease(cry, goal, if (goal > cry) 14.0 else 3.2, dt)
        if (voice != null && voice > 0.15) usual = ease(usual, clamp(voice, 0.2, 0.8), 0.22 * (1 - 0.9 * goal), dt)
    }
}

/** Le cadrage : l'image couvre toute la zone, en gardant le premier rang. */
class View(val w: Double, val h: Double, val plan: Plan, look: Offset, foot: Double, zoom: Double) {
    val width = max(w, h * RATIO) * zoom
    private val tall = width / RATIO
    private val left = (width - w) / 2
    private val top: Double
    private val px: Double
    private val py: Double

    init {
        val middle = (KEEP_TOP + KEEP_BOTTOM) / 2 * tall - h / 2
        val low = plan.seats[MINE][1] * tall + foot - h
        val more = (plan.margin - 1) / 2
        val spare = max(0.0, tall - h)
        top = max(clamp(middle, 0.0, spare), min(low, spare + more * tall * 0.7))
        fun room(hidden: Double, extra: Double, most: Double) = clamp((hidden + extra) / PAN_FRONT - 0.5, 0.0, most * width)
        px = -look.x * room(left, more * width, 0.13)
        py = -look.y * (if (look.y < 0) room(top, more * tall, 0.06) else room(tall - h - top, more * tall, 0.04))
    }

    fun x(v: Double, part: Double = PAN) = (v * width - left + px * part).toFloat()
    fun y(v: Double, part: Double = PAN) = (v * tall - top + py * part).toFloat()
}

/**
 * Le lobby : les flammes de mon canal autour du feu. Il vit hors de l'affichage, pour
 * retrouver chacun à sa place quand on revient. Mêmes règles que `lobby.rs`.
 */
class Lobby {
    val people = LinkedHashMap<Long, Sitter>()
    private val poked = HashMap<Long, Pair<Int, Long>>()
    private val bubbles = HashMap<Long, Pair<String, Long>>()
    private var channel = 0L
    var fire = 0.35
        private set
    private var quiet = 0.0
    private var heard = 0L
    private var heardAt = 0L
    var look = Offset.Zero
    var goal = Offset.Zero
    var ground: Ground? = null
        private set
    private var before: Ground? = null
    private var beforeAt = 0L

    /** Vrai tant que l'image change vite. */
    var busy = true
        private set

    fun say(who: Long, text: String) {
        val line = text.lineSequence().first().trim()
        if (line.isNotEmpty()) bubbles[who] = (if (line.length > 48 || line.length < text.trim().length) line.take(48) + "…" else line) to SystemClock.uptimeMillis()
    }

    fun poke(who: Long, style: Int) {
        poked[who] = style to SystemClock.uptimeMillis()
    }

    fun startled(who: Long): Startle? = poked[who]?.let { (style, at) ->
        Startle.at(style, at, SystemClock.uptimeMillis()).also { if (it == null) poked.remove(who) }
    }

    fun show(new: Ground, fade: Boolean) {
        if (ground != null && fade) {
            before = ground
            beforeAt = SystemClock.uptimeMillis()
        }
        ground = new
    }

    /** Les sièges occupés, par seizièmes : le décor se recompose quand ils changent. */
    fun lives(): List<Double> = List(MINE + 1) { i ->
        people.values.filter { it.seat == i }.maxOfOrNull { Math.round(clamp(it.life) * 4) / 4.0 } ?: 0.0
    }

    /** Une place pour chacun. Qui est assis le reste ; un arrivant évite une flamme qui s'éteint. */
    private fun seat(here: List<Long>, me: Long, seats: Int): Map<Long, Int> {
        val taken = hashSetOf(MINE)
        val found = hashMapOf(me to MINE)
        val left = mutableListOf<Long>()
        for (id in here.sortedBy { people[it]?.gone == true }) {
            val p = people[id]
            if (id == me) p?.seat = MINE
            else if (p != null && p.seat < seats && taken.add(p.seat)) found[id] = p.seat
            else left += id
        }
        val leaving = people.filterKeys { it !in here }.values.map { it.seat }.toSet()
        for (id in left.sorted()) {
            val free = (0 until seats).filter { it !in taken }
            val seat = free.firstOrNull { it !in leaving } ?: free.firstOrNull() ?: seats
            taken += seat
            found[id] = seat
            people[id]?.seat = seat
        }
        return found
    }

    /** Fait passer `dt` secondes. */
    fun step(s: Server, voices: Voices, levels: Map<Long, Float>, volumes: Map<String, Float>, color: (String, String) -> Int, plan: Plan, dt: Double, calm: Boolean) {
        val now = SystemClock.uptimeMillis()
        if (channel != s.myChannel) {
            people.clear()
            heard = 0
            fire = 0.35
            channel = s.myChannel
        }
        val here = s.inside(s.myChannel).sortedBy { it.id }
        val found = seat(here.map { it.id }, s.me, plan.seats.size)
        people.values.forEach { it.gone = true }
        var sum = 0.0
        for (c in here) {
            val p = people.getOrPut(c.id) { Sitter(found[c.id] ?: plan.seats.size).apply { life = if (calm) 1.0 else 0.0 } }
            p.gone = false
            p.form = flameForm(c.identity.ifEmpty { c.nickname }, s.shapes[c.identity] ?: 0, s.skins[c.identity].orEmpty(), Closet.wardrobe)
            p.name = if (c.id == s.me) tr("Toi") else c.nickname
            p.color = color(c.identity, c.nickname)
            val talks = if (c.id == s.me) voices.me else c.id in voices.speaking
            p.mood = s.mood(c, talks)
            p.volume = if (c.id == s.me) 1.0 else min(1.0, (volumes[c.identity] ?: 1f).toDouble())
            val voice = if (talks) (levels[c.id] ?: 0.6f).toDouble() else null
            p.level = ease(p.level, if (voice == null) 0.0 else 0.16 + 0.84 * voice, if (voice == null) 8.0 else 16.0, dt)
            p.hear(voice, dt)
            if (voice != null) p.spoke = now
            sum += p.level
        }
        quiet = if (sum > 0.1) 0.0 else quiet + dt
        fire = ease(fire, if (here.isEmpty()) 0.0 else if (quiet > 5) 0.16 else min(1.0, 0.34 + sum * 0.24), 2.2, dt)
        // On regarde qui parle le plus fort, sans changer sans cesse.
        val loud = people.entries.filter { it.value.mood == Mood.Talking && !it.value.gone }.maxByOrNull { it.value.level }?.key ?: 0L
        if (if (loud != 0L) loud != heard && now - heardAt > 500 else heard != 0L && now - heardAt > 1500) {
            heard = loud
            heardAt = now
        }
        var moving = before != null
        look = Offset(ease(look.x.toDouble(), goal.x.toDouble(), 12.0, dt).toFloat(), ease(look.y.toDouble(), goal.y.toDouble(), 12.0, dt).toFloat())
        if ((look - goal).getDistance() > 0.002f) moving = true
        val speaker = people[heard]?.at
        for ((id, p) in people) {
            val seat = plan.seats.getOrNull(p.seat) ?: continue
            p.life = if (calm) (if (p.gone) 0.0 else 1.0) else ease(p.life, if (p.gone) 0.0 else 1.0, 3.8, dt)
            val at = p.at ?: seat.copyOf()
            p.at = DoubleArray(3) { ease(at[it], seat[it], 4.5, dt) }
            p.smooth = ease(p.smooth, p.level, if (p.level > p.smooth) 14.0 else 6.0, dt)
            p.near = ease(p.near, if (now - p.spoke < 1200) 1.0 else 0.0, 5.0, dt)
            // Le volume que je laisse à cette personne raccourcit ses mèches.
            val low = 1 - (1 - p.volume) * 0.6
            val goal = when (p.mood) {
                Mood.Mute -> Pose.MUTE
                Mood.Deaf -> Pose.DEAF
                Mood.Away -> Pose.AWAY
                else -> Pose.CALM
            }
            p.pose = Pose(
                ease(p.pose.tall, goal.tall * low, 5.0, dt), ease(p.pose.others, goal.others * low, 5.0, dt), ease(p.pose.fold, goal.fold, 5.0, dt),
                ease(p.pose.sag, goal.sag, 5.0, dt), ease(p.pose.lively, goal.lively, 5.0, dt),
            )
            // Il regarde qui parle, sinon le feu.
            val (tx, ty) = if (speaker != null && id != heard) speaker[0] to speaker[1] / RATIO - speaker[2] * 0.4 else plan.fire[0] to plan.fire[1] / RATIO
            val dx = tx - at[0]
            val dy = ty - (at[1] / RATIO - at[2] * 0.4)
            val far = hypot(dx, dy).let { if (it == 0.0) 1.0 else it }
            // Celui de devant tournerait le dos : il garde un œil sur nous.
            val part = if (id == s.me) 0.4 else 1.0
            p.gaze = P(ease(p.gaze.x, dx / far * part, 7.0, dt), ease(p.gaze.y, dy / far * part, 7.0, dt))
            p.blink -= dt
            if (p.blink < -0.15) p.blink = 2.2 + Random.nextDouble() * 4.5
            val poke = startled(id)
            p.lean = ease(p.lean, poke?.lean ?: 0.0, 16.0, dt)
            if (p.life < 0.98 || poke != null) moving = true
        }
        people.entries.removeAll { it.value.gone && it.value.life <= 0.02 }
        bubbles.entries.removeAll { now - it.value.second > 4500 }
        if (bubbles.isNotEmpty()) moving = true
        busy = !calm && (sum > 0.02 || moving || fire > 0.3)
    }

    // --- Peinture -----------------------------------------------------------------------------

    /** Un halo de lumière : une seule tache blanche, teintée. */
    private val dot by lazy {
        Bitmap.createBitmap(128, 128, Bitmap.Config.ARGB_8888).also {
            val shine = RadialGradient(64f, 64f, 64f, intArrayOf(-1, 0x75ffffff, 0x00ffffff), floatArrayOf(0f, 0.4f, 1f), Shader.TileMode.CLAMP)
            Canvas(it).drawRect(0f, 0f, 128f, 128f, Paint().apply { shader = shine })
        }
    }
    private val light = Paint(Paint.FILTER_BITMAP_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD) }
    private val tints = HashMap<Int, PorterDuffColorFilter>()
    private val place = RectF()

    fun glow(c: Canvas, x: Float, y: Float, rx: Double, ry: Double, color: Int, strength: Double) {
        if (strength <= 0.01) return
        light.alpha = (255 * min(1.0, strength)).toInt()
        light.colorFilter = tints.getOrPut(color or OPAQUE) { PorterDuffColorFilter(color or OPAQUE, PorterDuff.Mode.SRC_IN) }
        place.set((x - rx).toFloat(), (y - ry).toFloat(), (x + rx).toFloat(), (y + ry).toFloat())
        c.drawBitmap(dot, null, place, light)
    }

    private val soft = Paint(Paint.FILTER_BITMAP_FLAG).apply { colorFilter = PorterDuffColorFilter(OPAQUE, PorterDuff.Mode.SRC_IN) }
    private val flat = Paint(Paint.FILTER_BITMAP_FLAG)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val words = TextPaint(Paint.ANTI_ALIAS_FLAG)

    private fun drawGround(c: Canvas, v: View, g: Ground, plan: Plan, alpha: Double, flames: Double) {
        val more = (plan.margin - 1) / 2
        flat.alpha = (255 * alpha).toInt()
        place.set(v.x(-more), v.y(-more), v.x(1 + more), v.y(1 + more))
        c.drawBitmap(g.image, null, place, flat)
        val fire = g.fire ?: return
        light.colorFilter = null
        light.alpha = (255 * clamp(flames * alpha)).toInt()
        c.drawBitmap(fire, null, place, light)
    }

    private fun drawFar(c: Canvas, v: View, g: Ground, plan: Plan, alpha: Double) {
        val f = plan.far ?: return
        flat.alpha = (255 * alpha).toInt()
        place.set(v.x(f[0], PAN_FAR), v.y(f[1], PAN_FAR), v.x(f[2], PAN_FAR), v.y(f[3], PAN_FAR))
        c.drawBitmap(g.far ?: return, null, place, flat)
    }

    /**
     * Dessine la scène. `dp` : un point d'écran ; `foot` : la place à garder sous ma flamme ;
     * `sharer` : le nom de qui partage ici. Rend le cadre de son écran, s'il y en a un.
     */
    fun draw(scope: DrawScope, plan: Plan, place: Place, hour: Light, t: Double, dp: Float, foot: Double, zoom: Double, sharer: String?): RectF? = with(scope) {
        val c = drawContext.canvas.nativeCanvas
        val v = View(size.width.toDouble(), size.height.toDouble(), plan, look, foot, zoom)
        val night = hour.dark
        val g = ground ?: return null
        val now = SystemClock.uptimeMillis()
        val old = before
        val fade = if (old == null) 1.0 else clamp((now - beforeAt) / 600.0)
        if (fade >= 1) before = null
        old?.let { drawFar(c, v, it, plan, 1.0) }
        drawFar(c, v, g, plan, fade)
        drawSky(c, v, plan, night, t)
        val flicker = 0.9 + 0.06 * sin(t * 9.1) * sin(t * 3.3) + 0.05 * sin(t * 5.7 + 1)
        val force = min(1.0, (0.25 + 1.1 * fire) * flicker)
        old?.let { drawGround(c, v, it, plan, 1.0, force) }
        drawGround(c, v, g, plan, fade, force)
        drawSmallLights(c, v, plan, night, t)
        val screen = sharer?.let { drawStand(c, v, plan, place, g, night, dp, it) }
        // La lumière que les voix jettent autour d'elles.
        for (p in people.values) {
            val at = p.at ?: continue
            val size = at[2] * v.width
            val k = p.near * (0.12 + 0.3 * p.smooth) * (0.45 + 0.55 * night)
            glow(c, v.x(at[0]), v.y(at[1]), 1.5 * size, 0.6 * size, p.color, k)
            glow(c, v.x(at[0]), (v.y(at[1]) - size * 0.35).toFloat(), 1.15 * size, 1.1 * size, p.color, k * 0.7)
        }
        val fx = v.x(plan.fire[0])
        val fy = v.y(plan.fire[1])
        var burnt = false
        val order = people.entries.filter { it.value.at != null }.sortedBy { it.value.at!![1] }
        for ((id, p) in order) {
            val at = p.at!!
            if (!burnt && at[1] > plan.fire[1]) {
                drawFire(c, fx, fy, plan.fire[2] * v.width, t)
                burnt = true
            }
            drawSitter(this, id, p, v.x(at[0]), v.y(at[1]), at[2] * v.width, fx, fy, v, g.tones.getOrNull(p.seat), night, t)
        }
        if (!burnt) drawFire(c, fx, fy, plan.fire[2] * v.width, t)
        for ((id, p) in order) {
            val at = p.at!!
            val size = at[2] * v.width
            plate(c, p, v.x(at[0]), (v.y(at[1]) + 21 * dp + size * 0.06).toFloat(), dp, clamp(p.life), t)
            bubbles[id]?.let { bubble(c, it.first, v.x(at[0]), (v.y(at[1]) - size * 1.05).toFloat(), dp) }
        }
        screen
    }

    private fun drawSitter(scope: DrawScope, id: Long, p: Sitter, x: Float, y: Float, size: Double, fx: Float, fy: Float, v: View, tone: DoubleArray?, night: Double, t: Double) = with(scope) {
        val c = drawContext.canvas.nativeCanvas
        val poke = startled(id) ?: Startle.REST
        val hx = (fx - x).toDouble()
        val hy = fy - (y - size * 0.35)
        val gap = hypot(hx, hy).let { if (it == 0.0) 1.0 else it }
        // Son ombre, du côté opposé au feu. Elle rétrécit sous un bond.
        val under = size * (1 - 0.35 * min(1.6, poke.hop))
        soft.alpha = (255 * 0.42 * clamp(p.life)).toInt()
        val sx = x - hx / gap * size * 0.1
        val sy = y - hy / gap * size * 0.05
        place.set((sx - under * 0.5).toFloat(), (sy - under * 0.15).toFloat(), (sx + under * 0.5).toFloat(), (sy + under * 0.15).toFloat())
        c.drawBitmap(dot, null, place, soft)
        c.drawBitmap(dot, null, place, soft)
        p.box.set((x - size * 0.42).toFloat(), (y - size * 0.95).toFloat(), (x + size * 0.42).toFloat(), (y + size * 0.1).toFloat())
        val shown = clamp(p.life * 9)
        if (shown > 0) {
            c.save()
            val k = (size / 400 * (1 + 0.38 * p.cry)).toFloat()
            val shake = ((sin(t * 53) + sin(t * 31) * 0.6) * p.cry * 7 * k).toFloat()
            c.translate((x + poke.shift * size).toFloat() + shake, (y - (poke.hop * HOP + 0.42 * poke.tall) * size).toFloat())
            c.rotate(Math.toDegrees(poke.roll).toFloat())
            c.translate(0f, (0.42 * poke.tall * size).toFloat())
            c.scale((poke.wide * max(0.05, abs(cos(poke.spin)))).toFloat() * k, poke.tall.toFloat() * k)
            c.translate(-200f, -BASE.toFloat())
            val lamp = tone?.let { lampAt(it, hx / gap, hy / gap, gap, v.width, y > fy, night, p) }
            drawBody(
                p.form, p.color, p.mood, Now(t, p.smooth, p.pose, p.cry, p.life, p.lean, poke.shock), p.gaze,
                p.blink < 0, back = cos(poke.spin) < 0, fade = clamp((p.life - 0.5) * 2.6).toFloat(), relief = lamp?.let { l -> { relief(c, l, 368 * p.pose.sag * 0.35) } },
            )
            c.restore()
        }
        for (d in poke.dots()) {
            fill.color = d.color
            fill.alpha = (255 * d.force).toInt()
            c.drawCircle((x + d.x * size).toFloat(), (y + d.y * size).toFloat(), (d.r * size).toFloat(), fill)
        }
        if (poke.bolt > 0) drawBolt(c, x, y, size, poke.bolt)
    }

    private fun drawBolt(c: Canvas, x: Float, y: Float, size: Double, force: Double) {
        val path = Path()
        for ((i, p) in BOLT.withIndex()) {
            val px = (x + p.x * size).toFloat()
            val py = (y + p.y * size).toFloat()
            if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
        }
        fill.style = Paint.Style.STROKE
        for ((wide, color, part) in listOf(Triple(0.13, 0xffffd166, 0.35), Triple(0.05, 0xfffff6d6, 1.0))) {
            fill.color = color.toInt()
            fill.alpha = (255 * force * part).toInt()
            fill.strokeWidth = (wide * size).toFloat()
            c.drawPath(path, fill)
        }
        fill.style = Paint.Style.FILL
    }

    // --- Le relief d'une flamme ------------------------------------------------------------------

    private class Lamp(val sky: DoubleArray, val day: Double, val fx: Double, val fy: Double, val behind: Boolean, val warm: Double, val own: Double)

    private fun lampAt(tone: DoubleArray, hx: Double, hy: Double, gap: Double, wide: Double, behind: Boolean, night: Double, p: Sitter): Lamp {
        val mean = max(0.02, 0.3 * tone[0] + 0.55 * tone[1] + 0.15 * tone[2])
        val near = clamp(1 - gap / (wide * 0.42), 0.35)
        return Lamp(
            DoubleArray(3) { clamp(tone[it] / mean, 0.55, 1.6) }, clamp((mean - 0.12) / 0.45), hx, hy, behind,
            near * (0.35 + 0.65 * fire) * (0.35 + 0.65 * night), max(p.near * (0.5 + 0.5 * p.smooth), 0.3 * night),
        )
    }

    private val shade = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.MULTIPLY) }
    private val shine = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD) }
    private val veil = Paint()

    /** Le corps est un volume rond, que le ciel éclaire par le haut et le feu par le côté. */
    private fun relief(c: Canvas, l: Lamp, low: Double) {
        val bright = 0.9 + 0.14 * l.day
        val lit = 0.45 * l.own
        val part = 0.22 * (1 - l.own)
        val cy = (246 + low).toFloat()
        fun tint(v: Double): Int {
            val a = l.sky.map { (255 * clamp(mixed(v * bright, 1.04, lit) * mixed(1.0, it, part))).toInt() }
            return OPAQUE or (a[0] shl 16) or (a[1] shl 8) or a[2]
        }
        fun box(p: Paint) = c.drawRect(-60f, -140f, 460f, 400f, p)
        shade.shader = RadialGradient(
            155f, cy - 55, 265f, intArrayOf(tint(1.14), tint(1.06), tint(0.88), tint(0.66), tint(0.54)), floatArrayOf(0f, 0.35f, 0.62f, 0.85f, 1f), Shader.TileMode.CLAMP,
        )
        box(shade)
        veil.shader = LinearGradient(0f, 300f, 0f, BASE.toFloat(), 0, (51 * (1 - l.own)).toInt() shl 24, Shader.TileMode.CLAMP)
        box(veil)
        if (l.behind) {
            shine.shader = RadialGradient(
                (200 - l.fx * 46).toFloat(), (cy + 10 - l.fy * 46).toFloat(), 214f, intArrayOf(0x00ff8f3d, 0x00ff8f3d, 0xccff8f3d.toInt()), floatArrayOf(0f, 0.45f, 1f), Shader.TileMode.CLAMP,
            )
            shine.alpha = (255 * clamp(0.75 * l.warm)).toInt()
        } else {
            shine.shader = RadialGradient(
                (200 + l.fx * 128).toFloat(), (cy + 8 + l.fy * 118).toFloat(), 230f, intArrayOf(0x9eff8f3d.toInt(), 0x42ff8f3d, 0x00ff8f3d), floatArrayOf(0f, 0.45f, 1f), Shader.TileMode.CLAMP,
            )
            shine.alpha = (255 * clamp(l.warm)).toInt()
        }
        box(shine)
        veil.shader = RadialGradient(142f, cy - 72, 74f, intArrayOf(0x2bffffff, 0x12ffffff, 0x00ffffff), floatArrayOf(0f, 0.5f, 1f), Shader.TileMode.CLAMP)
        box(veil)
    }

    // --- Le feu de camp --------------------------------------------------------------------------

    private val tongue = Path()

    private fun tongue(c: Canvas, w: Double, h: Double, t: Double, q: Double, color: Int) {
        fun s(k: Double) = sin(t * k + q) * w * 0.13
        fun m(x: Double) = x.toFloat()
        val a = 1 + sin(t * 5.3 + q) * 0.06
        tongue.rewind()
        tongue.moveTo(0f, 4f)
        tongue.cubicTo(m(-w * 0.8), 4f, m(-w * 1.05), m(-h * 0.18), m(-w * 0.86), m(-h * 0.34))
        tongue.quadTo(m(-w * 0.7), m(-h * 0.46), m(-w * 0.62 + s(3.1)), m(-h * 0.6 * (1 + sin(t * 4.1 + q) * 0.12)))
        tongue.quadTo(m(-w * 0.36), m(-h * 0.5), m(-w * 0.32), m(-h * 0.42))
        tongue.quadTo(m(-w * 0.2), m(-h * 0.7), m(s(2.3)), m(-h * a))
        tongue.quadTo(m(w * 0.3), m(-h * 0.72), m(w * 0.3), m(-h * 0.46))
        tongue.quadTo(m(w * 0.46), m(-h * 0.5), m(w * 0.6 + s(3.7)), m(-h * 0.66 * (1 + sin(t * 4.7 + q + 2) * 0.12)))
        tongue.quadTo(m(w * 0.8), m(-h * 0.44), m(w * 0.9), m(-h * 0.3))
        tongue.cubicTo(m(w * 1.04), m(-h * 0.14), m(w * 0.8), 4f, 0f, 4f)
        fill.color = color
        c.drawPath(tongue, fill)
    }

    fun drawFire(c: Canvas, x: Float, y: Float, unit: Double, t: Double) {
        val k = unit / 75
        val h = fire * 170
        val w = 20 + fire * 44
        val big = unit * (0.55 + fire * 0.6) * (1 + 0.05 * sin(t * 9) + 0.04 * sin(t * 5.7))
        glow(c, x, (y - h * k * 0.3).toFloat(), 3.4 * big, 2.5 * big, 0xff7a34, 0.1 + fire * 0.34)
        if (fire > 0.09) {
            c.save()
            c.translate(x, y)
            c.scale(k.toFloat(), k.toFloat())
            tongue(c, w, h, t * (1 + 1 / 9.0), 5.0, 0xffff502b.toInt())
            tongue(c, w * 0.68, h * 0.68, t * (1 + 0.68 / 9), 3.4, 0xffff8f3f.toInt())
            tongue(c, w * 0.36, h * 0.38, t * (1 + 0.36 / 9), 1.8, 0xffffd98a.toInt())
            c.restore()
        }
        // Étincelles, puis braises quand le feu dort.
        for (i in 0 until 14) {
            val life = (t * (0.24 + 0.05 * (i % 4)) + i / 14.0) % 1
            val sx = i * 37 % 60 - 30 + sin(t * 1.7 + i) * 12 * life
            val sy = -h * 0.3 - life * (60 + fire * 190)
            val r = (1 - life) * 3.6 * max(0.4, k) * min(0.8, fire) * sin(life * PI)
            if (r > 0.2) glow(c, (x + sx * k).toFloat(), (y + sy * k).toFloat(), r * 2.6, r * 2.6, 0xffb066, 0.9)
            if (i < 9) glow(
                c, (x + (i - 4) * 11 * k).toFloat(), (y + (i * 5 % 4 - 1) * 4 * k).toFloat(), 9 * k, 9 * k, 0xff502b,
                0.25 + 0.45 * (0.5 + 0.5 * sin(t * 1.3 + i * 2.1)),
            )
        }
    }

    // --- Ce qui vit autour -------------------------------------------------------------------------

    private fun drawSky(c: Canvas, v: View, plan: Plan, dark: Double, t: Double) {
        val f = plan.far ?: return
        val night = if (plan.space) 1.0 else dark
        val x0 = v.x(f[0], PAN_FAR)
        val y0 = v.y(f[1], PAN_FAR)
        val unit = (v.x(f[2], PAN_FAR) - x0).toDouble()
        val high = (v.y(f[3], PAN_FAR) - y0).toDouble()
        fun x(k: Double) = (x0 + k * unit).toFloat()
        fun y(k: Double) = (y0 + k * high).toFloat()
        if (!plan.space) {
            val puff = blend(0xfff4e6, 0x465086, night)
            for (i in 0 until 9) {
                val cx = (i * 0.381 + t * (0.0024 + 0.0003 * (i % 4))) % 1 * 1.3 - 0.15
                val cy = 0.1 + 0.035 * (i * 7 % 6)
                for ((dx, dy, r) in PUFFS) glow(c, x(cx + dx), y(cy + dy), 0.062 * unit * r, 0.017 * unit * r, puff, 0.3 - 0.16 * night)
            }
        }
        val k = t / 19 % 1 * 24
        if (night > 0.7 && k < 1) for (i in 0 until 12) {
            val back = k - i * 0.03
            val from = 0.15 + 0.7 * (floor(t / 19) * 0.618 % 1)
            glow(c, x(from + back * 0.1), y(0.05 + back * 0.16), unit * 0.0028, unit * 0.0028, 0xffffff, (1 - i / 12.0) * sin(k * PI))
        }
        if (night >= 0.3) return
        fill.style = Paint.Style.STROKE
        fill.color = 0xff3a4052.toInt()
        fill.strokeWidth = (unit * 0.0012).toFloat()
        for (i in 0 until 5) {
            val bx = x((t * 0.011 + 0.3) % 1 * 1.4 - 0.2 - 0.014 * i)
            val by = y(0.17 + 0.012 * abs(i - 2) + 0.006 * sin(t * 0.9 + i))
            val w = (unit * 0.0052).toFloat()
            val flap = (w * 0.8 * (0.4 + 0.6 * sin(t * 7 + i * 1.3))).toFloat()
            c.drawLine(bx - w, by - flap, bx, by, fill)
            c.drawLine(bx, by, bx + w, by - flap, fill)
        }
        fill.style = Paint.Style.FILL
    }

    /** Guirlandes qui scintillent, tasses qui fument, et ce qui flotte dans l'air. */
    private fun drawSmallLights(c: Canvas, v: View, plan: Plan, night: Double, t: Double) {
        val unit = v.width
        plan.bulbs.forEachIndexed { i, (x, y) ->
            val slow = 0.5 + 0.5 * sin(t * (0.7 + 0.13 * (i % 5)) + i * 2.4)
            val r = unit * (0.016 + 0.008 * slow)
            glow(c, v.x(x), v.y(y), r, r, 0xffc070, (0.1 + 0.3 * slow * slow) * (0.15 + 0.85 * night))
        }
        for ((x, y) in plan.steams) for (i in 0 until 5) {
            val k = (t * 0.16 + i / 5.0) % 1
            glow(c, v.x(x + sin(k * 7 + t * 0.8) * 0.004 * k), v.y(y - k * 0.055), (0.005 + 0.008 * k) * unit, (0.008 + 0.01 * k) * unit, 0xfff0e0, 0.16 * sin(k * PI))
        }
        fun petal(x: Double, y: Double, rx: Double, ry: Double, angle: Double) {
            c.save()
            c.translate(v.x(x), v.y(y))
            c.rotate(Math.toDegrees(angle).toFloat())
            c.drawOval((-rx * unit).toFloat(), (-ry * unit).toFloat(), (rx * unit).toFloat(), (ry * unit).toFloat(), fill)
            c.restore()
        }
        when {
            plan.air == "neige" -> {
                fill.color = -1
                fill.alpha = (255 * (0.85 - 0.25 * night)).toInt()
                for (i in 0 until 110) {
                    val near = i % 4
                    val r = 0.001 + 0.0004 * near
                    petal((i * 0.618 + t * 0.006) % 1 * 1.1 - 0.05 + 0.012 * sin(t * 0.8 + i * 1.7), (i * 0.377 + t * (0.022 + 0.008 * near)) % 1 * 1.1 - 0.05, r, r, 0.0)
                }
            }
            plan.air == "petales" -> {
                fill.color = OPAQUE or blend(0xffc6d8, 0xb08cc4, night)
                for (i in 0 until 36) {
                    // En tournant, un pétale se montre de face puis par la tranche.
                    val k = (i * 0.377 + t * (0.016 + 0.004 * (i % 3))) % 1
                    val face = 0.35 + 0.65 * abs(cos(t * 1.3 + i))
                    petal((i * 0.618 + k * 0.22) % 1 * 1.1 - 0.05 + 0.03 * sin(t * 0.5 + i * 1.7), k * 1.05 - 0.02, 0.0042, 0.0026 * face, t * (0.5 + 0.2 * (i % 3)) + i)
                }
            }
            plan.air == "lucioles" && night > 0.2 -> for (i in 0 until 30) {
                val x = v.x(0.5 + 0.47 * sin(i * 2.399 + t * 0.05) + 0.02 * sin(t * 0.7 + i))
                val y = v.y(0.3 + 0.5 * (i * 0.377 % 1) + 0.03 * sin(t * 0.45 + i * 2.1))
                val blink = (0.5 + 0.5 * sin(t * 0.9 + i * 1.9)).pow(3)
                glow(c, x, y, unit * 0.008, unit * 0.008, 0xd8ff7a, 0.4 * blink * night)
                glow(c, x, y, unit * 0.0024, unit * 0.0024, 0xd8ff7a, blink * night)
            }
            else -> {
                val dusty = plan.air == "poussiere"
                for (i in 0 until if (dusty) 40 else 22) {
                    val x = (((0.5 + 0.42 * sin(i * 2.399 + t * 0.03) + (if (dusty) t * 0.012 * (1 + i % 3) else 0.0)) % 1) + 1) % 1
                    val edge = min(1.0, (0.5 - abs(x - 0.5)) * 12)
                    glow(c, v.x(x), v.y(0.62 - 0.45 * ((i * 0.377 + t * 0.008) % 1)), unit * 0.0022, unit * 0.0022, 0xffe2b8, 0.35 * (0.5 + 0.5 * sin(t * 0.6 + i * 1.9)) * edge)
                }
            }
        }
        fill.alpha = 255
    }

    // --- L'écran du lieu ----------------------------------------------------------------------------

    /** Quelqu'un partage : un écran se dresse derrière le banc. */
    private fun drawStand(c: Canvas, v: View, plan: Plan, place: Place, g: Ground, night: Double, dp: Float, name: String): RectF {
        val (wood, neon) = FRAMES[place.ordinal]
        val x = v.x(0.5)
        val foot = v.y(plan.benchAt(0.5))
        val wide = clamp(v.width * 0.2, 128.0 * dp, size(v, dp)).toFloat()
        val tall = wide * 9 / 16
        val low = foot - 0.02f * v.width.toFloat()
        val r = RectF(x - wide / 2, low - tall, x + wide / 2, low)
        val by = doubleArrayOf(1 - 0.56 * night, 1 - 0.56 * night, 1 - 0.4 * night)
        fun dyed(k: Double): Int = OPAQUE or (0..2).fold(0) { all, i -> (all shl 8) or clamp(((wood shr (16 - 8 * i)) and 255) * by[i] * k, 0.0, 255.0).toInt() }
        val round = 10 * dp
        val edge = 5 * dp
        for (side in listOf(-0.33f, 0.33f)) {
            val lx = x + wide * side
            val w = max(4 * dp, wide * 0.018f)
            fill.color = dyed(0.8)
            c.drawRect(lx - w / 2, r.bottom, lx + w / 2, foot + 6 * dp, fill)
        }
        fill.color = 0x66000000
        c.drawRoundRect(r.left - edge - dp, r.top - edge + 3 * dp, r.right + edge + dp, r.bottom + edge + 5 * dp, round + edge, round + edge, fill)
        fill.color = dyed(1.0)
        c.drawRoundRect(r.left - edge, r.top - edge, r.right + edge, r.bottom + edge, round + edge, round + edge, fill)
        if (neon != 0) {
            fill.style = Paint.Style.STROKE
            fill.strokeWidth = 1.5f * dp
            fill.color = OPAQUE or neon
            c.drawRoundRect(r.left - 2 * dp, r.top - 2 * dp, r.right + 2 * dp, r.bottom + 2 * dp, round, round, fill)
            fill.style = Paint.Style.FILL
        }
        fill.color = 0xff09090c.toInt()
        c.drawRoundRect(r, round, round, fill)
        words.textSize = 13 * dp
        words.color = 0xffc8c8c8.toInt()
        words.textAlign = Paint.Align.CENTER
        val shown = TextUtils.ellipsize(name, words, wide - 16 * dp, TextUtils.TruncateAt.END).toString()
        c.drawText(shown, x, r.top + 20 * dp, words)
        // Le bouton « Regarder ».
        val at = r.centerY() + 10 * dp
        val label = tr("Regarder")
        words.color = 0xff141518.toInt()
        words.typeface = bold
        val half = words.measureText(label) / 2 + 14 * dp
        fill.color = 0xffff502b.toInt()
        c.drawRoundRect(x - half, at - 14 * dp, x + half, at + 14 * dp, 14 * dp, 14 * dp, fill)
        c.drawText(label, x, at + 4.6f * dp, words)
        words.typeface = medium
        words.textAlign = Paint.Align.LEFT
        // Le banc et les plantes repassent devant les pieds.
        g.front?.let { front ->
            val m = plan.margin
            fun side(k: Double) = (k - 0.5) * m + 0.5
            flat.alpha = 255
            c.save()
            c.clipRect(r.left, r.bottom + edge, r.right, foot + 8 * dp)
            this.place.set(v.x(side(FRONT[0])), v.y(side(FRONT[1])), v.x(side(FRONT[0] + FRONT[2])), v.y(side(FRONT[1] + FRONT[3])))
            c.drawBitmap(front, null, this.place, flat)
            c.restore()
        }
        return r
    }

    private fun size(v: View, dp: Float) = max(128.0 * dp, v.w * 0.6)

    // --- Noms et bulles -------------------------------------------------------------------------------

    var medium: android.graphics.Typeface = android.graphics.Typeface.DEFAULT
    var bold: android.graphics.Typeface = android.graphics.Typeface.DEFAULT_BOLD

    private fun icon(c: Canvas, icon: Icon, x: Float, y: Float, size: Float, color: Int) {
        c.save()
        c.translate(x - size / 2, y + size / 2)
        c.scale(size / 960, size / 960)
        fill.color = color
        c.drawPath(icon.native, fill)
        c.restore()
    }

    /** Le nom sous la flamme, bordé d'orange quand la personne parle. */
    private fun plate(c: Canvas, p: Sitter, x: Float, y: Float, dp: Float, show: Double, t: Double) {
        if (show < 0.05) return
        val w = c.width.toFloat()
        words.textSize = 13 * dp
        words.typeface = medium
        val mark = when (p.mood) {
            Mood.Mute -> Icon.MicOff to 0xffffa8b8.toInt()
            Mood.Deaf -> Icon.HeadsetOff to 0xffffa8b8.toInt()
            Mood.Away -> Icon.Moon to 0xff8fa3d9.toInt()
            else -> null
        }
        val extra = if (mark != null) 19 * dp else 0f
        val text = TextUtils.ellipsize(p.name, words, 112 * dp, TextUtils.TruncateAt.END).toString()
        val wide = words.measureText(text)
        val half = (wide + 20 * dp + extra) / 2
        val cx = x.coerceIn(half + 4 * dp, max(half + 4 * dp, w - half - 4 * dp))
        val cy = min(y, c.height - 15 * dp)
        val alpha = (255 * show).toInt()
        fill.color = 0xff141518.toInt()
        fill.alpha = alpha * 92 / 100
        c.drawRoundRect(cx - half, cy - 12 * dp, cx + half, cy + 12 * dp, 12 * dp, 12 * dp, fill)
        if (p.mood == Mood.Talking) {
            fill.style = Paint.Style.STROKE
            fill.strokeWidth = 2 * dp
            fill.color = 0xffff502b.toInt()
            c.drawRoundRect(cx - half, cy - 12 * dp, cx + half, cy + 12 * dp, 12 * dp, 12 * dp, fill)
            fill.style = Paint.Style.FILL
        }
        words.color = -1
        words.alpha = alpha
        c.drawText(text, cx - half + 10 * dp, cy + 4.6f * dp, words)
        mark?.let { (icon, color) -> icon(c, icon, cx + half - 15 * dp, cy, 15 * dp, color) }
        fill.alpha = 255
    }

    private fun bubble(c: Canvas, text: String, x: Float, y: Float, dp: Float) {
        words.textSize = 14 * dp
        words.typeface = medium
        val w = c.width.toFloat()
        val shown = TextUtils.ellipsize(text, words, min(w - 48 * dp, max(200 * dp, w * 0.55f)), TextUtils.TruncateAt.END).toString()
        val half = words.measureText(shown) / 2 + 12 * dp
        val cx = x.coerceIn(half + 8 * dp, max(half + 8 * dp, w - half - 8 * dp))
        val cy = max(24 * dp, y - 20 * dp)
        fill.color = 0xfff4f4f6.toInt()
        c.drawRoundRect(cx - half, cy - 15 * dp, cx + half, cy + 15 * dp, 15 * dp, 15 * dp, fill)
        words.color = 0xff141518.toInt()
        c.drawText(shown, cx - half + 12 * dp, cy + 5 * dp, words)
    }

    private companion object {
        const val OPAQUE = 0xff000000.toInt()
        val PUFFS = listOf(Triple(0.0, 0.0, 1.0), Triple(0.028, 0.012, 0.8), Triple(-0.03, 0.014, 0.7))
        val BOLT = listOf(P(0.22, -2.4), P(-0.06, -1.95), P(0.16, -1.85), P(-0.12, -1.4), P(0.1, -1.3), P(0.0, -0.82))
        val FRAMES = listOf(
            0x7a5238 to 0, 0x343842 to 0, 0xc99a5a to 0, 0x91603a to 0, 0x74502f to 0, 0x241a3d to 0xff4fa3,
            0xb06a40 to 0, 0xb23a2c to 0, 0x805c38 to 0, 0xcdd6e2 to 0x6fe3ff,
        )
    }
}
