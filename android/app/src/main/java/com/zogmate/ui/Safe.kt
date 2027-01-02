package com.zogmate.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.zogmate.app.Clearing
import com.zogmate.app.State
import com.zogmate.app.TERMS
import com.zogmate.model.Message
import com.zogmate.model.Rules
import com.zogmate.model.Server
import com.zogmate.model.Lang
import com.zogmate.model.plain
import com.zogmate.app.tagOf
import com.zogmate.model.tr
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

// Ce qui protège les gens : les conditions, le signalement, et la suppression du compte.

const val CONTACT = "contact@zogmate.com"

fun termsPage() = if (Lang.english) "https://zogmate.com/en/terms/" else "https://zogmate.com/conditions/"

/** Les règles en quelques lignes, à accepter une fois. */
@Composable
fun TermsScreen() {
    val store = LocalStore.current
    val hands = LocalHands.current
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(24.dp),
        Arrangement.Center, Alignment.CenterHorizontally,
    ) {
        Txt(tr("Avant de continuer"), Modifier.semantics { heading() }, Type.title, pal.strong, align = TextAlign.Center)
        Column(Modifier.widthIn(max = 460.dp).padding(top = 18.dp)) {
            Section("") {
                Item(tr("Tu réponds de ce que tu dis, écris et partages"), icon = Icon.Mic)
                Item(tr("Ce qui est interdit"), sub = tr("Harcèlement, menaces, haine, contenu sexuel imposé ou montrant un mineur, arnaques, et tout ce que la loi interdit"), icon = Icon.Block)
                Item(tr("Tu peux bloquer ou signaler quelqu'un"), sub = tr("Depuis sa fiche ou un de ses messages"), icon = Icon.Shield)
                Item(tr("Chaque serveur est tenu par la personne qui l'héberge"), sub = tr("Elle peut en exclure quelqu'un."), icon = Icon.Forum)
                Item(tr("Tu as 15 ans ou plus, ou l'accord d'un parent"), icon = Icon.Person)
            }
            Item(tr("Lire les conditions d'utilisation"), icon = Icon.Open, onClick = { hands.link(termsPage()) })
            Spacer(Modifier.height(14.dp))
            Button(tr("J'accepte"), { store.patch { put("terms", TERMS) } }, Modifier.fillMaxWidth(), main = true)
        }
    }
}

private val REASONS = listOf(
    "Harcèlement ou menaces", "Haine ou discrimination", "Contenu sexuel", "Mise en danger d'un mineur", "Violence ou automutilation", "Arnaque ou spam", "Autre chose",
)

/** Qui je signale, et le message en cause s'il y en a un. */
class Reported(val identity: String, val name: String, val message: Message? = null)

/** Ce que reçoit le créateur de Zogmate : toujours en français, c'est lui qui le lit. */
internal fun reportText(who: Reported, server: String, reason: String, more: String): String {
    val said = who.message?.let { m -> plain(m.text).take(500).ifBlank { m.file?.name.orEmpty() } }.orEmpty()
    return listOfNotNull(
        "SIGNALEMENT : $reason", "Personne : ${who.name} #${tagOf(who.identity)} (${who.identity})", "Serveur : $server".takeIf { server.isNotBlank() },
        "Message : « $said »".takeIf { said.isNotBlank() }, more.trim().takeIf { it.isNotEmpty() }?.let { "Précisions : $it" },
    ).joinToString("\n").take(Rules.FEEDBACK_MAX)
}

/** Signaler quelqu'un au créateur de Zogmate. Par le registre, ou par e-mail s'il ne me connaît pas. */
@Composable
fun AccuseSheet(state: State, s: Server?, who: Reported, close: () -> Unit) {
    val store = LocalStore.current
    val context = LocalContext.current
    var reason by rememberSaveable { mutableStateOf("") }
    var more by rememberSaveable { mutableStateOf("") }
    val shut = who.identity in state.account.shutOut
    var block by rememberSaveable { mutableStateOf(!shut) }
    var sent by rememberSaveable { mutableStateOf(-1) }
    LaunchedEffect(Unit) { store.purse.hush(); store.purse.refresh() }
    val said = state.sparks.said?.takeIf { it.about == "feedback" && sent >= 0 }
    fun finish() {
        if (block && !shut) store.shutOut(who.identity, who.name)
        store.purse.hush()
        store.toast(tr("Merci, ton signalement est envoyé."))
        close()
    }
    LaunchedEffect(said) { if (said?.bad == false && state.sparks.done > sent) finish() }
    val server = s?.name.orEmpty()
    fun mail() {
        val text = reportText(who, server, reason, more)
        val go = Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:$CONTACT?subject=${Uri.encode("Signalement : $reason")}&body=${Uri.encode(text)}"))
        if (runCatching { context.startActivity(go) }.isSuccess) {
            if (block && !shut) store.shutOut(who.identity, who.name)
            close()
        } else store.toast(tr("Aucune application d'e-mail. Écris à {}.", CONTACT), error = true)
    }
    val direct = !state.account.sparksOff && state.sparks.wallet != null && said?.bad != true
    Sheet(close) {
        SheetTitle(tr("Signaler {}", who.name), tr("Que s'est-il passé ?"))
        for (r in REASONS) Item(tr(r), onClick = { reason = r }, after = { if (reason == r) Glyph(Icon.Check, tint = pal.accentText) })
        Field(more, { more = it }, Modifier.padding(top = 10.dp).heightIn(min = 84.dp), hint = tr("Des précisions (facultatif)"), lines = 4, limit = 600)
        if (!shut) Toggle(tr("Bloquer aussi cette personne"), block, tr("Tu ne la liras et ne l'entendras plus. Elle n'en saura rien."), Icon.Block) { block = it }
        Dim(
            (if (who.message == null) tr("Le créateur de Zogmate reçoit ton choix, tes précisions, le nom du serveur, le pseudo et l'identité de cette personne, et les tiens.")
            else tr("Le créateur de Zogmate reçoit ton choix, tes précisions, ce message, le nom du serveur, le pseudo et l'identité de cette personne, et les tiens.")) +
                " " + tr("En cas de danger immédiat, appelle les secours."),
            Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
        )
        if (said?.bad == true) Txt(said.text + " " + tr("Tu peux l'envoyer par e-mail."), Modifier.padding(horizontal = 12.dp, vertical = 4.dp), Type.small, pal.red)
        Actions {
            Button(tr("Annuler"), close)
            if (direct) Button(if (state.sparks.busy) tr("Un instant…") else tr("Envoyer"), {
                sent = state.sparks.done
                store.purse.feedback("other", reportText(who, server, reason, more))
            }, icon = Icon.Send, main = true, enabled = reason.isNotEmpty() && !state.sparks.busy)
            else Button(tr("Envoyer par e-mail"), ::mail, icon = Icon.Mail, main = true, enabled = reason.isNotEmpty())
        }
    }
}

/** Supprimer mon compte : ce qui part, ce qui reste ailleurs, puis tout s'efface. */
@Composable
fun GoneSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf("") }
    Sheet({ if (!busy) close() }) {
        SheetTitle(tr("Supprimer ton compte ?"), tr("C'est définitif : personne ne pourra te le rendre."))
        Section(tr("Ce qui est effacé")) {
            Item(tr("Sur ce téléphone"), sub = tr("Ton identité, tes amis, tes serveurs, tes messages gardés et tes réglages"), icon = Icon.Person)
            Item(tr("Chez Zogmate"), sub = tr("Ton compte Sparks, tes objets et ton code de secours"), icon = Icon.Diamond)
        }
        Section(tr("Ce qui reste")) {
            Item(tr("Dans les sauvegardes de Zogmate"), sub = tr("Trente jours, puis elles s'effacent"), icon = Icon.Recent)
            Item(tr("Sur les serveurs où tu es passé"), sub = tr("Tes messages et ton pseudo : demande à la personne qui héberge le serveur"), icon = Icon.Forum)
            Item(tr("Sur tes autres appareils"), sub = tr("Supprime aussi ton compte là-bas"), icon = Icon.Devices)
        }
        if (failed.isNotEmpty()) Txt(failed, Modifier.padding(12.dp), Type.small, pal.red)
        Actions {
            Button(tr("Annuler"), close, enabled = !busy)
            Button(if (busy) tr("Un instant…") else tr("Tout supprimer"), {
                busy = true
                failed = ""
                scope.launch {
                    when (store.clearAccount()) {
                        // Android vide tout et ferme l'application.
                        Clearing.Done -> if (!store.shell.wipe()) failed = tr("Ton compte est effacé chez Zogmate. Pour finir, désinstalle l'application.")
                        Clearing.Offline -> failed = tr("Zogmate ne répond pas. Vérifie ta connexion et recommence : rien n'est encore effacé sur ce téléphone.")
                    }
                    busy = false
                }
            }, icon = Icon.Delete, danger = true, enabled = !busy)
        }
    }
}
