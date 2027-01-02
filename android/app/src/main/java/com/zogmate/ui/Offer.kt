package com.zogmate.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.zogmate.app.OFFER_ABOUT
import com.zogmate.app.OFFER_NAME
import com.zogmate.app.OFFER_PEOPLE
import com.zogmate.app.Standing
import com.zogmate.app.State
import com.zogmate.app.addressIn
import com.zogmate.app.offerLine
import com.zogmate.app.wish
import com.zogmate.model.tr
import kotlinx.coroutines.delay

/** Un serveur hébergé par Zogmate. Ne se montre que s'il reste une place, ou si j'en ai demandé une. */
@Composable
fun OfferCard(state: State, modifier: Modifier = Modifier) {
    val store = LocalStore.current
    var open by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        while (true) {
            store.offers.look()
            delay(5000)
        }
    }
    val line = state.offerLine()
    if (line != null) Box(modifier) { Section("") { Item(tr("Hébergé par Zogmate"), sub = line, icon = Icon.Server, onClick = { open = true }) } }
    if (open) OfferSheet(state) { open = false }
}

/** La demande, l'attente, puis l'entrée. */
@Composable
fun OfferSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val o = state.offer
    Sheet(close) {
        when (o.standing) {
            Standing.Waiting -> {
                SheetTitle(tr("Demande envoyée"), tr("« {} » attend une réponse. Zogmate te préviendra ici, tu peux fermer cette page.", o.name))
                Wrong(o.error)
                Actions {
                    Button(tr("Retirer ma demande"), { store.offers.cancel() }, enabled = !o.busy)
                    Button(tr("D'accord"), close, main = true)
                }
            }
            Standing.Ready -> Ready(state, tr("Retour"), close, close)
            else -> Ask(state, close)
        }
    }
}

/** Mon serveur vient d'être préparé : le dire une fois, où que je sois dans l'app. */
@Composable
fun OfferReady(state: State) {
    val store = LocalStore.current
    Sheet(store.offers::later) { Ready(state, tr("Plus tard"), store.offers::later, store.offers::later) }
}

@Composable
private fun Ready(state: State, no: String, left: () -> Unit, entered: () -> Unit) {
    val hands = LocalHands.current
    SheetTitle(tr("« {} » est prêt", state.offer.name), tr("Zogmate l'héberge pour toi. En entrant, tu en deviens l'administrateur."))
    Actions {
        Button(no, left)
        Button(tr("Entrer"), { entered(); hands.join(addressIn(state.offer.address)) }, main = true)
    }
}

@Composable
private fun Ask(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val o = state.offer
    var name by rememberSaveable { mutableStateOf("") }
    var people by rememberSaveable { mutableStateOf("") }
    var about by rememberSaveable { mutableStateOf("") }
    val wish = wish(name, people, about, state.account.nickname)
    SheetTitle(tr("Hébergé par Zogmate"), state.offerLine().orEmpty())
    if (o.standing == Standing.Refused) Dim(tr("Ta dernière demande n'a pas été retenue. Tu peux en envoyer une autre."), Modifier.padding(horizontal = 8.dp, vertical = 6.dp))
    @Composable
    fun part(title: String, field: @Composable () -> Unit) = Column(Modifier.padding(bottom = 14.dp), Arrangement.spacedBy(6.dp)) {
        Txt(title, Modifier.padding(start = 12.dp), Type.label, pal.strong)
        field()
    }
    val words = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences)
    part(tr("Nom")) { Field(name, { name = it }, limit = OFFER_NAME, keyboard = words) }
    part(tr("Combien serez-vous ? {} au plus", OFFER_PEOPLE)) {
        NumberField(people, { v -> people = v.toIntOrNull()?.coerceAtMost(OFFER_PEOPLE)?.toString() ?: "" }, hint = "10")
    }
    part(tr("Ton groupe, en une phrase")) {
        Field(about, { about = it }, limit = OFFER_ABOUT, lines = 4, hint = tr("On joue ensemble le soir, et on cherche un coin à nous."), keyboard = words)
    }
    Wrong(o.error)
    Dim(
        tr("Zogmate reçoit ce que tu écris ici, ton pseudo et ton identité, et répond à la main. En envoyant ta demande, tu acceptes qu'un serveur qui sert à harceler ou à partager des contenus illégaux soit coupé, et que l'offre puisse s'arrêter après l'alpha."),
        Modifier.padding(horizontal = 8.dp, vertical = 10.dp),
    )
    Actions {
        Button(tr("Annuler"), close)
        Button(tr("Envoyer ma demande"), { wish?.let(store.offers::send) }, main = true, enabled = wish != null && !o.busy)
    }
}

@Composable
private fun Wrong(text: String) {
    if (text.isNotEmpty()) Txt(text, Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), Type.small, pal.red)
}
