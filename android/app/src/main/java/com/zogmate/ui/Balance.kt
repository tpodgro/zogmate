package com.zogmate.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.app.balance
import com.zogmate.app.undoable
import com.zogmate.app.veiled
import com.zogmate.game.amount
import com.zogmate.model.Goods
import com.zogmate.model.Shop
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Le dernier solde montré, et à qui : d'une page à l'autre, un gain ne se compte qu'une fois. */
private var told: Pair<String, Int>? = null

private const val CLIMB = 900
private const val WHOLE = 1800

/** Mon solde : un gain monte jusqu'à lui, la pièce tourne. Une dépense se voit tout de suite. */
@Composable
fun Balance(state: State, coin: Dp, style: TextStyle, modifier: Modifier = Modifier, under: @Composable () -> Unit = {}) {
    val balance = state.balance?.takeIf { !state.veiled }
    val me = state.me.identity
    val calm = calm(state)
    val shown = remember(me) { Animatable((told?.takeIf { it.first == me }?.second ?: balance ?: 0).toFloat()) }
    val turn = remember { Animatable(0f) }
    var gain by remember { mutableIntStateOf(0) }
    LaunchedEffect(me, balance) {
        if (balance == null) return@LaunchedEffect
        val before = told?.takeIf { it.first == me }?.second ?: balance
        told = me to balance
        if (balance <= before || calm) {
            gain = 0
            shown.snapTo(balance.toFloat())
            return@LaunchedEffect
        }
        gain = balance - before
        launch { turn.snapTo(0f); turn.animateTo(720f, tween(WHOLE, easing = FastOutSlowInEasing)) }
        shown.animateTo(balance.toFloat(), tween(CLIMB))
        delay((WHOLE - CLIMB).toLong())
        gain = 0
    }
    Row(modifier, Arrangement.spacedBy(if (coin > 40.dp) 14.dp else 10.dp), Alignment.CenterVertically) {
        Coin(coin, Modifier.graphicsLayer { rotationY = turn.value })
        Column {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                // Un grand nombre ne tient pas exact dans la course : à l'arrivée, c'est le vrai.
                val n = if (shown.value == balance?.toFloat()) balance.toLong() else shown.value.toLong()
                val end = balance?.let { tr("{} Sparks", amount(it.toLong())) } ?: "Sparks"
                Txt(if (balance == null) "Sparks" else tr("{} Sparks", amount(n)), Modifier.semantics { contentDescription = end }, style, pal.strong, 1)
                if (gain > 0) Txt("+${amount(gain.toLong())}", style = Type.label, color = pal.greenText)
            }
            under()
        }
    }
}

/** « Annuler l'achat », à côté de ce que je viens d'acheter, tant qu'il peut se rendre. */
@Composable
fun Undo(state: State, g: Goods) {
    val store = LocalStore.current
    val items = when (g) {
        is Goods.Item -> setOf(listOf(g.family, g.n))
        is Goods.Pack -> Shop.inside(g.n).map { listOf(it.first, it.second) }.toSet()
    }
    val bought = state.undoable { it in items } ?: return
    var sure by remember(bought.items, bought.until) { mutableStateOf(false) }
    val left = state.sparks.wallet?.returns?.left ?: 0
    Dim(
        when {
            sure -> tr("Tu récupères {} Sparks.", amount(bought.price.toLong())) + " " +
                if (left == 1) tr("Encore un remboursement ce mois-ci.") else tr("Encore {} remboursements ce mois-ci.", left)
            bought.worn -> tr("Il se rembourse dans l'heure qui suit l'achat.")
            else -> tr("Il se rembourse pendant {} jours si tu ne le portes pas, une heure sinon.", 14)
        }, Modifier.padding(horizontal = 4.dp, vertical = 4.dp),
    )
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
        // « Garder » prend la place du premier bouton : un double toucher ne rend rien.
        if (!sure) Button(tr("Annuler l'achat"), { store.purse.hush(); sure = true }, icon = Icon.Undo, enabled = !state.sparks.busy)
        else {
            Button(tr("Garder"), { sure = false })
            Button(tr("Rembourser"), { sure = false; store.purse.giveBack(bought.items.first()) }, enabled = !state.sparks.busy)
        }
    }
}
