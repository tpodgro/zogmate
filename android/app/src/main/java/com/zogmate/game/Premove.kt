package com.zogmate.game

import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** Mon coup de poker choisi d'avance. `Follow` : ce qui est demandé maintenant ; `Any` : toute mise ; `Raise` : la plus petite relance. */
enum class Wish { Fold, Follow, Any, Raise }

/** Ce que devient le choix quand mon tour arrive : il part, il se confirme, ou il ne vaut plus. */
sealed interface Outcome {
    data class Go(val move: JsonElement) : Outcome
    data object Confirm : Outcome
    data object Lapsed : Outcome
}

/** Ce qu'il me faudrait ajouter pour suivre, même hors de mon tour. */
fun PokerView.owed(me: Int): Long {
    if (turn == me) return call
    val most = hands.maxOfOrNull { it.bet } ?: 0
    // Une grosse blinde à tapis peut valoir moins que ce qu'il faut suivre.
    val least = if (board.isEmpty()) blinds[1] else 0
    val hand = hands[me]
    return (maxOf(most, least) - hand.bet).coerceAtLeast(0).coerceAtMost(hand.chips)
}

/** Ce que je peux choisir d'avance : rien si je n'ai plus à jouer. */
fun PokerView.offers(me: Int): List<Wish> {
    val hand = hands[me]
    if (turn == null || turn == me || over || hand.away || hand.status != Status.Playing) return emptyList()
    val owed = owed(me)
    // J'ai déjà joué : mon tour ne revient que si quelqu'un relance.
    if (hand.last != null && hand.last != JsonNull && owed == 0L) return listOf(Wish.Fold, Wish.Any)
    val rival = hands.withIndex().any { (i, h) -> i != me && h.status == Status.Playing }
    return if (rival && hand.chips > owed) Wish.entries else listOf(Wish.Fold, Wish.Follow, Wish.Any)
}

/** Un choix, et ce qu'il y avait à payer quand je l'ai fait. Mêmes règles que `premove.rs`. */
data class Premove(val wish: Wish, private val number: Int, private val street: Int, private val owed: Long) {
    constructor(wish: Wish, v: PokerView, me: Int) : this(wish, v.number, v.board.size, v.owed(me))

    /** Une carte de plus l'annule, et une mise de plus aussi, sauf pour qui se couche ou suit tout. */
    fun stands(v: PokerView, me: Int): Boolean {
        val hand = v.hands[me]
        return v.number == number && v.board.size == street && !v.over && !hand.away && hand.status == Status.Playing &&
            (wish == Wish.Fold || wish == Wish.Any || v.owed(me) == owed)
    }

    /** Mon tour est là. */
    fun settle(v: PokerView, me: Int): Outcome = when {
        !stands(v, me) -> Outcome.Lapsed
        wish == Wish.Fold -> if (v.call == 0L) Outcome.Confirm else Outcome.Go(JsonPrimitive("Fold"))
        wish == Wish.Raise -> if (v.raise[1] == 0L) Outcome.Lapsed else Outcome.Go(JsonObject(mapOf("Raise" to JsonPrimitive(v.raise[0]))))
        else -> Outcome.Go(JsonPrimitive(if (v.call == 0L) "Check" else "Call"))
    }
}
