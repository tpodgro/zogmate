package com.zogmate.app

import android.os.SystemClock
import com.zogmate.game.Bet
import com.zogmate.game.Hand
import com.zogmate.game.Kind
import com.zogmate.game.NightPhase
import com.zogmate.game.Play
import com.zogmate.game.Stage
import com.zogmate.game.Status
import com.zogmate.game.Table
import com.zogmate.game.WolfPhase
import com.zogmate.game.amount
import com.zogmate.core.json
import com.zogmate.model.DAY
import com.zogmate.model.Effect
import com.zogmate.model.Goods
import com.zogmate.model.Opinion
import com.zogmate.model.Owned
import com.zogmate.model.Present
import com.zogmate.model.Receipt
import com.zogmate.model.Received
import com.zogmate.model.Returnable
import com.zogmate.model.Rules
import com.zogmate.model.Season
import com.zogmate.model.Shop
import com.zogmate.model.Stake
import com.zogmate.model.Wallet
import com.zogmate.model.count
import com.zogmate.model.flag
import com.zogmate.model.text
import com.zogmate.model.tr
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

/** Mes Sparks, vus de l'écran. Pas de `wallet` : le registre n'a pas encore répondu. */
data class Sparks(
    val wallet: Wallet? = null,
    val owned: Owned? = null,
    /** Une demande faite d'un geste attend sa réponse. */
    val busy: Boolean = false,
    /** Ce qu'elle a donné, si c'est un refus, et de quoi elle parlait. */
    val said: Said? = null,
    /** Combien de demandes ont abouti : une page qui attend la sienne le voit changer. */
    val done: Int = 0,
    /** Ce qui a fait bouger mon solde, du plus ancien au plus récent. Rien : pas encore reçu. */
    val moves: List<com.zogmate.model.Move>? = null,
    /** L'historique demandé n'est pas arrivé. */
    val lost: Boolean = false,
)

data class Said(val text: String, val bad: Boolean, val about: String)

private const val BEAT = 60_000L
private const val RETRY = 8_000L
private const val CLAIM = 20_000L
private const val AGAIN = 15_000L
private const val LOST = 200_000L

/** Ce qui se demande d'un geste : la réponse se lit à l'écran. */
private val CLICKED = setOf(
    "buy", "pack", "redeem", "sponsor", "invite", "send", "gift", "gift_pack", "send_limit", "play_limit", "stake", "stake_shared", "wager", "bring", "feedback", "erase", "return", "deal", "wish",
)

/** Ce code ne servira jamais : inutile de le redonner. */
private val LOST_CODE = setOf("unknown_code", "already_sponsored", "already_invited", "code_expired", "too_late_for_sponsor")

/** La table disparue, on laisse au serveur le temps de dire où je suis, avant de la croire fermée. */
private const val VANISHED = 3_000L

/** Et s'il a perdu ma connexion : il ne garde plus ma place après ce temps. */
private const val FORSAKEN = 200_000L

/** Au poker, sans savoir comment la partie a fini, je me tais jusque-là : le registre a alors payé qui réclamait, ou tout rendu. */
private const val SILENCE = 1_000_000L

/** Déposer sa mise : le premier au poker, le deuxième si plusieurs places sont payées, le dernier dans les autres jeux. */
private val STAKING = setOf("stake", "stake_shared", "wager")

/** Le registre n'a pas pu compter cette demande : elle est à refaire. */
private fun again(code: String) = code == "network" || code == "too_many" || code == "unavailable"

private fun about(kind: String, table: String) = action(kind) { put("table", table) }
private fun playing(table: String, players: Int) = action("playing") { put("table", table); put("players", players) }
private fun ranking(table: String, order: List<String>) = action("ranking") { put("table", table); put("order", JsonArray(order.map(::JsonPrimitive))) }

/** Ma mise dans une partie, tant que le registre ne l'a pas réglée. Mêmes règles que `Wager`, dans `gui/games.rs`. */
private class Wager(val table: String, /** Hors poker, les gagnants se partagent tout, et chacun dit qui ils sont. */ val even: Boolean, /** Le canal de la partie. */ var channel: Long) {
    constructor(t: Table) : this(t.id, t.kind != Kind.Poker, t.channel)

    var pot = 0
    var said: Pair<JsonElement, Long>? = null
    var started = false

    /** La partie est finie : ce que je réclame, ou qui a gagné, même si la table a changé depuis. */
    var won: JsonElement? = null

    /** Depuis quand je ne vois plus la table, et si c'est ma connexion qui l'a perdue. */
    var gone: Long? = null
    var lost = false

    fun seen() {
        gone = null
        lost = false
    }

    private fun away() = clock() - (gone ?: clock().also { gone = it })

    /** Les gagnants que dit le serveur, retenus dès qu'ils sont connus. */
    fun hearWinners(bet: Bet) {
        if (even && started && won == null) bet.winners?.let { won = ranking(table, it) }
    }

    /** Un tournoi vient de finir : ce que je dirai, retenu même si la table change aussitôt. */
    fun hearOrder(t: Table, prizes: Int) {
        if (even || won != null || table != t.id || t.stage != Stage.Over || t.me == null) return
        won = when {
            t.me !in t.over.take(prizes) -> about("concede", table)
            t.places > 1 -> ranking(table, t.over.take(t.places).mapNotNull { t.seats.getOrNull(it)?.identity })
            else -> about("claim", table)
        }
    }

    /** Ce que je dis d'une partie hors poker. Rien : on attend. */
    fun evenNews(t: Table?, here: Long): Pair<JsonElement, Long>? {
        val quit = about("concede", table) to BEAT
        if (t != null) {
            seen()
            if (t.me == null) return quit
            val running = t.stage != Stage.Waiting && !t.finished
            started = started || running
            if (t.finished) {
                hearWinners(t.bet)
                return won?.let { it to CLAIM }
            }
            return playing(table, if (running) t.paid else 0) to BEAT
        }
        if (!started) return about("unstake", table) to BEAT
        val away = away()
        // La partie continue sans moi, ou les autres diront comment elle a fini.
        if (lost) return quit.takeIf { away >= FORSAKEN }
        if (away < VANISHED) return null
        if (here != channel) return quit
        // Fermée avant la fin : personne n'a gagné.
        return ranking(table, emptyList()).also { won = it } to CLAIM
    }

    /** Un tournoi que je ne vois plus. Concéder parce qu'il a disparu donnerait le pot au dernier qui le fait : si tous réclament, chacun retrouve sa mise. */
    fun vanished(here: Long): Pair<JsonElement, Long>? {
        val away = away()
        if (!lost && here == channel) return if (away < VANISHED) null else about("claim", table).also { won = it } to CLAIM
        // Dans un autre canal, ma place m'attend un moment.
        return (about("concede", table) to BEAT).takeIf { away >= if (lost) SILENCE else FORSAKEN }
    }
}

/** Mes Sparks sur une table de cashgame, tant que le registre ne les a pas rendus. */
private class Session(val table: String) {
    var hand = 0L
    var nets: List<JsonArray> = emptyList()
    var said: Triple<Long, Boolean, Long>? = null
    var lost: Long? = null
}

private fun clock() = SystemClock.elapsedRealtime()
fun seconds() = System.currentTimeMillis() / 1000
private fun action(name: String, value: JsonElement) = JsonObject(mapOf(name to value))
private inline fun action(name: String, args: JsonObjectBuilder.() -> Unit) = action(name, buildJsonObject(args))
internal val JsonElement.kind get() = (this as? JsonPrimitive)?.content ?: (this as? JsonObject)?.keys?.firstOrNull() ?: ""

/** Les Sparks : ce que je gagne, ce que je débloque, et mes mises. Mêmes règles que `gui/sparks.rs`. */
class Purse(private val store: Store, private val set: ((State) -> State) -> Unit) {
    private val now get() = store.now
    private val account get() = now.account
    private val wallet get() = now.sparks.wallet
    private fun sparks(change: (Sparks) -> Sparks) = set { it.copy(sparks = change(it.sparks)) }

    private var read = false
    private var fresh = false
    private var opened: Long? = null
    private var beaten: Long? = null
    private var offered: Long? = null
    private var following = false
    private val asked = HashSet<String>()

    /** Ce que le registre disait en dernier, même s'il s'est tu depuis. */
    private var last: Wallet? = null
    private val quests = HashSet<Pair<String, Long>>()
    private var checked: Pair<String, Long>? = null
    private var wager: Wager? = null
    private var settled: String? = null

    /** Mes victoires, pour les badges : la table, et si le registre la connaît. */
    private val wins = LinkedHashMap<String, Pair<String, Boolean>>()

    /** Portés pour la première fois, et le registre ne le sait pas encore. */
    private val worn = LinkedHashSet<List<Int>>()
    private var telling = false
    private var cash: Session? = null

    /** La table qui attend de commencer, où ma mise est posée. */
    private var paidAt: String? = null
    private var cashed: String? = null

    val waging get() = wager != null

    /** Un pot à la fois : celui d'avant doit être versé. */
    val claiming get() = wager?.won != null
    fun waits(table: String) = wager?.table == table

    /** Le serveur vient de dire qui a gagné cette partie. */
    fun winners(table: String, bet: Bet) {
        wager?.takeIf { it.table == table }?.hearWinners(bet)
    }

    /** Mes Sparks d'avant un changement de blindes reviennent d'abord. */
    fun owed(table: String) = cash?.let { it.table != table } == true
    private fun today() = seconds() / DAY
    private fun due(at: Long?, every: Long) = at == null || clock() - at >= every

    fun start() {
        store.scope.launch {
            Shop.stock(store.quietly("sparks_catalogue"))
            val receipt = account.sparksReceipt
            if (receipt != null) check(now.me.identity, receipt)?.let { o -> sparks { it.copy(owned = o) } }
            store.tuneAll()
            read = true
            while (true) {
                tick()
                delay(2000)
            }
        }
    }

    private suspend fun check(identity: String, receipt: Receipt): Owned? {
        val said = store.quietly("sparks_check") { put("identity", identity); put("body", receipt.body); put("signature", receipt.signature) }
        return (said as? JsonObject)?.let { runCatching { json.decodeFromJsonElement<Owned>(it) }.getOrNull() }
    }

    // --- Demander -------------------------------------------------------------------------------

    private fun ask(action: JsonElement) = store.tellCore("sparks", action)
    private fun ask(name: String) = ask(JsonPrimitive(name))

    private fun click(action: JsonElement) {
        sparks { it.copy(busy = true, said = null) }
        ask(action)
    }

    fun hush() = sparks { it.copy(said = null) }
    fun buy(g: Goods) = when (g) {
        is Goods.Item -> Shop.deal(g)?.let { deal(g, it, null) } ?: click(action("buy", pair(g.family, g.n)))
        is Goods.Pack -> click(action("pack", JsonPrimitive(g.n)))
    }

    fun give(to: String, g: Goods) = when (g) {
        is Goods.Item -> Shop.deal(g)?.let { deal(g, it, to) } ?: click(action("gift") { put("to", to); put("item", pair(g.family, g.n)) })
        is Goods.Pack -> click(action("gift_pack") { put("to", to); put("pack", g.n) })
    }

    /** Acheter ou offrir un objet de la vitrine. Jamais plus que le prix affiché, même si elle vient de changer. */
    private fun deal(g: Goods.Item, price: Int, to: String?) = click(action("deal") { put("item", pair(g.family, g.n)); put("price", price); if (to != null) put("to", to) })

    /** Met un objet dans ma liste d'envies, ou l'en retire. */
    fun wish(g: Goods.Item, on: Boolean) = click(action("wish") { put("item", pair(g.family, g.n)); put("on", on) })

    fun history() {
        sparks { it.copy(lost = false) }
        ask("history")
    }

    fun send(to: String, amount: Int) = click(action("send") { put("to", to); put("amount", amount) })
    fun sendLimit(n: Int) = click(action("send_limit", JsonPrimitive(n)))
    fun playLimit(n: Int?) = click(action("play_limit", n?.let(::JsonPrimitive) ?: JsonNull))
    /** Le code d'un ami ou d'un créateur : le registre sait lequel c'est. Celui d'avant les codes créateur ne lirait pas « invite ». */
    fun sponsor(code: String) = click(
        if (wallet?.invites == true) action("invite") { put("code", code.trim()); put("from", "other") } else action("sponsor", JsonPrimitive(code.trim())),
    )
    fun redeem(code: String) = click(action("redeem", JsonPrimitive(code.trim())))
    /** `picture` : une capture, en JPEG. */
    fun feedback(topic: String, text: String, picture: ByteArray? = null) = click(action("feedback") {
        put("topic", topic); put("text", clean(text)); put("version", now.me.version); put("name", account.nickname)
        if (picture != null) put("picture", android.util.Base64.encodeToString(picture, android.util.Base64.NO_WRAP))
    })
    /** Rend l'achat où se trouve cet objet. */
    fun giveBack(item: List<Int>) = click(action("return", pair(item[0], item[1])))

    /** Les badges de ma carte. L'écran les montre tout de suite. */
    fun showMedals(list: List<Int>) {
        sparks { it.copy(owned = it.owned?.copy(shown = list)) }
        ask(action("show", JsonArray(list.map(::JsonPrimitive))))
    }
    fun erase() = click(JsonPrimitive("erase"))

    /** Efface mon compte Sparks, et attend que ce soit fait. Vrai aussi si je n'en ai pas. */
    suspend fun eraseNow(): Boolean {
        if (account.sparksErased) return true
        erase()
        kotlinx.coroutines.withTimeoutOrNull(45_000) { store.state.first { it.account.sparksErased || it.sparks.said?.bad == true } }
        sparks { it.copy(busy = false) }
        return account.sparksErased
    }
    fun stake(t: Table) = click(staking(t))

    /** Déposer ma mise, pour le partage que la table annonce. */
    private fun staking(t: Table) = when {
        t.kind != Kind.Poker -> action("wager") { put("table", t.id); put("amount", t.stake) }
        t.places > 1 -> action("stake_shared") { put("table", t.id); put("amount", t.stake); put("places", t.places) }
        else -> action("stake") { put("table", t.id); put("amount", t.stake) }
    }
    fun bring(table: String, amount: Long, before: Long) = click(action("bring") { put("table", table); put("amount", amount); put("before", before) })

    private fun pair(a: Int, b: Int) = JsonArray(listOf(JsonPrimitive(a), JsonPrimitive(b)))

    /** Une page qui montre mon solde est ouverte : il se redemande, au cas où le registre n'aurait pas pu me prévenir. */
    fun refresh() {
        if (now.sparks.busy || account.sparksOff || !due(opened, BEAT)) return
        opened = clock()
        ask("open")
    }

    /** Un autre compte vient de prendre la place du mien. */
    fun changedHands() {
        opened = null
        asked.clear()
        last = null
        quests.clear()
        wins.clear()
        worn.clear()
        telling = false
        fresh = false
        follow(false)
        Shop.show(null)
        sparks { Sparks() }
        store.scope.launch { account.sparksReceipt?.let { check(now.me.identity, it) }?.let { o -> sparks { it.copy(owned = o) } } }
        store.offers.changedHands()
    }

    fun refuse(off: Boolean) {
        store.patch { put("sparks_off", off) }
        opened = null
        asked.clear()
        follow(false)
        Shop.show(null)
        sparks { it.copy(wallet = null, busy = false, said = null, moves = null) }
        tick()
    }

    /** Je viens de faire ceci : c'est peut-être une première fois, ou un défi du jour. */
    fun did(what: String) {
        val day = today()
        if (account.sparksOff || account.deeds[what] == day) return
        // Gardé dans un fichier : fermer l'app avant la réponse du registre ne le perd pas.
        deeds(account.deeds + (what to day))
    }

    private fun deeds(all: Map<String, Long>) = store.patch { put("deeds", json.encodeToJsonElement(all)) }

    /** Le registre fait foi : ce qu'il a payé n'est plus à demander, et un compte qu'il sait sauvegardé l'est. */
    private fun settleDeeds(w: Wallet) {
        val day = today()
        val left = account.deeds.filter { (what, at) -> at == day || (Rules.FIRSTS.any { it.first == what } && !w.did(what)) }
        if (left.size != account.deeds.size) deeds(left)
        if (!account.backedUp && w.did("backup")) store.patch { put("backed_up", true) }
    }

    // --- Ce que je peux ----------------------------------------------------------------------------

    fun owns(family: Int, n: Int) = n == 0 || Shop.free(family, n) || now.sparks.owned?.has(family, n) == true

    fun name(identity: String): String = when {
        identity.isEmpty() -> tr("un compte effacé")
        else -> account.friends.find { it.identity == identity }?.name
            ?: now.server?.people?.values?.find { it.identity == identity }?.nickname ?: "#${tagOf(identity)}"
    }

    /** À qui je peux donner : mes amis, puis les autres personnes du serveur. */
    fun people(): List<Pair<String, String>> {
        val s = now.server
        val friends = account.friends.map { it.identity to it.name }.sortedBy { it.second.lowercase() }
        val here = s?.people?.values.orEmpty().filter { !s!!.isBot(it) }.map { it.identity to it.nickname }.sortedBy { it.second.lowercase() }
        return (friends + here).filter { it.first.isNotEmpty() && it.first != now.me.identity }.distinctBy { it.first }
    }

    // --- Le temps qui passe ---------------------------------------------------------------------------

    fun tick() {
        if (!read || !Shop.live) return
        val a = account
        // Une tenue choisie avant les Sparks perd ce qui n'est pas à moi, une fois qu'on en est sûr.
        if (fresh || a.sparksOff) {
            val mine = Shop.earned(a.skin, ::owns)
            if (mine != a.skin.dropLastWhile { it == 0 }) store.skin(mine)
        }
        if (a.nickname.isBlank() || a.sparksOff) return
        // App fermée et rien en cours : le registre peut attendre.
        val awake = store.shell.visible || now.phase != Phase.Off || wager != null || cash != null
        follow(awake && wallet != null)
        if (!awake) return
        if (wallet == null && due(opened, 300_000)) {
            opened = clock()
            ask("open")
        }
        wallet?.let { w ->
            for ((first, _) in Rules.FIRSTS) if (!w.did(first) && first !in asked && hasDone(first)) {
                asked += first
                ask(action("first", JsonPrimitive(first)))
            }
        }
        invited()
        challenges()
        victories()
        firstWorn()
        wagers()
        if (due(beaten, BEAT)) voiceBeat()?.let {
            beaten = clock()
            ask(it)
        }
    }

    private fun follow(on: Boolean) {
        if (on == following) return
        following = on
        store.tellCore("sparks_follow") { put("on", on) }
        // Pendant que je n'écoutais pas, mon compte a pu changer.
        if (on) refresh()
    }

    /** Le registre dit que mon compte a changé : des Sparks reçus, un objet offert, un pot gagné… */
    fun changed() {
        if (account.sparksOff) return
        opened = clock()
        ask("open")
        wager?.takeIf { it.won != null }?.said = null
        cash?.takeIf { it.said?.second == true }?.said = null
    }

    /** Donne le code tapé au premier lancement, dès que mon compte Sparks est ouvert. */
    private fun invited() {
        val code = account.sponsorCode.trim()
        val w = wallet ?: return
        if (code.isEmpty() || now.sparks.busy) return
        if (w.sponsored && (w.invited != null || !w.invites)) store.patch { put("sponsor_code", "") }
        else if (due(offered, BEAT)) {
            offered = clock()
            sponsor(code)
        }
    }

    /** Sa réponse se dit dans une bulle : je ne suis pas sur la page Sparks. */
    private fun answered(text: String, bad: Boolean) {
        if (account.sponsorCode.isEmpty()) return
        store.patch { put("sponsor_code", "") }
        store.toast(text, error = bad, long = true)
    }

    private fun challenges() {
        val daily = wallet?.daily ?: return
        val day = today()
        if (daily.day != day) return refresh()
        for (q in daily.quests) {
            val quest = q[0].text() ?: continue
            if (q[1].flag() || (quest to day) in quests || !questDone(quest, day)) continue
            quests += quest to day
            ask(action("quest", JsonPrimitive(quest)))
        }
    }

    /** Une partie gagnée compte pour les badges. Sans réponse, elle se redit. */
    private fun victories() {
        now.play.table?.takeIf { now.play.wonByMe() && it.id !in wins }?.let { wins[it.id] = it.kind.name.lowercase() to false }
        if (wallet?.badges != true) return
        for ((table, win) in wins.entries.toList()) if (!win.second) {
            wins[table] = win.first to true
            ask(action("won") { put("game", win.first); put("table", table) })
        }
    }

    /** Un achat porté ne se rend plus que dans l'heure : le registre doit savoir que je m'en sers. */
    private fun firstWorn() {
        val a = account
        for (bought in wallet?.returns?.purchases.orEmpty()) if (!bought.worn) for (item in bought.items) {
            val (family, n) = item
            val used = when (family) {
                Shop.voiceFamily -> Shop.speakers.find { it.id == a.soundSpeaker }?.number == n
                Shop.pokeFamily -> a.pokeStyle == n
                else -> a.skin.withIndex().any { (place, v) -> v == n && com.zogmate.flame.familyAt(place) == family }
            }
            if (used) worn += item
        }
        if (telling || worn.isEmpty()) return
        telling = true
        ask(action("worn", JsonArray(worn.map { pair(it[0], it[1]) })))
    }

    private fun questDone(quest: String, day: Long): Boolean {
        if (account.deeds[quest] == day) return true
        if (!now.online) return false
        return when (quest) {
            "watch" -> now.watching != null
            "win" -> now.play.wonByMe()
            "trio" -> company() >= 3 && !now.inCall
            "call" -> now.inCall && now.server!!.people.size >= 2
            else -> false
        }
    }

    private fun hasDone(first: String): Boolean {
        val a = account
        return first in account.deeds || when (first) {
            "flame" -> a.lookSet || a.skinSet || a.shape != 0
            "server" -> now.online && !now.inCall
            "friend" -> a.friends.isNotEmpty()
            "call" -> now.online && now.inCall && now.server!!.people.size >= 2
            "backup" -> a.backedUp
            "share" -> now.online && watched()
            "game" -> now.online && now.play.playing()
            "win" -> now.online && now.play.wonByMe()
            else -> false
        }
    }

    /** Combien nous sommes dans mon canal, moi compris. Zéro : je suis seul, ou en AFK. */
    private fun company(): Int {
        val s = now.server?.takeIf { now.online } ?: return 0
        // Une personne dont la connexion vient de tomber peut y être deux fois.
        val here = s.inside(s.myChannel).distinctBy { it.identity }.size
        return if (s.afkChannel == s.myChannel || here < 2) 0 else here
    }

    private fun watched() = now.showing != null && !now.server?.viewers?.get(now.server?.me).isNullOrEmpty()

    /** Ce que je dis au registre quand je suis en vocal avec quelqu'un : que deux personnes sont ensemble, pas où. */
    private fun voiceBeat(): JsonElement? {
        val people = company().takeIf { it > 0 } ?: return null
        val s = now.server ?: return null
        return action("beat") {
            put("room", store.sha("${s.fingerprint}|${s.myChannel}|${today()}"))
            put("shared", watched()); put("game", now.play.playing()); put("people", people.coerceAtMost(Rules.CROWD_PEOPLE))
        }
    }

    // --- Les réponses -------------------------------------------------------------------------------

    fun hears(e: JsonObject) {
        val action = e["action"] ?: return
        val kind = action.kind
        val clicked = kind in CLICKED
        val opening = kind == "open" && wallet == null
        if (clicked || opening) sparks { it.copy(busy = false) }
        val error = e["error"].text()
        if (error != null) return refused(action, kind, error, clicked || opening)
        val answer = e["answer"] as? JsonObject ?: return
        val new = json.decodeFromJsonElement<Wallet>(answer["state"] ?: return)
        val owned = json.decodeFromJsonElement<Owned>(e["owned"] ?: return)
        val receipt = json.decodeFromJsonElement<Receipt>(answer["receipt"] ?: return)
        val first = account.sparksReceipt == null
        val gains = new.gains.map { it[1].count() to told(it[0]) } + unannounced(last, new) + gifts(new.received) + rewards(new.feedbacks.orEmpty()) +
            new.season?.let { weeklies(last?.season, it) + tiers(it, first) }.orEmpty()
        store.gains(gains)
        wagerAnswer(action, new.stake, answer["ticket"] as? JsonObject)
        // Première fois : dire ce qui commence, et où le lire en détail.
        if (kind == "open" && first) store.toast(
            tr("Tu gagnes des Sparks en parlant avec tes amis. Ce que Zogmate envoie pour les compter est écrit dans la page Sparks, onglet Toi."), long = true,
        )
        val creator = new.invited?.takeIf { kind == "invite" && wallet?.invited == null }
        if (clicked || opening) sparks { it.copy(said = null, done = it.done + 1) }
        if (kind == "erase") {
            // Ce reçu vide remplace l'ancien sur les serveurs.
            sparks { it.copy(owned = owned) }
            store.patch { put("sparks_receipt", json.encodeToJsonElement(receipt)) }
            erased()
            return prove()
        }
        fun tell(text: String) = sparks { it.copy(said = Said(text, false, kind)) }
        val args = (action as? JsonObject)?.get(kind)
        when (kind) {
            "worn" -> {
                telling = false
                worn -= (args as JsonArray).map { i -> (i as JsonArray).map { it.count() } }.toSet()
            }
            "return" -> {
                val item = (args as JsonArray).map { it.count() }
                wallet?.returns?.purchases?.find { item in it.items }?.let { bought ->
                    worn -= bought.items.toSet()
                    // La tenue perd ses objets toute seule. La voix et l'animation reviennent aux premières.
                    store.patch {
                        for ((family, n) in bought.items) {
                            if (family == Shop.voiceFamily && Shop.speakers.find { it.id == account.soundSpeaker }?.number == n) put("sound_speaker", "")
                            if (family == Shop.pokeFamily && account.pokeStyle == n) put("poke_style", 0)
                        }
                    }
                    tell(tr("Remboursé : {} Sparks te reviennent.", amount(bought.price.toLong())))
                }
            }
            "invite" -> creator?.let { tell(tr("Code {} enregistré ! Un objet est à toi, et {} Sparks arrivent après {} jours de vocal.", it.name, Rules.WELCOMED, Rules.CREATOR_DAYS)) }
            "redeem" -> if (owned.all) tell(tr("Tous les objets sont à toi, ceux à venir aussi."))
            "send" -> tell(tr("{} Sparks envoyés à {}.", (args as JsonObject)["amount"].text(), name(args["to"].text() ?: "")))
            "gift", "gift_pack" -> tell(tr("Ton cadeau est chez {}.", name((args as JsonObject)["to"].text() ?: "")))
            "deal" -> (args as JsonObject)["to"].text()?.let { tell(tr("Ton cadeau est chez {}.", name(it))) }
            "wish" -> tell(if ((args as JsonObject)["on"].flag()) tr("C'est dans ta liste d'envies. Les personnes de ton serveur la voient sur ton profil.") else tr("Retiré de ta liste d'envies."))
            "feedback" -> tell(tr("Merci ! Ton feedback est envoyé, tu peux le suivre plus bas."))
            "buy" -> (args as JsonArray).let { (family, n) ->
                if (family.count() == Shop.voiceFamily) Shop.speakers.find { it.number == n.count() }?.let { v -> store.patch { put("sound_speaker", v.id) } }
            }
        }
        if (kind == "invite" || kind == "sponsor") answered(
            if (creator != null) tr("Code {} enregistré ! Un objet est à toi, et {} Sparks arrivent après {} jours de vocal.", creator.name, Rules.WELCOMED, Rules.CREATOR_DAYS)
            else tr("Parrainage enregistré ! Après {} jours de vocal avec ton parrain, tu gagnes {} Sparks.", Rules.SPONSOR_DAYS, Rules.SPONSORED), false,
        )
        val presents = presents(new.presents, owned)
        medal(owned)
        Shop.show(new.shop)
        sparks { it.copy(owned = owned, wallet = new.copy(moves = emptyList()), moves = if (kind == "history") new.moves else it.moves) }
        if (kind != "wish") showcase(new, owned)
        last = new
        settleDeeds(new)
        fresh = true
        if (account.sparksErased || account.sparksReceipt != receipt) {
            store.patch { put("sparks_erased", false); put("sparks_receipt", json.encodeToJsonElement(receipt)) }
            prove()
        }
        announce(presents)
    }

    private fun refused(action: JsonElement, kind: String, code: String, shown: Boolean) {
        fun say(text: String) = sparks { it.copy(said = Said(text, true, kind)) }
        val args = (action as? JsonObject)?.get(kind)
        // Le registre n'a pas pu répondre : le code du premier lancement sera redonné.
        if ((kind == "invite" || kind == "sponsor") && code in LOST_CODE) answered(refusal(code), true)
        if (kind == "erase" && code == "not_opened") return erased()
        if (code == "not_opened" && kind !in CLICKED) sparks { it.copy(wallet = null) }
        when {
            // À refaire quand le registre répondra.
            kind == "first" -> if (again(code)) {
                sparks { it.copy(wallet = null) }
                asked -= args.text() ?: ""
            }
            kind == "quest" && again(code) -> {
                sparks { it.copy(wallet = null) }
                quests.removeAll { it.first == args.text() }
            }
            kind == "won" -> if (again(code)) {
                sparks { it.copy(wallet = null) }
                (args as? JsonObject)?.get("table").text()?.let { id -> wins[id]?.let { wins[id] = it.first to false } }
            }
            kind == "worn" -> {
                // À redire quand le registre répondra.
                telling = false
                sparks { it.copy(wallet = null) }
            }
            kind == "show" -> {
                store.toast(refusal(code), error = true)
                store.scope.launch { account.sparksReceipt?.let { check(now.me.identity, it) }?.let { o -> sparks { it.copy(owned = o) } } }
            }
            kind == "history" -> sparks { it.copy(lost = true) }
            code == "network" && (kind in setOf("send", "gift", "gift_pack", "return") || (args as? JsonObject)?.get("to").text() != null) -> {
                // Le don, ou l'achat rendu, est peut-être parti : le solde le dira.
                say(tr("Pas de réponse. Vérifie ton solde avant de recommencer."))
                ask("open")
            }
            shown -> {
                // Assis à la table, je ne vois pas la page des Sparks.
                if (kind in STAKING && wager?.table == (args as? JsonObject)?.get("table").text()) store.toast(refusal(code), error = true)
                say(refusal(code))
            }
            kind == "rebuy" -> store.toast(refusal(code), error = true)
        }
    }

    /** Mon compte n'existe plus : ne pas en rouvrir un sans moi. */
    private fun erased() {
        refuse(true)
        store.patch {
            put("sparks_erased", true); put("sparks_gift_seen", 0); put("sparks_present_seen", 0); put("sparks_feedback_seen", 0); put("sparks_shop_seen", 0)
            put("deeds", JsonObject(emptyMap())); put("sparks_season_seen", pair(0, 0)); put("sparks_medal_seen", 0); put("sparks_badges_seen", JsonArray(emptyList()))
        }
        store.toast(tr("Ton compte Sparks est effacé."))
    }

    /** Donne ma preuve au serveur courant, s'il ne l'a pas déjà. */
    fun prove() {
        val s = now.server ?: return
        val receipt = account.sparksReceipt ?: return
        if (!Shop.live || s.protocol < 27 || !s.described || now.sparks.owned == null || s.proofs[now.me.identity]?.body == receipt.body) return
        store.sendRaw("SetReceipt", json.encodeToJsonElement(receipt))
    }

    // --- Ce qui s'annonce ------------------------------------------------------------------------------

    /** Les dons que je n'ai pas encore vus. Sur un nouvel appareil, les plus vieux sont passés sous silence. */
    private fun gifts(received: List<Received>): List<Pair<Int, String>> {
        val last = received.lastOrNull()?.n ?: 0
        if (last == account.giftSeen) return emptyList()
        // Moins de dons qu'avant : le compte a été effacé, puis rouvert.
        val seen = if (last < account.giftSeen) 0 else account.giftSeen
        store.patch { put("sparks_gift_seen", last) }
        return received.filter { it.n > seen && it.at >= seconds() - 7 * DAY }.map { it.amount to tr("cadeau de {}", name(it.from)) }
    }

    private fun rewards(mine: List<Opinion>): List<Pair<Int, String>> {
        val all = mine.flatMap { it.gains }
        val seen = account.feedbackSeen
        val last = all.maxOfOrNull { it[0] } ?: 0
        if (last <= seen) return emptyList()
        store.patch { put("sparks_feedback_seen", last) }
        return all.filter { it[0] > seen && it[0] >= seconds() - 7 * DAY }.map { (_, n) ->
            n.toInt() to if (n.toInt() == Rules.FEEDBACK_ACCEPTED) tr("ton feedback est retenu") else tr("ton feedback est traité")
        }
    }

    /** Les défis de la semaine qui viennent d'être payés. Pas au changement de semaine : ceux d'avant n'y sont plus. */
    private fun weeklies(before: Season?, now: Season) = now.weekly.filter { w ->
        w[3].flag() && before?.weekly.orEmpty().any { it[0] == w[0] && !it[3].flag() }
    }.map { 0 to tr("Quête réussie : {} (+{} étoiles)", weeklyName(it[0].text()), Rules.STARS_WEEKLY) }

    private fun tiers(season: Season, fresh: Boolean): List<Pair<Int, String>> {
        val seen = account.seasonSeen
        val from = if (seen.getOrNull(0) == season.n) seen.getOrNull(1) ?: 0 else 0
        val new = season.rewards.withIndex().filter { (i, r) -> r.got && i + 1 > from }
        val last = new.lastOrNull()?.let { it.index + 1 } ?: from
        if (listOf(season.n, last) != seen) store.patch { put("sparks_season_seen", pair(season.n, last)) }
        // Cet appareil découvre mon compte : les anciens paliers se taisent.
        if (fresh) return emptyList()
        return new.map { (i, r) ->
            if (r.item == null) r.amount to tr("palier {} de la saison", i + 1)
            else 0 to tr("palier {} de la saison : « {} » est à toi", i + 1, itemName(r.item))
        }
    }

    private fun presents(all: List<Present>, owned: Owned): List<Present> {
        val last = all.lastOrNull()?.n ?: 0
        if (last == account.presentSeen) return emptyList()
        val seen = if (last < account.presentSeen) 0 else account.presentSeen
        store.patch { put("sparks_present_seen", last) }
        return all.filter { it.n > seen && it.at >= seconds() - 7 * DAY && owned.has(it.item[0], it.item[1]) }
    }

    private fun announce(new: List<Present>) {
        val last = new.lastOrNull() ?: return
        // Un nom seulement s'ils viennent tous de la même personne.
        val from = last.from.takeIf { f -> f.isNotEmpty() && new.all { it.from == f } }?.let(::name)
        val text = if (new.size > 3) {
            if (from != null) tr("{} t'a offert {} objets. À toi de les essayer !", from, new.size) else tr("On t'a offert {} objets. À toi de les essayer !", new.size)
        } else {
            val names = new.joinToString(", ") { presentName(it.item) }
            if (from != null) tr("{} t'a offert : {}.", from, names) else tr("On t'a offert : {}.", names)
        }
        store.alertGame(Effect.Play("gift"))
        store.alertGame(Effect.Alert("gift", "sparks", tr("Un cadeau pour toi"), text))
        if (store.shell.visible) store.toast(text, long = true)
    }

    /** Une envie est dans la vitrine d'aujourd'hui : le dire une fois. */
    private fun showcase(w: Wallet, owned: Owned) {
        val day = w.shop?.day?.takeIf { it > account.shopSeen } ?: return
        val (item, price) = owned.wishes.firstNotNullOfOrNull { i -> Shop.deal(Goods.Item(i[0], i[1]))?.let { i to it } } ?: return
        store.patch { put("sparks_shop_seen", day) }
        val text = tr("« {} », de ta liste d'envies, est dans la vitrine aujourd'hui : {} Sparks.", itemName(item), price)
        store.alertGame(Effect.Play("gift"))
        store.alertGame(Effect.Alert("gift", "vitrine", tr("Vitrine du jour"), text))
        if (store.shell.visible) store.toast(text, long = true)
    }

    private fun medal(owned: Owned) {
        val fresh = (owned.badges + if (owned.alpha) listOf(54) else emptyList()).filter { it !in account.badgesSeen }
        if (fresh.isNotEmpty()) {
            store.patch { put("sparks_badges_seen", JsonArray((account.badgesSeen + fresh).map(::JsonPrimitive))) }
            // Un nouvel appareil retient ceux d'avant sans rien dire.
            val one = fresh.singleOrNull()?.let(Medals::find)
            if (account.sparksReceipt != null) {
                if (one != null) store.toast(tr("Nouveau badge : {}. {}.", com.zogmate.model.td(one.name), com.zogmate.model.td(one.goal)), long = true)
                else if (fresh.size > 1) store.toast(tr("{} nouveaux badges sur ton profil.", fresh.size), long = true)
            }
        }
        val since = owned.since ?: return
        val got = Medals.earned(since)
        val seen = account.medalSeen
        if (got == seen) return
        val known = account.sparksReceipt != null
        store.patch { put("sparks_medal_seen", got) }
        val badge = Medals.find(got) ?: return
        if (got > seen && known) store.toast(tr("Nouveau badge : {}. {}.", com.zogmate.model.td(badge.name), Medals.member(since)), long = true)
    }

    // --- Les mises ----------------------------------------------------------------------------------------

    private fun settle() {
        settled = wager?.table
        wager = null
    }

    /** Tient le registre au courant de la partie où j'ai misé. */
    private fun wagers() {
        val p = now.play
        val t = p.table
        if (t != null && t.stake > 0 && checked != t.id to t.stake) {
            // On va me proposer de miser : mon solde a pu changer ailleurs.
            checked = t.id to t.stake
            ask("open")
        }
        // Le gérant a changé la mise : la mienne me revient.
        val before = paidAt
        if (before != null && t?.me != null && t.id != before && t.stage == Stage.Waiting && !t.seats[t.me].paid && !p.hosting(now.me.identity)) store.toast(tr("{} : les réglages ont changé, tes Sparks te sont rendus.", t.kind.title))
        paidAt = t?.takeIf { it.stage == Stage.Waiting && it.me != null && it.seats[it.me].paid }?.id
        // Assis à un tournoi en cours, qui attend ma mise. Ou Zogmate a redémarré en pleine partie : elle y est toujours.
        if (wager == null && t?.me != null && t.stake > 0 && !t.finished && (entering(p, t, t.me) || (t.seats[t.me].paid && settled != t.id))) {
            wager = Wager(t)
            settled = null
        }
        cashgame(p)
        val w = wager ?: return
        val table = t?.takeIf { it.id == w.table }
        if (!w.even && table != null) {
            w.hearOrder(table, p.prizes.size)
            w.seen()
            w.channel = table.channel
        }
        if (table == null && !now.online) {
            w.lost = true
            w.gone = null
        }
        val here = now.server?.myChannel ?: 0
        val claim = w.won
        val (what, every) = when {
            claim != null -> claim to CLAIM
            // Connexion perdue : je peux revenir. Le registre patiente un moment.
            table == null && !now.online -> return
            w.even -> w.evenNews(table, here) ?: return
            table?.me != null -> progress(w, p, table, table.me)
            table == null && w.started -> w.vanished(here) ?: return
            // J'ai quitté la table.
            else -> about(if (w.started) "concede" else "unstake", w.table) to BEAT
        }
        val said = w.said
        if (said == null || said.first != what || clock() - said.second >= every) {
            w.said = what to clock()
            ask(what)
        }
    }

    /** J'arrive en cours de partie : ma place attend ma mise. */
    private fun entering(p: Play, t: Table, me: Int) = p.felt?.rebuy == "Asked" && !t.seats[me].paid

    private fun progress(w: Wager, p: Play, t: Table, me: Int): Pair<JsonElement, Long> {
        val players = t.paid
        return when (t.stage) {
            Stage.Waiting -> playing(t.id, 0) to BEAT
            Stage.Poker -> {
                w.started = true
                val hand: Hand? = t.poker?.hands?.getOrNull(me)
                when {
                    entering(p, t, me) -> staking(t) to RETRY
                    // Trop tard : si ma mise est partie, elle me revient.
                    !t.seats[me].paid -> about("concede", t.id) to BEAT
                    hand?.status != Status.Out -> playing(t.id, players) to BEAT
                    // Je me recave : la table m'attend.
                    p.felt?.rebuy == "Asked" -> action("rebuy") { put("table", t.id); put("entry", (p.felt.entries.getOrNull(me) ?: 1) + 1) } to RETRY
                    // Tant que je peux revenir, je n'ai pas perdu.
                    p.felt?.rebuy == "Open" || p.coming(me) > 0 -> playing(t.id, players) to BEAT
                    // Encore trop de joueurs devant moi : ma place n'est pas payée. Sinon, le classement dira ce que j'ai gagné.
                    t.poker.hands.withIndex().count { (i, h) -> h.status != Status.Out || p.coming(i) > 0 } >= p.prizes.size -> about("concede", t.id) to BEAT
                    else -> playing(t.id, players) to BEAT
                }
            }
            else -> about("concede", t.id) to BEAT
        }
    }

    private fun cashgame(p: Play) {
        val here = p.table?.takeIf { p.cash }
        // Zogmate a redémarré : mes Sparks sont toujours sur la table.
        if (cash == null && here?.me != null && (p.felt?.brought ?: 0) > 0 && cashed != here.id) cash = Session(here.id)
        val s = cash ?: return
        var leaves = true
        if (here?.id == s.table) {
            s.lost = null
            s.hand = p.felt!!.hand
            s.nets = p.felt.nets
            leaves = here.me == null
        } else if (!now.online) {
            // Je peux revenir : mes Sparks m'attendent un moment.
            val since = s.lost ?: clock().also { s.lost = it }
            if (clock() - since < LOST) return
        }
        val said = s.said
        if (said != null && said.first == s.hand && said.second == leaves && clock() - said.third < if (leaves) AGAIN else BEAT) return
        s.said = Triple(s.hand, leaves, clock())
        ask(action(if (leaves) "cash_out" else "books") { put("table", s.table); put("hand", s.hand); put("nets", JsonArray(s.nets)) })
    }

    private fun wagerAnswer(action: JsonElement, stake: Stake?, ticket: JsonObject?) {
        val kind = action.kind
        val table = ((action as? JsonObject)?.get(kind) as? JsonObject)?.get("table").text() ?: return
        when (kind) {
            "bring" -> {
                cash = Session(table)
                cashed = null
            }
            "cash_out" -> if (cash?.table == table && (stake == null || stake.fate == "cashed")) {
                cash = null
                cashed = table
                if (stake != null && stake.pot > 0) store.toast(tr("Tu quittes la table avec {} Sparks.", amount(stake.pot.toLong())))
            }
        }
        if (ticket != null && (kind in STAKING || kind == "rebuy" || kind == "bring")) {
            // La table a pu changer entre-temps : la mise se reprend.
            if (kind in STAKING && wager?.table != table) wager = now.play.table?.takeIf { it.id == table }?.let(::Wager) ?: Wager(table, kind == "wager", 0)
            if (now.play.table?.id == table) store.games.act("Ticket", ticket)
        }
        val w = wager?.takeIf { it.table == table && (kind in STAKING || kind in setOf("unstake", "playing", "rebuy", "concede", "claim", "ranking")) } ?: return
        // Reprise, ou rendue avant le début.
        if (stake == null) return settle()
        w.pot = stake.pot
        when (stake.fate) {
            "won" -> {
                settle()
                // Un registre d'avant le partage ne dit pas ce que j'ai gagné : tout.
                val shared = stake.won in 1 until stake.pot
                store.gains(listOf(if (shared) stake.won to tr("ta part du pot") else stake.pot to tr("tu remportes la partie")))
            }
            "lost" -> settle()
            "refunded" -> {
                settle()
                store.toast(tr("Les mises ont été rendues : chacun retrouve ses Sparks."))
            }
        }
        // J'ai concédé : il ne me reste rien à dire.
        if (kind == "concede") settle()
    }
}

/** Je joue avec quelqu'un, la partie est en cours. */
fun Play.playing(): Boolean {
    val t = table ?: return false
    return t.me != null && t.seats.size > 1 && t.runs
}

/** La partie est finie, et je l'ai gagnée. */
fun Play.wonByMe(): Boolean {
    val t = table ?: return false
    val me = t.me ?: return false
    return when (t.stage) {
        Stage.Over -> t.over.size > 1 && t.over.first() == me
        Stage.Refuge -> t.night?.takeIf { it.phase == NightPhase.Over }?.let { (it.ending == "Chores" || it.ending == "Chased") != it.blows(me) } == true
        Stage.Wolves -> t.village?.takeIf { it.phase == WolfPhase.Over }?.let { me in it.winners } == true
        else -> false
    }
}

/** Mon solde ne se montre pas pendant que je partage mon écran, si je l'ai choisi. */
val State.veiled get() = account.shareHidesSparks && showing == Show.Screen
val State.balance get() = sparks.wallet?.balance?.takeIf { !account.sparksOff }

/** Ma limite de jeu m'empêche de miser autant aujourd'hui. */
fun State.playedEnough(n: Long) = (sparks.wallet?.play?.left ?: Int.MAX_VALUE) < n

fun veil() = tr("Ton solde est caché pendant ton partage.")
fun played() = tr("Ta limite de jeu ne te laisse pas miser autant aujourd'hui.")

/** Le texte tel que le registre l'accepte : sans tabulation ni autre caractère invisible. */
fun clean(text: String) = text.replace("\r\n", "\n").replace('\t', ' ').filter { it == '\n' || !it.isISOControl() }.trim()

fun refusal(code: String) = when (code) {
    "not_enough" -> tr("Il te manque des Sparks.")
    "already_owned" -> tr("Tu l'as déjà.")
    "unknown_item" -> tr("Cet objet n'est pas encore en vente.")
    "unknown_code" -> tr("Ce code n'existe pas.")
    "code_expired" -> tr("Ce code n'est plus valable.")
    "code_spent" -> tr("Ce code a déjà été utilisé.")
    "tier_reached" -> tr("Tu as déjà cet avantage, ou un plus grand. Le code n'est pas perdu.")
    "already_invited" -> tr("Tu as déjà donné un code créateur.")
    "already_sponsored" -> tr("Tu as déjà un parrain.")
    "too_late_for_sponsor" -> tr("Le code d'un parrain se donne dans la semaine qui suit ton arrivée.")
    "not_returnable" -> tr("Cet achat ne se rembourse plus.")
    "returned_enough" -> tr("Tu as fait tes remboursements du mois.")
    "they_own_it" -> tr("Cette personne l'a déjà.")
    "no_account" -> tr("Cette personne n'a pas activé ses Sparks.")
    "too_soon" -> tr("Tu pourras envoyer des Sparks une semaine après ton arrivée.")
    "sent_enough" -> tr("Tu as atteint ta limite d'envoi pour aujourd'hui.")
    "received_enough" -> tr("Cette personne a déjà beaucoup reçu aujourd'hui. Réessaie demain.")
    "played_enough" -> played()
    "pot_closed" -> tr("Cette partie ne prend plus de mise.")
    "feedback_enough" -> tr("Tu as déjà envoyé beaucoup de feedbacks aujourd'hui. Réessaie demain.")
    "price_changed" -> tr("La vitrine vient de changer : regarde le nouveau prix.")
    "wishes_full" -> tr("Ta liste d'envies est pleine : enlève d'abord un objet.")
    "too_many" -> tr("Trop de demandes. Réessaie dans une minute.")
    else -> tr("Les Sparks sont injoignables. Réessaie plus tard.")
}

/** Ce qui s'annonce : une quête dit qu'elle est réussie. */
private fun told(gain: JsonElement) = if (gain.kind in setOf("first", "quest", "week", "days")) tr("Quête réussie : {}", reason(gain)) else reason(gain)

/** Les quêtes payées depuis `before` sans que `now` en parle : la réponse s'est perdue, ou un autre de mes appareils les a réussies. */
fun unannounced(before: Wallet?, now: Wallet): List<Pair<Int, String>> {
    if (before == null) return emptyList()
    fun known(kind: String, what: String) = now.gains.any { it[0].kind == kind && ((it[0] as? JsonObject)?.get(kind)).text() == what }
    val firsts = Rules.FIRSTS.filter { (f, _) -> now.did(f) && !before.did(f) && !known("first", f) }.map { (f, n) -> n to tr("Quête réussie : {}", firstName(f)) }
    val old = before.daily?.takeIf { it.day == now.daily?.day }?.quests.orEmpty()
    val quests = now.daily?.quests.orEmpty().filter { q -> q[1].flag() && old.any { it[0] == q[0] && !it[1].flag() } }
        .mapNotNull { it[0].text() }.filter { !known("quest", it) }.map { Rules.QUEST to tr("Quête réussie : {}", questName(it)) }
    return firsts + quests
}

/** Le dernier achat où `wanted` trouve son objet, s'il peut encore se rendre. */
fun State.undoable(wanted: (List<Int>) -> Boolean): Returnable? =
    sparks.wallet?.returns?.takeIf { it.left > 0 && !account.sparksOff }?.purchases?.lastOrNull { seconds() < it.until && it.items.any(wanted) }

fun reason(gain: JsonElement): String {
    val inner = (gain as? JsonObject)?.values?.firstOrNull()
    return when (gain.kind) {
        "voice" -> tr("premier vocal du jour")
        "block" -> tr("une demi-heure de vocal")
        "share" -> tr("ton écran a été regardé")
        "week" -> tr("quatre jours de vocal cette semaine")
        "first" -> firstName(inner.text())
        "sponsor" -> tr("ton filleul est resté")
        "sponsored" -> tr("tu as été parrainé")
        "creator" -> tr("un nouveau venu avec ton code est resté")
        "welcome" -> tr("bienvenue de la part d'un créateur")
        "game" -> tr("tu as joué avec quelqu'un")
        "crowd" -> tr("du vocal à cinq ou plus")
        "days" -> tr("un palier de jours de vocal")
        "quest" -> questName(inner.text())
        else -> tr("code cadeau")
    }
}

fun questName(quest: String?) = when (quest) {
    "poke" -> tr("Poker quelqu'un")
    "watch" -> tr("Regarder l'écran de quelqu'un")
    "win" -> tr("Gagner une partie")
    "react" -> tr("Réagir à un message")
    "trio" -> tr("Être trois en vocal")
    "clip" -> tr("Enregistrer un clip")
    "dress" -> tr("Changer l'apparence de ta flamme")
    "call" -> tr("Passer un appel")
    else -> tr("Un nouveau défi : mets Zogmate à jour")
}

fun firstName(first: String?) = when (first) {
    "flame" -> tr("Personnaliser ta flamme")
    "server" -> tr("Rejoindre un serveur")
    "friend" -> tr("Ajouter un ami")
    "call" -> tr("Passer un appel")
    "backup" -> tr("Sauvegarder mon compte")
    "host" -> tr("Réunir trois personnes sur ton serveur")
    "share" -> tr("Montrer ton écran à quelqu'un")
    "game" -> tr("Jouer à un jeu de Zogmate")
    "win" -> tr("Gagner une partie")
    else -> tr("Enregistrer un clip")
}

fun weeklyName(quest: String?) = when (quest) {
    "days" -> tr("Venir en vocal trois jours différents")
    "shares" -> tr("Montrer ton écran deux jours différents")
    "challenges" -> tr("Réussir six défis du jour")
    "crowd" -> tr("Passer dix minutes en vocal à cinq")
    "blocks" -> tr("Passer quatre heures en vocal")
    "games" -> tr("Jouer ensemble deux jours différents")
    "weekend" -> tr("Venir en vocal samedi et dimanche")
    "perfect" -> tr("Réussir tous les défis d'un même jour")
    else -> tr("Un nouveau défi : mets Zogmate à jour")
}

fun itemName(item: List<Int>) = Shop.name(Goods.Item(item[0], item[1])).ifEmpty { tr("Un nouvel objet") }

fun presentName(item: List<Int>) = when (item[0]) {
    Shop.voiceFamily -> tr("voix « {} »", itemName(item))
    Shop.pokeFamily -> tr("animation de poke « {} »", itemName(item))
    else -> "« ${itemName(item)} »"
}
