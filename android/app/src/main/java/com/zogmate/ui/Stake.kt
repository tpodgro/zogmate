package com.zogmate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.app.balance
import com.zogmate.app.played
import com.zogmate.app.playedEnough
import com.zogmate.app.veil
import com.zogmate.app.veiled
import com.zogmate.game.Kind
import com.zogmate.game.MAX_WAGER
import com.zogmate.game.PRIZES
import com.zogmate.game.Play
import com.zogmate.game.Table
import com.zogmate.game.amount
import com.zogmate.model.Shop
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private const val CASH_MOST = 10_000L
private const val STAKE_MOST = 100_000_000L

/** Ce que je peux encore apporter à cette table, au moins et au plus. Un cavage : de 20 à 200 grosses blindes. */
private fun room(p: Play, t: Table): Pair<Long, Long> {
    val big = (p.felt?.house?.cash ?: 0) * 2
    val mine = t.me?.let { (t.poker?.hands?.getOrNull(it)?.chips ?: 0L) + p.coming(it) } ?: 0L
    return (big * 20 - mine).coerceAtLeast(1) to (big * 200 - mine).coerceAtLeast(0)
}

/** Le salon d'une partie à Sparks : s'asseoir, miser, ou prendre des jetons. */
@Composable
fun StakeRoom(state: State, p: Play, t: Table) {
    val games = LocalStore.current.games
    val paid = t.me?.let { t.seats[it].paid } == true
    var more by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (t.me == null) {
            val full = t.seats.size >= t.kind.most
            Button(if (full) tr("La table est pleine") else tr("Rejoindre la partie"), { games.act("Join") }, Modifier.fillMaxWidth(), main = true, enabled = !full)
            if (t.kind != Kind.Poker && !full) Dim(tr("Chacun mise {} Sparks. Assieds-toi d'abord : rien n'est misé tant que tu ne l'as pas confirmé.", amount(t.stake)))
        } else if (p.cash) {
            if (paid) Button(tr("Ajouter des jetons"), { more = true }, Modifier.fillMaxWidth()) else Cave(state, p, t)
        } else StakeButton(state, t)
    }
    if (more) CaveSheet(state, p, t) { more = false }
}

@Composable
private fun StakeButton(state: State, t: Table) {
    val store = LocalStore.current
    val balance = state.balance?.takeIf { Shop.live }?.toLong()
    val limited = state.playedEnough(t.stake)
    val owed = store.purse.claiming
    Button(
        tr("Miser {} Sparks", amount(t.stake)), { store.purse.stake(t) }, Modifier.fillMaxWidth(), main = true,
        enabled = balance != null && balance >= t.stake && !limited && !state.sparks.busy && !owed && !store.purse.waging,
    )
    Row(Modifier.padding(horizontal = 6.dp), Arrangement.spacedBy(8.dp)) {
        Coin(20.dp)
        Dim(
            when {
                balance == null -> tr("Active les Sparks dans les réglages pour miser.")
                state.veiled -> veil()
                balance < t.stake -> tr("Tu as {} Sparks, il t'en manque {}.", amount(balance), amount(t.stake - balance))
                limited -> played()
                owed -> tr("Le pot de la partie d'avant est en route. Tu pourras miser dès qu'il est versé.")
                t.kind != Kind.Poker -> tr("Tu as {} Sparks.", amount(balance)) + " " + splitRule(t.kind)
                t.places > 1 -> tr("Tu as {} Sparks. Le pot se partage ({}), et chacun retrouve sa mise si la partie n'a pas lieu.", amount(balance), splitText(t.places))
                else -> tr("Tu as {} Sparks. Le dernier en jeu emporte tout, et chacun retrouve sa mise si la partie n'a pas lieu.", amount(balance))
            },
        )
    }
    SaidLine(state, "stake", "stake_shared", "wager")
}

/** De quoi prendre des jetons contre des Sparks. */
@Composable
private fun Cave(state: State, p: Play, t: Table) {
    val store = LocalStore.current
    val (least, limit) = room(p, t)
    val balance = state.balance?.takeIf { Shop.live }?.toLong() ?: return Dim(tr("Active les Sparks dans les réglages pour miser."))
    if (limit < least) return Dim(tr("Tu as déjà le maximum de jetons pour cette table."))
    if (balance < least) return Dim(if (state.veiled) veil() else tr("Tu as {} Sparks, il t'en manque {}.", amount(balance), amount(least - balance)))
    if (state.playedEnough(least)) return Dim(played())
    val most = minOf(limit, balance, state.sparks.wallet?.play?.left?.toLong() ?: Long.MAX_VALUE)
    var wanted by rememberSaveable { mutableLongStateOf((p.felt?.house?.cash ?: 1) * 100) }
    val n = wanted.coerceIn(least, most)
    val said = tr("Jetons à prendre")
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        if (most > least) RoundButton(Icon.Minimize, tr("Un jeton de moins"), { wanted = (n - 1).coerceIn(least, most) }, back = pal.raised, enabled = n > least)
        Slide(said, n.toFloat(), least.toFloat()..maxOf(most, least + 1).toFloat(), Modifier.weight(1f), most > least) { wanted = it.toLong() }
        if (most > least) RoundButton(Icon.Add, tr("Un jeton de plus"), { wanted = (n + 1).coerceIn(least, most) }, back = pal.raised, enabled = n < most)
        var typed by remember(n) { mutableStateOf("$n") }
        NumberField(typed, { v -> typed = v; v.toLongOrNull()?.takeIf { it in least..most }?.let { wanted = it } }, Modifier.width(104.dp))
    }
    Button(
        tr("Prendre {} jetons", amount(n)), { store.purse.bring(t.id, n, p.felt?.brought ?: 0) }, Modifier.fillMaxWidth(), main = true,
        enabled = !state.sparks.busy && !store.purse.waging && !store.purse.owed(t.id) && p.felt?.leaving != true && t.me != null,
    )
    Dim(
        if (state.veiled) tr("Un jeton vaut un Spark : tu repars avec tes jetons quand tu veux.")
        else tr("Tu as {} Sparks. Un jeton vaut un Spark : tu repars avec tes jetons quand tu veux.", amount(balance)),
    )
    SaidLine(state, "bring")
}

@Composable
private fun CaveSheet(state: State, p: Play, t: Table, close: () -> Unit) {
    val done = remember { state.sparks.done }
    androidx.compose.runtime.LaunchedEffect(state.sparks.done) { if (state.sparks.done > done && state.sparks.said?.bad != true) close() }
    Sheet(close) {
        SheetTitle(tr("Prendre des jetons"))
        Column(Modifier.padding(horizontal = 6.dp), Arrangement.spacedBy(8.dp)) { Cave(state, p, t) }
    }
}

/** Éliminé : remettre une mise en tournoi, ou reprendre des jetons en cashgame. */
@Composable
fun BuyIn(state: State, p: Play, t: Table) {
    val games = LocalStore.current.games
    var open by remember { mutableStateOf(false) }
    if (p.cash) {
        Button(tr("Prendre des jetons"), { open = true }, main = true)
        if (open) CaveSheet(state, p, t) { open = false }
        return
    }
    val limited = state.playedEnough(t.stake)
    // Arrivé en cours de partie, je n'ai pas encore misé.
    val first = t.me != null && p.felt?.entries?.getOrNull(t.me) == 0
    Button(if (first) tr("Miser {} Sparks", amount(t.stake)) else tr("Se recaver : {} Sparks", amount(t.stake)), { games.act("Rebuy") }, main = true, enabled = (state.balance ?: 0) >= t.stake && !limited)
    if (limited) Dim(played())
}

/** Entrer dans un tournoi en cours, tant qu'on peut s'y recaver. */
@Composable
fun Enter(state: State, t: Table) {
    val games = LocalStore.current.games
    val limited = t.stake > 0 && state.playedEnough(t.stake)
    val rich = t.stake == 0L || Shop.live && (state.balance ?: 0) >= t.stake
    if (limited || !rich) return Txt(
        if (limited) played() else tr("Il faut {} Sparks pour rejoindre la partie.", amount(t.stake)), Modifier.padding(bottom = 14.dp), Type.label, androidx.compose.ui.graphics.Color.White,
        align = androidx.compose.ui.text.style.TextAlign.Center,
    )
    Button(if (t.stake == 0L) tr("Rejoindre la partie") else tr("Rejoindre : {} Sparks", amount(t.stake)), { games.act("Join") }, main = true)
}

/** Les règles d'argent d'une table de poker, choisies par la personne qui l'a ouverte. */
@Composable
fun StakeSetup(state: State, p: Play, t: Table) {
    if (!Shop.live) return
    val games = LocalStore.current.games
    val house = p.felt?.house
    val locked = t.seats.any { it.paid }
    fun house(rebuy: Int, cash: Long) = games.act("House", buildJsonObject { put("rebuy", rebuy); put("cash", cash) })
    fun stake(n: Long) = games.setup("stake" to JsonPrimitive(n))
    if (locked) Dim(tr("Changer le mode, la mise, les places payées ou les blindes rend ses Sparks à chacun : il faudra miser à nouveau."))
    if (house != null) {
        Pills(
            tr("Table"), if (p.cash) tr("Chacun arrive et repart quand il veut, avec ses jetons.") else when {
                t.places > 1 && t.stake > 0 -> tr("Mêmes jetons pour tous, les derniers en jeu se partagent le pot.")
                else -> tr("Tout le monde commence ensemble, le dernier en jeu gagne.")
            },
            listOf(false to tr("Tournoi"), true to tr("Cashgame")), p.cash,
        ) { cash -> if (cash != p.cash) house(house.rebuy, if (cash) 5 else 0) }
        if (p.cash) {
            Pills(
                tr("Blindes"), tr("On s'assoit avec {} à {} Sparks", amount(house.cash * 40), amount(house.cash * 400)),
                listOf(1L, 2L, 5L, 10L, 25L).map { it to "$it / ${it * 2}" }, house.cash,
                { Other(house.cash, CASH_MOST) { if (it > 0) house(house.rebuy, it) } },
            ) { house(house.rebuy, it) }
            return
        }
    }
    // Ce serveur sait partager le pot.
    val shares = (state.server?.protocol ?: 0) >= 50
    Pills(
        tr("Mise"),
        when {
            !shares -> tr("En Sparks, par joueur. Le gagnant emporte tout.")
            t.stake == 0L -> tr("En Sparks, par joueur. Avec une mise, tu choisis combien de places sont payées.")
            else -> tr("En Sparks, par joueur.")
        },
        listOf(0L, 10L, 50L, 200L, 1000L).map { it to if (it == 0L) tr("Gratuit") else "$it" }, t.stake,
        { Other(t.stake, STAKE_MOST, ::stake) },
    ) { stake(it) }
    if (!shares || t.stake == 0L) return
    val places = t.places.coerceAtLeast(1)
    Pills(
        tr("Places payées"),
        if (places > 1) tr("Le pot se partage : {}. Il y a toujours moins de gagnants que de joueurs.", splitText(places)) else tr("Le gagnant emporte tout."),
        PRIZES.indices.map { it + 1 to winnersLabel(it + 1) }, places,
    ) { if (it != places) games.act("Winners", it) }
}

/** Un jeu hors poker : gratuit, ou avec une petite mise. */
@Composable
fun WagerSetup(t: Table) {
    val games = LocalStore.current.games
    fun bet(n: Long) { if (n != t.stake) games.act("Wager", JsonPrimitive(n)) }
    Pills(
        tr("Mise de chacun"), if (t.stake > 0) splitRule(t.kind) else tr("En Sparks, par joueur."),
        listOf(0L, 10L, 25L, 50L, 100L).map { it to if (it == 0L) tr("Gratuit") else "$it" }, t.stake,
        { Other(t.stake, MAX_WAGER, ::bet) }, ::bet,
    )
    if (t.seats.any { it.paid }) Dim(tr("Changer la mise rend ses Sparks à chacun : il faudra miser à nouveau."))
}

/** Combien de places sont payées, en quelques mots. */
fun winnersLabel(n: Int) = if (n > 1) tr("Les {} premiers", n) else tr("Le 1er")

/** Le partage du pot : « 50 / 30 / 20 % ». */
fun splitText(places: Int) = PRIZES[places.coerceIn(1, PRIZES.size) - 1].joinToString(" / ") + " %"

/** Qui gagne les mises d'un jeu hors poker. */
private fun splitRule(kind: Kind) =
    if (kind == Kind.Draw) tr("Le gagnant emporte tout, et une égalité se partage. Partir en cours de partie fait perdre sa mise. Elle est rendue si la partie est annulée.")
    else tr("Le camp gagnant se partage tout, éliminés compris. Partir en cours de partie fait perdre sa mise. Elle est rendue si la partie est annulée.")

/** Ce que devient le pot, à la fin. Rien : la partie était gratuite. */
fun potText(purse: com.zogmate.app.Purse, p: Play, t: Table): String? {
    if (p.pot == 0L) return null
    if (t.kind != Kind.Poker && t.bet.winners?.isEmpty() == true) return tr("Chacun retrouve sa mise.")
    val won = t.me?.let { p.gains()[it] }?.takeIf { purse.waits(t.id) }
    return when {
        won == null -> tr("Pot : {} Sparks", amount(p.pot))
        won < p.pot -> tr("Ta part de {} Sparks arrive…", amount(won))
        else -> tr("Le pot de {} Sparks arrive…", amount(p.pot))
    }
}

/** Le montant de son choix, dans une petite fenêtre. */
@Composable
private fun Other(now: Long, most: Long, pick: (Long) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Button(tr("Autre montant"), { open = true })
    if (open) {
        var text by rememberSaveable { mutableStateOf("$now") }
        val n = text.toLongOrNull()?.takeIf { it in 0..most }
        Sheet({ open = false }) {
            SheetTitle(tr("Le montant de ton choix"))
            NumberField(text, { text = it })
            Actions {
                Button(tr("Annuler"), { open = false })
                Button(tr("Choisir"), { n?.let(pick); open = false }, main = true, enabled = n != null)
            }
        }
    }
}
