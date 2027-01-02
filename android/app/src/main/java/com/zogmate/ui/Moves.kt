package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.app.kind
import com.zogmate.app.presentName
import com.zogmate.app.reason
import com.zogmate.app.veil
import com.zogmate.app.veiled
import com.zogmate.game.amount
import com.zogmate.model.Move
import com.zogmate.model.count
import com.zogmate.model.text
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlin.math.abs

// L'historique de mes Sparks : ce que j'ai gagné, reçu, envoyé, dépensé et misé. Le registre le
// garde ; l'application le demande quand la page s'ouvre.

/** Lignes montrées d'un coup, et ce que le registre garde de chaque famille. */
private const val PAGE = 60
private const val KEPT = 200

enum class Sort { Earned, Received, Sent, Spent, Played }

/** La famille d'un mouvement, comme au registre (`moves.rs`). */
fun Move.sort(): Sort {
    val inside = (what as? JsonObject)?.get(what.kind)
    return when (what.kind) {
        "gain" -> if (inside?.kind == "code") Sort.Received else Sort.Earned
        "code", "received" -> Sort.Received
        "season", "feedback" -> Sort.Earned
        "sent", "offered" -> Sort.Sent
        "bought", "returned" -> Sort.Spent
        "bet", "won", "refunded", "cashed_out" -> Sort.Played
        else -> if (change < 0) Sort.Spent else Sort.Received
    }
}

private fun names(items: JsonElement?) =
    (items as? JsonArray).orEmpty().joinToString(", ") { i -> presentName((i as JsonArray).map { it.count() }) }.capital()

private fun String.capital() = replaceFirstChar { it.uppercase() }

/** Ce qui s'est passé, et une précision quand il y en a une. */
fun Move.told(name: (String) -> String): Pair<String, String> {
    val inside = (what as? JsonObject)?.get(what.kind)
    return when (what.kind) {
        "gain" -> (inside?.let(::reason) ?: "").capital() to ""
        "season" -> tr("Un palier de la saison") to ""
        "feedback" -> tr("Ton feedback a compté") to ""
        "code" -> tr("code cadeau").capital() to ""
        "adjusted" -> tr("Correction de l'administrateur") to ""
        "received" -> (inside.text().orEmpty().let { if (it.isEmpty()) tr("Reçu d'un compte effacé") else tr("Reçu de {}", name(it)) }) to ""
        "sent" -> tr("Envoyé à {}", name(inside.text().orEmpty())) to ""
        "offered" -> (inside as? JsonObject).let { o -> tr("Cadeau pour {}", name(o?.get("to").text().orEmpty())) to names(o?.get("items")) }
        "bought" -> names(JsonArray(listOfNotNull(inside))) to tr("Achat")
        "returned" -> names(inside) to tr("Remboursement")
        "bet" -> tr("Mise dans une partie") to ""
        "won" -> tr("Partie gagnée") to ""
        "refunded" -> tr("Mise rendue") to ""
        "cashed_out" -> tr("Repris en quittant la table") to ""
        else -> tr("Autre chose : mets Zogmate à jour pour le savoir") to ""
    }
}

@Composable
fun MovesSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    var sort by rememberSaveable { mutableStateOf<Sort?>(null) }
    var shown by rememberSaveable { mutableIntStateOf(PAGE) }
    // Mon solde vient de changer : la page ouverte se remet à jour.
    LaunchedEffect(state.sparks.wallet?.balance) { store.purse.history() }
    Sheet(close) {
        SheetTitle(tr("Historique de tes Sparks"))
        if (state.veiled) return@Sheet Dim(veil(), Modifier.padding(8.dp))
        if (state.sparks.lost) Row(Modifier.fillMaxWidth().padding(8.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Dim(tr("L'historique n'est pas arrivé."), Modifier.weight(1f))
            Button(tr("Réessayer"), store.purse::history)
        }
        val moves = state.sparks.moves ?: return@Sheet if (!state.sparks.lost) Dim(tr("Je demande ton historique…"), Modifier.padding(8.dp)) else Unit
        LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(listOf(null) + Sort.entries) { s ->
                val on = s == sort
                Box(
                    Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.Tab) { sort = s; shown = PAGE }.heightIn(min = 44.dp).padding(horizontal = 16.dp),
                    Alignment.Center,
                ) {
                    Txt(
                        when (s) {
                            null -> tr("Tout")
                            Sort.Earned -> tr("Gagnés")
                            Sort.Received -> tr("Reçus")
                            Sort.Sent -> tr("Envoyés")
                            Sort.Spent -> tr("Dépensés")
                            Sort.Played -> tr("Jeux")
                        }, style = Type.tinyBold, color = if (on) pal.onInk else pal.text,
                    )
                }
            }
        }
        val found = moves.asReversed().filter { sort == null || it.sort() == sort }
        if (found.isEmpty()) Dim(tr("Rien pour l'instant."), Modifier.padding(8.dp, 16.dp))
        for ((date, list) in found.take(shown).groupBy { dayOf(it.at) }) {
            Txt(day(date), Modifier.padding(start = 12.dp, top = 16.dp, bottom = 2.dp), Type.tinyBold, pal.dim)
            for (m in list) {
                val (text, more) = m.told(store.purse::name)
                Item(text, sub = hour(m.at) + if (more.isEmpty()) "" else " · $more", after = {
                    Txt((if (m.change > 0) "+" else "−") + amount(abs(m.change)), style = Type.label, color = if (m.change > 0) pal.greenText else pal.strong)
                })
            }
        }
        if (found.size > shown) Button(tr("Voir plus"), { shown += PAGE }, Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp))
        // Une famille pleine a oublié ses plus vieux mouvements.
        else if (found.groupingBy { it.sort() }.eachCount().any { it.value >= KEPT }) Dim(tr("Seuls les {} derniers de chaque sorte sont gardés.", KEPT), Modifier.padding(8.dp, 12.dp))
    }
}
