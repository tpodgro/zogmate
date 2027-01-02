package com.zogmate.ui

import android.graphics.Bitmap
import android.graphics.Rect
import android.graphics.RectF
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush as Shade
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.flame.P
import com.zogmate.game.Kind
import com.zogmate.game.Play
import com.zogmate.game.Table
import com.zogmate.game.WolfPhase
import com.zogmate.game.WolfRole
import com.zogmate.game.WolvesView
import com.zogmate.game.turnLabel
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.double
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive

val WolfRole.title get() = when (this) {
    WolfRole.Villager -> tr("Villageois")
    WolfRole.Wolf -> tr("Loup-garou")
    WolfRole.Seer -> tr("Voyante")
    WolfRole.Witch -> tr("Sorcière")
    WolfRole.Hunter -> tr("Chasseur")
    WolfRole.Cupid -> tr("Cupidon")
    WolfRole.Girl -> tr("Petite fille")
}
private val WolfRole.you get() = when (this) {
    WolfRole.Villager -> tr("Tu es Villageois")
    WolfRole.Wolf -> tr("Tu es Loup-garou")
    WolfRole.Seer -> tr("Tu es la Voyante")
    WolfRole.Witch -> tr("Tu es la Sorcière")
    WolfRole.Hunter -> tr("Tu es le Chasseur")
    WolfRole.Cupid -> tr("Tu es Cupidon")
    WolfRole.Girl -> tr("Tu es la Petite fille")
}
private val WolfRole.hint get() = when (this) {
    WolfRole.Villager -> tr("Tu dors la nuit. Le jour, écoute bien et démasque les Loups-garous.")
    WolfRole.Wolf -> tr("Chaque nuit, dévore quelqu'un avec ta meute. Le jour, fais semblant de rien.")
    WolfRole.Seer -> tr("Chaque nuit, tu découvres la carte de quelqu'un.")
    WolfRole.Witch -> tr("Tu as deux potions, une seule fois chacune : l'une sauve, l'autre tue.")
    WolfRole.Hunter -> tr("Si tu meurs, tu emportes quelqu'un avec toi.")
    WolfRole.Cupid -> tr("La première nuit, tu unis deux amoureux. Si l'un meurt, l'autre aussi.")
    WolfRole.Girl -> tr("Tu peux entrouvrir les yeux pendant que les Loups-garous choisissent.")
}
private val SPECIAL = linkedMapOf(WolfRole.Seer to "seer", WolfRole.Witch to "witch", WolfRole.Hunter to "hunter", WolfRole.Cupid to "cupid", WolfRole.Girl to "girl")

private fun call(phase: WolfPhase) = when (phase) {
    WolfPhase.Cupid -> tr("Cupidon se réveille")
    WolfPhase.Lovers -> tr("Les amoureux se reconnaissent")
    WolfPhase.Seer -> tr("La Voyante se réveille")
    WolfPhase.Wolves -> tr("Les Loups-garous se réveillent")
    WolfPhase.Witch -> tr("La Sorcière se réveille")
    else -> tr("Le village dort")
}

/** Qui joue quoi, comme `wolves_for` et `cast` de `wolves.rs`. */
class Cast(val wolves: Int, val kept: List<WolfRole>, val plain: Int, val count: Int)

fun wolvesFor(asked: Int, n: Int) = (asked.takeIf { it > 0 } ?: if (n >= 16) 4 else if (n >= 12) 3 else if (n >= 7) 2 else 1).coerceIn(1, maxOf(1, (n - 1) / 3))
fun villageCast(t: Table, n: Int): Cast {
    val wolves = wolvesFor(t.number("wolves"), n)
    val kept = SPECIAL.filter { t.flag(it.value) }.keys.take(maxOf(0, n - wolves - 1))
    return Cast(wolves, kept, n - wolves - kept.size, n)
}
fun castText(c: Cast) = tr("À {} joueurs : {}", c.count, (listOf(tr("{} × Loup-garou", c.wolves)) + c.kept.map { it.title } + tr("{} × Villageois", c.plain)).joinToString(", "))

// --- Les cartes et les visages ------------------------------------------------------------------------

@Composable
private fun Cut(image: String, col: Int, row: Int, cols: Int, rows: Int, modifier: Modifier) {
    val art = gameImage(image)
    val pen = remember { android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG) }
    Canvas(modifier) {
        val b = art ?: return@Canvas
        val w = b.width / cols
        val h = b.height / rows
        drawContext.canvas.nativeCanvas.drawBitmap(b, Rect(col * w, row * h, (col + 1) * w, (row + 1) * h), RectF(0f, 0f, size.width, size.height), pen)
    }
}

@Composable
private fun RoleCard(role: WolfRole?, modifier: Modifier) {
    val n = role?.ordinal ?: WolfRole.entries.size
    Cut("village-roles", n % 4, n / 4, 4, 2, modifier.aspectRatio(0.7f, matchHeightConstraintsFirst = true).clip(RoundedCornerShape(8)).semantics { if (role != null) contentDescription = role.title })
}

@Composable
private fun RoleFace(role: WolfRole, size: Dp, modifier: Modifier = Modifier) =
    Cut("village-tetes", role.ordinal, 0, WolfRole.entries.size, 1, modifier.size(size).semantics { contentDescription = role.title })

/** Une grande carte, qui se retourne la première fois qu'on la voit. */
@Composable
private fun BigCard(role: WolfRole, calm: Boolean, modifier: Modifier) {
    val turn = remember(role) { Animatable(if (calm) 0f else 180f) }
    LaunchedEffect(role) { turn.animateTo(0f, tween(1100, 250, CubicBezierEasing(0.3f, 0.1f, 0.2f, 1f))) }
    Box(modifier.aspectRatio(0.7f, matchHeightConstraintsFirst = true).graphicsLayer { rotationY = turn.value; cameraDistance = 14 * density }) {
        if (turn.value > 90f) RoleCard(null, Modifier.fillMaxSize().graphicsLayer { rotationY = 180f })
        else {
            RoleCard(role, Modifier.fillMaxSize())
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val high = maxHeight
                Box(Modifier.padding(top = high * 0.832f).fillMaxWidth().height(high * 0.09f), Alignment.Center) {
                    val sp = with(LocalDensity.current) { (high * 0.056f).toSp() }
                    Txt(role.title, style = titleOf(Kind.Wolves, Type.head).copy(fontSize = sp, lineHeight = sp), color = Color(0xffffe2a0), lines = 1)
                }
            }
        }
    }
}

// --- L'écran ----------------------------------------------------------------------------------------------

private val Night = Color(0xff08081a)
private val Gold = Color(0xffffd98a)
private val Bad = Color(0xffff8b84)
private val Love = Color(0xffff8fab)

@Composable
private fun shadowed(base: androidx.compose.ui.text.TextStyle) = base.copy(shadow = Shadow(Night, androidx.compose.ui.geometry.Offset(0f, 3f), 14f))

@Composable
private fun Heading(text: String, color: Color = Color(0xfffff3d6), big: Boolean = false) = Txt(
    text, Modifier.semantics { heading(); liveRegion = LiveRegionMode.Polite },
    shadowed(titleOf(Kind.Wolves, Type.title)).let { if (big) it.copy(fontSize = it.fontSize * 1.2f, lineHeight = it.lineHeight * 1.2f) else it }, color, align = TextAlign.Center,
)

@Composable
private fun Below(text: String) = Txt(text, style = shadowed(Type.small), color = Color.White, align = TextAlign.Center)

@Composable
fun Village(state: State, p: Play, t: Table, v: WolvesView) {
    val calm = calm(state)
    val day = !(v.phase.night || (v.phase == WolfPhase.Over && v.ending != "Village" && v.ending != "Lovers"))
    val red = v.phase == WolfPhase.Wolves || (v.phase == WolfPhase.Over && v.ending == "Wolves")
    val art: Map<String, Bitmap?> = VILLAGE_ART.associateWith { gameImage("village-$it") }
    val plan = gamePlan("village")
    val sky = remember(plan) {
        fun at(o: JsonElement) = o.jsonArray.let { P(it[0].jsonPrimitive.double, it[1].jsonPrimitive.double) }
        Sky(plan?.get("fumees")?.jsonArray?.map(::at).orEmpty(), plan?.get("feu")?.let(::at))
    }
    val clock = gameClock(calm, 24)
    Box(Modifier.fillMaxSize()) {
        Canvas(Modifier.fillMaxSize()) { inDp { c, w, h -> sky.paint(c, w, h, clock.value, day, red, calm) { art[it] } } }
        when (v.phase) {
            WolfPhase.Roles -> Roles(t, v, calm)
            WolfPhase.Over -> End(state, p, t, v)
            else -> Act(state, t, v, calm)
        }
    }
}

@Composable
private fun Page(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxSize().padding(horizontal = 12.dp, vertical = 14.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally, content,
)

@Composable
private fun Roles(t: Table, v: WolvesView, calm: Boolean) = Page {
    val games = LocalStore.current.games
    val role = v.role
    if (t.me == null || role == null) {
        Heading(tr("La nuit tombe sur le village"), big = true)
        Below(tr("Chacun découvre son rôle."))
        Box(Modifier.weight(1f).padding(vertical = 10.dp), Alignment.Center) { BigCard(WolfRole.Villager, calm, Modifier.heightIn(max = 460.dp)) }
        return@Page
    }
    Heading(role.you, if (role == WolfRole.Wolf) Bad else Gold, true)
    Box(Modifier.weight(1f).padding(vertical = 10.dp), Alignment.Center) { BigCard(role, calm, Modifier.heightIn(max = 460.dp)) }
    Note(role.hint)
    val pack = v.known.filter { it.value == WolfRole.Wolf && it.key != t.me }.keys
    if (pack.isNotEmpty()) Below(tr("Ta meute : {}", pack.joinToString(", ") { t.name(it) }))
    if (v.may) Wood(tr("J'ai lu ma carte")) { games.village("Ready") } else Below(tr("On attend que tout le monde ait lu la sienne."))
}

@Composable
private fun Note(text: String) = Box(
    Modifier.widthIn(max = 560.dp).clip(RoundedCornerShape(12.dp)).background(Shade.verticalGradient(listOf(Color(0xeb261e4a), Color(0xf0120e2a))))
        .border(1.dp, Gold.copy(alpha = 0.4f), RoundedCornerShape(12.dp)).padding(horizontal = 18.dp, vertical = 9.dp),
) { Txt(text, style = Type.small, color = Color.White, align = TextAlign.Center) }

/** Les boutons du village : le doré décide, les autres sont de nuit. */
@Composable
private fun Wood(text: String, main: Boolean = true, on: Boolean = true, go: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    val colors = if (!on) listOf(Color(0xe63a325c), Color(0xeb221c3e)) else if (main) listOf(Color(0xffffe39a), Color(0xfff6b440), Color(0xffdd8a26)) else listOf(Color(0xf2423674), Color(0xf7201944))
    Box(
        Modifier.clip(shape).background(Shade.verticalGradient(colors)).border(1.5.dp, if (main && on) Color(0xffa8611a) else Gold.copy(alpha = if (on) 0.5f else 0.22f), shape)
            .clickable(on, role = Role.Button, onClick = go).heightIn(min = 48.dp).padding(horizontal = 20.dp, vertical = 8.dp), Alignment.Center,
    ) { Txt(text, style = titleOf(Kind.Wolves, Type.label), color = if (!on) Color(0xb3ffe9bd) else if (main) Color(0xff3a1c06) else Color(0xffffe9bd), align = TextAlign.Center) }
}

private class Go(val label: String, val main: Boolean = true, val on: Boolean = true, val does: () -> Unit)

/** Ce qui se joue : un titre, une aide, qui l'on peut choisir et les boutons. */
private class Scene(
    val title: String, val sub: String = "", val count: Int = 0, val can: (Int) -> Boolean = { true }, val row: List<Go> = emptyList(),
    val only: List<Int>? = null, val card: WolfRole? = null, val now: ((Int) -> Unit)? = null, val on: (Int) -> Boolean = { false },
    val hot: Int? = null, val votes: Boolean = false, val ready: Boolean = false, val call: String = "",
)

private fun one(i: Int?): JsonElement = i?.let { JsonPrimitive(it) } ?: JsonNull

private fun scene(t: Table, v: WolvesView, picks: List<Int>, send: (String, JsonElement?) -> Unit): Scene {
    val me = t.me
    val a = picks.getOrNull(0)
    val b = picks.getOrNull(1)
    val name = { i: Int? -> t.name(i) }
    val out = me == null || (me in v.dead && v.acting != me)
    val mine = v.acting != null && v.acting == me
    val watch = if (me == null) tr("Tu regardes cette partie.") else if (out) tr("Tu es mort : tu vois tout, mais tu ne joues plus.") else ""
    fun pick(what: String, label: (String) -> String) = Go(if (a == null) tr("Choisis quelqu'un") else label(name(a)), on = a != null) { send(what, one(a)) }
    val others = { i: Int -> i != me }
    when (v.phase) {
        WolfPhase.Cupid -> if (v.may) return Scene(
            tr("Cupidon, choisis deux amoureux"), tr("Si l'un meurt, l'autre aussi. Tu peux te choisir."), 2,
            row = listOf(Go(if (b == null) tr("Choisis deux personnes") else tr("Unir {} et {}", name(a), name(b)), on = b != null) { send("Pair", JsonArray(listOf(one(a), one(b)))) }),
        )
        WolfPhase.Lovers -> if (!out && v.lovers?.contains(me) == true) return Scene(
            tr("Vous êtes amoureux, {} et toi", name(v.lovers.find { it != me })), tr("Si l'un de vous meurt, l'autre aussi. Vous êtes seuls à vous entendre."), only = v.lovers,
        )
        WolfPhase.Seer -> {
            if (v.shown != null) return Scene("${name(v.shown)} : ${v.known[v.shown]?.title}", tr("Garde-le pour toi, ou pas."), card = v.known[v.shown])
            if (v.may) return Scene(tr("Voyante, quelle carte veux-tu voir ?"), tr("Toi seul la verras."), 1, { it != me && it !in v.known }, listOf(pick("See") { tr("Voir la carte de {}", it) }))
        }
        WolfPhase.Wolves -> {
            if (!out && v.role == WolfRole.Wolf) return Scene(
                tr("Loups-garous, choisissez votre victime"),
                if (v.known.count { it.value == WolfRole.Wolf && it.key !in v.dead } > 1) tr("Mettez-vous d'accord : vous êtes seuls à vous entendre.") else tr("Tu peux changer d'avis jusqu'au dernier moment."),
                can = { v.known[it] != WolfRole.Wolf }, now = { send("Mark", one(it)) }, on = { i -> v.marks.any { it[0] == me && it[1] == i } },
            )
            if (!out && v.role == WolfRole.Girl) {
                val seen = v.glimpse?.takeIf { it != JsonNull }
                val wolf = (seen as? JsonObject)?.get("Wolf")?.jsonPrimitive?.intOrNull
                if (wolf != null) return Scene(tr("Tu as reconnu {}", name(wolf)), tr("Loup-garou ! Referme vite les yeux."), only = listOf(wolf))
                if (seen != null) {
                    val caught = (seen as? JsonPrimitive)?.contentOrNull == "Caught"
                    return Scene(if (caught) tr("Les Loups-garous t'ont vue !") else tr("Il fait trop noir, tu n'as rien vu"), if (caught) tr("Ils savent maintenant qui tu es.") else tr("Tu refermes les yeux."), card = WolfRole.Girl)
                }
                return Scene(tr("Les Loups-garous se réveillent"), tr("Une chance sur trois d'en reconnaître un, une sur six qu'ils te voient."), card = WolfRole.Girl, row = listOf(Go(tr("Entrouvrir les yeux")) { send("Spy", null) }))
            }
        }
        WolfPhase.Witch -> if (v.may) {
            val row = mutableListOf<Go>()
            if (v.heal && v.victim != null) row += Go(tr("Sauver {}", name(v.victim))) { send("Heal", null) }
            if (v.poison) row += Go(if (a == null) tr("Empoisonner…") else tr("Empoisonner {}", name(a)), false, a != null) { send("Poison", one(a)) }
            row += Go(tr("Me rendormir"), false) { send("Sleep", null) }
            return Scene(
                if (v.healed) tr("{} est hors de danger", name(v.victim)) else if (v.victim != null) tr("Cette nuit, les Loups-garous dévorent {}", name(v.victim))
                else if (v.heal) tr("Cette nuit, personne n'est attaqué") else tr("Sorcière, il te reste une potion"),
                if (v.poison) tr("Touche quelqu'un pour l'empoisonner, ou rendors-toi.") else tr("Chaque potion ne sert qu'une fois."),
                if (v.poison) 1 else 0, others, row, hot = if (v.healed) null else v.victim,
            )
        }
        WolfPhase.News -> {
            val lines = v.news.map { (i, fate) ->
                when (fate) {
                    "Night" -> tr("{} n'a pas passé la nuit", name(i))
                    "Vote" -> tr("Le village élimine {}", name(i))
                    "Shot" -> tr("Le Chasseur emporte {}", name(i))
                    "Grief" -> tr("{} meurt de chagrin", name(i))
                    else -> tr("{} a quitté le village", name(i))
                }
            }
            return Scene(
                if (lines.isEmpty()) tr("Personne n'est mort cette nuit") else lines.joinToString(". "), watch.ifEmpty { if (lines.isEmpty()) tr("Le village se réveille au complet.") else "" },
                only = v.news.map { it.first }, card = if (lines.isEmpty()) WolfRole.Villager else null,
            )
        }
        WolfPhase.Election -> return Scene(
            tr("Élisez votre maire"), watch.ifEmpty { if (v.may) tr("Sa voix comptera double à chaque vote.") else tr("Tu as voté. On attend les autres.") }, if (v.may) 1 else 0,
            row = if (v.may) listOf(pick("Vote") { tr("Voter pour {}", it) }, Go(tr("Voter blanc"), false) { send("Vote", JsonNull) }) else emptyList(),
        )
        WolfPhase.Elected -> return Scene(tr("{} devient maire", name(v.mayor)), tr("Sa voix compte double."), only = listOfNotNull(v.mayor), votes = v.ballots.isNotEmpty())
        WolfPhase.Debate -> {
            val alive = t.seats.withIndex().count { (i, s) -> i !in v.dead && s.here }
            return Scene(
                tr("Le village débat"), watch.ifEmpty { if (v.may) tr("Qui est Loup-garou ? Parlez-en, puis passez au vote.") else tr("On vote dès que plus de la moitié du village est prête.") },
                row = if (v.may) listOf(Go(tr("Passer au vote ({} sur {})", v.voted.size, alive)) { send("Ready", null) }) else emptyList(), ready = true,
            )
        }
        WolfPhase.Vote -> return Scene(
            tr("Qui faut-il éliminer ?"), watch.ifEmpty { if (v.may) tr("À égalité, personne ne meurt.") else tr("Tu as voté. On attend les autres.") }, if (v.may) 1 else 0, others,
            if (v.may) listOf(pick("Vote") { tr("Voter contre {}", it) }, Go(tr("Voter blanc"), false) { send("Vote", JsonNull) }) else emptyList(),
        )
        WolfPhase.Verdict -> {
            val role = v.chased?.let { v.known[it] }
            return Scene(
                if (v.chased == null) tr("Personne n'est éliminé") else if (role != null) tr("Le village élimine {} : {}", name(v.chased), role.title) else tr("Le village élimine {}", name(v.chased)),
                tr("Les voix de chacun sont sous les noms"), votes = true, hot = v.chased,
            )
        }
        WolfPhase.Hunter -> return if (mine) Scene(
            tr("Chasseur, qui emportes-tu ?"), tr("Il te reste une dernière flèche."), 1, row = listOf(pick("Shoot") { tr("Tirer sur {}", it) }, Go(tr("Ne pas tirer"), false) { send("Shoot", JsonNull) }),
        ) else Scene(tr("{} était le Chasseur", name(v.acting)), tr("Une dernière flèche va partir…"), hot = v.acting)
        WolfPhase.Heir -> return if (mine) Scene(tr("Qui sera maire après toi ?"), tr("Sa voix comptera double à chaque vote."), 1, row = listOf(pick("Heir") { tr("Nommer {}", it) }))
        else Scene(tr("{} choisit qui sera maire", name(v.acting)), watch, hot = v.acting)
        else -> Unit
    }
    // La nuit, sans rien à faire : on dort. Les morts, eux, voient tout le village.
    if (out && me != null) return Scene(call(v.phase), watch)
    return Scene(tr("Le village dort"), if (me == null) watch else tr("Ferme les yeux et attends le matin."), call = call(v.phase))
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Act(state: State, t: Table, v: WolvesView, calm: Boolean) = Page {
    val games = LocalStore.current.games
    var picks by remember(t.id, v.phase, v.day) { mutableStateOf(emptyList<Int>()) }
    val kept = picks.filter { it !in v.dead }
    val s = scene(t, v, kept) { what, value -> games.village(what, value) }
    Heading(s.title)
    if (s.sub.isNotEmpty()) Below(s.sub)
    if (s.call.isNotEmpty()) {
        Box(Modifier.weight(1f), Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(22.dp)) {
                Box(
                    Modifier.clip(Round).background(Shade.verticalGradient(listOf(Color(0xe6261e4a), Color(0xf0100c26)))).border(1.dp, Gold.copy(alpha = 0.45f), Round).padding(horizontal = 28.dp, vertical = 14.dp),
                ) { Txt(s.call, style = titleOf(Kind.Wolves, Type.head), color = Gold, align = TextAlign.Center) }
                if (t.me != null && v.role != null) Row(
                    Modifier.clip(Pill).background(Color(0xeb1a1438)).border(1.dp, Gold.copy(alpha = 0.4f), Pill).padding(start = 5.dp, top = 4.dp, bottom = 4.dp, end = 16.dp),
                    Arrangement.spacedBy(9.dp), Alignment.CenterVertically,
                ) {
                    RoleFace(v.role, 44.dp)
                    Txt(v.role.title, style = titleOf(Kind.Wolves, Type.label), color = Color.White)
                    if (v.lovers?.contains(t.me) == true) Glyph(Icon.Heart, size = 16.dp, tint = Love, label = tr("Amoureux"))
                }
            }
        }
        return@Page
    }
    if (s.card != null && s.only.isNullOrEmpty()) Box(Modifier.weight(1f).padding(vertical = 8.dp), Alignment.Center) { BigCard(s.card, calm, Modifier.heightIn(max = 460.dp)) }
    else Crowd(t.seats.indices.filter { s.only == null || it in s.only }, Modifier.weight(1f)) { i, high ->
        Villager(state, t, v, s, i, i in kept || s.on(i), high, calm) {
            if (s.now != null) s.now.invoke(i) else picks = if (i in kept) kept - i else (kept + i).takeLast(s.count)
        }
    }
    if (s.row.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (go in s.row) Wood(go.label, go.main, go.on, go.does)
    }
}

/** Une grille dont les cases sont aussi grandes que possible, et qui défile s'il le faut. */
@Composable
fun Crowd(who: List<Int>, modifier: Modifier, cell: @Composable (Int, Dp) -> Unit) = BoxWithConstraints(modifier.fillMaxWidth(), Alignment.TopCenter) {
    if (who.isEmpty()) return@BoxWithConstraints
    val gap = 8.dp
    var best = Triple(0.dp, 1, 0.dp)
    for (cols in 1..minOf(who.size, 8)) {
        val rows = (who.size + cols - 1) / cols
        val w = minOf(230.dp, (maxWidth - gap * (cols - 1)) / cols)
        val h = minOf(210.dp, (maxHeight - gap * (rows - 1)) / rows)
        val good = minOf(w, h * 0.9f)
        if (good >= best.first) best = Triple(good, cols, h)
    }
    val cols = if (best.third < 104.dp) maxOf(3, (maxWidth / 116.dp).toInt()).coerceAtMost(who.size) else best.second
    val high = maxOf(best.third, 112.dp)
    LazyVerticalGrid(
        GridCells.Fixed(cols), Modifier.widthIn(max = 238.dp * cols).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(gap), verticalArrangement = Arrangement.spacedBy(gap),
    ) { items(who, key = { it }) { cell(it, high) } }
}

@Composable
private fun Frame(high: Dp, on: Boolean = false, out: Boolean = false, won: Boolean = false, click: (() -> Unit)? = null, content: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit) {
    val colors = if (on) listOf(Color(0xe6963e22), Color(0xf23a121a)) else if (won) listOf(Color(0xe08e621e), Color(0xf0301e16)) else if (out) listOf(Color(0xb828263e), Color(0xd1100e20)) else listOf(Color(0xd6382e68), Color(0xeb14102e))
    val edge = if (on) Color(0xffff9a4d) else if (won) Gold else Gold.copy(alpha = if (click != null) 0.7f else 0.34f)
    Box(
        Modifier.fillMaxWidth().height(high).clip(Round).background(Shade.verticalGradient(colors)).border(if (on || won) 2.5.dp else 1.5.dp, edge, Round)
            .then(if (click != null) Modifier.selectable(on, role = Role.Button, onClick = click) else Modifier), content = content,
    )
}

@Composable
private fun Marks(v: WolvesView, i: Int, won: Boolean = false) = Column(Modifier.padding(9.dp), Arrangement.spacedBy(4.dp)) {
    if (won) Glyph(Icon.Trophy, size = 18.dp, tint = Gold, label = tr("A gagné"))
    else if (v.mayor == i) Glyph(Icon.Crown, size = 18.dp, tint = Gold, label = tr("Maire"))
    if (v.lovers?.contains(i) == true) Glyph(Icon.Heart, size = 17.dp, tint = Love, label = tr("Amoureux"))
}

@Composable
private fun Villager(state: State, t: Table, v: WolvesView, s: Scene, i: Int, chosen: Boolean, high: Dp, calm: Boolean, tap: () -> Unit) {
    val dead = i in v.dead
    val fresh = (s.only != null) || s.hot == i
    val may = (s.count > 0 || s.now != null) && !dead && s.can(i)
    val role = v.known[i]
    val fate = if (v.phase == WolfPhase.News) v.news.find { it.first == i }?.second else null
    // Qui vient de mourir tombe sous nos yeux, puis sa tombe sort de terre.
    val fell = remember(v.day, v.phase, fate) { Animatable(if (fate != null && !calm) 0f else 1f) }
    LaunchedEffect(fell) { fell.animateTo(1f, tween(2000)) }
    Frame(high, chosen || s.hot == i, dead && !fresh, click = if (may) tap else null) {
        Column(Modifier.fillMaxSize().padding(horizontal = 6.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), Alignment.BottomCenter) {
                val size = minOf(maxWidth, maxHeight)
                val grave = (dead && !fresh) || (fate != null && fell.value > 0.55f)
                if (grave) Grave(Modifier.size(size), if (fate != null) (fell.value - 0.55f) / 0.45f else 1f)
                else SeatFlame(state, t, i, size)
            }
            Txt(t.name(i), style = titleOf(Kind.Wolves, Type.small), color = if (role == WolfRole.Wolf) Bad else Color.White, lines = 1)
            val faces = (if (v.marks.isNotEmpty()) v.marks.map { it[0] to it[1] } else if (s.votes) v.ballots.map { (it[0] ?: 0) to it[1] } else emptyList())
            val here = faces.filter { it.second == i }.map { it.first }
            Row(Modifier.height(20.dp), Arrangement.spacedBy(if (here.size > 5) (-10).dp else 0.dp), Alignment.CenterVertically) {
                for (from in here) SeatFlame(state, t, from, 20.dp, Modifier.semantics { contentDescription = t.name(from) }, aim = false)
                if (faces.isEmpty()) {
                    if (dead) Txt(role?.title ?: tr("Mort"), style = Type.tiny, color = Color(0xbfffffff), lines = 1)
                    else if (i in v.voted) Txt(if (s.ready) tr("Prêt à voter") else tr("A voté"), style = Type.tinyBold, color = Color(0xffa6ee8e), lines = 1)
                    else if (role != null && i != t.me) Txt(role.title, style = Type.tiny, color = Color.White, lines = 1)
                }
            }
        }
        Marks(v, i)
        if (role != null) RoleFace(role, (high * 0.26f).coerceIn(28.dp, 54.dp), Modifier.align(Alignment.TopEnd).padding(5.dp))
        if (fate == "Night" && fell.value > 0.2f && fell.value < 0.95f) Canvas(Modifier.fillMaxSize().alpha(1f - ((fell.value - 0.6f) / 0.35f).coerceIn(0f, 1f))) {
            for (x in listOf(18, 42, 66)) drawPath(
                androidx.compose.ui.graphics.Path().apply {
                    val w = size.width / 100
                    val h = size.height / 100
                    moveTo((x + 14) * w, 6 * h)
                    quadraticTo((x + 12) * w, 50 * h, (x - 6) * w, 94 * h)
                    quadraticTo((x + 3) * w, 52 * h, (x + 14) * w, 6 * h)
                },
                Color(0xffe8202c),
            )
        }
    }
}

/** Une tombe et sa bougie ; `up` : elle sort de terre. */
@Composable
private fun Grave(modifier: Modifier, up: Float) {
    val art = gameImage("village-tombe")
    val pen = remember { android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG) }
    Canvas(modifier.clip(RoundedCornerShape(0))) {
        val s = size.width
        val k = up.coerceIn(0f, 1f)
        val y = (1 - k * k * (3 - 2 * k)) * s * 0.8f
        art?.let { drawContext.canvas.nativeCanvas.drawBitmap(it, null, RectF(0f, y, s, y + s), pen) }
    }
}

@Composable
private fun End(state: State, p: Play, t: Table, v: WolvesView) = Page {
    val (title, why) = when (v.ending) {
        "Village" -> tr("Le village gagne !") to tr("Plus aucun Loup-garou ne rôde.")
        "Wolves" -> tr("Les Loups-garous gagnent !") to tr("Le village ne peut plus leur résister.")
        "Lovers" -> tr("Les amoureux gagnent !") to tr("Seuls au monde, et de camps opposés.")
        else -> tr("Personne ne gagne") to tr("Il ne reste plus personne au village.")
    }
    Heading(title, if (v.ending == "Village" || v.ending == "Lovers") Gold else Bad, true)
    Below(why + potText(LocalStore.current.purse, p, t)?.let { " $it" }.orEmpty())
    Crowd(t.seats.indices.sortedByDescending { it in v.winners }, Modifier.weight(1f)) { i, high ->
        val won = i in v.winners
        val role = v.known[i]
        Frame(high, won = won, out = i in v.dead && !won) {
            Column(Modifier.fillMaxSize().padding(horizontal = 6.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), Alignment.BottomCenter) {
                    val size = minOf(maxWidth, maxHeight)
                    if (i in v.dead && !won) Grave(Modifier.size(size), 1f) else SeatFlame(state, t, i, size)
                }
                Txt(t.name(i), style = titleOf(Kind.Wolves, Type.small), color = if (role == WolfRole.Wolf) Bad else Color.White, lines = 1)
                Txt(role?.title ?: "", style = Type.tiny, color = Color.White, lines = 1)
            }
            Marks(v, i, won)
            if (role != null) RoleFace(role, (high * 0.26f).coerceIn(28.dp, 54.dp), Modifier.align(Alignment.TopEnd).padding(5.dp))
        }
    }
    val games = LocalStore.current.games
    if (p.hosting(state.me.identity)) Wood(tr("Rejouer")) { games.act("Again") } else Below(tr("Le gérant de la partie peut en relancer une."))
}

// --- Dans la salle d'attente ---------------------------------------------------------------------------------

@Composable
fun VillageRules() = Fold(tr("Comment jouer")) {
    for (text in listOf(
        tr("Des Loups-garous se cachent dans le village. Chaque nuit, ils choisissent ensemble une victime. Chaque jour, le village débat et vote pour éliminer un suspect."),
        tr("Le village gagne quand il ne reste plus de Loups-garous. Eux gagnent quand il ne reste plus personne d'autre."),
        tr("La nuit, les micros se coupent tout seuls. Seuls les Loups-garous s'entendent entre eux."),
        tr("Les morts voient tout et parlent entre eux, mais les vivants ne les entendent plus."),
        tr("Le maire a deux voix. S'il meurt, il choisit qui le remplace."),
        tr("Si les deux amoureux sont de camps opposés, ils gagnent en restant les deux derniers en vie."),
    )) Txt(text, style = Type.small)
    for (role in WolfRole.entries) Row(Modifier.padding(top = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        RoleFace(role, 56.dp)
        Column {
            Txt(role.title, style = titleOf(Kind.Wolves, Type.label), color = pal.strong)
            Txt(role.hint, style = Type.small)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VillageSetup(t: Table) {
    val games = LocalStore.current.games
    val n = maxOf(Kind.Wolves.least, t.seats.size)
    val yes = listOf(true to tr("Oui"), false to tr("Non"))
    Pills(tr("Loups-garous"), tr("Jamais plus d'un pour deux autres joueurs"), listOf(0 to tr("Auto ({})", wolvesFor(0, n))) + (1..5).map { it to "$it" }, t.number("wolves")) { games.setup("wolves" to JsonPrimitive(it)) }
    Txt(tr("Rôles"), Modifier.padding(top = 8.dp), Type.label, pal.strong)
    Dim(castText(villageCast(t, n)))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), maxItemsInEachRow = 5) {
        for ((role, key) in SPECIAL) {
            val on = t.flag(key)
            Column(
                Modifier.width(92.dp).clip(Round).background(pal.raised).border(2.dp, if (on) pal.accentText else Color.Transparent, Round)
                    .toggleable(on, role = Role.Checkbox) { games.setup(key to JsonPrimitive(it)) }.padding(vertical = 8.dp),
                Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally,
            ) {
                RoleCard(role, Modifier.height(100.dp).alpha(if (on) 1f else 0.4f))
                Txt(role.title, style = Type.tiny, color = pal.strong, lines = 1)
            }
        }
    }
    Pills(tr("Élire un maire"), tr("Sa voix compte double"), yes, t.flag("mayor")) { games.setup("mayor" to JsonPrimitive(it)) }
    Pills(tr("Révéler les rôles"), tr("Montre la carte de qui meurt"), yes, t.flag("reveal")) { games.setup("reveal" to JsonPrimitive(it)) }
    Pills(tr("Temps de débat"), tr("Le village peut voter plus tôt"), listOf(60, 120, 180, 300).map { it to turnLabel(it) }, t.number("talk")) { games.setup("talk" to JsonPrimitive(it)) }
}
