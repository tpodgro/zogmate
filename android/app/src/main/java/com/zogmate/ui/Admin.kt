package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.core.json
import com.zogmate.model.ALIAS_MAX
import com.zogmate.model.Alias
import com.zogmate.model.BYPASS
import com.zogmate.model.aliasHint
import com.zogmate.model.aliasRule
import com.zogmate.model.Ban
import com.zogmate.model.ENTRY_POWER
import com.zogmate.model.FIRST_ROLE
import com.zogmate.model.FileInfo
import com.zogmate.model.LEGACY
import com.zogmate.model.MOST_ROLES
import com.zogmate.model.NO_ICON
import com.zogmate.model.RIGHTS
import com.zogmate.model.ROLE_ICONS
import com.zogmate.model.Right
import com.zogmate.model.Server
import com.zogmate.model.ServerDraft
import com.zogmate.model.accessSummary
import com.zogmate.model.draft
import com.zogmate.model.fine
import com.zogmate.model.isAdmin
import com.zogmate.model.lockOf
import com.zogmate.model.manages
import com.zogmate.model.may
import com.zogmate.model.mayAssign
import com.zogmate.model.roleName
import com.zogmate.model.roleOrder
import com.zogmate.model.roleStyle
import com.zogmate.model.td
import com.zogmate.model.text
import com.zogmate.model.tr
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put
import java.text.DateFormat
import java.util.Date
import com.zogmate.model.Role as Rank

private const val BOT_GUIDE = "https://github.com/tpodgro/zogmate/tree/main/bots"
private const val BOT_PATH = "/api/v1/bot"

/** Y a-t-il quelque chose à régler sur ce serveur ? */
val Server.adminable get() = isAdmin || may(Right.SERVER) || may(Right.BAN) || (fine && (may(Right.ROLES) || may(Right.CHANNELS)))

/** Tout ce qui se règle sur un serveur. */
@Composable
fun ServerDesk(state: State, s: Server, close: () -> Unit) {
    val store = LocalStore.current
    val mayAll = s.may(Right.SERVER)
    var was by remember { mutableStateOf<ServerDraft?>(null) }
    var now by remember { mutableStateOf(ServerDraft(null)) }
    var icon by remember { mutableStateOf(s.icon) }
    var channel by rememberSaveable { mutableStateOf<Long?>(null) }
    LaunchedEffect(Unit) { if (mayAll) store.openSetup() }
    LaunchedEffect(state.setup, mayAll) {
        if (was == null && (!mayAll || state.setup != null)) {
            now = s.draft(if (mayAll) state.setup else null)
            was = now
        }
    }
    channel?.let { id -> s.channels[id]?.let { return ChannelDesk(state, s, it, "access") { channel = null } } }
    val before = was
    val full = before?.setup != null
    fun change(next: ServerDraft) {
        now = next
    }
    val groups = listOf(
        tr("Serveur") to if (!full) emptyList() else listOf(
            DeskTab("identity", Icon.Server, tr("Identité"), tr("Le nom et les images du serveur")) { Identity(now, icon, s.wantedAlias, ::change) { icon = it } },
            DeskTab("welcome", Icon.Mood, tr("Accueil"), tr("Ce que voit une personne qui arrive")) {
                Labeled(tr("Message d'accueil"), now.text("motd"), 500, 4, tr("Affiché à chaque personne qui arrive")) { change(now.with("motd", it)) }
                Labeled(tr("Règlement"), now.text("rules"), 4000, 14, tr("À accepter avant d'entrer. Laisse vide pour ne rien demander.")) { change(now.with("rules", it)) }
            },
            DeskTab("limits", Icon.Lock, tr("Accès et limites"), tr("Mot de passe, places et taille des fichiers")) { Limits(now, ::change) },
            DeskTab("idle", Icon.Recent, tr("Inactivité"), tr("Que faire des personnes qui ne sont plus là")) { Idle(s, now, ::change) },
        ),
        tr("Personnes") to buildList {
            if (full && s.isAdmin) add(DeskTab("roles", Icon.Shield, tr("Rôles et droits"), tr("Ce que chaque rôle peut faire")) { Roles(s, now, ::change) })
            if (s.fine && s.may(Right.ROLES)) add(DeskTab("staff", Icon.People, tr("Qui a quel rôle"), tr("Toute l'équipe, même absente")) { Team(state, s) })
            if (s.may(Right.BAN)) add(DeskTab("bans", Icon.Block, tr("Bannissements"), tr("Les personnes qui ne peuvent plus revenir")) { Bans(s) })
            if (s.isAdmin && s.protocol >= 36) add(DeskTab("bots", Icon.Robot, tr("Bots"), tr("Des programmes qui répondent et qui aident")) { Bots(state, s) })
        },
        tr("Canaux") to if (!s.fine || !s.may(Right.CHANNELS)) emptyList() else listOf(
            DeskTab("channels", Icon.Volume, tr("Accès aux canaux"), tr("Qui entre où, en un coup d'œil")) {
                Section("") {
                    for (c in s.channels.values.sortedWith(compareBy({ s.channelPath(it.id).lowercase() }, { it.position }))) Item(
                        c.name, sub = s.accessSummary(c), icon = if (s.lockOf(c.id) != null) Icon.Locked else if (s.textOnly(c.id)) Icon.Tag else Icon.Volume,
                        enabled = s.manages(c), onClick = { channel = c.id }, after = { Glyph(Icon.Next) },
                    )
                }
            },
        ),
    )
    if (before == null) return SubPage(tr("Réglages du serveur"), close) { Dim(tr("Un instant…"), Modifier.padding(12.dp)) }
    Desk(
        tr("Réglages du serveur"), groups, "", now != before, now.ready,
        save = { store.sendAll(now.since(before)); store.toast(tr("Réglages du serveur enregistrés.")); was = now }, undo = { now = before; icon = s.icon }, close = close,
    ) { tab ->
        when (tab) {
            "staff" -> store.demand("GetStaff")
            "bans" -> store.demand("ListBans")
            "bots" -> store.demand("ListBots")
        }
    }
}

@Composable
private fun ColumnScope.Identity(now: ServerDraft, icon: FileInfo?, known: Alias?, change: (ServerDraft) -> Unit, face: (FileInfo?) -> Unit) {
    val latest by androidx.compose.runtime.rememberUpdatedState(now)
    val pick = rememberImage("icon") { face(it); change(latest.with("icon", it.id)) }
    Labeled(tr("Nom du serveur"), now.text("name"), 48) { change(now.with("name", it)) }
    if (now.alias != null) Labeled(
        tr("Alias"), now.alias, ALIAS_MAX, hint = tr("Aucun"),
        sub = if (now.alias.isNotBlank() && known?.name == now.alias.trim()) aliasHint(known.standing) else aliasRule(now.alias),
    ) { change(now.copy(alias = it)) }
    Section(tr("Image du serveur")) {
        Row(Modifier.padding(8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
            ServerIcon(now.text("name"), icon.takeIf { now.text("icon").isNotEmpty() }, 72.dp)
            Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
                Dim(tr("Affichée dans la liste des serveurs, à la place des initiales."))
                Button(if (now.text("icon").isEmpty()) tr("Choisir une image") else tr("Changer l'image"), pick, icon = Icon.ImageAdd)
                if (now.text("icon").isNotEmpty()) Button(tr("Retirer"), { face(null); change(now.with("icon", JsonNull)) }, danger = true)
            }
        }
    }
    Section(tr("Bannière du serveur")) {
        Dim(tr("Affichée au-dessus de la liste des canaux et dans la discussion Global."), Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
        BannerEditor(now.banner) { change(latest.copy(banner = it)) }
    }
}

@Composable
private fun ColumnScope.Limits(now: ServerDraft, change: (ServerDraft) -> Unit) {
    Labeled(
        tr("Mot de passe du serveur"), now.text("password"), 128, sub = tr("Demandé à chaque nouvelle personne. Vide : le serveur est ouvert à tous."), hint = tr("aucun"),
    ) { change(now.with("password", if (it.isEmpty()) JsonNull else JsonPrimitive(it))) }
    Section("") {
        Number(tr("Nombre de places"), now.number("max_clients"), 0L..10_000, none = tr("illimité")) { change(now.with("max_clients", JsonPrimitive(it))) }
        Number(tr("Taille maximale d'un fichier"), now.number("max_file_mb"), 0L..100_000, unit = tr("Mo"), none = tr("illimitée")) { change(now.with("max_file_mb", JsonPrimitive(it))) }
    }
    if (now.pokes != null) {
        Section(tr("Pokes par minute, au plus")) { PokeLimits(now.pokes) { change(now.copy(pokes = it)) } }
        Remark(tr("D'une personne à une autre. Chacun peut choisir une autre limite pour les pokes qu'il reçoit."))
    }
}

/** Les limites de pokes proposées, pour soi comme pour le serveur, avec celle déjà réglée. */
@Composable
fun PokeLimits(now: Int, change: (Int) -> Unit) {
    val all = listOf(1, 3, 5, 10, 0)
    Choice((if (now in all) all else (all.dropLast(1) + now + 0)).map { it to if (it == 0) tr("Sans limite") else "$it" }, now, Modifier.padding(6.dp), change)
}

@Composable
private fun ColumnScope.Idle(s: Server, now: ServerDraft, change: (ServerDraft) -> Unit) {
    var choosing by remember { mutableStateOf(false) }
    val list = s.channels.values.filter { it.permanent && !s.textOnly(it.id) }.sortedBy { s.channelPath(it.id) }
    val own = list.find { it.name == "AFK" }
    Section("") {
        Toggle(tr("Déplacer les personnes inactives"), now.away, tr("Vers le canal de ton choix"), Icon.Move) { change(now.copy(away = it, awayTo = now.awayTo ?: own?.id)) }
        if (now.away) {
            Number(tr("Après"), now.awayAfter.toLong(), 1L..1440, unit = "min") { change(now.copy(awayAfter = it.toInt())) }
            Item(tr("Vers le canal"), sub = now.awayTo?.let { s.channels[it]?.name } ?: tr("Nouveau canal « AFK »"), icon = Icon.Volume, onClick = { choosing = true }, after = { Glyph(Icon.Next) })
        }
    }
    if (s.idleKick != null) Section("") {
        Toggle(tr("Déconnecter les personnes inactives"), now.kick, tr("Elles peuvent revenir quand elles veulent"), Icon.Leave) { change(now.copy(kick = it)) }
        if (now.kick) Number(tr("Après"), now.kickAfter.toLong(), 1L..1440, unit = "min") { change(now.copy(kickAfter = it.toInt())) }
    }
    Remark(tr("Est inactif qui ne parle pas, n'écrit pas et ne touche pas à son appareil. Une personne qui partage son écran ou regarde un stream n'est jamais concernée."))
    if (choosing) Sheet({ choosing = false }) {
        SheetTitle(tr("Vers le canal"))
        fun take(id: Long?) {
            change(now.copy(awayTo = id))
            choosing = false
        }
        if (own == null) Item(tr("Nouveau canal « AFK »"), icon = Icon.Add, onClick = { take(null) })
        for (c in list) Item(c.name, icon = Icon.Volume, onClick = { take(c.id) }, after = { if (now.awayTo == c.id) Glyph(Icon.Check, tint = pal.accentText) })
    }
}

// --- Les rôles ------------------------------------------------------------------------------------------------

/** L'icône d'un rôle : la sienne, un émoji, ou celle d'origine. */
@Composable
fun RoleBadge(chosen: String?, key: Int, staff: Boolean, color: Color, size: Dp = 18.dp, label: String? = null) {
    val name = chosen?.takeIf { it.isNotEmpty() } ?: if (key == 2) "crown" else if (staff) "shield" else NO_ICON
    if (name == NO_ICON) return
    val icon = if (name in ROLE_ICONS) Icon.entries.find { it.name.equals(name, true) } else null
    if (icon != null) Glyph(icon, size = size, tint = color, label = label)
    else Txt(name, if (label != null) Modifier.semantics { contentDescription = label } else Modifier, Type.small)
}

/** Celle d'une personne, à côté de son nom. */
@Composable
fun RoleBadge(s: Server, key: Int, size: Dp = 18.dp) {
    val style = s.roleStyle(key) ?: return
    val staff = key in 1..2 || s.customRoles.any { it.id == key && it.base != Rank.Member }
    RoleBadge(s.roleIcons[key], key, staff, readable(style.color, pal.light), size, td(style.name))
}

private val ROLE_COLORS = listOf(0xa5a7b0, 0x6db3ec, 0xf2b04b, 0xf08a5d, 0xe86a6a, 0xe87bb0, 0xb58af0, 0x7f8cf2, 0x5cc8c0, 0x74c96b, 0xc4d14f)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ColumnScope.Roles(s: Server, now: ServerDraft, change: (ServerDraft) -> Unit) {
    var key by rememberSaveable { mutableIntStateOf(0) }
    var icons by remember { mutableStateOf(false) }
    var gone by remember { mutableStateOf(false) }
    if (key !in now.order) key = 0
    val style = now.style(key)
    RoleChips(now.order.map { Triple(it, td(now.style(it).name), now.style(it).color) }, key) { key = it }
    val added = key >= FIRST_ROLE
    val staff = now.rank(key) != Rank.Member
    Remark(
        when {
            added && staff -> tr("Rôle ajouté, rangé avec les modérateurs")
            added -> tr("Rôle ajouté, rangé avec les membres")
            key == 0 -> tr("Rôle de base, donné à tout le monde")
            key == 1 -> tr("Aide à la modération")
            else -> tr("Tous les droits")
        },
    )
    Labeled(tr("Nom du rôle"), style.name, 24) { change(now.restyle(key, style.copy(name = it))) }
    Section(tr("Couleur du rôle")) { Box(Modifier.padding(8.dp)) { Swatches(ROLE_COLORS.map { "#%06x".format(it) to it }, style.color) { change(now.restyle(key, style.copy(color = it))) } } }
    Section("") {
        if (s.protocol >= 17) Item(
            tr("Icône du rôle"), onClick = { icons = true }, before = {
                Box(Modifier.size(30.dp), Alignment.Center) {
                    val shown = now.icons[key]?.takeIf { it.isNotEmpty() }
                    if (shown == NO_ICON || (shown == null && !staff)) Glyph(Icon.Add) else RoleBadge(shown, key, staff, readable(style.color, pal.light), 24.dp)
                }
            }, after = { Glyph(Icon.Next) },
        )
        Item(
            tr("Nouveau rôle"), sub = tr("Copie du rôle affiché, à renommer et à régler"), icon = Icon.Add, enabled = now.roles.size < MOST_ROLES,
            onClick = { now.another(key, s.fine).let { (next, id) -> change(next); key = id } },
        )
        if (added) Item(tr("Supprimer ce rôle"), icon = Icon.Delete, danger = true, onClick = { gone = true })
    }
    if (gone) Confirm(tr("Supprimer le rôle « {} » ?", td(style.name)), tr("Les personnes qui l'ont reprennent le rôle de base."), tr("Supprimer"), { gone = false }) { change(now.without(key)); key = 0 }
    if (icons) IconSheet(now.icons[key], { icons = false }) { chosen -> change(now.copy(icons = if (chosen == null) now.icons - key else now.icons + (key to chosen))) }
    if (key == 2) return Remark(tr("Un administrateur a tous les droits, entre dans tous les canaux et reste intouchable."))

    val perms = now.perms(key)
    val mine = now.rights[key] ?: legacy(perms)
    for ((title, list) in RIGHTS) {
        val shown = list.filter { (s.fine || it.bit and LEGACY != 0L) && (now.entry != null || it.bit != Right.NO_LOCK) }
        if (shown.isNotEmpty()) Section(title) {
            for (r in shown) Toggle(r.name, mine and r.bit != 0L, r.hint) { on -> change(now.allow(key, if (on) mine or r.bit else mine and r.bit.inv(), s.fine)) }
        }
    }
    Section(tr("Force et protection")) {
        Power(tr("Protection"), perms.protection, tr("Force qu'il faut dépasser pour agir sur ce rôle")) { change(now.repower(key, perms.copy(protection = it))) }
        if (mine and (Right.KICK or Right.MUZZLE) != 0L) Power(tr("Force d'expulsion"), perms.kickPower) { change(now.repower(key, perms.copy(kickPower = it))) }
        if (mine and Right.BAN != 0L) Power(tr("Force de bannissement"), perms.banPower) { change(now.repower(key, perms.copy(banPower = it))) }
        if (mine and Right.MOVE != 0L) Power(tr("Force de déplacement"), perms.movePower) { change(now.repower(key, perms.copy(movePower = it))) }
        if (now.entry != null && mine and BYPASS != 0L) Power(tr("Force d'entrée"), now.entry[key] ?: ENTRY_POWER, tr("Doit dépasser la protection du canal pour ignorer ce qui le ferme")) {
            change(now.copy(entry = now.entry + (key to it)))
        }
        if (mine and Right.BAN != 0L) Number(
            tr("Durée maximale d'un bannissement"), perms.maxBanHours, 0L..87_600, tr("Vide : sans limite, bannissement définitif compris"), tr("h"), tr("sans limite"),
        ) { change(now.repower(key, perms.copy(maxBanHours = it))) }
    }
    Remark(tr("Un rôle agit sur ceux dont la protection est plus basse que sa force. Avec une force de 50, un modérateur agit sur les membres (0) mais pas sur un autre modérateur (50)."))
    if (s.fine) Remark(tr("Un canal peut changer ces droits chez lui : appui long sur le canal, puis « Régler le canal »."))
}

/** Les droits d'un rôle sur un serveur qui n'en connaît que dix. */
private fun legacy(p: com.zogmate.model.RolePerms): Long {
    var r = 0L
    for ((on, bit) in listOf(
        p.globalChat to Right.GLOBAL, p.upload to Right.UPLOAD, p.screenShare to Right.SHARE, p.poke to Right.POKE, p.createChannels to Right.CREATE,
        p.manageChannels to Right.CHANNELS, p.moveUsers to Right.MOVE, p.kick to Right.KICK, p.ban to Right.BAN, p.deleteMessages to Right.DELETE,
    )) if (on) r = r or bit
    return r
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun IconSheet(now: String?, close: () -> Unit, take: (String?) -> Unit) = Sheet(close) {
    fun pick(name: String?) {
        take(name)
        close()
    }
    var emoji by remember { mutableStateOf(now?.takeIf { it !in ROLE_ICONS && it != NO_ICON } ?: "") }
    SheetTitle(tr("Icône du rôle"))
    FlowRow(Modifier.align(Alignment.CenterHorizontally), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
        for (name in ROLE_ICONS) {
            val icon = Icon.entries.find { it.name.equals(name, true) } ?: continue
            Box(
                Modifier.size(52.dp).clip(Round).background(if (now == name) pal.on else pal.field).selectable(now == name, role = Role.RadioButton) { pick(name) }
                    .semantics { contentDescription = name }, Alignment.Center,
            ) { Glyph(icon, size = 26.dp, tint = if (now == name) pal.onInk else pal.strong) }
        }
    }
    Row(Modifier.padding(top = 12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Field(emoji, { emoji = it }, Modifier.weight(1f), hint = tr("Ou un émoji"), limit = 16)
        Button(tr("Choisir"), { pick(emoji.trim()) }, enabled = emoji.isNotBlank())
    }
    Actions {
        Button(tr("Aucune icône"), { pick(NO_ICON) })
        Button(tr("Celle d'origine"), { pick(null) })
    }
}

// --- L'équipe, les bannissements et les bots --------------------------------------------------------------------

/** Choisir un rôle parmi ceux que je peux donner. */
@Composable
fun RolePick(s: Server, title: String, now: Int, close: () -> Unit, pick: (Int) -> Unit) = Sheet(close) {
    SheetTitle(title)
    for (k in s.roleOrder.filter { it == now || s.mayAssign(it) }) Item(
        s.roleName(k), before = { Box(Modifier.size(24.dp), Alignment.Center) { Box(Modifier.size(14.dp).clip(Pill).background(Color(0xff000000 or (s.roleStyle(k)?.color ?: 0).toLong()))) } },
        after = { if (now == k) Glyph(Icon.Check, tint = pal.accentText, label = tr("Choisi")) }, onClick = { if (k != now) pick(k); close() },
    )
}

@Composable
private fun ColumnScope.Team(state: State, s: Server) {
    val store = LocalStore.current
    var changing by remember { mutableStateOf<com.zogmate.model.Staff?>(null) }
    var adding by remember { mutableStateOf(false) }
    val staff = s.staff ?: return Dim(tr("Un instant…"), Modifier.padding(12.dp))
    fun give(identity: String, role: Int) = store.send("AssignIdentity") { put("identity", identity); put("role", role) }
    Section("") {
        for (one in staff) {
            val mine = one.person.identity == s.identity
            Item(
                nameHere(s, one.person), sub = "${s.roleName(one.role)} · ${whereIs(s, one.person.identity)}", before = { NamedFlame(s, one.person.identity, one.person.name, 40.dp) },
                enabled = !mine && s.mayAssign(one.role), onClick = { changing = one }, after = { RoleBadge(s, one.role) },
            )
        }
        if (staff.isEmpty()) Dim(tr("Tout le monde a le rôle de base."), Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
        val first = s.roleOrder.reversed().find { it != 0 && s.mayAssign(it) }
        Item(tr("Donner un rôle à quelqu'un"), icon = Icon.PersonAdd, enabled = first != null, onClick = { adding = true })
    }
    Remark(tr("Tous les autres ont le rôle de base. Le changement est immédiat."))
    changing?.let { one -> RolePick(s, tr("Rôle de {}", nameHere(s, one.person)), one.role, { changing = null }) { give(one.person.identity, it) } }
    if (adding) {
        val free = acquaintances(state, s).filter { p -> s.people.values.any { it.identity == p.identity } && staff.none { it.person.identity == p.identity } }
        PickSheet(s, tr("Donner un rôle à quelqu'un"), free, { adding = false }) { changing = com.zogmate.model.Staff(it, 0) }
    }
}

/** Les personnes bannies, avec de quoi lever chaque bannissement. */
@Composable
fun BanRows(bans: List<Ban>, lift: (Int, Ban) -> Unit) {
    var sure by remember { mutableStateOf<Pair<Int, Ban>?>(null) }
    bans.forEachIndexed { i, b ->
        val until = b.until?.let { tr("jusqu'au {}", DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT).format(Date(it * 1000))) } ?: tr("définitif")
        Item(
            b.nickname.ifEmpty { b.ip ?: "?" }, sub = tr("{}, par {} ({})", td(b.reason).ifEmpty { tr("sans motif") }, b.by, until), icon = Icon.Block,
            after = { Button(tr("Lever"), { sure = i to b }) },
        )
    }
    sure?.let { (i, b) -> Confirm(tr("Lever le bannissement de {} ?", b.nickname), tr("Cette personne pourra revenir tout de suite."), tr("Lever"), { sure = null }) { lift(i, b) } }
}

@Composable
private fun ColumnScope.Bans(s: Server) {
    val store = LocalStore.current
    val bans = s.bans ?: return Dim(tr("Un instant…"), Modifier.padding(12.dp))
    if (bans.isEmpty()) return Empty(tr("Personne n'est banni"), tr("Touche quelqu'un dans la liste du serveur pour l'expulser ou le bannir."))
    Section("") {
        BanRows(bans) { i, b ->
            if (s.protocol >= 41) store.sendRaw("LiftBan", json.encodeToJsonElement(b))
            else {
                store.send("Unban") { put("index", i) }
                store.demand("ListBans")
            }
        }
    }
}

@Composable
private fun ColumnScope.Bots(state: State, s: Server) {
    val store = LocalStore.current
    val hands = LocalHands.current
    @Suppress("DEPRECATION") val clipboard = LocalClipboardManager.current
    var name by rememberSaveable { mutableStateOf("") }
    var role by remember { mutableStateOf<com.zogmate.model.BotInfo?>(null) }
    var sure by remember { mutableStateOf<Pair<com.zogmate.model.BotInfo, Boolean>?>(null) }
    val bots = s.botList ?: return Dim(tr("Un instant…"), Modifier.padding(12.dp))
    if (s.webPort == 0) Remark(tr("Les bots se connectent par le client web, qui est coupé sur ce serveur : mets « web = true » dans sa configuration."))
    s.botToken?.let { (identity, token) ->
        val named = state.address.contains('#')
        val env = "ZOGMATE_URL=wss://${if (named) "ADRESSE-DU-SERVEUR" else host(state.address)}:${s.webPort}$BOT_PATH\nZOGMATE_TOKEN=$token\nZOGMATE_FINGERPRINT=${s.fingerprint}\n"
        Section(tr("Jeton de {}", bots.find { it.identity == identity }?.name ?: "")) {
            Column(Modifier.padding(10.dp), Arrangement.spacedBy(10.dp)) {
                Dim(tr("Copie ces réglages dans un fichier « bot.env », à côté de ton bot. Le jeton ne sera plus jamais affiché. Ne le montre à personne : qui l'a peut agir à la place du bot."))
                if (named) Dim(tr("Remplace ADRESSE-DU-SERVEUR par l'adresse de la machine du serveur."))
                Button(tr("Copier les réglages du bot"), { clipboard.setText(AnnotatedString(env)); store.toast(tr("Copié.")) }, icon = Icon.Copy)
                Button(tr("Les envoyer vers mon PC"), { hands.share(env) }, icon = Icon.Send)
                Button(tr("C'est noté"), { store.forgetToken() })
            }
        }
    }
    for (b in bots) Section(b.name) {
        Item(tr("Rôle"), sub = "${s.roleName(b.role)} · ${if (b.online) tr("Connecté") else tr("Absent")}", icon = Icon.Shield, onClick = { role = b }, after = { Glyph(Icon.Next) })
        Toggle(tr("Lire tous les messages"), b.readsAll, tr("Dans les canaux où il peut entrer. Sinon, il ne reçoit que ses messages privés, ceux qui le taguent et ceux qui commencent par « ! »")) {
            store.send("SaveBot") { put("identity", b.identity); put("name", b.name); put("reads_all", it) }
        }
        Item(tr("Nouveau jeton"), icon = Icon.Key, onClick = { sure = b to false })
        Item(tr("Supprimer ce bot"), icon = Icon.Delete, danger = true, onClick = { sure = b to true })
    }
    fun create() {
        if (name.isBlank()) return
        store.send("SaveBot") { put("identity", JsonNull); put("name", name.trim()); put("reads_all", false) }
        name = ""
    }
    Section(tr("Ajouter un bot")) {
        Column(Modifier.padding(8.dp), Arrangement.spacedBy(10.dp)) {
            Dim(tr("Il commence avec le rôle de base, sans lire tous les messages"))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Field(name, { name = it }, Modifier.weight(1f), hint = tr("Nom"), limit = 32, done = ::create)
                Button(tr("Créer"), ::create, enabled = name.isNotBlank())
            }
        }
        Item(tr("Écrire son premier bot"), icon = Icon.Code, onClick = { hands.link(BOT_GUIDE) }, after = { Glyph(Icon.Open) })
    }
    role?.let { b -> RolePick(s, tr("Rôle de {}", b.name), b.role, { role = null }) { r -> store.send("AssignIdentity") { put("identity", b.identity); put("role", r) } } }
    sure?.let { (b, remove) ->
        Confirm(
            if (remove) tr("Supprimer {} ?", b.name) else tr("Changer le jeton de {} ?", b.name),
            if (remove) tr("Il sera déconnecté, et son jeton ne marchera plus.") else tr("L'ancien jeton cessera aussitôt de marcher."),
            if (remove) tr("Supprimer") else tr("Changer"), { sure = null },
        ) { store.send(if (remove) "RemoveBot" else "RenewBot") { put("identity", b.identity) } }
    }
}

/** L'adresse sans son port. */
private fun host(address: String): String = when {
    address.startsWith("[") -> address.substringBefore(']') + "]"
    address.count { it == ':' } == 1 -> address.substringBefore(':')
    else -> address
}
