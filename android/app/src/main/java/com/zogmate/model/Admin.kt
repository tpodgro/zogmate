package com.zogmate.model

import com.zogmate.core.json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

// Les réglages d'un serveur et de ses canaux, avant de les enregistrer. Tout est
// ici plutôt que dans les écrans, pour pouvoir le vérifier sans téléphone.

/** Un droit : son bit, son nom, et ce qu'il permet quand le nom ne suffit pas. */
class Entitled(val bit: Long, val name: String, val hint: String = "")

/** Les droits, dans l'ordre où ils se règlent. */
val RIGHTS: List<Pair<String, List<Entitled>>> get() = listOf(
    tr("Voix et écran") to listOf(
        Entitled(Right.ENTER, tr("Entrer dans les canaux"), tr("Sans ce droit, seulement là où on est invité")),
        Entitled(Right.SPEAK, tr("Parler"), tr("Être entendu dans son canal")),
        Entitled(Right.SHARE, tr("Partager son écran")),
        Entitled(Right.WATCH, tr("Regarder les partages d'écran")),
        Entitled(Right.WHISPER, tr("Chuchoter"), tr("Parler à une seule personne, où qu'elle soit")),
        Entitled(Right.LISTEN, tr("Écouter un canal ouvert"), tr("Entendre un canal en écoute ouverte sans y entrer")),
    ),
    tr("Tchat") to listOf(
        Entitled(Right.WRITE, tr("Écrire dans les canaux")),
        Entitled(Right.GLOBAL, tr("Écrire dans Global"), tr("L'onglet lu par tout le serveur")),
        Entitled(Right.PRIVATE, tr("Envoyer des messages privés")),
        Entitled(Right.UPLOAD, tr("Envoyer des fichiers"), tr("Images, GIF, vidéos, sons, documents")),
        Entitled(Right.LINKS, tr("Envoyer des liens"), tr("Pratique à retirer contre la publicité")),
        Entitled(Right.REACT, tr("Réagir aux messages")),
        Entitled(Right.CARDS, tr("Créer des sondages et des évènements")),
        Entitled(Right.POKE, tr("Poker"), tr("Attirer l'attention de quelqu'un")),
        Entitled(Right.NICKNAME, tr("Changer de pseudo"), tr("Sans se reconnecter")),
    ),
    tr("Canaux") to listOf(
        Entitled(Right.CREATE, tr("Créer un canal temporaire"), tr("Il disparaît quand il est vide. Qui le crée en est l'administrateur")),
        Entitled(Right.TEMPORARY, tr("Régler les canaux temporaires des autres"), tr("Les modifier et les supprimer")),
        Entitled(Right.CHANNELS, tr("Gérer tous les canaux"), tr("Créer, régler, déplacer et supprimer les canaux permanents où son rôle peut entrer")),
        Entitled(Right.NO_LOCK, tr("Ignorer les verrous"), tr("Entrer dans un canal verrouillé ou privé, et le voir")),
        Entitled(Right.NO_PASSWORD, tr("Ignorer les mots de passe"), tr("Entrer dans un canal protégé sans le donner")),
        Entitled(Right.NO_LIMIT, tr("Ignorer les limites de places"), tr("Entrer dans un canal plein")),
        Entitled(Right.NO_SILENCE, tr("Écrire là où les messages sont interdits")),
    ),
    tr("Modération") to listOf(
        Entitled(Right.DELETE, tr("Supprimer les messages des autres"), tr("Chacun peut toujours supprimer les siens")),
        Entitled(Right.PIN, tr("Épingler des messages")),
        Entitled(Right.MUZZLE, tr("Rendre muet"), tr("Plus personne n'entend la personne, sur tout le serveur. Demande la force d'expulsion")),
        Entitled(Right.MOVE, tr("Déplacer des personnes"), tr("Vers un canal où son rôle peut entrer")),
        Entitled(Right.KICK, tr("Expulser"), tr("La personne peut revenir")),
        Entitled(Right.BAN, tr("Bannir"), tr("Et lever les bannissements")),
    ),
    tr("Administration") to listOf(
        Entitled(Right.SERVER, tr("Régler le serveur"), tr("Nom, image, accueil, mot de passe et limites, mais pas les rôles")),
        Entitled(Right.ROLES, tr("Donner des rôles"), tr("Seulement des rôles qui n'ont pas plus de droits que le sien")),
    ),
)

/** Les droits que tous les serveurs connaissent, un par un. */
const val LEGACY = Right.GLOBAL or Right.UPLOAD or Right.SHARE or Right.POKE or Right.CREATE or Right.CHANNELS or
    Right.MOVE or Right.KICK or Right.BAN or Right.DELETE

/** Ceux qu'un canal peut changer chez lui. */
const val IN_CHANNEL = Right.SPEAK or Right.WRITE or Right.UPLOAD or Right.LINKS or Right.REACT or Right.CARDS or
    Right.SHARE or Right.WATCH or Right.LISTEN or Right.DELETE or Right.PIN

const val BYPASS = Right.NO_LOCK or Right.NO_PASSWORD or Right.NO_LIMIT
const val FIRST_ROLE = 10
const val MOST_ROLES = 20
const val NO_ICON = "none"

/** Les icônes proposées pour les rôles : les mêmes que dans l'application Windows. */
val ROLE_ICONS = listOf(
    "crown", "shield", "star", "diamond", "trophy", "medal", "verified", "gavel", "key", "bolt", "fire", "rocket", "swords",
    "gamepad", "skull", "robot", "paw", "leaf", "snow", "moon", "heart", "handshake", "megaphone", "mic", "music", "movie",
    "palette", "code", "tool", "school",
)

/** Reporte les droits précis dans ceux que les anciens serveurs connaissent. */
fun RolePerms.follow(rights: Long): RolePerms {
    fun has(bit: Long) = rights and bit != 0L
    return copy(
        upload = has(Right.UPLOAD), screenShare = has(Right.SHARE), createChannels = has(Right.CREATE), poke = has(Right.POKE),
        moveUsers = has(Right.MOVE), kick = has(Right.KICK), ban = has(Right.BAN), deleteMessages = has(Right.DELETE),
        manageChannels = has(Right.CHANNELS), globalChat = has(Right.GLOBAL),
    )
}

// --- Les rôles, vus d'ailleurs ---------------------------------------------------------------------------

/** Tous les rôles, du plus au moins important. */
val Server.roleOrder: List<Int> get() {
    fun added(base: Role) = customRoles.filter { it.base == base }.map { it.id }
    return listOf(2) + added(Role.Moderator) + 1 + added(Role.Member) + 0
}

fun Server.roleName(key: Int) = td(roleStyle(key)?.name ?: "")

/** Donner ou retirer ce rôle : il ne doit rien avoir de plus que le mien. */
fun Server.mayAssign(key: Int): Boolean {
    if (isAdmin) return true
    fun guard(k: Int) = roleStyle(k)?.protection ?: 0
    return fine && may(Right.ROLES) && key != 2 && rightsOf(key) and rightsOf(myKey).inv() == 0L && guard(key) <= guard(myKey)
}

/** Où l'on arrive : le premier canal où l'on parle. */
val Server.home: Long? get() = channels.keys.sorted().find { !textOnly(it) }

/** Ce rôle ignore-t-il ce qui ferme un canal de cette protection ? */
fun Server.overrides(key: Int, guard: Int, right: Long) =
    key == 2 || (rightsOf(key) and right != 0L && (guards == null || (entryPowers[key] ?: ENTRY_POWER) > guard))

fun Server.overriders(guard: Int): String {
    val names = roleOrder.filter { it != 2 }.mapNotNull { key ->
        val what = listOf(Right.NO_LOCK to tr("verrou"), Right.NO_PASSWORD to tr("mot de passe"), Right.NO_LIMIT to tr("limite de places"))
            .filter { overrides(key, guard, it.first) }
        if (what.isEmpty()) null else "${roleName(key)} (${what.joinToString { it.second }})"
    }
    return if (names.isEmpty()) tr("Aucun rôle ne passe outre ici, sauf les administrateurs.")
    else tr("Passent outre ici : {}.", names.joinToString(" ; "))
}

/** Qui entre dans un canal, en une ligne. */
fun Server.accessSummary(c: Channel): String = buildList {
    val lock = lockOf(c.id)
    val a = access[c.id]
    if (c.id in hidden) add(tr("Invisible pour les autres"))
    add(if (lock == null) tr("Ouvert à tous") else if (lock.isEmpty()) tr("Privé, sur invitation") else tr("Privé : {}", lock.joinToString { roleName(it) }))
    if (c.hasPassword) add(tr("mot de passe"))
    if (a != null) {
        if (a.admins.isNotEmpty()) add(tr("administré par {}", a.admins.joinToString { it.name }))
        if (a.guests.size == 1) add(tr("1 invité")) else if (a.guests.isNotEmpty()) add(tr("{} invités", a.guests.size))
        if (a.rules.isNotEmpty()) add(tr("droits modifiés"))
    }
}.joinToString(" · ")

/** Une adresse web, ou rien. */
fun linkOk(b: Banner?) = b == null || b.link.isBlank() || Regex("https?://\\S+").matches(b.link.trim())

private fun Banner?.ref(): JsonElement =
    if (this == null) JsonNull else buildJsonObject { put("file", image.id); put("link", link.trim()) }

// --- Le serveur --------------------------------------------------------------------------------------------

data class ServerDraft(
    /** Le nom, l'accueil, les limites et les rôles d'origine. Rien : je n'ai pas le droit de les régler. */
    val setup: JsonObject?,
    val banner: Banner? = null,
    val roles: List<CustomRole> = emptyList(),
    val icons: Map<Int, String> = emptyMap(),
    val rights: Map<Int, Long> = emptyMap(),
    /** La force d'entrée des rôles, si le serveur la connaît. */
    val entry: Map<Int, Int>? = null,
    val away: Boolean = false,
    val awayAfter: Int = 30,
    val awayTo: Long? = null,
    val kick: Boolean = false,
    val kickAfter: Int = 60,
    val pokes: Int? = null,
    /** Rien : ce serveur n'a pas d'alias à choisir. */
    val alias: String? = null,
) {
    fun text(key: String) = setup?.get(key).text() ?: ""
    fun number(key: String) = setup?.get(key).long() ?: 0
    fun with(key: String, value: JsonElement) = copy(setup = JsonObject(setup.orEmpty() + (key to value)))
    fun with(key: String, value: String) = with(key, JsonPrimitive(value))

    private val base: List<RoleStyle> get() = (setup?.get("roles") as? JsonArray)?.let { json.decodeFromJsonElement(it) } ?: emptyList()

    val order: List<Int> get() {
        fun added(b: Role) = roles.filter { it.base == b }.map { it.id }
        return listOf(2) + added(Role.Moderator) + 1 + added(Role.Member) + 0
    }

    fun rank(key: Int): Role = roles.find { it.id == key }?.base ?: Role.entries[key.coerceIn(0, 2)]
    fun style(key: Int): RoleStyle = roles.find { it.id == key }?.style ?: base.getOrNull(key) ?: RoleStyle()
    fun perms(key: Int): RolePerms = roles.find { it.id == key }?.perms
        ?: (setup?.get(if (key == 1) "moderator" else "member") as? JsonObject)?.let { json.decodeFromJsonElement(it) } ?: RolePerms()

    fun restyle(key: Int, style: RoleStyle): ServerDraft =
        if (key >= FIRST_ROLE) copy(roles = roles.map { if (it.id == key) it.copy(style = style) else it })
        else with("roles", json.encodeToJsonElement(base.mapIndexed { i, s -> if (i == key) style else s }))

    /** La protection vit aux deux endroits : le serveur lit l'un, les gens l'autre. */
    fun repower(key: Int, perms: RolePerms): ServerDraft {
        val next = if (key >= FIRST_ROLE) copy(roles = roles.map { if (it.id == key) it.copy(perms = perms) else it })
        else {
            val name = if (key == 1) "moderator" else "member"
            with(name, JsonObject((setup?.get(name) as? JsonObject).orEmpty() + (json.encodeToJsonElement(perms) as JsonObject)))
        }
        return next.restyle(key, next.style(key).copy(protection = perms.protection))
    }

    fun allow(key: Int, all: Long, fine: Boolean): ServerDraft =
        repower(key, perms(key).follow(all)).let { if (fine) it.copy(rights = it.rights + (key to all)) else it }

    /** Un nouveau rôle, copie de celui qu'on regarde, et son numéro. */
    fun another(from: Int, fine: Boolean): Pair<ServerDraft, Int> {
        val like = if (from == 2) 1 else from
        val id = generateSequence(FIRST_ROLE) { it + 1 }.first { n -> roles.none { it.id == n } }
        val old = style(like)
        val role = CustomRole(
            id, if (rank(like) == Role.Member) Role.Member else Role.Moderator,
            old.copy(name = tr("{} (copie)", td(old.name)).take(24)), perms(like),
        )
        return copy(
            roles = roles + role, icons = icons[like]?.let { icons + (id to it) } ?: icons,
            rights = if (fine) rights + (id to (rights[like] ?: 0)) else rights,
            entry = entry?.let { it + (id to (it[like] ?: ENTRY_POWER)) },
        ) to id
    }

    fun without(key: Int) = copy(roles = roles.filter { it.id != key }, icons = icons - key, rights = rights - key, entry = entry?.minus(key))

    val ready get() = (setup == null || text("name").isNotBlank()) && linkOk(banner) && order.all { style(it).name.isNotBlank() || setup == null }

    /** Ce qu'il faut demander au serveur pour passer de `was` à ce brouillon. */
    fun since(was: ServerDraft): List<Pair<String, JsonElement>> = buildList {
        fun <V> pairs(all: Map<Int, V>, value: (V) -> JsonElement) = buildJsonArray {
            for ((k, v) in all) add(JsonArray(listOf(JsonPrimitive(k), value(v))))
        }
        if (alias != null && alias != was.alias) add("SetAlias" to JsonPrimitive(cleanAlias(alias)))
        if (setup != null && setup != was.setup) add("UpdateSettings" to with("name", text("name").trim()).setup!!)
        if (banner != was.banner) add("SetServerBanner" to JsonObject(mapOf("banner" to banner.ref())))
        if (roles != was.roles) add("SetCustomRoles" to buildJsonObject { put("roles", json.encodeToJsonElement(roles)) })
        if (icons != was.icons) add("SetRoleIcons" to pairs(icons) { JsonPrimitive(it) })
        if (listOf(away, awayAfter, awayTo) != listOf(was.away, was.awayAfter, was.awayTo)) add(
            "SetAfk" to buildJsonObject { put("minutes", if (away) awayAfter else 0); put("channel", awayTo) },
        )
        if (kick != was.kick || kickAfter != was.kickAfter) add("SetIdleKick" to JsonPrimitive(if (kick) kickAfter else 0))
        if (pokes != null && pokes != was.pokes) add("SetPokeLimit" to JsonPrimitive(pokes))
        if (rights != was.rights) add("SetRoleRights" to pairs(rights) { JsonPrimitive(it) })
        if (entry != null && entry != was.entry) add("SetEntryPowers" to pairs(entry) { JsonPrimitive(it) })
    }
}

/** L'alias d'un serveur : son nom court, et où il en est (`alias::Standing`). `able` : il peut se choisir d'ici. */
data class Alias(val name: String?, val standing: JsonElement?, val able: Boolean)

const val ALIAS_MAX = 24
private const val ALIAS_HOURS = 151

/** L'alias tel que le registre l'accepte, ou rien. */
fun cleanAlias(text: String): String? = text.trim().lowercase().takeIf { a ->
    a.length in 3..ALIAS_MAX && a.all { it in 'a'..'z' || it in '0'..'9' || it == '-' } && a.any { it in 'a'..'z' } &&
        !a.startsWith('-') && !a.endsWith('-') && a != "localhost"
}

/** Ce qu'il faut pour ce nom, pendant qu'on le tape. */
fun aliasRule(typed: String) = when {
    typed.isBlank() -> tr("Un nom court à taper pour entrer, comme « zogma »")
    cleanAlias(typed) == null -> tr("3 à 24 lettres sans accent, chiffres ou tirets")
    else -> tr("Il s'ouvre après une semaine en ligne, avec au moins 3 personnes passées")
}

/** Où en est l'alias du serveur. */
fun aliasHint(standing: JsonElement?): String {
    val about = (standing as? JsonObject)?.values?.firstOrNull() as? JsonObject
    fun n(key: String) = about?.get(key).long() ?: 0
    return when ((standing as? JsonObject)?.keys?.firstOrNull() ?: standing.text()) {
        null -> tr("Demande en cours…")
        "active" -> tr("Il suffit de le taper pour entrer")
        "waiting" -> if (n("hours") < ALIAS_HOURS) tr("Réservé. Il s'ouvre après {} h en ligne sur une semaine ({} h pour l'instant)", ALIAS_HOURS, n("hours"))
        else tr("Réservé. Il s'ouvre dès que 3 personnes sont passées dans la semaine")
        "quiet" -> tr("Ton serveur est trop calme : alias suspendu dans {} j", n("days"))
        "suspended" -> tr("Suspendu, et libéré dans {} j. Il revient dès que 3 personnes passent dans la semaine", n("days"))
        "taken" -> tr("Déjà pris par un autre serveur : choisis-en un autre")
        "too_many" -> tr("Trop d'alias demandés depuis ta connexion")
        else -> tr("Ce nom n'est pas accepté : choisis-en un autre")
    }
}

fun Server.draft(setup: JsonObject?): ServerDraft {
    val there = afkChannel in channels
    return ServerDraft(
        setup, banner, customRoles, roleIcons, if (fine) roleOrder.associateWith(::rightsOf) else emptyMap(),
        if (guards != null) roleOrder.associateWith { entryPowers[it] ?: ENTRY_POWER } else null,
        afkMinutes > 0 && there, afkMinutes.takeIf { it > 0 } ?: 30, afkChannel.takeIf { there },
        (idleKick ?: 0) > 0, idleKick?.takeIf { it > 0 } ?: 60, pokeLimit, wantedAlias?.takeIf { it.able }?.let { it.name ?: "" },
    )
}

// --- Un canal ------------------------------------------------------------------------------------------------

data class ChannelDraft(
    val channel: Long,
    val name: String,
    val topic: String = "",
    val about: String = "",
    /** Rien : le mot de passe ne change pas. Vide : plus de mot de passe. */
    val password: String? = null,
    val limit: Long = 0,
    val textOnly: Boolean = false,
    val banner: Banner? = null,
    val quiet: Boolean = false,
    /** Les rôles qui entrent. Rien : tout le monde. */
    val lock: List<Int>? = null,
    val hidden: Boolean = false,
    val whispers: Boolean = true,
    /** Rien : ce serveur ne protège pas ses canaux. */
    val guard: Int? = null,
    val noText: Boolean = false,
    val noVoice: Boolean = false,
    val open: Boolean = false,
    val access: Access = Access(),
) {
    val ready get() = name.isNotBlank() && linkOk(banner)

    fun rule(role: Int) = access.rules.find { it.role == role } ?: RoleRule(role)

    /** 1 : permis ici, -1 : refusé ici, 0 : comme ailleurs. */
    fun state(role: Int, bit: Long) = rule(role).let { if (it.allow and bit != 0L) 1 else if (it.deny and bit != 0L) -1 else 0 }

    fun decide(role: Int, bit: Long, state: Int): ChannelDraft {
        val old = rule(role)
        val next = RoleRule(
            role, (old.allow and bit.inv()) or (if (state > 0) bit else 0), (old.deny and bit.inv()) or (if (state < 0) bit else 0),
        )
        val rest = access.rules.filter { it.role != role }
        return copy(access = access.copy(rules = (if (next.allow or next.deny != 0L) rest + next else rest).sortedBy { it.role }))
    }

    fun since(was: ChannelDraft): List<Pair<String, JsonElement>> = buildList {
        fun ask(kind: String, fill: kotlinx.serialization.json.JsonObjectBuilder.() -> Unit) =
            add(kind to buildJsonObject { put("channel", channel); fill() })
        if (listOf(name, topic, password, limit) != listOf(was.name, was.topic, was.password, was.limit)) ask("EditChannel") {
            put("name", name.trim()); put("topic", topic.trim()); put("password", password?.takeIf { it.isNotEmpty() })
            put("keep_password", password == null); put("max_clients", limit.takeIf { it > 0 })
        }
        if (about != was.about) ask("SetChannelAbout") { put("about", about.trim()) }
        // Les invités avant le verrou : personne ne reste dehors entre les deux.
        if (access != was.access) ask("SetChannelAccess") { put("access", json.encodeToJsonElement(access)) }
        if (quiet != was.quiet || lock != was.lock) ask("SetChannelRule") { put("quiet", quiet); put("lock", lock?.let { json.encodeToJsonElement(it) } ?: JsonNull) }
        // Rouvert à tous, il n'est déjà plus privé.
        if (hidden != was.hidden && lock != null) ask("HideChannel") { put("hidden", hidden) }
        if (guard != null && guard != was.guard) ask("SetChannelGuard") { put("guard", guard) }
        if (whispers != was.whispers) ask("SetChannelWhispers") { put("allowed", whispers) }
        if (noText != was.noText || noVoice != was.noVoice) ask("SetChannelSilence") { put("text", noText); put("voice", noVoice) }
        if (open != was.open) ask("SetOpenListen") { put("open", open) }
        if (textOnly != was.textOnly || banner != was.banner) ask("SetChannelExtra") { put("text_only", textOnly); put("banner", banner.ref()) }
    }
}

fun Server.draft(c: Channel): ChannelDraft {
    val silence = silences[c.id] ?: ChannelSilence(c.id)
    return ChannelDraft(
        c.id, c.name, c.topic, abouts[c.id] ?: "", null, c.maxClients ?: 0, textOnly(c.id), extras[c.id]?.banner, isQuiet(c.id),
        lockOf(c.id), c.id in hidden, c.id !in noWhispers.orEmpty(), if (guards != null) guards[c.id] ?: 0 else null, silence.text,
        // Les personnes bannies ont leur propre liste, tenue par le serveur.
        silence.voice, c.id in openChannels, (access[c.id] ?: Access()).copy(banned = emptyList()),
    )
}
