package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.Attire
import com.zogmate.app.State
import com.zogmate.app.Store
import com.zogmate.app.balance
import com.zogmate.app.veil
import com.zogmate.app.veiled
import com.zogmate.flame.BEARD_COLOR
import com.zogmate.flame.Closet
import com.zogmate.flame.FACE_NAMES
import com.zogmate.flame.FlameView
import com.zogmate.flame.LivingFlame
import com.zogmate.flame.rememberTurn
import com.zogmate.flame.SHAPE_NAMES
import com.zogmate.flame.SECOND
import com.zogmate.flame.SLOTS
import com.zogmate.flame.Wardrobe
import com.zogmate.flame.flameForm
import com.zogmate.model.DAY
import com.zogmate.model.Goods
import com.zogmate.model.Look
import com.zogmate.model.Shop
import com.zogmate.model.count
import com.zogmate.model.td
import com.zogmate.model.tr
import java.text.Normalizer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put
import kotlin.random.Random

/** Une silhouette et un visage (quatre bits chacun), et ce que la flamme porte. */
data class Outfit(val shape: Int, val skin: List<Int>) {
    fun worn(slot: Int) = skin.getOrNull(slot) ?: 0
    fun with(slot: Int, n: Int) = copy(skin = (skin + List((slot + 1 - skin.size).coerceAtLeast(0)) { 0 }).toMutableList().also { it[slot] = n }.dropLastWhile { it == 0 })
}

const val EYES = 0
const val MOUTH = 1
const val TRIM = 4
const val LOCKS = 6
const val MATTER = 7
const val BEARD = 8
const val CUT = 9
const val TOOL = 5
const val TATTOO = 13
const val MAKEUP = 14

/** Les parures et les outils se portent à deux. */
private val PAIRED = listOf(TRIM, TOOL)
private fun second(slot: Int) = SECOND[SLOTS.getOrNull(slot)]

/** Ce que la flamme porte d'une famille, dans l'ordre. */
fun Outfit.all(slot: Int): List<Int> = listOfNotNull(worn(slot), second(slot)?.let(::worn)).filter { it != 0 }

private fun Outfit.withAll(slot: Int, items: List<Int>) = with(slot, items.getOrNull(0) ?: 0).with(second(slot)!!, items.getOrNull(1) ?: 0)
private fun Outfit.without(slot: Int, n: Int) = withAll(slot, all(slot) - n)

/** Met cet objet avec ce qui va avec lui. Un troisième prend la place du dernier. */
private fun Outfit.putting(slot: Int, n: Int, closet: Wardrobe): Outfit = when {
    slot !in PAIRED -> with(slot, n)
    n == 0 -> withAll(slot, emptyList())
    n in all(slot) -> this
    else -> withAll(slot, all(slot).filter { closet.pairs(SLOTS[slot], it, n) }.take(1) + n)
}

/** Un visage d'avant se défait en éléments séparés dès qu'on touche à l'un d'eux. */
private fun Outfit.separated(key: String, closet: Wardrobe): Outfit {
    val parts = closet.faceParts(flameForm(key, shape, skin, null).face)
    var o = copy(shape = (shape and 15) or (1 shl 4))
    for ((slot, n) in listOf(EYES, MOUTH, TRIM).zip(parts)) if (n != 0 && o.all(slot).isEmpty()) o = o.with(slot, n)
    return o
}

/** Un pack laisse mes mèches, la couleur de ma barbe, et mes yeux et ma bouche s'il n'en a pas. */
private fun Outfit.packed(pack: Int): Outfit {
    var o = copy(skin = Shop.packs[pack - 1].second)
    for (slot in listOf(EYES, MOUTH, LOCKS, CUT, BEARD_COLOR, BEARD_COLOR + 1, BEARD_COLOR + 2)) if (worn(slot) != 0 && o.worn(slot) == 0) o = o.with(slot, worn(slot))
    return o
}

/** Cette tenue avec cet objet, à côté de ce qui va avec lui, ou ce pack. */
fun Outfit.trying(g: Goods, key: String, closet: Wardrobe): Outfit = when (g) {
    is Goods.Pack -> packed(g.n)
    is Goods.Item -> (if (g.family == EYES || g.family == MOUTH || g.family == TRIM) separated(key, closet) else this).putting(g.family, g.n, closet)
}

private fun Outfit.beard(): Int? = (0..2).map { worn(BEARD_COLOR + it) }.takeIf { c -> c.any { it != 0 } }?.let { (r, g, b) -> (r shl 16) or (g shl 8) or b }

/** Le noir pur ne voyage pas : il dirait « sans choix ». */
private fun Outfit.beard(color: Int?): Outfit {
    val c = if (color == 0) 0x010101 else color ?: 0
    return with(BEARD_COLOR, c shr 16 and 255).with(BEARD_COLOR + 1, c shr 8 and 255).with(BEARD_COLOR + 2, c and 255)
}

/** Une tenue au hasard, avec ce que j'ai : trois objets en moyenne, au-delà la flamme disparaît dessous. */
private fun surprise(closet: Wardrobe, mine: (Int, Int) -> Boolean): Outfit {
    var o = Outfit(Random.nextInt(1, SHAPE_NAMES.size + 1) or (Random.nextInt(1, FACE_NAMES.size + 1) shl 4), emptyList())
    SLOTS.forEachIndexed { slot, name -> if (name.isNotEmpty() && Random.nextInt(8) < 3) closet.offered(name).filter { mine(slot, it) }.randomOrNull()?.let { o = o.with(slot, it) } }
    // De temps en temps, un second objet.
    for ((name, place) in SECOND) {
        val slot = SLOTS.indexOf(name)
        val first = o.worn(slot)
        if (first != 0 && Random.nextInt(10) < 3) closet.offered(name).filter { mine(slot, it) }.randomOrNull()?.takeIf { closet.pairs(name, first, it) }?.let { o = o.with(place, it) }
    }
    return if (o.worn(BEARD) != 0 && Random.nextBoolean()) o.beard(closet.beards.random().second) else o
}

/** Ce qui se cherche par famille ; devant, la vitrine, mes tenues et mes favoris. */
private val PAGES = listOf("couleur", "packs", "meches", "matiere", "yeux", "bouche", "lunettes", "tete", "maquillage", "tatouage", "barbe", "parure", "outil")

@Composable
private fun pageName(page: String) = when (page) {
    "vitrine" -> tr("Vitrine")
    "envies" -> tr("Ta liste d'envies")
    "tenues" -> tr("Mes tenues")
    "favoris" -> tr("Favoris")
    "tout" -> tr("Tout")
    "couleur" -> tr("Couleur")
    "packs" -> tr("Packs")
    "meches" -> tr("Mèches")
    "matiere" -> tr("Matière")
    "yeux" -> tr("Yeux")
    "bouche" -> tr("Bouche")
    "lunettes" -> tr("Lunettes")
    "tete" -> tr("Chapeau")
    "maquillage" -> tr("Maquillage")
    "tatouage" -> tr("Tatouage")
    "barbe" -> tr("Barbe")
    "parure" -> tr("Parure")
    else -> tr("Outil")
}

val COLORS = listOf(
    0xff502b, 0xff8a3d, 0xe8b04a, 0xd6d34a, 0x8bc75a, 0x3ecf7a, 0x6db3a4, 0x45b8d6, 0x5a8dee, 0x8fa3d9, 0x9a7bea, 0xc86bd8,
    0xd98fa6, 0xf0607f, 0xb5835a, 0xb9bcc7,
)

private fun plain(text: String) = Normalizer.normalize(text.lowercase(), Normalizer.Form.NFD).replace(Regex("\\p{Mn}+"), "")

/** Une case de l'atelier : ma flamme habillée, un nom, et ce qu'il reste à payer. */
private class Cell(val name: String, val outfit: Outfit, val on: Boolean, val goods: Goods? = null, val level: Int? = null, val owned: Boolean = true, val shape: Int = 0, val pick: () -> Unit) {
    /** Comme mes favoris le rangent (`closet::Item`) : ces numéros-là ne changent plus. Rien : « Rien » ou « Naturel ». */
    val kept: List<Int>? = when (goods) {
        is Goods.Item -> listOf(goods.family, goods.n)
        is Goods.Pack -> listOf(PACK, goods.n)
        null -> if (shape > 0) listOf(SHAPE, shape) else null
    }
}

private const val SHAPE = 255
private const val PACK = 254

/** Ce que le compte garde au plus de tenues et d'envies (`closet.rs`, `rules.rs`). */
private const val OUTFITS = 40
private const val OUTFIT_NAME = 24

/** L'atelier : une page par partie de la tenue. Un objet qui n'est pas à moi s'essaie, sans se porter. */
@Composable
fun WardrobePage(state: State, start: String, back: () -> Unit) {
    val store = LocalStore.current
    val closet = Closet.wardrobe ?: return
    val a = state.account
    val key = state.me.identity.ifEmpty { a.nickname }
    val color = myColor(a)
    val worn = Outfit(a.shape, a.skin)
    var page by rememberSaveable { mutableStateOf(start) }
    /** Ce que j'ai touché en dernier : à essayer s'il n'est pas à moi, à offrir si je veux. */
    var goods by remember { mutableStateOf<Goods?>(null) }
    var giving by remember { mutableStateOf<Goods?>(null) }
    var query by rememberSaveable { mutableStateOf("") }
    var rarity by rememberSaveable { mutableStateOf<Int?>(null) }
    var sorting by remember { mutableStateOf(false) }
    /** Tous les objets, seulement les miens, ou seulement les autres. */
    var own by rememberSaveable { mutableStateOf<Boolean?>(null) }
    /** L'objet dont les options sont ouvertes. */
    var about by remember { mutableStateOf<Cell?>(null) }
    val shop = state.sparks.wallet?.shop
    val pages = listOfNotNull("vitrine".takeIf { shop != null }, "tenues", "favoris", "tout") + PAGES
    /** Le tatouage se choisit pour le visage ou pour le dos : ma flamme se retourne alors. */
    var behind by rememberSaveable { mutableStateOf(false) }
    val turned = behind && page == "tatouage" && query.isBlank()
    val turn = rememberTurn(calm(state))
    LaunchedEffect(turned) { turn.to(turned) }
    fun mine(g: Goods) = when (g) {
        is Goods.Item -> store.purse.owns(g.family, g.n)
        is Goods.Pack -> Shop.inside(g.n).all { (f, n) -> store.purse.owns(f, n) }
    }
    val trying = goods?.takeIf { !mine(it) }
    /** L'objet va dans la famille ouverte ; un tatouage va à l'endroit choisi. */
    fun Outfit.put(g: Goods) = if (turned && g is Goods.Item && g.family == TATTOO) with(SECOND.getValue("tatouage"), g.n) else trying(g, key, closet)
    /** Des ailes et des outils cacheraient les tatouages du dos. */
    fun Outfit.bare() = if (turned) withAll(TRIM, emptyList()).withAll(TOOL, emptyList()) else this
    val shown = (trying?.let { worn.put(it) } ?: worn).bare()
    fun wear(o: Outfit) = store.wear(o.shape, o.skin)
    fun touch(g: Goods) {
        goods = g
        store.purse.hush()
        if (mine(g)) wear(worn.put(g))
    }
    BackHandler(trying != null) { goods = null }
    // Acheté à l'instant : c'est à moi, et ça se porte.
    val before = remember { mutableStateOf<Goods?>(null) }
    androidx.compose.runtime.SideEffect {
        val was = before.value
        if (was != null && goods == was && mine(was)) wear(worn.put(was))
        before.value = goods?.takeIf { !mine(it) }
    }

    /** Ma tenue, son visage d'avant défait : ce qu'elle porte se lit alors place par place. */
    val apart = worn.separated(key, closet)
    fun item(slot: Int, n: Int): Cell {
        val g = Goods.Item(slot, n)
        val now = if (slot == EYES || slot == MOUTH || slot == TRIM) apart else worn
        val on = when {
            turned && slot == TATTOO -> now.worn(SECOND.getValue("tatouage")) == n
            slot in PAIRED -> n in now.all(slot)
            else -> now.worn(slot) == n
        }
        return Cell(Shop.name(g), worn.put(g).bare(), if (trying != null) trying == g else on, g, closet.level(SLOTS[slot], n), mine(g)) {
            // Un objet qui se porte à deux s'enlève en le touchant encore.
            if (on && slot in PAIRED) { goods = null; wear(now.without(slot, n)) } else touch(g)
        }
    }
    fun nothing(slot: Int, name: String): Cell {
        val place = if (turned) SECOND.getValue("tatouage") else slot
        val o = (if (slot == TRIM) apart else worn).let { if (slot in PAIRED) it.withAll(slot, emptyList()) else it.with(place, 0) }
        return Cell(name, o.bare(), trying == null && (if (slot in PAIRED) worn.all(slot).isEmpty() else worn.worn(place) == 0)) { goods = null; wear(o) }
    }
    fun cells(page: String, sought: Boolean): List<Cell> = when (page) {
        "couleur", "tenues" -> emptyList()
        "packs" -> Shop.packs.indices.map { i ->
            val g = Goods.Pack(i + 1)
            Cell(Shop.name(g), worn.trying(g, key, closet), if (trying != null) trying == g else worn.trying(g, key, closet) == worn, g, null, mine(g)) { touch(g) }
        }
        "meches" -> {
            val cut = worn.worn(CUT)
            SHAPE_NAMES.indices.map { i ->
                val o = Outfit((i + 1) or (a.shape and 0xf0), worn.with(CUT, 0).skin)
                Cell(tr(SHAPE_NAMES[i]), o, cut == 0 && a.shape and 15 == i + 1, shape = i + 1) { goods = null; wear(o) }
            } + closet.offered("coupe").map { item(CUT, it) } + (if (sought) emptyList() else listOf(nothing(LOCKS, tr("Naturel")))) + closet.offered("meches").map { item(LOCKS, it) }
        }
        else -> {
            val slot = SLOTS.indexOf(page)
            // Une flamme a toujours des yeux et une bouche.
            val none = if (sought || rarity != null || own != null || slot == EYES || slot == MOUTH) emptyList() else listOf(nothing(slot, if (slot == MATTER) tr("Unie") else tr("Rien")))
            none + closet.offered(page).map { item(slot, it) }
        }
    }
    val words = plain(query).split(' ').filter { it.isNotBlank() }
    /** Toutes les familles à la suite. */
    val everywhere = words.isNotEmpty() || page == "tout"
    val favorites = a.favorites
    val list: List<Pair<String, List<Cell>>> = if (words.isEmpty() && page == "vitrine") listOf(
        "vitrine" to shop?.items.orEmpty().map { (i, _) -> (i as JsonArray).map { it.count() } },
        "envies" to state.sparks.owned?.wishes.orEmpty(),
    ).map { (p, items) -> p to items.filter { (f, n) -> SLOTS.getOrNull(f)?.let { closet.level(it, n) } != null }.map { (f, n) -> item(f, n) } }
    else if (words.isEmpty() && page == "favoris") PAGES.map { p -> p to (if (favorites.isEmpty()) emptyList() else cells(p, true).filter { it.kept in favorites }) }
    else (if (everywhere) PAGES else listOf(page)).map { p ->
        val family = pageName(p)
        p to cells(p, everywhere).filter { c ->
            (own == null || c.owned == own) && (rarity == null || c.level == rarity || (!everywhere && (p == "packs" || p == "meches"))) &&
                words.all { w -> plain("${c.name} $family ${c.level?.let { closet.rarities.getOrNull(it) }?.first?.let(::td) ?: ""}").contains(w) }
        }
    }

    @Composable
    fun stage(modifier: Modifier, size: Dp) = Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.fillMaxWidth().clip(Big).background(pal.panel).padding(8.dp), Alignment.Center) {
            LivingFlame(key, color, size, turn, shape = shown.shape, skin = shown.skin, whole = true)
            Row(Modifier.align(Alignment.TopEnd)) {
                RoundButton(Icon.Refresh, tr("Au hasard"), { goods = null; wear(surprise(closet) { s, n -> store.purse.owns(s, n) }) })
                RoundButton(Icon.Undo, tr("Tout enlever"), { goods = null; wear(Outfit(0, emptyList())) })
            }
        }
        Till(state, goods, trying != null, { goods = null }) { g -> store.purse.hush(); about = Cell(Shop.name(g), shown, true, g, owned = mine(g)) {} }
    }

    @Composable
    fun choose(modifier: Modifier) = Column(modifier) {
        Row(Modifier.padding(bottom = 6.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Field(query, { query = it }, Modifier.weight(1f), tr("Chercher un objet"), Icon.Search, back = pal.panel, trailing = if (query.isEmpty()) null else ({ RoundButton(Icon.Close, tr("Effacer"), { query = "" }) }))
            val sieve = rarity != null || own != null
            RoundButton(Icon.Tune, tr("Filtrer"), { sorting = true }, back = if (sieve) pal.on else pal.panel, tint = if (sieve) pal.onInk else pal.text)
        }
        LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(pages.size, { pages[it] }) { i ->
                val on = pages[i] == page && words.isEmpty()
                Box(
                    Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.Tab) { page = pages[i]; query = ""; goods = null }
                        .heightIn(min = 44.dp).padding(horizontal = 16.dp), Alignment.Center,
                ) { Txt(pageName(pages[i]), style = Type.tinyBold, color = if (on) pal.onInk else pal.text) }
            }
        }
        // Changer de famille ramène en haut de la liste.
        val top = remember(page, words.isEmpty()) { LazyGridState() }
        LazyVerticalGrid(
            GridCells.Adaptive(100.dp), state = top, modifier = Modifier.fillMaxSize().padding(top = 8.dp), contentPadding = PaddingValues(bottom = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            fun line(key: String, content: @Composable () -> Unit) = item(key, { GridItemSpan(maxLineSpan) }) { content() }
            if (words.isEmpty()) when (page) {
                "vitrine" -> line("note") { Showcase() }
                "tenues" -> {
                    line("note") { Keep(state, worn) }
                    items(a.outfits.size, { "tenue-$it" }) { i -> OutfitTile(state, a.outfits[i], key, worn) { goods = null } }
                }
                "favoris" -> if (list.all { it.second.isEmpty() }) line("note") { Dim(tr("Appuie longtemps sur un objet pour l'ajouter à tes favoris."), Modifier.padding(8.dp)) }
                "couleur" -> line("couleurs") { Colors(state) }
                "packs" -> line("note") { Dim(tr("Une tenue entière, {} % moins chère que ses objets un par un. Ta silhouette ne change pas.", 30)) }
                "matiere" -> line("note") { Dim(tr("Une matière remplace la couleur de ta flamme. Cette couleur reste celle de ton pseudo.")) }
                "tatouage" -> line("note") {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Dim(tr("Tu peux porter deux tatouages, un sur le visage et un dans le dos. Choisis d'abord l'endroit."))
                        Choice(listOf(false to tr("Visage"), true to tr("Dos")), behind) { behind = it; goods = null }
                    }
                }
                "parure" -> line("note") { Dim(tr("Tu peux porter deux parures si elles vont à des endroits différents : des ailes et un collier, par exemple. Celles rangées sous « À porter seules », tout en bas, n'en acceptent pas d'autre.")) }
                "outil" -> line("note") { Dim(tr("Tu peux tenir deux outils, un dans chaque main. Ceux rangés sous « À porter seuls », tout en bas, prennent les deux mains.")) }
                "barbe" -> line("note") { BeardColors(closet, worn) { wear(it) } }
            }
            if (words.isEmpty() && worn.skin.size > SLOTS.size && state.server.let { it != null && it.protocol < 48 }) line("ancien") {
                Dim(tr("Ce serveur est trop ancien : les autres n'y voient pas tes seconds objets."))
            }
            for ((family, cells) in list) if (cells.isNotEmpty()) {
                val slot = SLOTS.indexOf(family)
                if (words.isEmpty() && slot in PAIRED && page == family) {
                    // Rangés par endroit, ceux qui se portent seuls tout en bas.
                    val spots = closet.spots(family)
                    val by = cells.groupBy { c -> (c.goods as? Goods.Item)?.let { closet.spot(family, it.n) } ?: -1 }
                    by[-1]?.let { bare -> items(bare.size, { "$family-rien-$it" }) { i -> Tile(state, bare[i], key, color, closet) { about = it } } }
                    for (n in (1..spots.size) + 0) by[n]?.let { here ->
                        line("endroit-$n") { Txt(if (n > 0) td(spots[n - 1]) else if (slot == TRIM) tr("À porter seules") else tr("À porter seuls"), Modifier.padding(top = 6.dp).semantics { heading() }, Type.label, pal.strong) }
                        items(here.size, { "$family-$n-$it" }) { i -> Tile(state, here[i], key, color, closet) { about = it } }
                    }
                    continue
                }
                if (everywhere || page == "favoris" || family == "envies") line("titre-$family") { Txt(pageName(family), Modifier.padding(top = 6.dp).semantics { heading() }, Type.label, pal.strong) }
                items(cells.size, { "$family-$it" }) { i -> Tile(state, cells[i], key, color, closet, turned) { about = it } }
            }
            if (words.isEmpty() && page == "vitrine" && list.last().second.isEmpty()) line("envies-vides") {
                Column {
                    Txt(tr("Ta liste d'envies"), Modifier.padding(top = 6.dp, bottom = 4.dp).semantics { heading() }, Type.label, pal.strong)
                    Dim(tr("Appuie longtemps sur un objet qui te plaît, puis sur « Ajouter à ma liste d'envies ». Les personnes de ton serveur la voient sur ton profil."))
                }
            }
            if (page !in listOf("couleur", "vitrine", "tenues", "favoris") || words.isNotEmpty()) if (list.all { it.second.isEmpty() }) line("rien") { Dim(tr("Aucun objet trouvé. Essaie un autre mot ou une autre rareté."), Modifier.padding(8.dp)) }
        }
    }

    Column {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundButton(Icon.Back, tr("Revenir"), back)
            Txt(tr("Ta flamme"), Modifier.weight(1f).padding(start = 4.dp).semantics { heading() }, Type.head, pal.strong)
        }
        BoxWithConstraints(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            if (maxWidth > maxHeight) Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                stage(Modifier.width(280.dp).fillMaxHeight(), 130.dp)
                choose(Modifier.weight(1f))
            } else {
                val size = if (maxHeight < 560.dp) 100.dp else 150.dp
                Column {
                    stage(Modifier.fillMaxWidth(), size)
                    choose(Modifier.weight(1f))
                }
            }
        }
    }
    if (sorting) Sheet({ sorting = false }) {
        SheetTitle(tr("Filtrer"))
        Choice(listOf(null to tr("Tous"), true to tr("Possédés"), false to tr("Non possédés")), own) { own = it }
        Txt(tr("Rareté"), Modifier.padding(start = 12.dp, top = 14.dp, bottom = 2.dp).semantics { heading() }, Type.tinyBold, pal.dim)
        Item(tr("Toutes les raretés"), onClick = { rarity = null; sorting = false }, after = { if (rarity == null) Glyph(Icon.Check, tint = pal.accentText) })
        closet.rarities.forEachIndexed { i, (name, ink) ->
            Item(td(name), onClick = { rarity = i; sorting = false }, before = { Box(Modifier.size(14.dp).clip(Pill).background(Color(0xff000000 or ink.toLong()))) }, after = { if (rarity == i) Glyph(Icon.Check, tint = pal.accentText) })
        }
    }
    about?.let { c -> AboutSheet(state, c, { giving = it }) { about = null } }
    giving?.let { g -> GiveSheet(state, g, closet) { giving = null } }
}

@Composable
private fun Tile(state: State, c: Cell, key: String, color: Int, closet: Wardrobe, back: Boolean = false, more: (Cell) -> Unit) = Box(
    Modifier.clip(Round).background(if (c.on) pal.hover else pal.panel).then(if (c.on) Modifier.border(2.dp, pal.on, Round) else Modifier)
        .combinedClickable(role = Role.RadioButton, onLongClickLabel = tr("Options"), onLongClick = if (c.kept == null) null else ({ more(c) }), onClick = c.pick).semantics { selected = c.on },
) {
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp, horizontal = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        FlameView(key, color, 78.dp, shape = c.outfit.shape, skin = c.outfit.skin, back = back, whole = true)
        Txt(c.name, Modifier.padding(top = 7.dp), Type.tinyBold, if (c.on) pal.strong else pal.text, lines = 2, align = TextAlign.Center)
        if (c.goods is Goods.Pack) Box(Modifier.padding(top = 3.dp).heightIn(min = 22.dp), Alignment.Center) { if (c.owned) Dim(tr("À toi"), style = Type.tiny) else Price(c.goods, state, Modifier) }
        c.level?.let { closet.rarities.getOrNull(it) }?.let { (name, ink) -> Txt(td(name), style = Type.tiny, color = readable(ink, pal.light), lines = 1) }
    }
    Row(Modifier.align(Alignment.TopStart).padding(6.dp), Arrangement.spacedBy(3.dp)) {
        if (c.kept in state.account.favorites) Glyph(Icon.Heart, size = 15.dp, tint = pal.accentText, label = tr("Dans tes favoris"))
        if (c.goods is Goods.Item && c.kept in state.sparks.owned?.wishes.orEmpty()) Glyph(Icon.Star, size = 15.dp, tint = pal.gold, label = tr("Dans ta liste d'envies"))
    }
    if (c.goods is Goods.Item && !c.owned) Price(c.goods, state, Modifier.align(Alignment.TopEnd).padding(5.dp))
}

/** Ce qu'il reste à payer, ou l'étoile d'un objet de saison. */
@Composable
private fun Price(g: Goods, state: State, modifier: Modifier) = Row(
    modifier.clip(Pill).background(pal.raised).padding(horizontal = 7.dp, vertical = 3.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
) {
    val price = Shop.cost(g, state.sparks.owned)
    if (price == null) Glyph(Icon.Star, size = 15.dp, tint = pal.gold, label = tr("Se gagne pendant sa saison")) else {
        Coin(15.dp)
        Txt("$price", style = Type.tinyBold, color = pal.strong)
    }
}

/** Sous ma flamme : mon solde, ou l'objet touché et comment l'avoir. Toujours là : rien ne bouge quand on essaie. */
@Composable
private fun Till(state: State, goods: Goods?, trying: Boolean, leave: () -> Unit, more: (Goods) -> Unit) {
    val store = LocalStore.current
    val balance = state.balance
    val off = state.account.sparksOff
    val price = goods?.let { Shop.cost(it, state.sparks.owned) }
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp).clip(Big).background(pal.panel).padding(horizontal = 14.dp, vertical = 8.dp)) {
        Row(Modifier.heightIn(min = 48.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            val name = goods?.let(Shop::name).orEmpty()
            if (goods == null && balance != null) Balance(state, 30.dp, Type.label, Modifier.weight(1f)) {
                Dim(if (off) tr("Pour en gagner, réactive les Sparks dans leur page.") else tr("Touche un objet pour l'essayer."), lines = 2)
            } else {
            Coin(30.dp)
            Column(Modifier.weight(1f)) {
                Txt(
                    when {
                        trying && price != null -> tr("{} : {} Sparks", name, price)
                        goods != null -> name
                        else -> "Sparks"
                    }, style = Type.label, color = pal.strong, lines = 1,
                )
                Dim(
                    when {
                        !Shop.live -> tr("Les Sparks arrivent bientôt. En attendant, essaie les objets.")
                        trying && price == null -> tr("Il se gagne pendant sa saison.")
                        goods != null && !trying -> tr("C'est à toi.")
                        off -> tr("Pour en gagner, réactive les Sparks dans leur page.")
                        balance == null -> tr("Je demande ton solde…")
                        !trying -> tr("Touche un objet pour l'essayer.")
                        state.veiled -> veil()
                        price!! > balance -> tr("Il t'en manque {}.", com.zogmate.game.amount((price - balance).toLong()))
                        else -> tr("Tu en as {}.", com.zogmate.game.amount(balance.toLong()))
                    }, lines = 2,
                )
            }
            }
            if (goods != null) RoundButton(Icon.More, tr("Options"), { more(goods) }, back = pal.raised)
            if (trying) RoundButton(Icon.Close, tr("Enlever"), leave, back = pal.raised)
        }
        if (trying && price != null) Button(
            if (goods is Goods.Pack) tr("Débloquer le pack") else tr("Débloquer l'objet"), { store.purse.buy(goods) }, Modifier.fillMaxWidth().padding(top = 6.dp),
            main = true, enabled = balance != null && balance >= price && !state.sparks.busy,
        )
        if (goods != null && !trying) Undo(state, goods)
        SaidLine(state, "buy", "pack", "return", "deal", "wish")
    }
}

/** Garder un objet dans mes favoris, l'ajouter à mes envies, ou l'offrir. */
@Composable
private fun AboutSheet(state: State, c: Cell, give: (Goods) -> Unit, close: () -> Unit) {
    val store = LocalStore.current
    val kept = c.kept ?: return
    val g = c.goods
    val all = state.account.favorites
    val liked = kept in all
    Sheet(close) {
        SheetTitle(c.name)
        Item(if (liked) tr("Retirer de mes favoris") else tr("Ajouter à mes favoris"), icon = Icon.Heart, onClick = {
            val new = if (liked) all - listOf(kept) else (all + listOf(kept)).sortedWith(compareBy({ it[0] }, { it[1] }))
            store.patch { put("favorites", com.zogmate.core.json.encodeToJsonElement(new)) }
            close()
        })
        val wished = kept in state.sparks.owned?.wishes.orEmpty()
        if (g is Goods.Item && state.sparks.wallet?.shop != null && (wished || Shop.cost(g, state.sparks.owned) != null)) Item(
            if (wished) tr("Retirer de ma liste d'envies") else tr("Ajouter à ma liste d'envies"), sub = if (wished) "" else tr("Les personnes de ton serveur la voient sur ton profil."),
            icon = if (wished) Icon.Star else Icon.StarEmpty, enabled = !state.sparks.busy, onClick = { store.purse.wish(g, !wished); close() },
        )
        if (g != null && Shop.cost(g, null) != null && state.sparks.wallet?.sending?.gifts == true) Item(tr("Offrir"), sub = tr("À un ami, ou à quelqu'un de ton serveur"), icon = Icon.People, onClick = { store.purse.hush(); close(); give(g) })
    }
}

/** La vitrine du jour, et quand elle change. */
@Composable
private fun Showcase() = Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
    Txt(tr("Vitrine du jour"), Modifier.semantics { heading() }, Type.label, pal.strong)
    Dim(tr("{} % moins cher aujourd'hui, pour tout le monde. Nouveaux objets dans {}.", 30, span(DAY - com.zogmate.app.seconds() % DAY)))
}

private fun tidy(skin: List<Int>) = skin.dropLastWhile { it == 0 }
private fun wornColor(a: com.zogmate.app.Account) = (a.look.badge ?: a.look.name).takeIf { a.lookSet }
private fun Attire.same(a: com.zogmate.app.Account, worn: Outfit) = color == wornColor(a) && shape == worn.shape && tidy(skin) == tidy(worn.skin)
private fun Store.keepOutfits(all: List<Attire>) = patch { put("outfits", com.zogmate.core.json.encodeToJsonElement(all)) }

/** Garder la tenue que montre ma flamme, sous un nom. */
@Composable
private fun Keep(state: State, worn: Outfit) {
    val store = LocalStore.current
    val a = state.account
    var naming by rememberSaveable { mutableStateOf(false) }
    val known = a.outfits.any { it.same(a, worn) }
    val full = a.outfits.size >= OUTFITS
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Dim(tr("Garde la tenue que montre ta flamme : sa couleur, sa silhouette et tous ses objets. Ensuite, touche-la pour la remettre."))
        Button(tr("Enregistrer cette tenue"), { naming = true }, Modifier.fillMaxWidth(), icon = Icon.Add, enabled = !known && !full)
        if (full) Dim(tr("Tu as déjà {} tenues : supprimes-en une d'abord.", OUTFITS)) else if (known) Dim(tr("Cette tenue est déjà enregistrée."))
    }
    val free = (1..a.outfits.size + 1).map { tr("Tenue {}", it) }.first { n -> a.outfits.none { it.name == n } }
    if (naming) Prompt(tr("Enregistrer cette tenue"), "", tr("Enregistrer"), OUTFIT_NAME, { naming = false }, empty = true, hint = free) { name ->
        store.keepOutfits(a.outfits + Attire(name.ifEmpty { free }, wornColor(a), worn.shape, tidy(worn.skin)))
    }
}

@Composable
private fun OutfitTile(state: State, k: Attire, key: String, worn: Outfit, leave: () -> Unit) {
    val store = LocalStore.current
    val a = state.account
    val on = k.same(a, worn)
    var editing by rememberSaveable { mutableStateOf(false) }
    Box(
        Modifier.clip(Round).background(if (on) pal.hover else pal.panel).then(if (on) Modifier.border(2.dp, pal.on, Round) else Modifier)
            .combinedClickable(role = Role.RadioButton, onLongClickLabel = tr("Modifier la tenue"), onLongClick = { editing = true }) {
                leave()
                if (k.color != wornColor(a)) store.look(Look(name = k.color, badge = k.color, mark = a.look.mark))
                // Un objet rendu depuis ne se porte plus.
                store.wear(k.shape, Shop.earned(k.skin, store.purse::owns))
            }.semantics { selected = on },
    ) {
        Column(Modifier.fillMaxWidth().padding(vertical = 8.dp, horizontal = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            FlameView(key, k.color ?: flameColor(a.nickname, null), 78.dp, shape = k.shape, skin = k.skin, whole = true)
            Txt(k.name, Modifier.padding(top = 7.dp, bottom = 4.dp), Type.tinyBold, if (on) pal.strong else pal.text, lines = 2, align = TextAlign.Center)
        }
        RoundButton(Icon.Edit, tr("Modifier « {} »", k.name), { editing = true }, Modifier.align(Alignment.TopEnd), size = 44.dp, tint = pal.dim)
    }
    if (editing) {
        val all = a.outfits
        val at = all.indexOf(k)
        var name by rememberSaveable { mutableStateOf(k.name) }
        fun change(new: Attire?) {
            if (at >= 0) store.keepOutfits(if (new == null) all - k else all.toMutableList().also { it[at] = new })
            editing = false
        }
        val now = name.trim().ifEmpty { k.name }
        Sheet({ editing = false }) {
            SheetTitle(tr("Modifier la tenue"))
            Box(Modifier.fillMaxWidth().clip(Big).background(pal.rail).padding(10.dp), Alignment.Center) {
                FlameView(key, k.color ?: flameColor(a.nickname, null), 120.dp, shape = k.shape, skin = k.skin, whole = true)
            }
            Spacer(Modifier.size(10.dp))
            Field(name, { name = it }, hint = tr("Nom de la tenue"), limit = OUTFIT_NAME, done = { change(k.copy(name = now)) })
            Spacer(Modifier.size(6.dp))
            Item(
                tr("Remplacer par la tenue affichée"), sub = tr("Elle prendra la couleur, la silhouette et les objets que montre ta flamme en ce moment."), icon = Icon.Refresh, enabled = !on,
                onClick = { change(Attire(now, wornColor(a), worn.shape, tidy(worn.skin))) },
            )
            Item(tr("Supprimer"), icon = Icon.Delete, danger = true, onClick = { change(null) })
            Actions {
                Button(tr("Annuler"), { editing = false })
                Button(tr("Enregistrer"), { change(k.copy(name = now)) }, main = true)
            }
        }
    }
}

/** Sa liste d'envies, sur sa carte : toucher un objet l'offre. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Wishes(title: String, owned: com.zogmate.model.Owned, give: ((Goods) -> Unit)?) {
    val closet = Closet.wardrobe ?: return
    val list = owned.wishes.filter { (f, n) -> SLOTS.getOrNull(f)?.let { closet.level(it, n) } != null }
    if (list.isEmpty()) return
    Txt(title, Modifier.padding(start = 12.dp, top = 12.dp, bottom = 6.dp).semantics { heading() }, Type.tinyBold, pal.dim)
    FlowRow(Modifier.padding(horizontal = 6.dp), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
        for ((f, n) in list) {
            val g = Goods.Item(f, n)
            if (give != null && Shop.cost(g, owned) != null) Button(Shop.name(g), { give(g) }, Modifier.semantics { onClick(tr("Lui offrir cet objet"), null) }, icon = Icon.Heart)
            else Row(Modifier.heightIn(min = 40.dp).clip(Pill).background(pal.raised).padding(horizontal = 14.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Glyph(Icon.Heart, size = 18.dp, tint = pal.dim)
                Txt(Shop.name(g), style = Type.small)
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Colors(state: State) {
    val store = LocalStore.current
    val a = state.account
    val now = (a.look.badge ?: a.look.name).takeIf { a.lookSet }
    fun take(c: Int) = store.look(Look(name = c, badge = c, mark = a.look.mark))
    Column {
        Dim(tr("Sa couleur est aussi celle de ton pseudo."), Modifier.padding(bottom = 8.dp))
        Swatches(COLORS.map { "#%06x".format(it) to it }, now, ::take)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Swatches(colors: List<Pair<String, Int>>, now: Int?, take: (Int) -> Unit) {
    var mixing by remember { mutableStateOf(false) }
    val own = now?.takeIf { n -> colors.none { it.second == n } }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((name, c) in colors + listOfNotNull(own?.let { tr("La tienne") to it })) {
            val on = now == c
            Box(
                Modifier.size(48.dp).clip(Pill).background(if (on) pal.on else Color.Transparent).selectable(on, role = Role.RadioButton) { take(c) }
                    .semantics { contentDescription = name }.padding(4.dp).clip(Pill).background(pal.panel).padding(3.dp).clip(Pill).background(Color(0xff000000 or c.toLong())),
            )
        }
        Button(tr("Autre couleur"), { mixing = true }, icon = Icon.Palette)
    }
    if (mixing) MixSheet(now ?: colors.first().second, { mixing = false }, take)
}

/** Une couleur à soi : sa teinte, sa vivacité et sa clarté. */
@Composable
private fun MixSheet(start: Int, close: () -> Unit, take: (Int) -> Unit) {
    val hsv = remember { FloatArray(3).also { android.graphics.Color.colorToHSV(start or (0xff shl 24), it) } }
    var hue by remember { mutableFloatStateOf(hsv[0]) }
    var vivid by remember { mutableFloatStateOf(hsv[1]) }
    var light by remember { mutableFloatStateOf(hsv[2]) }
    val color = Color.hsv(hue.coerceIn(0f, 360f), vivid, light)
    Sheet(close) {
        SheetTitle(tr("Autre couleur"))
        Box(Modifier.align(Alignment.CenterHorizontally).size(84.dp).clip(Pill).background(color))
        Gauge(tr("Teinte"), hue, 0f..360f, "") { hue = it }
        Gauge(tr("Vivacité"), vivid, 0f..1f, "${(vivid * 100).toInt()} %") { vivid = it }
        Gauge(tr("Clarté"), light, 0f..1f, "${(light * 100).toInt()} %") { light = it }
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Choisir"), { take(color.toArgb() and 0xffffff); close() }, main = true)
        }
    }
}

@Composable
private fun BeardColors(closet: Wardrobe, worn: Outfit, wear: (Outfit) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
    Txt(tr("Couleur de la barbe"), style = Type.label, color = pal.strong)
    val now = worn.beard()
    Swatches(closet.beards.map { (n, c) -> td(n) to c }, now) { wear(worn.beard(it)) }
    if (now != null) Button(tr("Couleur d'origine"), { wear(worn.beard(null)) })
    Spacer(Modifier.size(2.dp))
}

/** À qui offrir cet objet, son prix, et la réponse du registre. */
@Composable
fun GiveSheet(state: State, g: Goods, closet: Wardrobe, who: String = "", close: () -> Unit) {
    val store = LocalStore.current
    val s = state.server
    var to by rememberSaveable { mutableStateOf(who) }
    val done = remember { state.sparks.done }
    fun theirs(id: String) = s?.proofs?.get(id)?.owned
    fun wants(id: String) = g is Goods.Item && listOf(g.family, g.n) in theirs(id)?.wishes.orEmpty()
    // Qui en a envie vient d'abord.
    val people = store.purse.people().sortedBy { !wants(it.first) }
    val price = Shop.cost(g, theirs(to))
    val balance = state.balance
    val wait = waitDays(state)
    val said = state.sparks.said
    if (state.sparks.done > done && said != null && !said.bad) return Sheet(close) {
        SheetTitle(said.text)
        Button(tr("Fermer"), close, Modifier.fillMaxWidth(), main = true)
    }
    Sheet(close) {
        SheetTitle(tr("Offrir « {} »", Shop.name(g)), tr("Tu l'achètes pour quelqu'un d'autre : ce que tu as déjà reste à toi."))
        val known = s?.people?.values?.find { it.identity == to }
        val base = if (known != null) Outfit(s.shapes[to] ?: 0, s.skins[to].orEmpty()) else Outfit(state.account.shape, state.account.skin)
        val key = known?.identity ?: state.me.identity
        val o = if (g is Goods.Item && g.family >= SLOTS.size) base else base.trying(g, key, closet)
        Box(Modifier.fillMaxWidth().clip(Big).background(pal.rail).padding(10.dp), Alignment.Center) {
            FlameView(key, if (known != null) s!!.colorOf(to, known.nickname) else myColor(state.account), 120.dp, shape = o.shape, skin = o.skin)
        }
        if (people.isEmpty()) Item(tr("Personne à qui l'offrir"), sub = tr("Ajoute un ami, ou rejoins un serveur."), icon = Icon.People)
        else PeoplePick(state, people, to, { Shop.cost(g, theirs(it)) == null }, ::wants) { to = it }
        Row(Modifier.padding(horizontal = 8.dp, vertical = 10.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Coin(28.dp)
            Column {
                val full = price ?: Shop.cost(g, null) ?: 0
                // Un pack coûte moins à qui en a déjà une partie : le registre le sait.
                Txt(if (g is Goods.Pack && theirs(to) == null) tr("{} Sparks au plus", full) else tr("{} Sparks", full), style = Type.label, color = pal.strong)
                Dim(
                    when {
                        wait > 0 -> tr("Possible une semaine après ton arrivée : encore {} j", wait)
                        price == null -> tr("Cette personne l'a déjà.")
                        balance == null -> tr("Je demande ton solde…")
                        state.veiled -> veil()
                        balance < price -> tr("Il t'en manque {}.", price - balance)
                        else -> tr("Tu en as {}.", balance)
                    },
                )
            }
        }
        SaidLine(state, "gift", "gift_pack", "deal")
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Offrir"), { store.purse.give(to, g) }, icon = Icon.Heart, main = true, enabled = to.isNotEmpty() && price != null && balance != null && balance >= price && wait == 0L && !state.sparks.busy)
        }
    }
}

/** Choisir une personne : mes amis, puis celles du serveur. */
@Composable
fun PeoplePick(state: State, people: List<Pair<String, String>>, chosen: String, has: (String) -> Boolean = { false }, wants: (String) -> Boolean = { false }, pick: (String) -> Unit) {
    var all by rememberSaveable { mutableStateOf(false) }
    val list = if (all || people.size <= 6) people else people.take(5)
    Column(Modifier.widthIn(max = 560.dp)) {
        for ((id, name) in list) {
            val taken = has(id)
            Item(
                name, sub = if (taken) tr("L'a déjà") else "#${com.zogmate.app.tagOf(id)}" + if (wants(id)) " · " + tr("en a envie") else "", enabled = !taken, onClick = { pick(id) }, before = { NamedFlame(state.server, id, name, 40.dp) },
                after = { if (id == chosen) Glyph(Icon.Check, tint = pal.accentText, label = tr("Choisi")) },
            )
        }
        if (list.size < people.size) Button(tr("Voir les {} personnes", people.size), { all = true }, Modifier.align(Alignment.CenterHorizontally), icon = Icon.More)
    }
}

/** Le texte sous un titre centré, dans une carte. */
@Composable
fun Centered(text: String) = Dim(text, Modifier.fillMaxWidth().padding(8.dp), align = TextAlign.Center)
