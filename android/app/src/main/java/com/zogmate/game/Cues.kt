package com.zogmate.game

/** Ce qu'on entend en passant d'une vue de la table à l'autre, dans l'ordre. Comme `cues.rs`. */
fun heardBetween(before: Table, then: Felt?, now: Table, felt: Felt?): List<String> = buildList {
    val was = before.stage
    val stage = now.stage
    val me = now.me
    if (was == Stage.Waiting && stage != Stage.Waiting) add("debut")
    when (stage) {
        Stage.Waiting -> {
            if (was != Stage.Waiting) return@buildList
            val more = now.seats.size - before.seats.size
            if (more != 0) add(if (more > 0) "rejoint" else "quitte")
            val paid = { t: Table -> t.seats.count { it.paid } }
            if (now.kind == Kind.Poker && (paid(now) > paid(before) || (felt?.brought ?: 0) > (then?.brought ?: 0))) add("jetons")
        }
        Stage.Over -> if (was != Stage.Over) add(if (me != null && now.over.firstOrNull() == me) "victoire" else "fin")
        Stage.Draw -> drawCues(before.draw, now.draw!!, me)
        Stage.Poker -> if (was == Stage.Poker) {
            if ((felt?.brought ?: 0) > (then?.brought ?: 0) || (felt?.coming?.sum() ?: 0) > (then?.coming?.sum() ?: 0)) add("jetons")
            pokerCues(before.poker!!, now.poker!!, me)
        } else {
            add("distribue")
            if (me != null && now.poker!!.turn == me) add("a_toi")
        }
        Stage.Refuge -> nightCues(before.night, now.night!!, me)
        Stage.Wolves -> wolfCues(before.village, now.village!!, me)
    }
}

private fun MutableList<String>.nightCues(before: NightView?, now: NightView, me: Int?) {
    if (before == null || before.phase != now.phase) when (now.phase) {
        NightPhase.Roles -> if (me != null) add(if (now.blows(me)) "souffleur" else "flamme")
        NightPhase.Meeting -> add(if (now.found != null) "cendres" else "cloche")
        NightPhase.Verdict -> {
            // Un roulement, puis ce qu'on apprend.
            add("verdict")
            if (now.chased == null) add("personne") else if (now.wasBlower != null) add(if (now.wasBlower) "demasque" else "innocent")
        }
        NightPhase.Over -> add(if (me != null && (now.ending == "Chores" || now.ending == "Chased") != now.blows(me)) "victoire" else "fin")
        NightPhase.Night -> Unit
    } else if (now.phase == NightPhase.Night) {
        if (now.gone(me) && !before.gone(me)) {
            add("eteinte")
            return
        }
        if (before.blows(me) && now.breath > before.breath + 1000) add("souffle")
        if (now.flue != before.flue) add("conduit")
        if (now.trouble != null && before.trouble == null) add(if (now.trouble == "Storm") "tempete" else "bourrasque")
        if (now.trouble == null && before.trouble != null) add("rallume")
        val held = { v: NightView -> v.held.count { it } }
        if (now.trouble == "Storm" && before.trouble == "Storm" && held(now) != held(before)) add(if (held(now) > held(before)) "volet" else "lache")
    } else if (now.phase == NightPhase.Meeting && now.voted.size > before.voted.size) add("vote")
}

private fun MutableList<String>.drawCues(before: DrawView?, now: DrawView, me: Int?) {
    if (before == null || before.round != now.round || before.artist != now.artist || before.phase != now.phase) {
        add(
            when (now.phase) {
                DrawPhase.Choosing -> if (me == now.artist) "a_toi" else "choisit"
                DrawPhase.Drawing -> "crayon"
                DrawPhase.Reveal -> if (now.gains.isNotEmpty()) "reponse" else "personne"
            },
        )
        return
    }
    // Une lettre s'est dévoilée. Quand je trouve, c'est tout le mot.
    if (now.phase == DrawPhase.Drawing && me !in now.found && now.word.count { it == '_' } < before.word.count { it == '_' }) add("indice")
}

private fun MutableList<String>.pokerCues(before: PokerView, now: PokerView, me: Int?) {
    val mine = { v: PokerView -> me != null && v.turn == me }
    if (now.number != before.number) {
        if (now.blinds[0] > before.blinds[0]) add("blindes")
        add("distribue")
        if (mine(now)) add("a_toi")
        return
    }
    if (before.turn != null && (now.turn != before.turn || now.over)) {
        val was = before.hands.getOrNull(before.turn)
        val now1 = now.hands.getOrNull(before.turn)
        if (was != null && now1 != null) {
            if (now1.status == Status.Folded && was.status != Status.Folded) add("couche")
            else if (now1.status == Status.AllIn && was.status == Status.Playing) add("tapis")
            else if (now1.raised != null) add("relance")
            else if (now1.move != null && now1.move != "Fold") add(if (now1.move == "Call") "suit" else "parole")
        }
    }
    val more = now.board.size - before.board.size
    if (more > 0) add(if (more >= 3) "flop" else "carte")
    if (now.hands.withIndex().any { (i, h) -> i != me && h.open && before.hands.getOrNull(i)?.open == false }) add("montre")
    if (now.over && !before.over) add(if (me != null && (now.hands.getOrNull(me)?.won ?: 0) > 0) "gagne" else "ramasse")
    val gone = { v: PokerView -> me != null && v.hands.getOrNull(me)?.status == Status.Out }
    if (gone(now) && !gone(before)) add("elimine")
    if (mine(now) && !mine(before)) add("a_toi")
}

/** Le temps presse-t-il pour moi : qui dessine ou devine, qui doit jouer. */
private fun Table.hurries(): Boolean {
    night?.let { return it.phase == NightPhase.Meeting && me != null && me !in it.gone && me !in it.voted }
    village?.let { return it.may && it.phase != WolfPhase.Roles && it.phase != WolfPhase.Debate }
    return draw?.phase == DrawPhase.Drawing || (poker != null && me != null && poker.turn == me)
}

/** Ce que fait entendre l'horloge quand il ne reste plus que `secs` secondes, après `before`. */
fun timerSound(t: Table, before: Long, secs: Long): String? {
    if (secs < 1 || !t.hurries()) return null
    if (t.stage != Stage.Poker) return if (secs <= 5) "tic" else null
    val from = minOf(10, t.total / 2000)
    if (secs > from) return null
    if (before > from) return "chrono"
    return if (secs <= 2) "urgence" else if (secs <= 5) "presse" else "tic"
}

private fun MutableList<String>.wolfCues(before: WolvesView?, now: WolvesView, me: Int?) {
    if (before != null && before.phase == now.phase && before.day == now.day) {
        if ((now.phase == WolfPhase.Election || now.phase == WolfPhase.Vote) && now.voted.size > before.voted.size) add("vote")
        return
    }
    val night = now.phase.night
    if (night && now.phase != WolfPhase.Roles && (before == null || before.phase == WolfPhase.Roles || !before.phase.night)) add("nuit")
    when {
        now.phase == WolfPhase.Roles -> if (me != null) add("carte")
        now.phase == WolfPhase.Wolves -> add("loups")
        night -> if (now.may) add("reveil")
        now.phase == WolfPhase.News -> add(if (now.news.any { it.second == "Shot" }) "tir" else if (now.news.isNotEmpty()) "mort" else "aube")
        now.phase == WolfPhase.Over -> add(if (me != null && me in now.winners) "victoire" else "fin")
        now.phase == WolfPhase.Election || now.phase == WolfPhase.Vote -> add("cloche")
        now.phase == WolfPhase.Elected -> add("maire")
        now.phase == WolfPhase.Verdict -> add("verdict")
        now.phase == WolfPhase.Hunter -> add("mort")
        else -> Unit
    }
}

/** La notification que mérite ce changement, s'il en mérite une. */
fun nightNews(now: NightView, then: NightView?, me: Int?): String {
    if (then?.phase != now.phase) return when (now.phase) {
        NightPhase.Roles -> "gameturn"
        NightPhase.Meeting -> "gamenew"
        NightPhase.Verdict -> "gamefound"
        NightPhase.Over -> "gameover"
        NightPhase.Night -> ""
    }
    if (now.gone(me) && !then.gone(me)) return "gameover"
    return if (now.trouble != null && then.trouble == null) "gameturn" else ""
}

fun villageNews(now: WolvesView, then: WolvesView?): String {
    if (then != null && then.phase == now.phase && then.day == now.day) return ""
    return when (now.phase) {
        WolfPhase.Roles -> "gameturn"
        WolfPhase.News -> "gamenew"
        WolfPhase.Over -> "gameover"
        else -> if (now.may) "gameturn" else ""
    }
}
