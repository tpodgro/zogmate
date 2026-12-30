package com.zogmate.scene

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.SweepGradient
import com.zogmate.core.json
import com.zogmate.flame.clamp
import com.zogmate.flame.mixed
import com.zogmate.model.Server
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.double
import java.util.Calendar
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

/** Les lieux du lobby, dans l'ordre du protocole (numérotés à partir de 1). */
enum class Place(val file: String) {
    Salon("salon"), Toit("toit"), Plage("plage"), Chalet("chalet"), Crete("crete"), Arcade("arcade"),
    Desert("desert"), Jardin("jardin"), Cabane("cabane"), Orbite("orbite"), Ocean("ocean");

    val title get() = when (this) {
        Salon -> tr("Salon")
        Toit -> tr("Toit")
        Plage -> tr("Plage")
        Chalet -> tr("Chalet")
        Crete -> tr("Crête")
        Arcade -> tr("Arcade")
        Desert -> tr("Désert")
        Jardin -> tr("Jardin")
        Cabane -> tr("Cabane")
        Orbite -> tr("Orbite")
        Ocean -> tr("Sous l'océan")
    }
}

/** Largeur sur hauteur des décors, ce qu'il faut toujours en voir, et ma place : devant. */
const val RATIO = 1.5
const val MINE = 8

/** Ce que dit `places.json` d'un lieu, en parts de l'image. */
class Plan(private val o: Map<String, JsonElement>) {
    private fun rows(name: String) = o[name]?.jsonArray.orEmpty().map { r -> DoubleArray(r.jsonArray.size) { r.jsonArray[it].jsonPrimitive.double } }
    private fun line(name: String) = o[name]?.jsonArray?.let { a -> DoubleArray(a.size) { a[it].jsonPrimitive.double } }

    val seats = rows("sieges")
    val fire = line("feu")!!
    val margin = o["marge"]?.jsonPrimitive?.double ?: 1.0
    val bulbs = rows("ampoules")
    val steams = rows("vapeurs")
    val air = o["air"]?.jsonPrimitive?.contentOrNull ?: ""
    val space = o["espace"]?.jsonPrimitive?.booleanOrNull == true
    val far = line("loin")
    /** Sous l'eau : ce qui nage derrière le dôme. */
    val sea = o["mer"]?.jsonObject?.let(::Sea)
    private val bench = line("pied") ?: doubleArrayOf(0.5, 0.5)

    /** Hauteur du banc à cet endroit du cadre. */
    fun benchAt(x: Double): Double {
        val at = clamp(x, 0.0, 0.9999) * (bench.size - 1)
        val i = floor(at).toInt()
        return mixed(bench[i], bench[i + 1], at - i)
    }
}

/** L'heure de la scène : la mienne, le jour ou la nuit. */
fun lobbyHour(light: Int): Double = when (light) {
    1 -> 14.0
    2 -> 23.0
    else -> Calendar.getInstance().let { it.get(Calendar.HOUR_OF_DAY) + it.get(Calendar.MINUTE) / 60.0 }
}

private val HOURS = listOf("matin", "jour", "coucher", "nuit")
private val STEPS = listOf(5.2 to 3, 7.2 to 0, 10.5 to 1, 16.5 to 1, 19.8 to 2, 21.5 to 3)

/** Les deux images à mélanger pour cette heure, et la part de la seconde. */
data class Light(val a: Int, val b: Int, val k: Double) {
    /** De 0 en plein jour à 1 la nuit. */
    val dark: Double
        get() = doubleArrayOf(0.45, 0.0, 0.55, 1.0).let { it[a] + (it[b] - it[a]) * k }
}

fun lightAt(hour: Double): Light {
    for (i in 1 until STEPS.size) {
        val (from, a) = STEPS[i - 1]
        val (to, b) = STEPS[i]
        if (hour >= from && hour < to) return Light(a, b, if (a == b) 0.0 else Math.round((hour - from) / (to - from) * 16) / 16.0)
    }
    return Light(3, 3, 0.0)
}

/** Le premier canal est au salon, celui des absents au chalet ; les autres se partagent le reste. */
private fun Server.naturalPlace(id: Long): Int {
    if (afkChannel == id) return 4
    val rooms = channels.values.filter { !textOnly(it.id) }.sortedWith(compareBy({ it.parent != null }, { it.position }, { it.id }))
    val i = rooms.indexOfFirst { it.id == id }
    return if (i <= 0) 1 else intArrayOf(8, 5, 6, 3, 2, 9, 7, 10, 4)[(i - 1) % 9]
}

/** Le lieu d'un canal : le mien, sauf s'il est imposé, puis celui du canal. */
fun Server.placeOf(id: Long, own: Int): Place {
    val known = 1..Place.entries.size
    // Un serveur plus récent peut avoir des lieux que cette version ne connaît pas.
    val n = if (own in known && id !in lockedPlaces.orEmpty()) own else places?.get(id)?.takeIf { it in known } ?: naturalPlace(id)
    return Place.entries[n - 1]
}

/** Un décor composé pour une heure et des sièges occupés. `tones` : la lumière à chaque siège. */
class Ground(val image: Bitmap, val far: Bitmap?, val fire: Bitmap?, val front: Bitmap?, val tones: List<DoubleArray>, val shoal: Shoal? = null)

/** Où est ce qui passe devant l'écran, en parts du décor. */
val FRONT = doubleArrayOf(0.1, 0.28, 0.8, 0.36)

/** Lit et mélange les images des lieux. À n'appeler que loin de l'écran. */
class Decor(private val context: Context) {
    val plans: Map<String, Plan> by lazy {
        json.parseToJsonElement(context.assets.open("lieux/places.json").bufferedReader().use { it.readText() }).jsonObject
            .mapValues { Plan(it.value.jsonObject) }
    }

    fun plan(place: Place) = plans.getValue(place.file)

    /** Une image à la taille utile : un petit écran n'a pas besoin de tout. */
    private fun read(name: String, wide: Int): Bitmap? = runCatching {
        val file = "lieux/$name.webp"
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        context.assets.open(file).use { BitmapFactory.decodeStream(it, null, size) }
        val options = BitmapFactory.Options().apply { while (size.outWidth / (inSampleSize.coerceAtLeast(1) * 2) >= wide) inSampleSize = inSampleSize.coerceAtLeast(1) * 2 }
        context.assets.open(file).use { BitmapFactory.decodeStream(it, null, options) }
    }.getOrNull()

    /** Entre deux heures, chaque image compte pour sa part, transparence comprise. */
    private fun lay(g: Canvas, place: Place, light: Light, layer: String, w: Int, h: Int): Boolean {
        val paint = Paint(Paint.FILTER_BITMAP_FLAG)
        val all = if (light.k > 0) listOf(light.a to 1 - light.k, light.b to light.k) else listOf(light.a to 1.0)
        var any = false
        all.forEachIndexed { i, (hour, part) ->
            val image = read("${place.file}-${HOURS[hour]}$layer", w) ?: return@forEachIndexed
            paint.alpha = (255 * part).toInt()
            paint.xfermode = if (i > 0) PorterDuffXfermode(PorterDuff.Mode.ADD) else null
            g.drawBitmap(image, null, Rect(0, 0, w, h), paint)
            image.recycle()
            any = true
        }
        return any
    }

    private fun layer(place: Place, light: Light, name: String, w: Int): Bitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        runCatching { context.assets.open("lieux/${place.file}-jour-$name.webp").use { BitmapFactory.decodeStream(it, null, size) } }
        if (size.outWidth <= 0) return null
        val out = Bitmap.createBitmap(w, w * size.outHeight / size.outWidth, Bitmap.Config.ARGB_8888)
        return out.takeIf { lay(Canvas(out), place, light, "-$name", w, out.height) }
    }

    /** Compose le décor et les coussins de ceux qui sont là : `life`, de 0 à 1 par siège. */
    fun bake(place: Place, light: Light, life: List<Double>, wide: Int): Ground {
        val plan = plan(place)
        val m = plan.margin
        val w = min(2208, max(480, wide))
        val h = Math.round(w / RATIO).toInt()
        val made = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val g = Canvas(made)
        lay(g, place, light, "", w, h)
        fun x(v: Double) = (((v - 0.5) / m + 0.5) * w).toFloat()
        fun y(v: Double) = (((v - 0.5) / m + 0.5) * h).toFloat()
        val cover = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(cover)
        if (lay(c, place, light, "-sieges", w, h)) {
            // Autour du feu, chaque secteur suit la présence de celui qui s'y assoit.
            val turn = 2 * PI
            val around = plan.seats.take(MINE + 1).mapIndexed { i, s ->
                (atan2((y(s[1]) - y(plan.fire[1])).toDouble(), (x(s[0]) - x(plan.fire[0])).toDouble()) + turn) % turn to (life.getOrNull(i) ?: 0.0)
            }.sortedBy { it.first }
            val start = (around.first().first + around.last().first - turn) / 2
            val colors = mutableListOf<Int>()
            val stops = mutableListOf<Float>()
            around.forEachIndexed { i, (angle, on) ->
                val from = if (i > 0) (around[i - 1].first + angle) / 2 else start
                val to = if (i + 1 < around.size) (angle + around[i + 1].first) / 2 else start + turn
                for (edge in listOf(from + 0.03, to - 0.03)) {
                    stops += clamp((edge - start) / turn).toFloat()
                    colors += Color.argb((255 * on).toInt(), 0, 0, 0)
                }
            }
            val fan = SweepGradient(x(plan.fire[0]), y(plan.fire[1]), colors.toIntArray(), stops.toFloatArray())
            fan.setLocalMatrix(android.graphics.Matrix().apply { setRotate(Math.toDegrees(start).toFloat(), x(plan.fire[0]), y(plan.fire[1])) })
            c.drawRect(0f, 0f, w.toFloat(), h.toFloat(), Paint().apply { shader = fan; xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_IN) })
            g.drawBitmap(cover, 0f, 0f, null)
        }
        cover.recycle()
        val far = if (plan.far != null) layer(place, light, "loin", min(1400, w)) else null
        val shoal = plan.sea?.let { sea -> read("${place.file}-betes", (sea.width / if (w > 1400) 1 else 2).toInt())?.let { shoal(sea, it, light) } }
        return Ground(made, far, layer(place, light, "feu", min(960, w)), front(place, made), tones(made, plan, ::x, ::y), shoal)
    }

    /** Le banc, les coussins et les plantes, détourés dans le décor : ils repassent devant l'écran. */
    private fun front(place: Place, ground: Bitmap): Bitmap? {
        val mask = read("${place.file}-devant", ground.width) ?: return null
        val w = (FRONT[2] * ground.width).toInt()
        val h = (FRONT[3] * ground.height).toInt()
        val small = Bitmap.createScaledBitmap(mask, w, h, true)
        val row = IntArray(w)
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        // Le gris de l'image devient sa transparence.
        for (j in 0 until h) {
            small.getPixels(row, 0, w, 0, j, w, 1)
            for (i in 0 until w) row[i] = (row[i] and 0xff0000) shl 8
            out.setPixels(row, 0, w, 0, j, w, 1)
        }
        val x = FRONT[0] * ground.width
        val y = FRONT[1] * ground.height
        Canvas(out).drawBitmap(
            ground, Rect(x.toInt(), y.toInt(), x.toInt() + w, y.toInt() + h), RectF(0f, 0f, w.toFloat(), h.toFloat()),
            Paint(Paint.FILTER_BITMAP_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_IN) },
        )
        return out
    }

    /** La couleur du décor autour de chaque siège : c'est sa lumière. */
    private fun tones(ground: Bitmap, plan: Plan, x: (Double) -> Float, y: (Double) -> Float): List<DoubleArray> {
        val w = 96
        val h = max(1, w * ground.height / ground.width)
        val small = Bitmap.createScaledBitmap(ground, w, h, true)
        val px = IntArray(w * h).also { small.getPixels(it, 0, w, 0, 0, w, h) }
        val k = w.toDouble() / ground.width
        val unit = ground.width / plan.margin
        return plan.seats.map { (sx, sy, size) ->
            val far = size * unit * 1.1
            val cx = x(sx).toDouble()
            val cy = y(sy) - size * unit * 0.6
            val sum = DoubleArray(3)
            var n = 0
            for (j in 0 until 12) for (i in 0 until 12) {
                val ax = floor((cx + (i / 5.5 - 1) * far) * k).toInt()
                val ay = floor((cy + (j / 5.5 - 1) * far) * k).toInt()
                if (ax !in 0 until w || ay !in 0 until h) continue
                val p = px[ay * w + ax]
                sum[0] += Color.red(p) / 255.0
                sum[1] += Color.green(p) / 255.0
                sum[2] += Color.blue(p) / 255.0
                n++
            }
            if (n == 0) doubleArrayOf(0.6, 0.6, 0.6) else DoubleArray(3) { sum[it] / n }
        }
    }
}
