package com.zogmate.game

import android.os.SystemClock
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.app.Store
import com.zogmate.core.json
import com.zogmate.model.Effect
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

const val CHEER_EVERY = 2000L
const val CHEER_SHOWN = 3000L
const val THROW_EVERY = 15_000L
const val TOSS_LASTS = 2600L

private fun now() = SystemClock.elapsedRealtime()

/** Ce que le serveur dit des jeux, et ce que je lui demande. Mêmes règles que `games.js`. */
class Dealer(private val store: Store, private val set: ((State) -> State) -> Unit) {
    val sheet = Sheet()
    val night = Night(this)
    private var asked: Long? = null
    private var recessOld: Recess? = null
    private var ticked = 0L

    /** Dits juste avant la table, pour elle. */
    private var bet = Bet()
    private var places = 0
    var cheered = -CHEER_EVERY
        private set
    var thrown = -THROW_EVERY
        private set

    private val play get() = store.now.play
    private fun play(change: (Play) -> Play) = set { it.copy(play = change(it.play)) }

    // --- Demander -------------------------------------------------------------------------------

    fun act(what: String) = store.sendRaw("Game", JsonPrimitive(what))
    fun act(what: String, value: JsonElement) = store.sendRaw("Game", JsonObject(mapOf(what to value)))
    fun act(what: String, value: Boolean) = act(what, JsonPrimitive(value))
    fun act(what: String, value: Int?) = act(what, value?.let { JsonPrimitive(it) } ?: JsonNull)

    /** `Refuge` et `Wolves` rangent leurs gestes un cran plus bas. */
    fun night(what: String, value: JsonElement? = null) = act("Refuge", value?.let { JsonObject(mapOf(what to it)) } ?: JsonPrimitive(what))
    fun village(what: String, value: JsonElement? = null) = act("Wolves", value?.let { JsonObject(mapOf(what to it)) } ?: JsonPrimitive(what))
    fun test(value: JsonElement) = act("Test", value)

    fun open(kind: Kind) = act("Open", JsonObject(mapOf(kind.name to START.getValue(kind).let { s ->
        if (kind == Kind.Draw) JsonObject(s + ("english" to JsonPrimitive(com.zogmate.model.Lang.english))) else s
    })))

    fun setup(vararg changes: Pair<String, JsonElement>) {
        val t = play.table ?: return
        act("Setup", JsonObject(mapOf(t.kind.name to JsonObject(t.setup + changes))))
    }

    fun watch(channel: Long) {
        val t = play.table
        if (play.far && t?.channel == channel) return show(true)
        if (t?.me != null) return store.toast(tr("Quitte d'abord ta partie."), error = true)
        asked = channel
        store.sendRaw("WatchGame", JsonPrimitive(channel))
    }

    fun unwatch() {
        asked = null
        store.sendRaw("WatchGame", JsonNull)
        show(false)
    }

    fun show(on: Boolean) = play { it.copy(shown = on && it.table != null) }

    fun cheer(emoji: String) {
        if (now() - cheered < CHEER_EVERY) return
        cheered = now()
        store.sendRaw("Cheer", JsonPrimitive(emoji))
    }

    /** Combien de temps avant de pouvoir lancer encore. */
    fun cooling() = (THROW_EVERY - (now() - thrown)).coerceAtLeast(0)

    fun throwAt(seat: Int, item: String) {
        if (now() - thrown < THROW_EVERY) return
        thrown = now()
        store.send("Throw") { put("seat", seat); put("item", item) }
    }

    // --- Les bruitages --------------------------------------------------------------------------

    fun volume(v: Int) {
        Local.set { it.copy(gameVolume = v) }
        store.tellCore("game_sounds") { put("volume", v / 100f) }
    }

    /** Un bruitage du jeu, si j'ai la partie sous les yeux. */
    fun effect(vararg names: String, level: Float = 1f) {
        val kind = play.table?.kind ?: return
        if (play.shown && names.isNotEmpty()) sound(kind, names.asList(), level)
    }

    private fun sound(kind: Kind, names: List<String>, level: Float = 1f) = store.tellCore("game_sounds") {
        put("kind", kind.name)
        put("names", JsonArray(names.map(::JsonPrimitive)))
        put("level", level)
    }

    fun beds(wanted: Map<String, Float>) = store.tellCore("game_sounds") {
        put("kind", Kind.Refuge.name)
        put("beds", JsonObject(wanted.mapValues { JsonPrimitive(it.value) }))
    }

    private fun beep(notice: String) = store.tellCore("play") { put("sound", notice) }

    /** Une notification de la partie. Le bruitage qui dit la même chose prend la place de son bip. */
    private fun call(notice: String, told: Boolean) {
        val heard = Local.prefs.value.gameVolume > 0 && !store.now.soundCut
        if (!play.shown || !(told && heard || Local.prefs.value.gameVolume == 0 && store.shell.visible)) beep(notice)
    }

    private fun alert(kind: String, text: String) {
        if ((!play.shown || !store.shell.visible) && !play.far) store.alertGame(Effect.Alert(kind, "jeu", tr("Partie en cours"), text))
    }

    // --- Ce que dit le serveur --------------------------------------------------------------------

    /** Vrai si ce message parle des jeux. */
    fun hears(msg: JsonElement): Boolean {
        val (kind, v) = (msg as? JsonObject)?.entries?.firstOrNull() ?: return false
        when (kind) {
            "Games" -> play { it.copy(briefs = v.jsonArray.map { b -> json.decodeFromJsonElement(Brief.serializer(), b) }) }
            "Table" -> table(readTable(v), null)
            "Winners" -> places = v.jsonPrimitive.int
            "Wager" -> {
                bet = json.decodeFromJsonElement(Bet.serializer(), v)
                // Il parle de la table que j'ai sous les yeux, avant de la renvoyer.
                play.table?.let { store.purse.winners(it.id, bet) }
            }
            "Poker" -> table(readTable(v.jsonArray[0]), json.decodeFromJsonElement(Felt.serializer(), v.jsonArray[1]))
            "Inked" -> {
                if (v.jsonObject["fresh"]?.jsonPrimitive?.booleanOrNull == true) sheet.clear()
                v.jsonObject["strokes"]?.jsonArray?.forEach { readInk(it)?.let(sheet::add) }
            }
            "Said" -> said(v.jsonObject)
            "Cheered" -> {
                val who = play.table?.seats?.getOrNull(v.jsonObject["seat"]!!.jsonPrimitive.int) ?: return true
                val c = Cheer(who.identity, who.name, v.jsonObject["emoji"]!!.jsonPrimitive.content, now())
                play { it.copy(cheers = it.cheers + (who.identity to c)) }
                store.scope.launch {
                    delay(CHEER_SHOWN)
                    play { p -> if (p.cheers[who.identity] === c) p.copy(cheers = p.cheers - who.identity) else p }
                }
            }
            "Thrown" -> {
                val seats = play.table?.seats ?: return true
                val from = seats.getOrNull(v.jsonObject["from"]!!.jsonPrimitive.int) ?: return true
                if (store.now.account.blocked[from.identity]?.tosses == true) return true
                val to = seats.getOrNull(v.jsonObject["to"]!!.jsonPrimitive.int) ?: return true
                val toss = Toss(from.identity, to.identity, v.jsonObject["item"]!!.jsonPrimitive.content, now())
                play { it.copy(tosses = (it.tosses + toss).takeLast(16)) }
                effect("lance")
                store.scope.launch {
                    delay(TOSS_FLIGHT)
                    effect(landing(toss.item))
                    delay(TOSS_LASTS - TOSS_FLIGHT)
                    play { p -> p.copy(tosses = p.tosses - toss) }
                }
            }
            "Steps" -> night.steps(v.jsonObject)
            "Recess" -> {
                recessOld = recessOld ?: play.recess ?: Recess()
                play { it.copy(recess = json.decodeFromJsonElement(Recess.serializer(), v), recessAt = now()) }
            }
            // Elle arrive juste avant la table.
            "Room" -> play { it.copy(room = v.jsonPrimitive.int) }
            "Stands" -> play { it.copy(stands = v.jsonArray.mapNotNull { id -> id.jsonPrimitive.longOrNull }) }
            else -> return false
        }
        return true
    }

    /** Plus de serveur : plus de jeux. */
    fun drop() {
        if (play.table != null) table(null, null)
        play { Play() }
    }

    private fun note(line: Line) = play { it.copy(lines = (it.lines + line).takeLast(200)) }

    private fun said(v: JsonObject) {
        val t = play.table ?: return
        (v["Found"] as? JsonObject)?.let {
            val seat = it["seat"]!!.jsonPrimitive.int
            call("gamefound", true)
            effect(if (seat == t.me) "trouve_moi" else "trouve")
            alert("gamefound", tr("{} a trouvé le mot", t.name(seat)))
            note(Line.Found(t.name(seat)))
        }
        (v["Near"] as? JsonObject)?.let {
            effect("presque")
            note(Line.Near(it["text"]!!.jsonPrimitive.content))
        }
        (v["Guess"] as? JsonObject)?.let {
            val seat = t.seats.getOrNull(it["seat"]!!.jsonPrimitive.int) ?: return
            note(Line.Guess(seat.name, seat.identity, it["text"]!!.jsonPrimitive.content, it["secret"]?.jsonPrimitive?.booleanOrNull == true))
        }
    }

    private fun table(bare: Table?, felt: Felt?) {
        val old = play
        val table = bare?.copy(bet = if (bare.kind == Kind.Poker) Bet() else bet, places = places)
        val here = store.now.server?.myChannel
        val far = table != null && table.channel != here
        if (table == null) {
            bet = Bet()
            places = 0
            recessOld = null
            asked = null
            night.forget()
            sheet.clear()
            store.tellCore("game_sounds") { put("over", true) }
            store.quietGame()
            play { Play(briefs = it.briefs) }
            return
        }
        // La table d'un autre canal : rien ne continue de l'une à l'autre.
        val before = old.table?.takeIf { it.channel == table.channel }
        val same = before?.id == table.id
        var p = old.copy(table = table, felt = felt, at = now(), far = far, shown = old.shown && before != null)
        if (!same) {
            sheet.clear()
            night.forget()
            p = p.copy(premove = null, confirm = false, lines = emptyList(), hands = emptyList(), cheers = emptyMap(), tosses = emptyList())
            store.tellCore("game_sounds") { put("kind", table.kind.name); put("volume", Local.prefs.value.gameVolume / 100f) }
        }
        if (before?.night != null && table.night == null) night.forget()
        val seated = table.me != null
        val title = table.kind.title
        var news: Pair<String, String>? = null
        var call = ""
        // Le coup choisi d'avance, à jouer maintenant.
        var chosen: JsonElement? = null
        if (before == null) {
            val wanted = asked == table.channel
            asked = null
            p = p.copy(shown = seated || wanted)
            if (!seated && !far && !old.far) {
                beep("gamenew")
                news = "gamenew" to when {
                    table.stage == Stage.Waiting && table.stake > 0 && !p.cash -> tr("{} propose une partie : {}, mise de {} Sparks", table.hostName, title, amount(table.stake))
                    table.stage == Stage.Waiting -> tr("{} propose une partie : {}", table.hostName, title)
                    else -> tr("Partie en cours : {}", title)
                }
            }
        }
        if (seated && (before?.me == null || (before.stage == Stage.Waiting && table.stage != Stage.Waiting))) p = p.copy(shown = true)
        when (table.stage) {
            Stage.Draw -> {
                val d = table.draw!!
                val was = before?.draw
                if (was?.phase != d.phase || was.artist != d.artist || was.round != d.round) {
                    if (d.phase == DrawPhase.Choosing) {
                        sheet.clear()
                        if (table.me == d.artist) {
                            call = "gamedraw"
                            news = "gamedraw" to tr("{} : à toi de dessiner", title)
                        }
                    }
                    if (d.phase == DrawPhase.Reveal) p = p.copy(lines = p.lines + Line.Word(d.word))
                }
            }
            Stage.Poker -> {
                val v = table.poker!!
                p = p.copy(hands = noteHand(p.hands, before?.poker, v, table))
                if (v.turn != null && v.turn == table.me && before?.poker?.turn != v.turn) {
                    call = "gameturn"
                    news = "gameturn" to tr("{} : à toi de jouer", title)
                }
                val me = table.me?.takeIf { it in v.hands.indices }
                val wish = p.premove
                if (me == null || v.turn != me) p = p.copy(confirm = false, premove = wish?.takeIf { me != null && it.stands(v, me) })
                else if (wish != null && !p.paused) {
                    p = p.copy(premove = null)
                    when (val o = wish.settle(v, me)) {
                        // Rien à me demander : ça ne sonne pas.
                        is Outcome.Go -> {
                            chosen = o.move
                            call = ""
                            news = null
                        }
                        Outcome.Confirm -> {
                            p = p.copy(confirm = true)
                            news = "gameturn" to tr("Poker : parole est gratuite, te coucher quand même ?")
                        }
                        Outcome.Lapsed -> Unit
                    }
                }
            }
            Stage.Refuge -> {
                val v = table.night!!
                call = nightNews(v, before?.night, table.me)
                night.follow(v, before?.night, table)
                if (call.isNotEmpty() && (v.phase == NightPhase.Roles || v.phase == NightPhase.Meeting)) news = "gameturn" to nightState(v)
                if (call.isNotEmpty() && v.phase == NightPhase.Over) news = "gameover" to tr("Partie terminée : {}", title)
            }
            Stage.Wolves -> {
                val v = table.village!!
                call = villageNews(v, before?.village)
                if (call == "gameturn" && seated) news = "gameturn" to if (v.phase == WolfPhase.Roles) villageState(v) else tr("{} : à toi de jouer", title)
                if (call == "gameover") news = "gameover" to tr("Partie terminée : {}", title)
            }
            Stage.Over -> if (before?.stage == Stage.Draw || before?.stage == Stage.Poker) {
                call = "gameover"
                news = "gameover" to tr("Partie terminée : {}", title)
            }
            Stage.Waiting -> Unit
        }
        val cues = if (same) heardBetween(before!!, old.felt, table, felt) else emptyList()
        play { p }
        if (call.isNotEmpty() && (!far || p.shown)) call(call, cues.isNotEmpty())
        effect(*(if (chosen != null) cues - "a_toi" else cues).toTypedArray())
        chosen?.let { act("Play", it) }
        if (news == null) {
            // Mon tour est passé : on ne l'annonce plus.
            val turn = table.poker?.let { it.turn != null && it.turn == table.me } ?: table.village?.may ?: (table.stage == Stage.Draw && table.draw?.phase == DrawPhase.Choosing)
            if (!turn && table.stage != Stage.Waiting) store.quietGame()
        } else alert(news.first, news.second)
        tellRecess(table)
        store.purse.tick()
        if (ticking?.isActive != true) ticking = store.scope.launch {
            while (play.table != null) {
                tick()
                delay(200)
            }
        }
    }

    private var ticking: kotlinx.coroutines.Job? = null

    /** Prévient de ce qui vient de changer, une fois la table arrivée. */
    private fun tellRecess(t: Table) {
        val old = recessOld ?: return
        val now = play.recess ?: return
        recessOld = null
        if (now.paused != null && old.paused == null) night.stop()
        if (t.me == null || !t.runs) return
        if (now.paused != null && old.paused == null) alert("gameturn", pausedText(now.paused))
        else if (now.paused == null && old.paused != null) {
            beep("gameturn")
            alert("gameturn", tr("La partie reprend"))
        } else if (now.ballot != null && old.ballot == null && now.ballot.mine == null) {
            beep("gameturn")
            alert("gameturn", ballotText(now.ballot))
        } else if (now.ballot == null && old.ballot != null) {
            store.toast(if (old.ballot.pause) tr("La pause est refusée : la partie continue.") else tr("La reprise est refusée : la pause continue."))
        }
    }

    /** Les dernières secondes s'entendent. Celles du poker, même quand on regarde ailleurs. */
    private fun tick() {
        val p = play
        val t = p.table ?: return
        if (p.paused) return
        warn(p, t)
        val secs = (p.left() + 999) / 1000
        val before = ticked
        if (secs == before) return
        ticked = secs
        val name = timerSound(t, before, secs) ?: return
        if (t.stage == Stage.Poker || (p.shown && store.shell.visible)) sound(t.kind, listOf(name))
    }

    /** Choisir son coup d'avance, ou y renoncer en le touchant encore. */
    fun premove(wish: Wish) = play { p ->
        val v = p.table?.poker
        val me = p.table?.me
        if (v == null || me == null) p else p.copy(premove = if (p.premove?.wish == wish) null else Premove(wish, v, me))
    }

    /** Finalement, je joue moi-même. */
    fun reconsider() = play { it.copy(confirm = false) }

    private var rung = false

    /** Mon tour de poker s'achève : le téléphone vibre et la table revient devant. Une seule fois par tour. */
    private fun warn(p: Play, t: Table) {
        val left = p.left()
        val from = t.warning
        val mine = t.pokerTurn
        if (!mine || left > from + 1000) rung = false
        if (!mine || left <= 0 || left > from || rung) return
        rung = true
        if (!Local.prefs.value.pokerCall) return
        store.shell.buzz()
        if (store.shell.visible) show(true)
        else store.alertGame(Effect.Alert("gameturn", "jeu", tr("Partie en cours"), tr("Poker : ton temps s'achève, à toi de jouer")))
    }

    // --- L'historique des mains ---------------------------------------------------------------------

    private fun noteHand(all: List<PlayedHand>, was: PokerView?, now: PokerView, t: Table): List<PlayedHand> {
        val before = was?.takeIf { it.number == now.number }
        var list = all
        val last = all.lastOrNull()
        if (last?.number != now.number || (!now.over && last.shown.any { it.won > 0 })) {
            val at = LocalTime.now().format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT))
            list = (all + PlayedHand(now.number, now.blinds, at)).takeLast(100)
        }
        var hand = list.last().copy(board = now.board, best = now.best)
        t.me?.let { now.hands.getOrNull(it) }?.let { hand = hand.copy(mine = it.cards, rank = it.rank) }
        hand = hand.copy(
            shown = now.hands.mapIndexed { i, h -> Showdown(t.name(i), i == t.me, h.cards, h.open, h.rank, h.won) }
                .filter { it.won > 0 || (!it.mine && it.open) },
        )
        if (before != null) {
            val lines = hand.lines.toMutableList()
            now.hands.forEachIndexed { i, h ->
                val w = before.hands.getOrNull(i) ?: return@forEachIndexed
                val who = t.name(i)
                if (h.status == Status.AllIn && w.status == Status.Playing) lines += HandLine(who, tr("Tapis : {}", amount(w.bet + w.chips)), true)
                else if (h.status == Status.Folded && w.status != Status.Folded) lines += HandLine(who, tr("Se couche"))
                else if (h.last != null && h.last != JsonNull && before.turn == i && now.turn != i) lines += h.raised?.let { HandLine(who, tr("Relance à {}", amount(it)), true) }
                    ?: HandLine(who, if (h.move == "Call") tr("Suit") else tr("Parole"))
            }
            if (now.board.size > before.board.size) lines += HandLine(
                street = when (now.board.size) { 3 -> "Flop"; 4 -> "Turn"; else -> "River" }, cards = now.board.drop(before.board.size),
            )
            hand = hand.copy(lines = lines)
        }
        return list.dropLast(1) + hand
    }

    companion object {
        const val TOSS_FLIGHT = 700L
        val THROWS = linkedMapOf(
            "🍌" to "choc", "🍅" to "splash", "🥚" to "splash", "🥧" to "splash", "💩" to "splash", "🐟" to "choc", "🧦" to "choc",
            "🪣" to "eau", "💣" to "boum", "🌹" to "tendre", "💋" to "tendre", "🍺" to "tendre",
        )
        val CHEERS = listOf("😂", "😍", "😮", "😱", "😭", "😡", "🤔", "🙄", "👏", "👍", "👎", "🎉")
        private fun landing(item: String) = THROWS[item] ?: "choc"
        private val START = mapOf(
            Kind.Draw to """{"rounds":3,"seconds":80,"english":false,"words":[],"only_mine":false}""",
            Kind.Poker to """{"stake":0,"seconds":30,"level":4}""",
            Kind.Refuge to """{"blowers":0,"chores":0,"talk":90,"breath":0,"voices":"Near","reveal":true}""",
            Kind.Wolves to """{"wolves":0,"seer":true,"witch":true,"hunter":true,"cupid":true,"girl":true,"mayor":true,"reveal":true,"talk":120}""",
        ).mapValues { json.parseToJsonElement(it.value).jsonObject }
    }
}

/** Est-ce à moi de jouer, au poker, sans m'être absenté ? */
val Table.pokerTurn get() = poker?.let { v -> me != null && v.turn == me && v.hands.getOrNull(me)?.away == false } == true

/** Millisecondes avant la fin où l'on prévient. Sur un tour court, pas avant d'en avoir laissé passer le tiers. */
val Table.warning get() = minOf(10_000L, total.toLong() / 3 * 2)

/** Millisecondes depuis cette vue de la table. Rien ne passe pendant une pause. */
fun Play.age() = if (paused) 0 else now() - at
fun Play.left() = maxOf(0, (table?.left ?: 0) - age())

fun ballotText(b: Ballot) = if (b.pause) tr("{} propose une pause", b.by) else tr("{} propose de reprendre la partie", b.by)
fun pausedText(p: Paused) = if (p.voted) tr("Pause proposée par {}, et votée", p.by) else tr("{} a mis la partie en pause", p.by)

fun nightState(v: NightView) = when (v.phase) {
    NightPhase.Roles -> tr("La nuit tombe")
    NightPhase.Night -> tr("Corvées : {} sur {}", v.done, v.total)
    NightPhase.Meeting -> tr("Réunion autour du feu")
    NightPhase.Verdict -> tr("Le vote est fini")
    NightPhase.Over -> tr("La partie est finie")
}

fun villageState(v: WolvesView) = when {
    v.phase == WolfPhase.Over -> tr("La partie est finie")
    v.phase == WolfPhase.Roles -> tr("La nuit tombe sur le village")
    v.phase.night -> tr("Nuit {}", v.day)
    else -> tr("Jour {}", v.day)
}
