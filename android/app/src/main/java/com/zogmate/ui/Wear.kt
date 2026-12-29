package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.app.balance
import com.zogmate.app.veil
import com.zogmate.app.veiled
import com.zogmate.flame.Closet
import com.zogmate.flame.FACE_NAMES
import com.zogmate.flame.FlameView
import com.zogmate.flame.SHAPE_NAMES
import com.zogmate.flame.SLOTS
import com.zogmate.flame.Wardrobe
import com.zogmate.flame.flameForm
import com.zogmate.model.Goods
import com.zogmate.model.Look
import com.zogmate.model.Shop
import com.zogmate.model.td
import com.zogmate.model.tr
import java.text.Normalizer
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
private const val BEARD_COLOR = 10

/** Un visage d'avant se défait en éléments séparés dès qu'on touche à l'un d'eux. */
private fun Outfit.separated(key: String, closet: Wardrobe): Outfit {
    val parts = closet.faceParts(flameForm(key, shape, skin, null).face)
    var o = copy(shape = (shape and 15) or (1 shl 4))
    for ((slot, n) in listOf(EYES, MOUTH, TRIM).zip(parts)) if (n != 0 && o.worn(slot) == 0) o = o.with(slot, n)
    return o
}

/** Un pack laisse mes mèches, la couleur de ma barbe, et mes yeux et ma bouche s'il n'en a pas. */
private fun Outfit.packed(pack: Int): Outfit {
    var o = copy(skin = Shop.packs[pack - 1].second)
    for (slot in listOf(EYES, MOUTH, LOCKS, CUT, BEARD_COLOR, BEARD_COLOR + 1, BEARD_COLOR + 2)) if (worn(slot) != 0 && o.worn(slot) == 0) o = o.with(slot, worn(slot))
    return o
}

/** Cette tenue avec cet objet, ou ce pack. */
fun Outfit.trying(g: Goods, key: String, closet: Wardrobe): Outfit = when (g) {
    is Goods.Pack -> packed(g.n)
    is Goods.Item -> (if (g.family == EYES || g.family == MOUTH || g.family == TRIM) separated(key, closet) else this).with(g.family, g.n)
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
    SLOTS.forEachIndexed { slot, name -> if (Random.nextInt(8) < 3) closet.offered(name).filter { mine(slot, it) }.randomOrNull()?.let { o = o.with(slot, it) } }
    return if (o.worn(BEARD) != 0 && Random.nextBoolean()) o.beard(closet.beards.random().second) else o
}

private val PAGES = listOf("couleur", "packs", "meches", "matiere", "yeux", "bouche", "lunettes", "tete", "barbe", "parure", "outil")

@Composable
private fun pageName(page: String) = when (page) {
    "couleur" -> tr("Couleur")
    "packs" -> tr("Packs")
    "meches" -> tr("Mèches")
    "matiere" -> tr("Matière")
    "yeux" -> tr("Yeux")
    "bouche" -> tr("Bouche")
    "lunettes" -> tr("Lunettes")
    "tete" -> tr("Chapeau")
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
private class Cell(val name: String, val outfit: Outfit, val on: Boolean, val goods: Goods? = null, val level: Int? = null, val owned: Boolean = true, val pick: () -> Unit)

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
    val owned = state.sparks.owned
    fun mine(g: Goods) = when (g) {
        is Goods.Item -> store.purse.owns(g.family, g.n)
        is Goods.Pack -> Shop.inside(g.n).all { (f, n) -> store.purse.owns(f, n) }
    }
    val trying = goods?.takeIf { !mine(it) }
    val shown = trying?.let { worn.trying(it, key, closet) } ?: worn
    fun wear(o: Outfit) = store.wear(o.shape, o.skin)
    fun touch(g: Goods) {
        goods = g
        store.purse.hush()
        if (mine(g)) wear(worn.trying(g, key, closet))
    }
    BackHandler(trying != null) { goods = null }
    // Acheté à l'instant : c'est à moi, et ça se porte.
    val before = remember { mutableStateOf<Goods?>(null) }
    androidx.compose.runtime.SideEffect {
        val was = before.value
        if (was != null && goods == was && mine(was)) wear(worn.trying(was, key, closet))
        before.value = goods?.takeIf { !mine(it) }
    }

    fun item(slot: Int, n: Int): Cell {
        val g = Goods.Item(slot, n)
        val o = worn.trying(g, key, closet)
        return Cell(Shop.name(g), o, if (trying != null) trying == g else worn.trying(Goods.Item(slot, worn.worn(slot)), key, closet).worn(slot) == n, g, closet.level(SLOTS[slot], n), mine(g)) { touch(g) }
    }
    fun nothing(slot: Int, name: String) = Cell(name, worn.with(slot, 0), trying == null && worn.worn(slot) == 0) { goods = null; wear(worn.with(slot, 0)) }
    fun cells(page: String, sought: Boolean): List<Cell> = when (page) {
        "couleur" -> emptyList()
        "packs" -> Shop.packs.indices.map { i ->
            val g = Goods.Pack(i + 1)
            Cell(Shop.name(g), worn.trying(g, key, closet), if (trying != null) trying == g else worn.trying(g, key, closet) == worn, g, null, mine(g)) { touch(g) }
        }
        "meches" -> {
            val cut = worn.worn(CUT)
            SHAPE_NAMES.indices.map { i ->
                val o = Outfit((i + 1) or (a.shape and 0xf0), worn.with(CUT, 0).skin)
                Cell(tr(SHAPE_NAMES[i]), o, cut == 0 && a.shape and 15 == i + 1) { goods = null; wear(o) }
            } + closet.offered("coupe").map { item(CUT, it) } + (if (sought) emptyList() else listOf(nothing(LOCKS, tr("Naturel")))) + closet.offered("meches").map { item(LOCKS, it) }
        }
        else -> {
            val slot = SLOTS.indexOf(page)
            // Une flamme a toujours des yeux et une bouche.
            val none = if (sought || rarity != null || slot == EYES || slot == MOUTH) emptyList() else listOf(nothing(slot, if (slot == MATTER) tr("Unie") else tr("Rien")))
            none + closet.offered(page).map { item(slot, it) }
        }
    }
    val words = plain(query).split(' ').filter { it.isNotBlank() }
    val list: List<Pair<String, List<Cell>>> = (if (words.isEmpty()) listOf(page) else PAGES).map { p ->
        val family = pageName(p)
        p to cells(p, words.isNotEmpty()).filter { c ->
            (rarity == null || c.level == rarity || (words.isEmpty() && (p == "packs" || p == "meches"))) &&
                words.all { w -> plain("${c.name} $family ${c.level?.let { closet.rarities.getOrNull(it) }?.first?.let(::td) ?: ""}").contains(w) }
        }
    }

    @Composable
    fun stage(modifier: Modifier, size: Dp) = Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.fillMaxWidth().clip(Big).background(pal.panel).padding(8.dp), Alignment.Center) {
            FlameView(key, color, size, shape = shown.shape, skin = shown.skin)
            Row(Modifier.align(Alignment.TopEnd)) {
                RoundButton(Icon.Refresh, tr("Au hasard"), { goods = null; wear(surprise(closet) { s, n -> store.purse.owns(s, n) }) })
                RoundButton(Icon.Undo, tr("Tout enlever"), { goods = null; wear(Outfit(0, emptyList())) })
            }
        }
        Till(state, goods, trying != null, { goods = null }) { giving = it }
    }

    @Composable
    fun choose(modifier: Modifier) = Column(modifier) {
        Row(Modifier.padding(bottom = 6.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Field(query, { query = it }, Modifier.weight(1f), tr("Chercher un objet"), Icon.Search, back = pal.panel, trailing = if (query.isEmpty()) null else ({ RoundButton(Icon.Close, tr("Effacer"), { query = "" }) }))
            RoundButton(Icon.Tune, tr("Rareté"), { sorting = true }, back = if (rarity != null) pal.on else pal.panel, tint = if (rarity != null) pal.onInk else pal.text)
        }
        LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(PAGES.size, { PAGES[it] }) { i ->
                val on = PAGES[i] == page && words.isEmpty()
                Box(
                    Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.Tab) { page = PAGES[i]; query = ""; goods = null }
                        .heightIn(min = 44.dp).padding(horizontal = 16.dp), Alignment.Center,
                ) { Txt(pageName(PAGES[i]), style = Type.tinyBold, color = if (on) pal.onInk else pal.text) }
            }
        }
        LazyVerticalGrid(
            GridCells.Adaptive(100.dp), Modifier.fillMaxSize().padding(top = 8.dp), contentPadding = PaddingValues(bottom = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            fun line(key: String, content: @Composable () -> Unit) = item(key, { GridItemSpan(maxLineSpan) }) { content() }
            if (words.isEmpty()) when (page) {
                "couleur" -> line("couleurs") { Colors(state) }
                "packs" -> line("note") { Dim(tr("Une tenue entière, {} % moins chère que ses objets un par un. Ta silhouette ne change pas.", 30)) }
                "matiere" -> line("note") { Dim(tr("Une matière remplace la couleur de ta flamme. Cette couleur reste celle de ton pseudo.")) }
                "barbe" -> line("note") { BeardColors(closet, worn) { wear(it) } }
            }
            for ((family, cells) in list) if (cells.isNotEmpty()) {
                if (words.isNotEmpty()) line("titre-$family") { Txt(pageName(family), Modifier.padding(top = 6.dp).semantics { heading() }, Type.label, pal.strong) }
                items(cells.size, { "$family-$it" }) { i -> Tile(state, cells[i], key, color, closet) }
            }
            if (page != "couleur" || words.isNotEmpty()) if (list.all { it.second.isEmpty() }) line("rien") { Dim(tr("Aucun objet trouvé. Essaie un autre mot ou une autre rareté."), Modifier.padding(8.dp)) }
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
        SheetTitle(tr("Rareté"))
        Item(tr("Toutes les raretés"), onClick = { rarity = null; sorting = false }, after = { if (rarity == null) Glyph(Icon.Check, tint = pal.accentText) })
        closet.rarities.forEachIndexed { i, (name, ink) ->
            Item(td(name), onClick = { rarity = i; sorting = false }, before = { Box(Modifier.size(14.dp).clip(Pill).background(Color(0xff000000 or ink.toLong()))) }, after = { if (rarity == i) Glyph(Icon.Check, tint = pal.accentText) })
        }
    }
    giving?.let { g -> GiveSheet(state, g, closet) { giving = null } }
}

@Composable
private fun Tile(state: State, c: Cell, key: String, color: Int, closet: Wardrobe) = Box(
    Modifier.clip(Round).background(if (c.on) pal.hover else pal.panel).then(if (c.on) Modifier.border(2.dp, pal.on, Round) else Modifier)
        .selectable(c.on, role = Role.RadioButton, onClick = c.pick),
) {
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp, horizontal = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        FlameView(key, color, 78.dp, shape = c.outfit.shape, skin = c.outfit.skin)
        Txt(c.name, Modifier.padding(top = 7.dp), Type.tinyBold, if (c.on) pal.strong else pal.text, lines = 2, align = TextAlign.Center)
        if (c.goods is Goods.Pack) Box(Modifier.padding(top = 3.dp).heightIn(min = 22.dp), Alignment.Center) { if (c.owned) Dim(tr("À toi"), style = Type.tiny) else Price(c.goods, state, Modifier) }
        c.level?.let { closet.rarities.getOrNull(it) }?.let { (name, ink) -> Txt(td(name), style = Type.tiny, color = readable(ink, pal.light), lines = 1) }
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
private fun Till(state: State, goods: Goods?, trying: Boolean, leave: () -> Unit, give: (Goods) -> Unit) {
    val store = LocalStore.current
    val balance = state.balance
    val off = state.account.sparksOff
    val price = goods?.let { Shop.cost(it, state.sparks.owned) }
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp).clip(Big).background(pal.panel).padding(horizontal = 14.dp, vertical = 8.dp)) {
        Row(Modifier.heightIn(min = 48.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Coin(30.dp)
            Column(Modifier.weight(1f)) {
                val name = goods?.let(Shop::name).orEmpty()
                Txt(
                    when {
                        trying && price != null -> tr("{} : {} Sparks", name, price)
                        goods != null -> name
                        balance != null && !state.veiled -> tr("{} Sparks", com.zogmate.game.amount(balance.toLong()))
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
            if (goods != null && Shop.cost(goods, null) != null && state.sparks.wallet?.sending?.gifts == true) RoundButton(Icon.Heart, tr("Offrir"), { store.purse.hush(); give(goods) }, back = pal.raised)
            if (trying) RoundButton(Icon.Close, tr("Enlever"), leave, back = pal.raised)
        }
        if (trying && price != null) Button(
            if (goods is Goods.Pack) tr("Débloquer le pack") else tr("Débloquer l'objet"), { store.purse.buy(goods) }, Modifier.fillMaxWidth().padding(top = 6.dp),
            main = true, enabled = balance != null && balance >= price && !state.sparks.busy,
        )
        SaidLine(state, "buy", "pack")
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
fun GiveSheet(state: State, g: Goods, closet: Wardrobe, close: () -> Unit) {
    val store = LocalStore.current
    val s = state.server
    var to by rememberSaveable { mutableStateOf("") }
    val done = remember { state.sparks.done }
    val people = store.purse.people()
    fun theirs(id: String) = s?.proofs?.get(id)?.owned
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
        else PeoplePick(state, people, to, { Shop.cost(g, theirs(it)) == null }) { to = it }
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
        SaidLine(state, "gift", "gift_pack")
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Offrir"), { store.purse.give(to, g) }, icon = Icon.Heart, main = true, enabled = to.isNotEmpty() && price != null && balance != null && balance >= price && wait == 0L && !state.sparks.busy)
        }
    }
}

/** Choisir une personne : mes amis, puis celles du serveur. */
@Composable
fun PeoplePick(state: State, people: List<Pair<String, String>>, chosen: String, has: (String) -> Boolean = { false }, pick: (String) -> Unit) {
    var all by rememberSaveable { mutableStateOf(false) }
    val list = if (all || people.size <= 6) people else people.take(5)
    Column(Modifier.widthIn(max = 560.dp)) {
        for ((id, name) in list) {
            val taken = has(id)
            Item(
                name, sub = if (taken) tr("L'a déjà") else "#${com.zogmate.app.tagOf(id)}", enabled = !taken, onClick = { pick(id) }, before = { NamedFlame(state.server, id, name, 40.dp) },
                after = { if (id == chosen) Glyph(Icon.Check, tint = pal.accentText, label = tr("Choisi")) },
            )
        }
        if (list.size < people.size) Button(tr("Voir les {} personnes", people.size), { all = true }, Modifier.align(Alignment.CenterHorizontally), icon = Icon.More)
    }
}

/** Le texte sous un titre centré, dans une carte. */
@Composable
fun Centered(text: String) = Dim(text, Modifier.fillMaxWidth().padding(8.dp), align = TextAlign.Center)
