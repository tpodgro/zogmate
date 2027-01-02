package com.zogmate.model

import com.zogmate.core.json
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.decodeFromJsonElement

// Les Sparks : ce qui se gagne, ce qui se vend, ce que chacun a débloqué. Les mêmes mots que
// `zogmate-registre`.

const val DAY = 86_400L

/** Un reçu signé par le registre, qui prouve ce que quelqu'un a débloqué. */
@Serializable
data class Receipt(val body: String = "", val signature: String = "")

@Serializable
data class Proof(val identity: String = "", val body: String = "", val signature: String = "")

/** Le contenu d'un reçu vérifié. `since` : jour d'ouverture du compte, depuis 1970. */
@Serializable
data class Owned(val identity: String = "", val all: Boolean = false, val items: List<List<Int>> = emptyList(), val since: Long? = null,
    /** Le badge des premiers, les numéros des autres sans ceux de l'ancienneté, et ceux choisis pour la carte. */
    val alpha: Boolean = false, val badges: List<Int> = emptyList(), val shown: List<Int> = emptyList(),
    /** Sa liste d'envies : on la voit pour savoir quoi lui offrir. */
    val wishes: List<List<Int>> = emptyList(),
) {
    private val set by lazy { items.mapTo(HashSet()) { it[0] * 256 + it[1] } }
    fun has(family: Int, n: Int) = all || family * 256 + n in set
}

/** Un reçu vérifié, et son texte tel qu'il a été signé. */
data class Proven(val body: String, val owned: Owned)

@Serializable
data class Received(val n: Int, val at: Long, val from: String = "", val amount: Int)

@Serializable
data class Present(val n: Int, val at: Long, val item: List<Int>, val from: String = "")

/** Ce que je peux donner. `limit` : la mienne, et la plus grande possible. */
@Serializable
data class Sending(val from: Long, val left: Int, val limit: List<Int>? = null, val gifts: Boolean = false)

/** Ma limite de jeu ; `next` : celle qui la remplacera, puis quand. */
@Serializable
data class Playing(val limit: Int? = null, val left: Int? = null, val next: JsonArray? = null)

/** La journée : payé ou non et secondes comptées, demi-heures, défis, prime de la semaine. */
@Serializable
data class Daily(
    val day: Long, val voice: JsonArray, val blocks: Int = 0, val share: JsonArray, val game: JsonArray, val crowd: JsonArray,
    val quests: List<JsonArray> = emptyList(), val week: Boolean = false,
)

@Serializable
data class Reward(val stars: Int, val item: List<Int>? = null, val amount: Int = 0, val got: Boolean = false)

/** `weekly` : le défi, où j'en suis, le but, et s'il est payé. */
@Serializable
data class Season(val n: Int, val ends: Long, val stars: Int, val weekly: List<JsonArray> = emptyList(), val rewards: List<Reward> = emptyList())

@Serializable
data class Stake(val table: String, val fate: String, val pot: Int, val mine: Int = 0, val won: Int = 0)

/** Un achat qui peut encore se rendre, au prix payé, jusqu'à `until` (secondes). */
@Serializable
data class Returnable(val items: List<List<Int>>, val price: Int, val worn: Boolean = false, val until: Long)

/** `left` : combien j'en ai encore ce mois-ci. Les achats, du plus ancien au plus récent. */
@Serializable
data class Returns(val left: Int, val purchases: List<Returnable> = emptyList())

/** La vitrine du jour (`day`, depuis 1970) : des objets moins chers, et leur prix. */
@Serializable
data class Showcase(val day: Long, val items: List<JsonArray> = emptyList())

/** Un mouvement de mes Sparks : ce que le solde a gagné ou perdu, et pourquoi. */
@Serializable
data class Move(val at: Long, val change: Long, val what: JsonElement)

@Serializable
data class Opinion(val n: Int, val at: Long, val excerpt: String, val status: String, val gains: List<List<Long>> = emptyList())

/** Le code d'un créateur que j'ai donné en arrivant ; `paid` : mes Sparks de bienvenue sont là. */
@Serializable
data class Invited(val name: String, val days: Int = 0, val paid: Boolean = false)

/** Ce qu'un code créateur a fait, ce mois-ci ou en tout. */
@Serializable
data class Month(val joined: Int = 0, val stayed: Int = 0, val rewarded: Int = 0, val creator: Int = 0)

@Serializable
data class Creator(val name: String, val open: Boolean = true, val monthly: Int = 0, val month: Month = Month(), val total: Month = Month())

/** Mon compte, tel que le registre le tient (`ledger::State`). */
@Serializable
data class Wallet(
    val balance: Int = 0,
    @SerialName("sponsor_code") val sponsorCode: String = "",
    val sponsored: Boolean = false,
    val together: Int = 0,
    val firsts: List<String> = emptyList(),
    @SerialName("more_firsts") val moreFirsts: List<String> = emptyList(),
    val days: Int? = null,
    val daily: Daily? = null,
    val tier: String? = null,
    val today: Int = 0,
    val week: Int = 0,
    val gains: List<JsonArray> = emptyList(),
    val received: List<Received> = emptyList(),
    val presents: List<Present> = emptyList(),
    val sending: Sending? = null,
    val play: Playing? = null,
    val stake: Stake? = null,
    val feedbacks: List<Opinion>? = null,
    /** Le registre accepte une capture avec un feedback. */
    val pictures: Boolean = false,
    /** Le registre compte mes victoires et retient les badges que je montre. */
    val badges: Boolean = false,
    /** Mes achats à rendre. Rien : ce registre ne les reprend pas. */
    val returns: Returns? = null,
    val season: Season? = null,
    /** Rien : ce registre ne connaît ni la vitrine, ni les envies. */
    val shop: Showcase? = null,
    /** Le registre sait rendre l'historique ; `moves` : lui, du plus ancien au plus récent, quand il est demandé. */
    val history: Boolean = false,
    val moves: List<Move> = emptyList(),
    /** Le registre connaît les codes créateur : « invite » marche. */
    val invites: Boolean = false,
    val invited: Invited? = null,
    /** Mes codes créateur. */
    val creator: List<Creator> = emptyList(),
) {
    fun did(first: String) = first in firsts || first in moreFirsts
}

/** Ce qui rapporte, et combien (`rules.rs`). */
object Rules {
    const val FIRST_VOICE = 10
    const val BLOCK = 5
    const val BLOCKS = 4
    const val SHARE = 10
    const val GAME = 10
    const val CROWD = 10
    const val CROWD_PEOPLE = 5
    const val WEEK = 30
    const val WEEK_DAYS = 4
    const val QUEST = 5
    const val DAILY = FIRST_VOICE + BLOCK * BLOCKS + SHARE + GAME + CROWD + QUEST * 3
    const val SPONSOR = 150
    const val SPONSORED = 100
    const val SPONSOR_DAYS = 3
    const val WELCOMED = 150
    const val CREATOR_DAYS = 3
    const val DAILY_MOST = 100_000
    const val STARS_WEEKLY = 5
    const val TIER_STARS = 15
    const val FEEDBACK_ACCEPTED = 50
    const val FEEDBACK_DONE = 100
    const val FEEDBACK_MIN = 10
    const val FEEDBACK_MAX = 1500
    const val PICTURE_MAX = 500_000
    val MILESTONES = listOf(10 to 50, 30 to 150, 100 to 400, 365 to 1000)
    val FIRSTS = listOf(
        "flame" to 20, "server" to 20, "friend" to 20, "call" to 20, "backup" to 30, "host" to 50, "share" to 20, "game" to 20, "win" to 30, "clip" to 20,
    )

    /** Les semaines commencent le lundi ; le 1er janvier 1970 était un jeudi. */
    fun monday(day: Long) = ((day + 3) / 7 + 1) * 7 - 3
}

/** Une voix d'annonce ; `number` : son numéro au registre, si elle se débloque. */
@Serializable
data class Speaker(val id: String, val name: String, val english: Boolean, val number: Int? = null, val level: Int? = null)

/** Ce que j'essaie, ou que j'offre. */
sealed interface Goods {
    /** Un objet d'une famille : une place de la tenue, une voix, une animation de poke. */
    data class Item(val family: Int, val n: Int) : Goods

    /** Un pack, par son numéro à partir de 1. */
    data class Pack(val n: Int) : Goods
}

/** Tout ce qui se porte et se vend, donné par le cœur au démarrage. */
object Shop {
    var live = false
        private set
    private var prices = HashMap<Int, Int>()
    private var seasonal = HashSet<Int>()
    private var names = emptyList<List<String?>>()
    private var levels = emptyList<Int>()
    var packs = emptyList<Pair<String, List<Int>>>()
        private set
    var speakers = emptyList<Speaker>()
        private set

    /** Nom, et niveau de prix (0 : gratuite). */
    var pokes = listOf("Sursaut" to 0, "Tremblote" to 0)
        private set
    var voiceFamily = 32
        private set
    var pokeFamily = 33
        private set
    private const val DISCOUNT = 30

    /** Les prix de la vitrine du jour, telle que le registre l'a dite en dernier. */
    private var today = emptyMap<Int, Int>()
    fun show(shop: Showcase?) {
        today = shop?.items.orEmpty().associate { (item, price) -> (item as JsonArray).let { (f, n) -> key(f.count(), n.count()) } to price.count() }
    }

    /** Le prix de cet objet dans la vitrine du jour, s'il y est. */
    fun deal(g: Goods): Int? = (g as? Goods.Item)?.let { today[key(it.family, it.n)] }

    private fun key(family: Int, n: Int) = family * 256 + n

    fun stock(all: JsonElement?) {
        val o = all as? kotlinx.serialization.json.JsonObject ?: return
        fun list(name: String) = (o[name] as? JsonArray).orEmpty()
        live = o["live"].flag()
        levels = list("levels").map { it.count() }
        prices = HashMap<Int, Int>().apply {
            for (p in list("prices")) (p as JsonArray).let { (item, price) -> (item as JsonArray).let { (f, n) -> put(key(f.count(), n.count()), price.count()) } }
        }
        seasonal = list("seasonal").mapTo(HashSet()) { (it as JsonArray).let { (f, n) -> key(f.count(), n.count()) } }
        names = list("names").map { slot -> (slot as JsonArray).map { it.text() } }
        packs = list("packs").map { p -> (p as JsonArray).let { (name, skin) -> (name.text() ?: "") to (skin as JsonArray).map { it.count() } } }
        speakers = json.decodeFromJsonElement(o["speakers"] ?: JsonArray(emptyList()))
        voiceFamily = o["voice_family"].count()
        pokeFamily = o["poke_family"].count()
        pokes = list("pokes").map { p -> (p as JsonArray).let { (name, level) -> (name.text() ?: "") to level.count() } }
    }

    fun seasonal(family: Int, n: Int) = key(family, n) in seasonal

    /** Prix d'un objet. Zéro : il est à tout le monde. Rien : il ne se vend pas, ou cette version ne le connaît pas. */
    fun price(family: Int, n: Int): Int? = when (family) {
        voiceFamily -> speakers.find { it.number == n }?.level?.let(levels::getOrNull)
        pokeFamily -> pokes.getOrNull(n)?.let { levels.getOrNull(it.second) }
        else -> prices[key(family, n)]
    }

    /** Tout le monde peut le montrer. Un objet d'une version plus récente aussi : il ne se verrait pas. */
    fun free(family: Int, n: Int) = !seasonal(family, n) && (price(family, n) ?: 0) == 0

    fun name(g: Goods): String = when (g) {
        is Goods.Pack -> packs.getOrNull(g.n - 1)?.first ?: ""
        is Goods.Item -> when (g.family) {
            voiceFamily -> speakers.find { it.number == g.n }?.name ?: ""
            pokeFamily -> pokes.getOrNull(g.n)?.first ?: ""
            else -> names.getOrNull(g.family)?.getOrNull(g.n - 1) ?: ""
        }
    }.let(::td)

    /** Les objets d'un pack : leur famille et leur numéro. */
    fun inside(pack: Int): List<Pair<Int, Int>> =
        packs.getOrNull(pack - 1)?.second.orEmpty().withIndex().map { com.zogmate.flame.familyAt(it.index) to it.value }.filter { it.first >= 0 && it.second != 0 }

    /** Ce que coûte ceci à quelqu'un qui a déjà `owned`. Rien : il n'y a rien à acheter pour cette personne. */
    fun cost(g: Goods, owned: Owned?): Int? {
        fun one(family: Int, n: Int) = price(family, n)?.takeIf { it > 0 && !seasonal(family, n) && owned?.has(family, n) != true }
        return when (g) {
            is Goods.Item -> one(g.family, g.n)?.let { deal(g) ?: it }
            is Goods.Pack -> {
                val missing = inside(g.n).sumOf { (f, n) -> one(f, n) ?: 0 }
                if (missing > 0) (missing * (100 - DISCOUNT) + 500) / 1000 * 10 else null
            }
        }
    }

    /** Cette tenue sans ce que `has` refuse. */
    fun earned(worn: List<Int>, has: (Int, Int) -> Boolean): List<Int> =
        worn.mapIndexed { place, n ->
            // Un second objet se débloque avec sa famille : il sert aux deux places.
            val slot = com.zogmate.flame.familyAt(place)
            if (n == 0 || slot < 0 || slot >= names.size || free(slot, n) || has(slot, n)) n else 0
        }.dropLastWhile { it == 0 }
}

/** Retient des tenues telles qu'elles arrivent, et n'en montre que ce qui est prouvé. */
fun Server.wear(all: Map<String, List<Int>>) = copy(sent = sent + all, skins = skins + all.mapValues { (who, worn) -> shown(who, worn) })

fun Server.prove(who: String, proven: Proven?): Server {
    val s = copy(proofs = if (proven == null) proofs - who else proofs + (who to proven))
    val worn = sent[who] ?: return s
    return s.copy(skins = skins + (who to s.shown(who, worn)))
}

/** Un serveur d'avant les Sparks ne transmet pas les preuves. */
private fun Server.shown(who: String, worn: List<Int>): List<Int> =
    if (!Shop.live || protocol < 27) worn else Shop.earned(worn) { slot, n -> proofs[who]?.owned?.has(slot, n) == true }

/** L'animation d'un poke : celle que cette personne a choisie, si elle est à elle. */
fun Server.pokeStyle(from: Long, style: Int): Int {
    if (!Shop.live || Shop.free(Shop.pokeFamily, style)) return style
    return if (proofs[people[from]?.identity]?.owned?.has(Shop.pokeFamily, style) == true) style else 0
}
