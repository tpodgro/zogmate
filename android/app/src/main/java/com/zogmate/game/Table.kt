package com.zogmate.game

import com.zogmate.model.Server
import com.zogmate.model.tr
import com.zogmate.ui.Icon
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** Les jeux d'un canal, comme `games.rs`. `since` : le protocole qui l'a apporté. */
enum class Kind(val least: Int, val most: Int, val since: Int) {
    Draw(2, 12, 0), Poker(2, 8, 0), Refuge(4, 12, 35), Wolves(5, 18, 43);

    val title get() = when (this) {
        Draw -> tr("Gribouille")
        Poker -> "Poker"
        Refuge -> tr("Qui a soufflé ?")
        Wolves -> tr("Loup-garou")
    }
    val pitch get() = when (this) {
        Draw -> tr("Chacun dessine un mot à son tour. Les autres le devinent, le plus vite possible.")
        Poker -> tr("Texas hold'em, en tournoi ou en cashgame. Gratuit, ou en misant des Sparks.")
        Refuge -> tr("Un Souffleur se cache parmi les flammes et les éteint, une à une : démasquez-le.")
        Wolves -> tr("La nuit, les Loups-garous dévorent quelqu'un. Le jour, le village débat et vote.")
    }
    val icon get() = when (this) {
        Draw -> Icon.Brush
        Poker -> Icon.Cards
        Refuge -> Icon.Moon
        Wolves -> Icon.Paw
    }

    /** Des robots savent y jouer. */
    val robots get() = this == Refuge || this == Wolves
}

enum class Stage { Waiting, Draw, Poker, Over, Refuge, Wolves }

@Serializable
data class Brief(val channel: Long, val kind: Kind, val host: String = "", val players: Int = 0, val running: Boolean = false)

@Serializable
data class Seat(val identity: String, val name: String = "", val here: Boolean = true, val paid: Boolean = false, val score: Long = 0) {
    val robot get() = identity.startsWith("robot:")
}

@Serializable
enum class DrawPhase { Choosing, Drawing, Reveal }

@Serializable
data class DrawView(
    val phase: DrawPhase, val round: Int = 1, val artist: Int = 0, val word: String = "", val choices: List<String> = emptyList(),
    val found: List<Int> = emptyList(), val gains: List<List<Long>> = emptyList(),
)

const val HIDDEN = 255

@Serializable
enum class Status { Playing, Folded, AllIn, Out }

@Serializable
data class Hand(
    val chips: Long = 0, val bet: Long = 0, val status: Status = Status.Playing, val cards: List<Int> = emptyList(), val last: JsonElement? = null,
    val won: Long = 0, val rank: Int? = null, val away: Boolean = false,
) {
    val open get() = cards.isNotEmpty() && cards[0] != HIDDEN

    /** Le total de sa relance, s'il vient de relancer. */
    val raised get() = (last as? JsonObject)?.get("Raise")?.jsonPrimitive?.intOrNull?.toLong()
    val move get() = (last as? JsonPrimitive)?.contentOrNull
    val out get() = status == Status.Folded || status == Status.Out
}

@Serializable
data class PokerView(
    val number: Int = 0, val button: Int = 0, val blinds: List<Long> = listOf(0, 0), @SerialName("raise_in") val raiseIn: Long = 0,
    val board: List<Int> = emptyList(), val pot: Long = 0, val hands: List<Hand> = emptyList(), val turn: Int? = null, val call: Long = 0,
    val raise: List<Long> = listOf(0, 0), val over: Boolean = false, val best: List<Int> = emptyList(),
)

@Serializable
data class House(val rebuy: Int = 0, val cash: Long = 0)

/** Le reste d'une table de poker : recaves et cashgame. */
@Serializable
data class Felt(
    val house: House = House(), val level: Int = 0, val entries: List<Int> = emptyList(), val rebuy: String = "No",
    @SerialName("last_call") val lastCall: Boolean = false, @SerialName("may_show") val mayShow: Boolean = false,
    val coming: List<Long> = emptyList(), val leaving: Boolean = false, val brought: Long = 0, val hand: Long = 0,
    val nets: List<JsonArray> = emptyList(),
)

@Serializable
enum class NightPhase { Roles, Night, Meeting, Verdict, Over }

@Serializable
data class NightView(
    val phase: NightPhase, val blowers: List<Int> = emptyList(), val count: Int = 1, val gone: List<Int> = emptyList(),
    val chores: List<JsonArray> = emptyList(), val done: Int = 0, val total: Int = 0, val caller: Int? = null, val found: Int? = null,
    val voted: List<Int> = emptyList(), val ballots: List<List<Int?>> = emptyList(), val chased: Int? = null,
    @SerialName("was_blower") val wasBlower: Boolean? = null, val breath: Long = 0, val trick: Long = 0, val trouble: String? = null,
    val storm: Long = 0, val held: List<Boolean> = listOf(false, false), val bell: Boolean = false, val flue: Int? = null,
    val ending: String? = null,
) {
    /** Mes corvées : leur numéro, et si elles sont faites. */
    val mine: List<Pair<Int, Boolean>> get() = chores.map { (it[0].jsonPrimitive.intOrNull ?: 0) to (it[1].jsonPrimitive.booleanOrNull == true) }
    fun blows(me: Int?) = me != null && me in blowers
    fun gone(me: Int?) = me != null && me in gone
}

@Serializable
enum class WolfRole { Villager, Wolf, Seer, Witch, Hunter, Cupid, Girl }

@Serializable
enum class WolfPhase(val night: Boolean = false) {
    Roles(true), Cupid(true), Lovers(true), Seer(true), Wolves(true), Witch(true),
    News, Election, Elected, Debate, Vote, Verdict, Hunter, Heir, Over
}

@Serializable
data class WolvesView(
    val phase: WolfPhase, val day: Int = 1, val role: WolfRole? = null, @SerialName("known") private val roles: List<JsonArray> = emptyList(),
    val dead: List<Int> = emptyList(), val lovers: List<Int>? = null, val mayor: Int? = null, val acting: Int? = null, val may: Boolean = false,
    val shown: Int? = null, val victim: Int? = null, val heal: Boolean = false, val poison: Boolean = false, val healed: Boolean = false,
    val marks: List<List<Int>> = emptyList(), val glimpse: JsonElement? = null, val voted: List<Int> = emptyList(),
    val ballots: List<List<Int?>> = emptyList(), @SerialName("news") private val fates: List<JsonArray> = emptyList(), val chased: Int? = null,
    val ending: String? = null, val winners: List<Int> = emptyList(),
) {
    val known: Map<Int, WolfRole> get() = roles.associate { (it[0].jsonPrimitive.intOrNull ?: 0) to WolfRole.valueOf(it[1].jsonPrimitive.content) }
    val news: List<Pair<Int, String>> get() = fates.map { (it[0].jsonPrimitive.intOrNull ?: 0) to it[1].jsonPrimitive.content }
}

@Serializable
data class Paused(val by: String = "", val voted: Boolean = false, val since: Long = 0)

@Serializable
data class Ballot(
    val pause: Boolean, val by: String = "", val yes: Int = 0, val no: Int = 0, val voters: Int = 0, val mine: Boolean? = null, val left: Long = 0,
)

@Serializable
data class Recess(val paused: Paused? = null, val ballot: Ballot? = null)

/** La mise d'un jeu hors poker, et ses gagnants une fois la partie finie. Liste vide : personne n'a gagné, chacun retrouve sa mise. */
@Serializable
data class Bet(val stake: Long = 0, val winners: List<String>? = null)

/** Ce que reçoit chaque place payée d'un tournoi, en pour cent du pot. Mêmes parts que `PRIZES`, dans `games.rs`. */
val PRIZES = listOf(listOf(100), listOf(65, 35), listOf(50, 30, 20), listOf(40, 30, 20, 10))

/** La plus grande mise des jeux hors poker. */
const val MAX_WAGER = 100L

/** Le pot entre les places payées : toujours moins que de joueurs. Ce qui ne se divise pas va au premier. */
fun prizes(pot: Long, places: Int, players: Int): List<Long> {
    val won = PRIZES[places.coerceAtMost(minOf(players - 1, PRIZES.size)).coerceAtLeast(1) - 1].map { pot * it / 100 }
    return listOf(won[0] + pot - won.sum()) + won.drop(1)
}

/** La cagnotte en parts égales. Ce qui ne se divise pas va aux premiers, un Spark chacun. */
fun even(pot: Long, winners: Int) = List(winners) { pot / winners + if (it < pot % winners) 1 else 0 }

/** Une table, vue par moi. Les réglages restent tels que le serveur les donne. */
data class Table(
    val id: String, val channel: Long, val kind: Kind, val setup: JsonObject, val custom: Int, val host: String, val seats: List<Seat>,
    val me: Int?, val stage: Stage, val left: Long, val total: Long, val draw: DrawView? = null, val poker: PokerView? = null,
    val over: List<Int> = emptyList(), val night: NightView? = null, val village: WolvesView? = null,
    /** La mise d'un jeu hors poker, et les places payées d'un tournoi : le serveur les dit juste avant la table. Zéro : il n'en dit rien. */
    val bet: Bet = Bet(), val places: Int = 0,
) {
    fun number(name: String) = setup[name]?.jsonPrimitive?.intOrNull ?: 0
    fun flag(name: String) = setup[name]?.jsonPrimitive?.booleanOrNull == true
    val stake get() = if (kind == Kind.Poker) number("stake").toLong() else bet.stake
    val paid get() = seats.count { it.paid }

    /** La partie est finie, et ses gagnants sont connus. */
    val finished get() = stage == Stage.Over || night?.phase == NightPhase.Over || village?.phase == WolfPhase.Over

    /** La partie se joue : ni attente, ni résultats. */
    val runs get() = stage == Stage.Draw || stage == Stage.Poker || (night != null && night.phase != NightPhase.Over) || (village != null && village.phase != WolfPhase.Over)
    fun name(i: Int?) = seats.getOrNull(i ?: -1)?.name ?: ""
    val hostName get() = seats.find { it.identity == host }?.name ?: ""
    val robots get() = seats.count { it.robot }
}

fun readTable(v: JsonElement?): Table? {
    val o = v as? JsonObject ?: return null
    val (kind, setup) = o["setup"]!!.jsonObject.entries.first()
    val stage = o["stage"]
    val name = (stage as? JsonPrimitive)?.content ?: (stage as JsonObject).keys.first()
    val inner = (stage as? JsonObject)?.values?.first()
    val read = com.zogmate.core.json
    return Table(
        o["id"]!!.jsonPrimitive.content, o["channel"]!!.jsonPrimitive.content.toLong(), Kind.valueOf(kind), setup.jsonObject,
        o["custom"]?.jsonPrimitive?.intOrNull ?: 0, o["host"]!!.jsonPrimitive.content,
        read.decodeFromJsonElement(kotlinx.serialization.builtins.ListSerializer(Seat.serializer()), o["seats"]!!),
        (o["me"] as? JsonPrimitive)?.intOrNull, Stage.valueOf(name),
        o["left"]!!.jsonPrimitive.content.toLong(), o["total"]!!.jsonPrimitive.content.toLong(),
        draw = inner?.takeIf { name == "Draw" }?.let { read.decodeFromJsonElement(DrawView.serializer(), it) },
        poker = inner?.takeIf { name == "Poker" }?.let { read.decodeFromJsonElement(PokerView.serializer(), it) },
        over = if (name == "Over") (inner as JsonArray).map { it.jsonPrimitive.intOrNull ?: 0 } else emptyList(),
        night = inner?.takeIf { name == "Refuge" }?.let { read.decodeFromJsonElement(NightView.serializer(), it) },
        village = inner?.takeIf { name == "Wolves" }?.let { read.decodeFromJsonElement(WolvesView.serializer(), it) },
    )
}

/** Ce qui se dit pendant qu'on dessine. */
sealed interface Line {
    data class Guess(val name: String, val identity: String, val text: String, val secret: Boolean) : Line
    data class Found(val name: String) : Line
    data class Near(val text: String) : Line
    data class Word(val word: String) : Line
}

/** Une réaction au-dessus d'une flamme, ou un objet qui vole d'une flamme à l'autre. */
data class Cheer(val identity: String, val name: String, val emoji: String, val at: Long)
data class Toss(val from: String, val to: String, val item: String, val at: Long)

/** Où en est la partie que j'ai sous les yeux. */
data class Play(
    /** Les parties ouvertes ; rien : ce serveur ne connaît pas les jeux. */
    val briefs: List<Brief>? = null,
    val table: Table? = null,
    /** L'heure de cette vue, sur l'horloge du téléphone. */
    val at: Long = 0,
    val shown: Boolean = false,
    val felt: Felt? = null,
    val recess: Recess? = null,
    val recessAt: Long = 0,
    /** Les spectateurs assis. */
    val stands: List<Long> = emptyList(),
    /** La salle de poker, par son numéro dans `ROOMS`. */
    val room: Int = 0,
    /** Cette table est celle d'un autre canal, que je regarde. */
    val far: Boolean = false,
    val lines: List<Line> = emptyList(),
    val hands: List<PlayedHand> = emptyList(),
    val cheers: Map<String, Cheer> = emptyMap(),
    val tosses: List<Toss> = emptyList(),
    /** Mon coup de poker choisi d'avance. `confirm` : je voulais me coucher, mais parole est gratuite. */
    val premove: Premove? = null,
    val confirm: Boolean = false,
) {
    val cash get() = (felt?.house?.cash ?: 0) > 0
    val paused get() = recess?.paused != null
    fun coming(i: Int): Long = felt?.coming?.getOrNull(i) ?: 0

    /** Mises déposées pour ce tournoi, recaves comprises. */
    val entries get() = table?.seats.orEmpty().withIndex().sumOf { (i, s) -> if (s.paid) maxOf(1, felt?.entries?.getOrNull(i) ?: 1) else 0 }
    val pot get() = (table?.stake ?: 0) * entries

    /** Ce que gagne chaque place payée de ce tournoi, de la première à la dernière. Vide s'il est gratuit. */
    val prizes get() = if (pot == 0L) emptyList() else prizes(pot, table!!.places, table.paid)

    /** Ce que gagne chacun, par place à la table. */
    fun gains(): Map<Int, Long> {
        val t = table ?: return emptyMap()
        if (t.kind == Kind.Poker) return t.over.zip(prizes).toMap()
        val winners = t.bet.winners.orEmpty()
        return winners.map { id -> t.seats.indexOfFirst { it.identity == id } }.zip(even(pot, winners.size)).filter { it.first >= 0 }.toMap()
    }

    /** Cette place a perdu au poker : plus de jetons, ou une partie finie sans la gagner. Comme `Table::lost`. */
    fun lost(seat: Int): Boolean {
        val t = table?.takeIf { it.kind == Kind.Poker } ?: return false
        if (t.stage == Stage.Over) return t.over.firstOrNull() != seat
        return t.poker?.hands?.getOrNull(seat)?.status == Status.Out && coming(seat) == 0L && (cash || felt?.entries?.getOrNull(seat) != 0)
    }

    /** Sur qui je peux lancer quelque chose. */
    fun targets() = table?.targets().orEmpty().filter { !lost(it) }
    fun hosting(me: String) = table != null && !far && table.host == me
    fun mayPause(me: String) = recess != null && table?.runs == true && (table.me != null || hosting(me))
    fun game(channel: Long) = briefs?.find { it.channel == channel }
}

/** Une réaction dirait qui est là : la nuit, et les morts, n'en ont pas. */
fun Table.mayCheer(): Boolean {
    village?.let { return it.phase == WolfPhase.Over || (!it.phase.night && me !in it.dead) }
    val v = night ?: return true
    return v.phase == NightPhase.Over || ((v.phase == NightPhase.Meeting || v.phase == NightPhase.Verdict) && me !in v.gone)
}

/** Ceux qui sont encore là, sauf moi. */
private fun Table.targets(): List<Int> {
    val gone = night?.takeIf { it.phase != NightPhase.Over }?.gone ?: village?.takeIf { it.phase != WolfPhase.Over }?.dead.orEmpty()
    return seats.indices.filter { it != me && seats[it].here && it !in gone }
}

fun Play.mayThrow(s: Server): Boolean {
    val t = table ?: return false
    return s.protocol >= 45 && t.me != null && t.mayCheer() && !lost(t.me) && targets().isNotEmpty()
}

/** Un nombre avec ses séparateurs. */
fun amount(n: Long): String = n.toString().replace(Regex("\\B(?=(\\d{3})+$)"), "\u202f")

private const val TURN_LEAST = 10
private const val TURN_MOST = 900

/** Une durée écrite à la main, en secondes : « 90 », « 2 min 30 ». Comme `read_turn`. */
fun readTurn(text: String): Int? {
    var rest = text.trim().lowercase().replace(',', '.')
    var total = 0.0
    while (rest.isNotEmpty()) {
        val m = Regex("^([\\d.]+)\\s*(\\D*)").find(rest) ?: return null
        val n = m.groupValues[1].toDoubleOrNull() ?: return null
        val unit = m.groupValues[2].trim().trimEnd('.')
        total += when {
            Regex("m|mn|mins?|minutes?|:").matches(unit) -> n * 60
            Regex("|s|secs?|secondes?|seconds?").matches(unit) -> n
            else -> return null
        }
        rest = rest.substring(m.value.length)
    }
    return if (total > 0) Math.round(total).toInt().coerceIn(TURN_LEAST, TURN_MOST) else null
}

fun turnLabel(n: Int) = if (n < 120) "$n s" else "${n / 60} min" + if (n % 60 > 0) " " + (n % 60).toString().padStart(2, '0') else ""

/** Une main de poker jouée, pour l'historique. */
data class PlayedHand(
    val number: Int, val blinds: List<Long>, val at: String, val board: List<Int> = emptyList(), val best: List<Int> = emptyList(),
    val mine: List<Int> = emptyList(), val rank: Int? = null, val lines: List<HandLine> = emptyList(), val shown: List<Showdown> = emptyList(),
)

data class HandLine(val who: String = "", val text: String = "", val hot: Boolean = false, val street: String = "", val cards: List<Int> = emptyList())
data class Showdown(val name: String, val mine: Boolean, val cards: List<Int>, val open: Boolean, val rank: Int?, val won: Long)
