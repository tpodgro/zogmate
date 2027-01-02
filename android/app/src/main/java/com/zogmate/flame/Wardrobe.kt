package com.zogmate.flame

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import kotlin.math.max

/** Une forme d'accessoire. Les lettres de `flags` : voir `tools/gen-accessoires.py`. */
class Layer(
    val flags: String,
    val color: String,
    val alpha: Double,
    val width: Double,
    val points: List<P>,
    val life: DoubleArray?,
    /** Comment elle tourne avec une flamme en volume : voir `TENUES` dans le générateur. */
    val axe: DoubleArray? = null,
    /** Le point qui tient un petit motif : voir `motifs` dans le générateur. */
    val motif: P? = null,
    /** Ses formes se calculent à chaque image. */
    val vif: Vivid? = null,
)

/** Une pièce d'un objet en volume : voir `SOLIDES` dans le générateur. */
class SolidPart(val kind: String, val flags: String, val color: Int, val gloss: Double, val numbers: DoubleArray, val life: DoubleArray?)

/** Le catalogue des tenues (`assets/accessoires.json`), le même que partout ailleurs. */
class Wardrobe(text: String) {
    private val all = Json.parseToJsonElement(text) as JsonObject
    private val cut = HashMap<String, List<Layer>>()

    private fun list(name: String) = all.getValue(name).jsonArray
    private fun ints(name: String) = (all[name] as? JsonArray).orEmpty().map { it.jsonPrimitive.int }.toSet()
    private fun JsonElement.numbers() = jsonArray.map { it.jsonPrimitive.double }.toDoubleArray()

    val covering = ints("couvre")
    val hiding = ints("cache")
    val hidingLeft = ints("cache_gauche")

    /** Les barbes qui couvrent la bouche : elles s'ouvrent autour d'elle. */
    val bearded = ints("cache_bouche")

    fun count(slot: String): Int = when (slot) {
        "yeux", "bouche", "meches" -> levels(slot)
        else -> (all[slot] as? JsonArray)?.size ?: levels(slot)
    }

    private fun levels(slot: String) = ((all["niveaux"] as JsonObject)[slot] as? JsonArray)?.size ?: 0

    /** Niveau de Sparks demandé : 0, tout le monde l'a. */
    fun level(slot: String, n: Int): Int =
        ((all["niveaux"] as JsonObject)[slot] as? JsonArray)?.getOrNull(n - 1)?.jsonPrimitive?.int ?: 0

    /** Le nom et la couleur de chaque rareté, de la plus commune à la plus rare. */
    val rarities = pairs("raretes")

    /** Les couleurs proposées pour une barbe. */
    val beards = pairs("poils")
    private fun pairs(name: String) = list(name).map { r -> r.jsonArray.let { it[0].jsonPrimitive.content to rgb(it[1].jsonPrimitive.content) } }

    /** Un visage d'avant, en éléments séparés : yeux, bouche et parure. */
    fun faceParts(face: Int): List<Int> = list("visages").getOrNull(face - 1)?.jsonArray?.map { it.jsonPrimitive.int } ?: listOf(1, 1, 0)

    /** Les objets d'une famille qui se choisissent, du plus commun au plus rare. */
    fun offered(slot: String): List<Int> {
        val gone = ((all["retires"] as? JsonObject)?.get(slot) as? JsonArray).orEmpty().map { it.jsonPrimitive.int }
        val most = all.getValue("niveau_max").jsonPrimitive.int
        return (1..levels(slot)).filter { it !in gone && level(slot, it) <= most }.sortedBy { level(slot, it) }
    }

    fun layers(slot: String, n: Int): List<Layer> = synchronized(cut) {
        cut.getOrPut("$slot$n") {
            // Sans points à elle, une couche suit le chemin de la précédente.
            var path = emptyList<P>()
            list(slot)[n - 1].jsonArray.last().jsonArray.map { e ->
                val l = e.jsonArray
                Layer(
                    flags = l[0].jsonPrimitive.content,
                    color = l[1].jsonPrimitive.content,
                    alpha = l[2].jsonPrimitive.double,
                    width = l[3].jsonPrimitive.double,
                    points = l[4].numbers().let { if (it.isNotEmpty()) path = polyline(it); path },
                    life = (l.getOrNull(5) as? JsonArray)?.numbers()?.takeIf { it.isNotEmpty() },
                    axe = (l.getOrNull(6) as? JsonArray)?.numbers()?.takeIf { it.isNotEmpty() }?.let { it.copyOf(max(6, it.size)) },
                    motif = (l.getOrNull(7) as? JsonArray)?.numbers()?.takeIf { it.isNotEmpty() }?.let { P(it[0], it[1]) },
                    vif = (l.getOrNull(8) as? JsonArray)?.let { v ->
                        val inks = v[1].jsonArray.map { ink -> VividInk(ink.jsonArray[0].jsonPrimitive.content, JsonArray(ink.jsonArray.drop(1)).numbers()) }
                        Vivid(v[0].jsonPrimitive.content, inks, v[2].numbers(), v.size > 3)
                    },
                )
            }
        }
    }

    /** Bouche du catalogue : demi-largeur, sourire, travers, ouverture ; puis son détail. */
    fun mouth(n: Int): Pair<DoubleArray, String> {
        val m = list("bouche")[n - 1].jsonArray
        return m[1].numbers() to ((m[2].takeIf { it !is JsonArray }?.jsonPrimitive?.content) ?: "")
    }

    class Cut(val wide: Double, val locks: List<DoubleArray>, val dips: List<P>)

    fun cutting(n: Int): Cut? {
        val c = list("coupe").getOrNull(n - 1)?.jsonArray ?: return null
        return Cut(
            c[1].jsonPrimitive.double,
            c[2].jsonArray.map { it.numbers() },
            c[3].jsonArray.map { it.numbers().let { p -> P(p[0], p[1]) } },
        )
    }

    /** Teinte du corps, puis des pointes et du pied, chacune avec sa force. */
    class Tint(val body: Int, val strong: Double, val tip: Int, val tipStrong: Double, val foot: Int, val footStrong: Double)

    fun tint(matter: Int): Tint? {
        val t = list("teintes").getOrNull(matter - 1)?.jsonArray ?: return null
        fun color(i: Int) = rgb(t[i].jsonPrimitive.content)
        fun force(i: Int) = t[i].jsonPrimitive.double
        return Tint(color(0), force(1), color(2), force(3), color(4), force(5))
    }

    /** Ce que `flamme.glsl` taille ou fait luire lui-même : 1 rubis, 2 glace, 3 nacre, 4 or ; 0, rien. */
    fun gem(matter: Int): Int = (all["eclats"] as? JsonArray)?.getOrNull(matter - 1)?.jsonPrimitive?.int ?: 0

    /** Le milieu d'un chapeau qui penche : son haut, le pas de ses mesures, puis chacune. */
    fun midline(hat: Int): DoubleArray? = (all["milieux"] as? JsonArray)?.getOrNull(hat - 1)?.numbers()?.takeIf { it.isNotEmpty() }

    fun solids(slot: String, n: Int): List<SolidPart> =
        (((all["solides"] as? JsonObject)?.get(slot) as? JsonObject)?.get("$n") as? JsonArray).orEmpty().map { e ->
            val p = e.jsonArray
            SolidPart(
                p[0].jsonPrimitive.content, p[1].jsonPrimitive.content, rgb(p[2].jsonPrimitive.content), p[3].jsonPrimitive.double, p[4].numbers(),
                (p.getOrNull(5) as? JsonArray)?.numbers(),
            )
        }

    private val spouts = HashMap<Int, List<Jet>>()

    /** Le feu ou l'eau qui jaillit d'une bouche. */
    internal fun jets(n: Int): List<Jet> = synchronized(spouts) {
        spouts.getOrPut(n) {
            ((all["jets"] as? JsonObject)?.get("$n") as? JsonArray).orEmpty().map { e ->
                val j = e.jsonArray
                val sheet = j[0].jsonPrimitive.content == "nappe"
                Jet(sheet, j[1].jsonArray.map { i ->
                    val ink = i.jsonArray
                    fun force(k: Int) = if (sheet) 1.0 else ink[k].jsonPrimitive.double
                    JetInk(rgb(ink[0].jsonPrimitive.content), if (sheet) rgb(ink[1].jsonPrimitive.content) else 0, force(1), force(2), force(3))
                }, j[2].numbers())
            }
        }
    }

    fun gesture(tool: Int): DoubleArray = list("gestes")[tool - 1].numbers()

    /** Un outil : ses lettres, où il va dans le repère de la flamme, et sur la planche. */
    class Picture(val flags: String, val at: DoubleArray, val sheet: DoubleArray)

    fun picture(tool: Int): Picture {
        val i = list("images")[tool - 1].jsonArray
        return Picture(i[0].jsonPrimitive.content, i[1].numbers(), i[3].numbers())
    }

    private fun JsonElement?.of(slot: String) = ((this as? JsonObject)?.get(slot) as? JsonArray).orEmpty()

    /** Les endroits où vont les objets d'une famille qui se porte à deux. */
    fun spots(slot: String): List<String> = all["endroits"].of(slot).map { it.jsonPrimitive.content }

    /** L'endroit où va un objet, à partir de 1 ; zéro s'il se porte seul. */
    fun spot(slot: String, n: Int): Int = all["paires"].of(slot).getOrNull(n - 1)?.jsonPrimitive?.int ?: 0

    /** Ces deux objets d'une même famille se portent-ils ensemble ? */
    fun pairs(slot: String, a: Int, b: Int): Boolean {
        if (slot == "tatouage" || a == 0 || b == 0) return true
        val p = spot(slot, a)
        val q = spot(slot, b)
        // Un outil dans chaque main, mais une seule parure par endroit.
        return a != b && p > 0 && q > 0 && (slot == "outil" || p != q)
    }

    companion object {
        /** Les courbes sont coupées une fois pour toutes. */
        private fun polyline(d: DoubleArray): List<P> {
            val out = mutableListOf(P(d[0], d[1]))
            var i = 2
            while (i + 5 < d.size) {
                val (x, y) = out.last()
                val a = d[i]; val b = d[i + 1]; val c = d[i + 2]; val e = d[i + 3]
                val ex = d[i + 4]; val ey = d[i + 5]
                if (a == x && b == y && c == ex && e == ey) {
                    out.add(P(ex, ey))
                } else {
                    for (j in 1..7) {
                        val t = j / 7.0
                        val u = 1 - t
                        val k0 = u * u * u; val k1 = 3 * u * u * t; val k2 = 3 * u * t * t; val k3 = t * t * t
                        out.add(P(x * k0 + a * k1 + c * k2 + ex * k3, y * k0 + b * k1 + e * k2 + ey * k3))
                    }
                }
                i += 6
            }
            if (out.size > 2 && Math.hypot(out[0].x - out.last().x, out[0].y - out.last().y) < 0.2) out.removeAt(out.lastIndex)
            return out
        }
    }
}
