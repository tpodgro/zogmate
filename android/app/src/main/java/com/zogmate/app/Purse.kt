package com.zogmate.app

import android.os.SystemClock
import com.zogmate.game.Hand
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
import com.zogmate.model.Rules
import com.zogmate.model.Season
import com.zogmate.model.Shop
import com.zogmate.model.Stake
import com.zogmate.model.Wallet
import com.zogmate.model.count
import com.zogmate.model.flag
import com.zogmate.model.text
import com.zogmate.model.tr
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
)

data class Said(val text: String, val bad: Boolean, val about: String)

private const val BEAT = 60_000L
private const val RETRY = 8_000L
private const val CLAIM = 20_000L
private const val AGAIN = 15_000L
private const val LOST = 200_000L

/** Ce qui se demande d'un geste : la réponse se lit à l'écran. */
private val CLICKED = setOf(
    "buy", "pack", "redeem", "sponsor", "invite", "send", "gift", "gift_pack", "send_limit", "play_limit", "stake", "bring", "feedback", "erase",
)

/** Ma mise dans une partie, tant que le registre ne l'a pas réglée. */
private class Wager(val table: String) {
    var pot = 0
    var said: Pair<JsonElement, Long>? = null
    var started = false
    var won = false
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
private val JsonElement.kind get() = (this as? JsonPrimitive)?.content ?: (this as? JsonObject)?.keys?.firstOrNull() ?: ""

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
    private var following = false
    private val asked = HashSet<String>()
    private val did = HashMap<String, Long>()
    private val quests = HashSet<Pair<String, Long>>()
    private var checked: Pair<String, Long>? = null
    private var wager: Wager? = null
    private var settled: String? = null
    private var cash: Session? = null

    /** La table qui attend de commencer, où ma mise est posée. */
    private var paidAt: String? = null
    private var cashed: String? = null

    val waging get() = wager != null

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
        is Goods.Item -> click(action("buy", pair(g.family, g.n)))
        is Goods.Pack -> click(action("pack", JsonPrimitive(g.n)))
    }

    fun give(to: String, g: Goods) = when (g) {
        is Goods.Item -> click(action("gift") { put("to", to); put("item", pair(g.family, g.n)) })
        is Goods.Pack -> click(action("gift_pack") { put("to", to); put("pack", g.n) })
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
        put("topic", topic); put("text", clean(text)); put("version", now.me.version)
        if (picture != null) put("picture", android.util.Base64.encodeToString(picture, android.util.Base64.NO_WRAP))
    })
    fun erase() = click(JsonPrimitive("erase"))
    fun stake(table: String, amount: Long) = click(action("stake") { put("table", table); put("amount", amount) })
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
        did.clear()
        quests.clear()
        fresh = false
        follow(false)
        sparks { Sparks() }
        store.scope.launch { account.sparksReceipt?.let { check(now.me.identity, it) }?.let { o -> sparks { it.copy(owned = o) } } }
    }

    fun refuse(off: Boolean) {
        store.patch { put("sparks_off", off) }
        opened = null
        asked.clear()
        follow(false)
        sparks { it.copy(wallet = null, busy = false, said = null) }
        tick()
    }

    /** Je viens de faire ceci : c'est peut-être une première fois, ou un défi du jour. */
    fun did(what: String) {
        did[what] = today()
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
        challenges()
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
        wager?.takeIf { it.won }?.said = null
        cash?.takeIf { it.said?.second == true }?.said = null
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

    private fun questDone(quest: String, day: Long): Boolean {
        if (did[quest] == day) return true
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
        return first in did || when (first) {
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
        val gains = new.gains.map { it[1].count() to reason(it[0]) } + gifts(new.received) + rewards(new.feedbacks.orEmpty()) +
            new.season?.let { weeklies(wallet?.season, it) + tiers(it, first) }.orEmpty()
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
            "invite" -> creator?.let { tell(tr("Code {} enregistré ! Un objet est à toi, et {} Sparks arrivent après {} jours de vocal.", it.name, Rules.WELCOMED, Rules.CREATOR_DAYS)) }
            "redeem" -> if (owned.all) tell(tr("Tous les objets sont à toi, ceux à venir aussi."))
            "send" -> tell(tr("{} Sparks envoyés à {}.", (args as JsonObject)["amount"].text(), name(args["to"].text() ?: "")))
            "gift", "gift_pack" -> tell(tr("Ton cadeau est chez {}.", name((args as JsonObject)["to"].text() ?: "")))
            "feedback" -> tell(tr("Merci ! Ton feedback est envoyé, tu peux le suivre plus bas."))
            "buy" -> (args as JsonArray).let { (family, n) ->
                if (family.count() == Shop.voiceFamily) Shop.speakers.find { it.number == n.count() }?.let { v -> store.patch { put("sound_speaker", v.id) } }
            }
        }
        val presents = presents(new.presents, owned)
        medal(owned.since)
        sparks { it.copy(owned = owned, wallet = new) }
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
        if (kind == "erase" && code == "not_opened") return erased()
        if (code == "not_opened" && kind !in CLICKED) sparks { it.copy(wallet = null) }
        when {
            // À refaire quand le registre répondra.
            kind == "first" -> if (code == "network") {
                sparks { it.copy(wallet = null) }
                asked -= args.text() ?: ""
            }
            kind == "quest" && code == "network" -> {
                sparks { it.copy(wallet = null) }
                quests.removeAll { it.first == args.text() }
            }
            code == "network" && kind in setOf("send", "gift", "gift_pack") -> {
                // Le don est peut-être parti : le solde le dira.
                say(tr("Pas de réponse. Vérifie ton solde avant de recommencer."))
                ask("open")
            }
            shown -> {
                // Assis à la table, je ne vois pas la page des Sparks.
                if (kind == "stake" && wager?.table == (args as? JsonObject)?.get("table").text()) store.toast(refusal(code), error = true)
                say(refusal(code))
            }
            kind == "rebuy" -> store.toast(refusal(code), error = true)
        }
    }

    /** Mon compte n'existe plus : ne pas en rouvrir un sans moi. */
    private fun erased() {
        refuse(true)
        store.patch {
            put("sparks_erased", true); put("sparks_gift_seen", 0); put("sparks_present_seen", 0); put("sparks_feedback_seen", 0)
            put("sparks_season_seen", pair(0, 0)); put("sparks_medal_seen", 0)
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
    }.map { 0 to tr("{} : +{} étoiles", weeklyName(it[0].text()), Rules.STARS_WEEKLY) }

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

    private fun medal(day: Long?) {
        val since = day ?: return
        val got = Medals.earned(since)
        val seen = account.medalSeen
        if (got == seen) return
        val known = account.sparksReceipt != null
        store.patch { put("sparks_medal_seen", got) }
        val badge = Medals.all.getOrNull(got - 1) ?: return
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
        if (before != null && t?.me != null && t.id != before && t.stage == Stage.Waiting && !t.seats[t.me].paid && !p.hosting(now.me.identity)) store.toast(tr("Poker : la mise a changé, tes Sparks te sont rendus."))
        paidAt = t?.takeIf { it.stage == Stage.Waiting && it.me != null && it.seats[it.me].paid }?.id
        // Assis à un tournoi en cours, qui attend ma mise. Ou Zogmate a redémarré en pleine partie : elle y est toujours.
        if (wager == null && t?.me != null && t.stake > 0 && t.stage != Stage.Over && (entering(p, t, t.me) || (t.seats[t.me].paid && settled != t.id))) {
            wager = Wager(t.id)
            settled = null
        }
        cashgame(p)
        val w = wager ?: return
        val table = t?.takeIf { it.id == w.table }
        val (what, every) = when {
            w.won -> about("claim", w.table) to CLAIM
            // Connexion perdue : je peux revenir. Le registre patiente un moment.
            table == null && !now.online -> return
            table?.me != null -> progress(w, p, table, table.me)
            // J'ai quitté la table, ou elle a fermé.
            else -> about(if (w.started) "concede" else "unstake", w.table) to BEAT
        }
        val said = w.said
        if (said == null || said.first != what || clock() - said.second >= every) {
            w.said = what to clock()
            ask(what)
        }
    }

    private fun about(kind: String, table: String) = action(kind) { put("table", table) }
    private fun playing(table: String, players: Int) = action("playing") { put("table", table); put("players", players) }

    /** J'arrive en cours de partie : ma place attend ma mise. */
    private fun entering(p: Play, t: Table, me: Int) = p.felt?.rebuy == "Asked" && !t.seats[me].paid

    private fun progress(w: Wager, p: Play, t: Table, me: Int): Pair<JsonElement, Long> {
        val players = t.seats.count { it.paid }
        return when (t.stage) {
            Stage.Waiting -> playing(t.id, 0) to BEAT
            Stage.Poker -> {
                w.started = true
                val hand: Hand? = t.poker?.hands?.getOrNull(me)
                when {
                    entering(p, t, me) -> action("stake") { put("table", t.id); put("amount", t.stake) } to RETRY
                    // Trop tard : si ma mise est partie, elle me revient.
                    !t.seats[me].paid -> about("concede", t.id) to BEAT
                    hand?.status != Status.Out -> playing(t.id, players) to BEAT
                    // Je me recave : la table m'attend.
                    p.felt?.rebuy == "Asked" -> action("rebuy") { put("table", t.id); put("entry", (p.felt.entries.getOrNull(me) ?: 1) + 1) } to RETRY
                    // Tant que je peux revenir, je n'ai pas perdu.
                    p.felt?.rebuy == "Open" || p.coming(me) > 0 -> playing(t.id, players) to BEAT
                    else -> about("concede", t.id) to BEAT
                }
            }
            Stage.Over -> if (t.over.firstOrNull() == me) {
                w.won = true
                about("claim", t.id) to CLAIM
            } else about("concede", t.id) to BEAT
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
        if (ticket != null && kind in setOf("stake", "rebuy", "bring")) {
            if (kind == "stake" && wager?.table != table) wager = Wager(table)
            if (now.play.table?.id == table) store.games.act("Ticket", ticket)
        }
        val w = wager?.takeIf { it.table == table && kind in setOf("stake", "unstake", "playing", "rebuy", "concede", "claim") } ?: return
        // Reprise, ou rendue avant le début.
        if (stake == null) return settle()
        w.pot = stake.pot
        when (stake.fate) {
            "won" -> {
                settle()
                store.gains(listOf(stake.pot to tr("tu remportes la partie")))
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
    "they_own_it" -> tr("Cette personne l'a déjà.")
    "no_account" -> tr("Cette personne n'a pas activé ses Sparks.")
    "too_soon" -> tr("Tu pourras envoyer des Sparks une semaine après ton arrivée.")
    "sent_enough" -> tr("Tu as atteint ta limite d'envoi pour aujourd'hui.")
    "received_enough" -> tr("Cette personne a déjà beaucoup reçu aujourd'hui. Réessaie demain.")
    "played_enough" -> played()
    "pot_closed" -> tr("Cette partie ne prend plus de mise.")
    "feedback_enough" -> tr("Tu as déjà envoyé beaucoup de feedbacks aujourd'hui. Réessaie demain.")
    "too_many" -> tr("Trop de demandes. Réessaie dans une minute.")
    else -> tr("Les Sparks sont injoignables. Réessaie plus tard.")
}

private fun reason(gain: JsonElement): String {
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

private fun presentName(item: List<Int>) = when (item[0]) {
    Shop.voiceFamily -> tr("voix « {} »", itemName(item))
    Shop.pokeFamily -> tr("animation de poke « {} »", itemName(item))
    else -> "« ${itemName(item)} »"
}
