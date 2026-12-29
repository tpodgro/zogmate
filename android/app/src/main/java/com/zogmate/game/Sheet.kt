package com.zogmate.game

import android.graphics.Bitmap
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive

const val SHEET_W = 1200
const val SHEET_H = 900
val INKS = intArrayOf(
    0xffffff, 0x141518, 0x6d6f7a, 0xc6c6cf, 0x8a4b2a, 0xe0a070, 0xffd9b8, 0xd9263a, 0xff502b, 0xf2b84b,
    0xffe45c, 0x2f8f4e, 0x7ed069, 0x6db3a4, 0x1f6fd6, 0x7cc4ff, 0x2b2f8f, 0x8a4fd0, 0xf08fc0, 0x7a1f3d,
)
val WIDTHS = intArrayOf(5, 12, 24, 44, 80)

sealed interface Ink {
    /** `points` : x, y, x, y… */
    class Line(val start: Boolean, val ink: Int, val width: Int, val points: IntArray) : Ink
    class Fill(val ink: Int, val x: Int, val y: Int) : Ink
    data object Undo : Ink
    data object Clear : Ink
}

fun readInk(v: JsonElement): Ink? {
    if (v is JsonPrimitive) return if (v.contentOrNull == "Undo") Ink.Undo else Ink.Clear
    val o = v as? JsonObject ?: return null
    fun JsonElement.n() = jsonPrimitive.int
    (o["Line"] as? JsonObject)?.let { l ->
        val points = l["points"]!!.jsonArray.flatMap { p -> (p as JsonArray).map { it.n() } }
        return Ink.Line(l["start"]!!.jsonPrimitive.booleanOrNull == true, l["ink"]!!.n(), l["width"]!!.n(), points.toIntArray())
    }
    val f = o["Fill"] as? JsonObject ?: return null
    return Ink.Fill(f["ink"]!!.n(), f["at"]!!.jsonArray[0].n(), f["at"]!!.jsonArray[1].n())
}

/**
 * La feuille : une couleur par point. Chaque trait se calcule en nombres entiers, comme dans
 * `sketch.rs` : tout le monde voit le même dessin, et un remplissage s'arrête aux mêmes bords.
 */
class Sheet {
    private val pixels = IntArray(SHEET_W * SHEET_H) { WHITE }
    val strokes = ArrayList<Ink>()
    private var end: Pair<Int, Int>? = null
    private var x0 = 0
    private var y0 = 0
    private var x1 = SHEET_W
    private var y1 = SHEET_H
    val image: Bitmap by lazy { Bitmap.createBitmap(SHEET_W, SHEET_H, Bitmap.Config.ARGB_8888) }

    /** Change à chaque trait, pour redessiner. */
    var version by mutableIntStateOf(0)
        private set
    val blank get() = strokes.isEmpty()

    private fun wipe() {
        pixels.fill(WHITE)
        end = null
        touch(0, 0, SHEET_W, SHEET_H)
    }

    fun clear() {
        strokes.clear()
        wipe()
        version++
    }

    fun add(ink: Ink) {
        when (ink) {
            Ink.Clear -> clear()
            Ink.Undo -> {
                while (strokes.isNotEmpty()) {
                    val last = strokes.removeAt(strokes.size - 1)
                    if (last !is Ink.Line || last.start) break
                }
                wipe()
                strokes.forEach(::paint)
            }
            else -> {
                paint(ink)
                strokes += ink
            }
        }
        version++
    }

    /** Met l'image à jour, là où elle a changé. */
    fun show(): Bitmap {
        if (x1 > x0 && y1 > y0) image.setPixels(pixels, y0 * SHEET_W + x0, SHEET_W, x0, y0, x1 - x0, y1 - y0)
        x0 = SHEET_W
        y0 = SHEET_H
        x1 = 0
        y1 = 0
        return image
    }

    private fun touch(a: Int, b: Int, c: Int, d: Int) {
        x0 = minOf(x0, a)
        y0 = minOf(y0, b)
        x1 = maxOf(x1, c)
        y1 = maxOf(y1, d)
    }

    private fun paint(ink: Ink) {
        if (ink is Ink.Fill) {
            end = null
            fill(ink.x, ink.y, tint(ink.ink))
        } else if (ink is Ink.Line) {
            if (ink.start) end = null
            for (i in ink.points.indices step 2) {
                val to = ink.points[i] to ink.points[i + 1]
                val from = end ?: to
                capsule(from.first, from.second, to.first, to.second, ink.width, tint(ink.ink))
                end = to
            }
        }
    }

    /** Tous les points à moins d'une demi-largeur du segment. */
    private fun capsule(ax: Int, ay: Int, bx: Int, by: Int, width: Int, color: Int) {
        val reach = (width shr 1) + 1
        val wide = (width * width).toLong()
        val dx = (bx - ax).toLong()
        val dy = (by - ay).toLong()
        val long = dx * dx + dy * dy
        val l = maxOf(0, minOf(ax, bx) - reach)
        val t = maxOf(0, minOf(ay, by) - reach)
        val r = minOf(SHEET_W, maxOf(ax, bx) + reach + 1)
        val b = minOf(SHEET_H, maxOf(ay, by) + reach + 1)
        for (y in t until b) {
            val row = y * SHEET_W
            val py = (y - ay).toLong()
            for (x in l until r) {
                val px = (x - ax).toLong()
                val along = px * dx + py * dy
                val inside = if (along <= 0) 4 * (px * px + py * py) <= wide
                else if (along >= long) {
                    val qx = (x - bx).toLong()
                    val qy = (y - by).toLong()
                    4 * (qx * qx + qy * qy) <= wide
                } else {
                    val off = px * dy - py * dx
                    4 * off * off <= wide * long
                }
                if (inside) pixels[row + x] = color
            }
        }
        touch(l, t, r, b)
    }

    /** Remplit tout ce qui se touche et a la même couleur. */
    private fun fill(x: Int, y: Int, color: Int) {
        val old = pixels[y * SHEET_W + x]
        if (old == color) return
        val todo = ArrayDeque<Int>()
        todo.addLast(y * SHEET_W + x)
        while (todo.isNotEmpty()) {
            val at = todo.removeLast()
            if (pixels[at] != old) continue
            val sy = at / SHEET_W
            val row = sy * SHEET_W
            var from = at - row
            var to = from + 1
            while (from > 0 && pixels[row + from - 1] == old) from--
            while (to < SHEET_W && pixels[row + to] == old) to++
            pixels.fill(color, row + from, row + to)
            touch(from, sy, to, sy + 1)
            for (next in intArrayOf(sy - 1, sy + 1)) {
                if (next !in 0 until SHEET_H) continue
                var before = false
                for (i in from until to) {
                    val here = pixels[next * SHEET_W + i] == old
                    if (here && !before) todo.addLast(next * SHEET_W + i)
                    before = here
                }
            }
        }
    }

    private fun tint(ink: Int) = INKS[ink.coerceIn(0, INKS.lastIndex)] or (0xff shl 24)

    private companion object {
        const val WHITE = -1
    }
}

/** Ce trait, tel que le serveur l'attend. */
fun Ink.write(): JsonElement = when (this) {
    Ink.Undo -> JsonPrimitive("Undo")
    Ink.Clear -> JsonPrimitive("Clear")
    is Ink.Fill -> JsonObject(mapOf("Fill" to JsonObject(mapOf("ink" to JsonPrimitive(ink), "at" to JsonArray(listOf(JsonPrimitive(x), JsonPrimitive(y)))))))
    is Ink.Line -> JsonObject(
        mapOf(
            "Line" to JsonObject(
                mapOf(
                    "start" to JsonPrimitive(start), "ink" to JsonPrimitive(ink), "width" to JsonPrimitive(width),
                    "points" to JsonArray(points.toList().chunked(2) { (x, y) -> JsonArray(listOf(JsonPrimitive(x), JsonPrimitive(y))) }),
                ),
            ),
        ),
    )
}
