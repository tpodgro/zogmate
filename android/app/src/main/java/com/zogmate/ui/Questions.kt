package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zogmate.app.Ask
import com.zogmate.app.State
import com.zogmate.model.tr

/** Ce que le serveur ou l'app demande, par-dessus tout le reste. */
@Composable
fun Questions(state: State) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val s = state.server
    if (s?.held == true) {
        BackHandler { store.refuseRules() }
        Box(Modifier.fillMaxSize().background(pal.page).clickable(enabled = false) {}, Alignment.Center) {
            Column(Modifier.widthIn(max = 560.dp).safeDrawingPadding().padding(20.dp)) {
                Txt(tr("Règlement du serveur"), Modifier.semantics { heading() }, Type.title, pal.strong)
                Dim(tr("Ton micro et le son restent coupés jusqu'à ta réponse."), Modifier.padding(vertical = 8.dp))
                Box(Modifier.weight(1f, fill = false).fillMaxWidth().clip(Big).background(pal.panel)) {
                    Txt(s.rules, Modifier.verticalScroll(rememberScrollState()).padding(18.dp))
                }
                Row(Modifier.fillMaxWidth().padding(top = 16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Button(tr("Refuser et quitter"), store::refuseRules, Modifier.weight(1f))
                    Button(tr("J'accepte"), store::acceptRules, Modifier.weight(1f), main = true)
                }
            }
        }
        return
    }
    val close = { store.ask(null) }
    when (val q = state.ask) {
        null -> Unit
        is Ask.ChannelKey -> Prompt(
            tr("Mot de passe de « {} »", s?.channels?.get(q.channel)?.name), "", if (q.read) tr("Lire") else tr("Entrer"), 200, close,
            if (q.wrong) tr("Ce n'était pas le bon. Réessaie.") else tr("Ce canal est protégé."), secret = true, hint = tr("Mot de passe"),
        ) { store.giveKey(q, it) }
        is Ask.ServerKey -> Prompt(
            tr("Mot de passe du serveur"), "", tr("Entrer"), 200, close,
            if (q.wrong) tr("Ce n'était pas le bon. Réessaie.") else q.address, secret = true, hint = tr("Mot de passe"),
        ) { store.connect(q.address, it) }
        is Ask.Changed -> Confirm(
            tr("Ce serveur a changé d'identité"),
            tr("Il a été réinstallé, ou quelqu'un se fait passer pour lui. Demande à son propriétaire avant de continuer."),
            tr("Lui faire confiance"), close,
        ) { store.forgetServer(q.address) }
        is Ask.Join -> Sheet(close) {
            SheetTitle(tr("Rejoindre « {} » ?", q.name), q.address)
            Actions {
                Button(tr("Annuler"), close)
                Button(tr("Rejoindre"), { close(); hands.join(q.address) }, main = true)
            }
        }
        // Un lien peut venir de n'importe qui : rien ne change sans un oui.
        is Ask.Link -> Sheet(close) {
            val mine = state.account.nickname
            SheetTitle(
                tr("Ouvrir ton compte sur ce téléphone ?"),
                if (mine.isBlank()) tr("Accepte seulement si tu viens toi-même d'afficher ce QR code sur ton autre appareil.")
                else tr("Il remplacera le compte « {} » de ce téléphone. Accepte seulement si tu viens toi-même d'afficher ce QR code sur ton autre appareil.", mine),
            )
            Actions {
                Button(tr("Annuler"), close)
                Button(tr("Ouvrir ce compte"), { close(); store.link(q.code) }, main = true)
            }
        }
        // Le PC garde le compte pour de bon : on le dit avant, et le téléphone vérifie que c'est bien moi.
        is Ask.Pc -> Sheet(close) {
            val name = state.account.nickname + if (state.me.tag.isEmpty()) "" else "#" + state.me.tag
            SheetTitle(
                tr("Connecter ce PC à ton compte ?"),
                tr("Il aura tout le compte « {} » : ton identité, tes amis, tes serveurs, tes rôles et tes Sparks. Tu ne pourras pas le lui reprendre.", name),
            )
            Txt(
                tr("Accepte seulement pour un PC à toi, devant toi. Si quelqu'un t'a envoyé ou montré ce QR code, annule : il prendrait ton compte."),
                Modifier.padding(horizontal = 6.dp), color = pal.red,
            )
            Actions {
                Button(tr("Annuler"), close)
                Button(tr("Connecter ce PC"), { close(); hands.proven { store.give(q.link) } }, main = true)
            }
        }
        is Ask.Release -> Sheet(close) {
            SheetTitle(tr("Zogmate {} est là", q.version), tr("Télécharge la nouvelle version, puis ouvre-la pour l'installer."))
            Actions {
                Button(tr("Plus tard"), close)
                Button(tr("Télécharger"), { close(); hands.link(q.url) }, main = true)
            }
        }
    }
}
