package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.core.json
import com.zogmate.model.Banner
import com.zogmate.model.Channel
import com.zogmate.model.ChannelDraft
import com.zogmate.model.IN_CHANNEL
import com.zogmate.model.RIGHTS
import com.zogmate.model.Right
import com.zogmate.model.Server
import com.zogmate.model.Someone
import com.zogmate.model.accessSummary
import com.zogmate.model.draft
import com.zogmate.model.fine
import com.zogmate.model.home
import com.zogmate.model.isQuiet
import com.zogmate.model.lockOf
import com.zogmate.model.may
import com.zogmate.model.overriders
import com.zogmate.model.rightsOf
import com.zogmate.model.roleName
import com.zogmate.model.roleOrder
import com.zogmate.model.roleStyle
import com.zogmate.model.tr
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

/** Tout ce qui se règle dans un canal. */
@Composable
fun ChannelDesk(state: State, s: Server, c: Channel, start: String, close: () -> Unit) {
    val store = LocalStore.current
    var was by remember { mutableStateOf(s.draft(c)) }
    var now by remember { mutableStateOf(was) }
    LaunchedEffect(Unit) { if (s.protocol >= 41) store.send("ListChannelBans") { put("channel", c.id) } }
    fun change(next: ChannelDraft) {
        now = next
    }
    val groups = listOf(
        tr("Canal") to buildList {
            add(DeskTab("general", if (s.textOnly(c.id)) Icon.Tag else Icon.Volume, tr("Général"), tr("Nom, sujet et description")) { General(s, c, now, close, ::change) })
            add(DeskTab("look", Icon.Banner, tr("Bannière"), tr("Une image en haut de la discussion")) {
                val latest by androidx.compose.runtime.rememberUpdatedState(now)
                Section("") { BannerEditor(now.banner) { change(latest.copy(banner = it)) } }
            })
            add(DeskTab("habits", Icon.Tune, tr("Ambiance"), tr("Ce qui est permis à tous ici")) { Habits(s, now, ::change) })
        },
        tr("Accès") to buildList {
            add(DeskTab("access", Icon.Lock, tr("Qui peut entrer"), s.accessSummary(c)) { Entry(state, s, c, now, was, ::change) })
            if (s.fine) {
                add(DeskTab("rights", Icon.Shield, tr("Droits des rôles"), tr("Ce que chaque rôle peut faire dans ce canal")) { Rules(s, now, ::change) })
                add(DeskTab("bosses", Icon.Crown, tr("Administrateurs"), tr("Ils règlent ce canal, et seulement lui")) {
                    Remark(tr("Un administrateur de canal change son nom, choisit qui entre, exclut des personnes, épingle et supprime les messages. Il n'a pas besoin d'un rôle sur le serveur, et n'a aucun droit ailleurs."))
                    Persons(state, s, "", now.access.admins, tr("Nommer quelqu'un"), tr("Personne pour l'instant. Seuls les rôles qui gèrent les canaux le règlent.")) { change(now.copy(access = now.access.copy(admins = it))) }
                })
            }
        },
    )
    Desk(
        c.name, groups, start, now != was, now.ready,
        save = {
            store.sendAll(now.since(was))
            store.toast(tr("Réglages du canal enregistrés."))
            now = now.copy(password = null)
            was = now
        }, undo = { now = was }, close = close,
    )
}

@Composable
private fun ColumnScope.General(s: Server, c: Channel, now: ChannelDraft, close: () -> Unit, change: (ChannelDraft) -> Unit) {
    var gone by remember { mutableStateOf(false) }
    Labeled(tr("Nom"), now.name, 40) { change(now.copy(name = it)) }
    Labeled(tr("Sujet"), now.topic, 200, hint = tr("Une phrase, affichée quand on touche le canal")) { change(now.copy(topic = it)) }
    Labeled(tr("Description"), now.about, 10_000, 8, tr("Affichée au-dessus de ce qu'on peut y faire.")) { change(now.copy(about = it)) }
    Section("") {
        if (!now.textOnly) Number(tr("Nombre de places"), now.limit, 0L..9999, none = tr("illimité")) { change(now.copy(limit = it)) }
        if (c.permanent && s.may(Right.CHANNELS)) Toggle(
            tr("Canal textuel"), now.textOnly, tr("On y écrit sans y entrer. Les personnes présentes sont ramenées dans le canal d'accueil."), Icon.Tag,
        ) { change(now.copy(textOnly = it)) }
        if (s.may(Right.CHANNELS) || !c.permanent) Item(tr("Supprimer ce canal"), sub = tr("Avec sa discussion. C'est définitif."), icon = Icon.Delete, danger = true, onClick = { gone = true })
    }
    if (gone) DropChannel(c) { gone = false }
}

@Composable
fun DropChannel(c: Channel, close: () -> Unit) {
    val store = LocalStore.current
    Confirm(
        tr("Supprimer « {} » ?", c.name), tr("Ses messages et ses sous-canaux partent avec lui. C'est définitif."), tr("Supprimer"), close,
    ) { store.send("DeleteChannel") { put("channel", c.id) } }
}

@Composable
private fun ColumnScope.Habits(s: Server, now: ChannelDraft, change: (ChannelDraft) -> Unit) = Section("") {
    val whispers = s.noWhispers != null
    Toggle(
        tr("Ne pas déranger"), now.quiet,
        if (whispers) tr("Impossible de poker les personnes de ce canal ou de leur chuchoter, sauf entre elles") else tr("Impossible de poker les personnes de ce canal, sauf entre elles"), Icon.Quiet,
    ) { change(now.copy(quiet = it)) }
    // « Ne pas déranger » les refuse déjà.
    if (whispers && !now.textOnly && !now.quiet) Toggle(
        tr("Chuchotements"), now.whispers, tr("Depuis un autre canal, on peut chuchoter aux personnes de celui-ci, même s'il est privé. Celui qui chuchote n'apprend pas si elles sont là."), Icon.Whisper,
    ) { change(now.copy(whispers = it)) }
    Toggle(tr("Messages interdits"), now.noText, tr("Personne ne peut écrire dans ce canal, sauf ceux qui peuvent gérer les canaux"), Icon.Forum) { change(now.copy(noText = it)) }
    if (now.textOnly) return@Section
    Toggle(tr("Voix interdite"), now.noVoice, tr("Personne n'est entendu dans ce canal. Le son des partages d'écran et les chuchotements passent."), Icon.MicOff) { change(now.copy(noVoice = it)) }
    Toggle(tr("Écoute ouverte"), now.open, tr("Tout le monde peut écouter ce canal depuis un autre canal, sans le rejoindre (pratique pendant un stream)."), Icon.Hearing) { change(now.copy(open = it)) }
}

@Composable
private fun ColumnScope.Entry(state: State, s: Server, c: Channel, now: ChannelDraft, was: ChannelDraft, change: (ChannelDraft) -> Unit) {
    val home = s.home == c.id
    val lock = now.lock
    if (home) Remark(tr("C'est le canal d'accueil : tout le monde y arrive en se connectant, il reste donc ouvert."))
    else {
        Section("") {
            Choice(listOf(false to tr("Ouvert"), true to tr("Privé")), lock != null, Modifier.padding(6.dp)) { shut ->
                if (shut == (lock != null)) return@Choice
                // Ceux qui y sont déjà restent, sauf si on les retire.
                val inside = s.inside(c.id).filter { p -> p.id != s.me && (now.access.admins + now.access.guests).none { it.identity == p.identity } }.map { Someone(it.identity, it.nickname) }
                val guests = if (!shut) was.access.guests else if (s.fine) now.access.guests + inside else now.access.guests
                change(now.copy(lock = if (shut) emptyList() else null, hidden = shut && s.protocol >= 31, access = now.access.copy(guests = guests)))
            }
            Dim(if (lock == null) tr("Tout le monde peut entrer") else tr("Seulement qui tu choisis"), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
            if (lock != null && s.protocol >= 31) Toggle(
                tr("Invisible pour les autres"), now.hidden, tr("Ils ne voient ni le canal, ni ceux qui y sont, qui leur semblent déconnectés. Ceux qui n'y ont pas droit en sortent."), Icon.Eye,
            ) { change(now.copy(hidden = it)) }
        }
    }
    if (lock != null) {
        Section(tr("Rôles qui entrent")) {
            for (key in s.roleOrder) Toggle(s.roleName(key), key == 2 || key in lock, if (key == 2) tr("Entre toujours") else "", Icon.Shield, enabled = key != 2) { on ->
                change(now.copy(lock = (if (on) lock + key else lock - key).sorted()))
            }
        }
        if (!now.hidden) Remark(tr("Les personnes déjà dans le canal y restent."))
    }
    if (s.fine && !home) Persons(state, s, tr("Personnes invitées"), now.access.guests, tr("Inviter"), tr("Une personne invitée entre toujours, quel que soit son rôle, sans mot de passe")) {
        change(now.copy(access = now.access.copy(guests = it)))
    }
    Section(tr("Mot de passe")) {
        if (now.password != null) {
            Field(now.password, { change(now.copy(password = it)) }, Modifier.padding(8.dp), hint = tr("Nouveau mot de passe"), secret = true, limit = 128)
            Dim(tr("Laisse vide pour ne plus en demander"), Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
        } else Item(
            if (c.hasPassword) tr("Ce canal est protégé") else tr("Aucun mot de passe"), sub = tr("Demandé une fois à chaque personne qui entre"), icon = Icon.Key,
            after = { Button(if (c.hasPassword) tr("Changer") else tr("En mettre un"), { change(now.copy(password = "")) }) },
        )
    }
    if (now.guard != null) {
        Section(tr("Force et protection")) {
            Power(tr("Protection du canal"), now.guard, tr("Force d'entrée à dépasser pour ignorer le verrou, le mot de passe ou la limite")) { change(now.copy(guard = it)) }
        }
        Remark(s.overriders(now.guard))
    }
    if (s.protocol >= 41 && !home) ChannelBans(state, s, c)
}

@Composable
private fun ChannelBans(state: State, s: Server, c: Channel) {
    val store = LocalStore.current
    var picking by remember { mutableStateOf(false) }
    var who by remember { mutableStateOf<Someone?>(null) }
    val bans = s.channelBans[c.id].orEmpty()
    Section(tr("Personnes bannies de ce canal")) {
        BanRows(bans) { _, b -> store.send("UnbanFromChannel") { put("channel", c.id); put("identity", b.identity) } }
        if (bans.isEmpty()) Dim(tr("Personne pour l'instant. Une personne bannie n'entre pas, même invitée."), Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
        Item(tr("Bannir quelqu'un"), icon = Icon.Block, danger = true, onClick = { picking = true })
    }
    if (picking) PickSheet(s, tr("Bannir quelqu'un"), acquaintances(state, s).filter { p -> bans.none { it.identity == p.identity } }, { picking = false }) { who = it }
    who?.let { p ->
        BanSheet(tr("Bannir {} de « {} »", p.name, c.name), tr("La personne sort du canal et n'y revient pas, pour un temps ou pour toujours."), 0, { who = null }) { why, seconds ->
            store.send("BanFromChannel") { put("channel", c.id); put("person", json.encodeToJsonElement(p)); put("reason", why); put("seconds", seconds) }
        }
    }
}

@Composable
private fun ColumnScope.Rules(s: Server, now: ChannelDraft, change: (ChannelDraft) -> Unit) {
    val order = s.roleOrder.filter { it != 2 }
    var role by rememberSaveable { mutableIntStateOf(0) }
    if (role !in order) role = 0
    RoleChips(order.map { Triple(it, s.roleName(it), s.roleStyle(it)?.color ?: 0) }, role) { role = it }
    Remark(tr("« Comme ailleurs » suit les droits du rôle sur le serveur."))
    val usual = s.rightsOf(role)
    for ((title, list) in RIGHTS) {
        val shown = list.filter { it.bit and IN_CHANNEL != 0L }
        if (shown.isNotEmpty()) Section(title) {
            for (r in shown) Column(Modifier.padding(horizontal = 6.dp, vertical = 8.dp)) {
                Row(Modifier.padding(horizontal = 6.dp, vertical = 4.dp)) {
                    Txt(r.name, Modifier.weight(1f), Type.label, pal.strong)
                    Dim(if (usual and r.bit != 0L) tr("Ailleurs : permis") else tr("Ailleurs : refusé"))
                }
                Choice(listOf(-1 to tr("Refuser"), 0 to tr("Comme ailleurs"), 1 to tr("Permettre")), now.state(role, r.bit)) { change(now.decide(role, r.bit, it)) }
            }
        }
    }
}

// --- En dehors des réglages ----------------------------------------------------------------------------------

/** La bannière, qui ouvre son lien. */
@Composable
fun BannerLink(b: Banner, modifier: Modifier = Modifier) {
    val hands = LocalHands.current
    BannerView(b, if (b.link.isBlank()) modifier else modifier.clip(Big).clickable(onClickLabel = tr("Ouvrir {}", b.link)) { hands.link(b.link) })
}

/** Ce qu'il faut savoir d'un canal avant d'y entrer. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Facts(s: Server, c: Channel) {
    val quiet = s.isQuiet(c.id)
    val silence = s.silences[c.id]
    val facts = buildList {
        if ((c.maxClients ?: 0) > 0 && !s.textOnly(c.id)) add(Icon.People to tr("{} places", c.maxClients))
        if (c.hasPassword) add(Icon.Lock to tr("Protégé par un mot de passe"))
        if (s.lockOf(c.id) != null) add(Icon.Locked to if (c.id in s.hidden) tr("Privé, invisible pour les autres") else tr("Verrouillé"))
        if (quiet) add(Icon.Quiet to tr("Ne pas déranger"))
        if (!quiet && c.id in s.noWhispers.orEmpty()) add(Icon.Whisper to tr("Pas de chuchotements venus d'un autre canal"))
        if (silence?.text == true) add(Icon.Forum to tr("Messages interdits"))
        if (silence?.voice == true) add(Icon.MicOff to tr("Voix interdite"))
        if (s.afkMinutes > 0 && s.afkChannel == c.id) add(Icon.Recent to tr("On y est déplacé après {} min d'inactivité", s.afkMinutes))
        if (c.id in s.openChannels) add(Icon.Hearing to tr("Écoute ouverte"))
    }
    if (facts.isNotEmpty()) FlowRow(Modifier.padding(start = 6.dp, bottom = 10.dp), Arrangement.spacedBy(14.dp), Arrangement.spacedBy(6.dp)) {
        for ((icon, text) in facts) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            Glyph(icon, size = 17.dp)
            Dim(text)
        }
    }
}

/** Ranger un canal : plus haut, plus bas, ou dans un autre. */
@Composable
fun MoveChannelSheet(s: Server, c: Channel, close: () -> Unit) {
    val store = LocalStore.current
    fun move(parent: Long?, before: Long?) = store.send("MoveChannel") { put("channel", c.id); put("parent", parent); put("before", before) }
    val peers = s.children(c.parent)
    val at = peers.indexOfFirst { it.id == c.id }
    // Ni lui-même, ni ce qu'il contient.
    val inside = buildSet {
        fun walk(id: Long) {
            if (add(id)) s.children(id).forEach { walk(it.id) }
        }
        walk(c.id)
    }
    Sheet(close) {
        SheetTitle(tr("Déplacer « {} »", c.name), tr("Dans « {} », numéro {} sur {}.", c.parent?.let { s.channels[it]?.name } ?: s.name, at + 1, peers.size))
        Row(Modifier.padding(bottom = 12.dp), Arrangement.spacedBy(8.dp)) {
            Button(tr("Monter"), { move(c.parent, peers[at - 1].id) }, Modifier.weight(1f), enabled = at > 0)
            Button(tr("Descendre"), { move(c.parent, peers.getOrNull(at + 2)?.id) }, Modifier.weight(1f), enabled = at in 0 until peers.size - 1)
        }
        Section(tr("Ranger dans")) {
            if (c.parent != null) Item(tr("Le haut de la liste, sans canal parent"), icon = Icon.Server, onClick = { move(null, null) })
            for (o in s.channels.values.filter { it.id !in inside && it.id != c.parent }.sortedBy { s.channelPath(it.id).lowercase() }) Item(
                o.name, sub = o.parent?.let { s.channelPath(it) } ?: "", icon = if (s.textOnly(o.id)) Icon.Tag else Icon.Volume, onClick = { move(o.id, null) },
            )
        }
    }
}

/** Créer un canal. */
@Composable
fun ChannelForm(state: State, s: Server, parent: Long?, close: () -> Unit) {
    val store = LocalStore.current
    var name by rememberSaveable { mutableStateOf("") }
    var text by rememberSaveable { mutableStateOf(false) }
    var locked by rememberSaveable { mutableStateOf(false) }
    var key by rememberSaveable { mutableStateOf("") }
    var secret by rememberSaveable { mutableStateOf(false) }
    var guests by remember { mutableStateOf(emptyList<Someone>()) }
    val lasting = s.may(Right.CHANNELS)
    var permanent by rememberSaveable { mutableStateOf(lasting) }
    fun go() {
        val password = key.trim().takeIf { locked && it.isNotEmpty() }
        if (secret) store.send("CreatePrivateChannel") {
            put("name", name.trim()); put("parent", parent); put("password", password); put("permanent", permanent); put("text_only", text)
            put("guests", json.encodeToJsonElement(guests))
        } else if (text) store.send("CreateTextChannel") { put("name", name.trim()); put("parent", parent); put("password", password) }
        else store.send("CreateChannel") { put("name", name.trim()); put("parent", parent); put("password", password); put("permanent", permanent) }
        close()
    }
    Sheet(close) {
        SheetTitle(if (parent != null) tr("Créer dans « {} »", s.channels[parent]?.name) else tr("Créer un canal"))
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (lasting) Choice(listOf(false to tr("Vocal"), true to tr("Texte seulement")), text) { text = it }
            Field(name, { name = it }, hint = tr("Nom du canal"), limit = 40)
            Column {
                Toggle(tr("Mot de passe"), locked, icon = Icon.Lock) { locked = it }
                if (locked) Field(key, { key = it }, hint = tr("Mot de passe du canal"), secret = true)
                if (lasting && !text) Toggle(tr("Garder le canal quand il est vide"), permanent, icon = Icon.Pin) { permanent = it }
                if (s.protocol >= 31) Toggle(tr("Canal privé"), secret, tr("Lui et ceux qui y sont n'apparaissent qu'aux personnes invitées et aux administrateurs du serveur."), Icon.Eye) { secret = it }
            }
            if (secret) Persons(state, s, tr("Personnes invitées"), guests, tr("Inviter"), tr("Personne pour l'instant")) { guests = it }
        }
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Créer"), ::go, main = true, enabled = name.isNotBlank())
        }
    }
}

private val UNITS get() = listOf(60L to tr("Minutes"), 3600L to tr("Heures"), 86_400L to tr("Jours"), 0L to tr("Toujours"))

/** Bannir, pour un temps ou pour toujours. `most` : la plus longue durée permise, en heures (0 : aucune limite). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun BanSheet(title: String, sub: String, most: Long, close: () -> Unit, ban: (String, Long?) -> Unit) {
    var unit by rememberSaveable { mutableLongStateOf(3600L) }
    var count by rememberSaveable { mutableStateOf("1") }
    var why by rememberSaveable { mutableStateOf("") }
    val seconds = (count.toLongOrNull() ?: 0) * unit
    val over = most > 0 && seconds > most * 3600
    Sheet(close) {
        SheetTitle(title, sub)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (unit > 0) Field(count, { t -> count = t.filter(Char::isDigit) }, Modifier.fillMaxWidth(0.24f), limit = 4, hint = "1", keyboard = KeyboardOptions(keyboardType = KeyboardType.Number))
            for ((n, name) in UNITS) if (n > 0 || most == 0L) Row(
                Modifier.clip(Pill).background(if (n == unit) pal.on else pal.field).selectable(n == unit, role = Role.RadioButton) { unit = n }.heightIn(min = 50.dp).padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) { Txt(name, style = Type.label, color = if (n == unit) pal.onInk else pal.text) }
        }
        if (over) Txt(tr("Ton rôle peut bannir pour {} h au plus.", most), Modifier.padding(start = 6.dp, top = 8.dp), Type.small, pal.red)
        Field(why, { why = it }, Modifier.padding(top = 12.dp), hint = tr("Raison (facultatif)"), limit = 200)
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Bannir"), { ban(why.trim(), seconds.takeIf { unit > 0 }); close() }, danger = true, enabled = unit == 0L || (seconds > 0 && !over))
        }
    }
}
