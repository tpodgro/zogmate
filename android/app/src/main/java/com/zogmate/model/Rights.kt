package com.zogmate.model

/** Les mêmes bits que `rights.rs`. */
object Right {
    const val ENTER = 1L
    const val SPEAK = 1L shl 1
    const val WRITE = 1L shl 2
    const val GLOBAL = 1L shl 3
    const val PRIVATE = 1L shl 4
    const val UPLOAD = 1L shl 5
    const val LINKS = 1L shl 6
    const val REACT = 1L shl 7
    const val CARDS = 1L shl 8
    const val SHARE = 1L shl 9
    const val WATCH = 1L shl 10
    const val WHISPER = 1L shl 11
    const val LISTEN = 1L shl 12
    const val POKE = 1L shl 13
    const val NICKNAME = 1L shl 14
    const val CREATE = 1L shl 15
    const val CHANNELS = 1L shl 16
    const val TEMPORARY = 1L shl 17
    const val NO_PASSWORD = 1L shl 18
    const val NO_LIMIT = 1L shl 19
    const val NO_SILENCE = 1L shl 20
    const val MOVE = 1L shl 21
    const val KICK = 1L shl 22
    const val BAN = 1L shl 23
    const val DELETE = 1L shl 24
    const val PIN = 1L shl 25
    const val MUZZLE = 1L shl 26
    const val SERVER = 1L shl 27
    const val ROLES = 1L shl 28
    const val NO_LOCK = 1L shl 29
    const val ALL = (1L shl 30) - 1
}

private const val ENTRY_POWER = 50
private const val ADMIN_PROTECTION = 255

private val Role.rank get() = ordinal

/** Rôle précis d'une personne : 0, 1, 2, ou celui d'un rôle ajouté. */
fun Server.roleKey(p: Person): Int = roleKeys[p.id] ?: p.role.rank

fun Server.roleStyle(key: Int): RoleStyle? =
    if (key < 3) roles.getOrNull(key) else customRoles.find { it.id == key }?.style

private val Server.myKey get() = self?.let(::roleKey) ?: 0
val Server.isAdmin get() = self?.role == Role.Admin

/** Le serveur règle chaque droit à part (protocole 16). */
private val Server.fine get() = rights.isNotEmpty()

/** Droits d'office d'un rôle, quand le serveur ne les règle pas un par un. */
private fun Server.base(rank: Int): Long {
    if (rank == 2) return Right.ALL
    var r = 0L
    fun give(on: Boolean, bit: Long) {
        if (on) r = r or bit
    }
    give(perms.globalChat, Right.GLOBAL)
    give(perms.upload, Right.UPLOAD)
    give(perms.screenShare, Right.SHARE)
    give(perms.poke, Right.POKE)
    give(perms.createChannels, Right.CREATE)
    give(perms.manageChannels, Right.CHANNELS)
    give(perms.moveUsers, Right.MOVE)
    give(perms.kick, Right.KICK)
    give(perms.ban, Right.BAN)
    give(perms.deleteMessages, Right.DELETE)
    var rest = Right.ENTER or Right.SPEAK or Right.WRITE or Right.PRIVATE or Right.LINKS or Right.REACT or
        Right.CARDS or Right.WATCH or Right.WHISPER or Right.LISTEN or Right.NICKNAME
    if (rank == 1) rest = rest or Right.TEMPORARY or Right.NO_LIMIT or Right.NO_SILENCE or Right.MUZZLE
    if (r and (Right.DELETE or Right.CHANNELS) != 0L) rest = rest or Right.PIN
    if (r and Right.CHANNELS != 0L) rest = rest or Right.NO_SILENCE
    return r or rest
}

fun Server.rightsOf(key: Int): Long = rights[key] ?: base(self?.role?.rank ?: 0)
fun Server.may(right: Long): Boolean = isAdmin || rightsOf(myKey) and right != 0L

private fun List<Someone>.has(identity: String) = any { it.identity == identity }
fun Server.isBoss(channel: Long, who: String = identity) = access[channel]?.admins?.has(who) == true
private fun Server.isWelcome(channel: Long) =
    isBoss(channel) || access[channel]?.guests?.has(identity) == true

fun Server.mayIn(channel: Long, right: Long): Boolean {
    val mine = rightsOf(myKey)
    val rule = access[channel]?.rules?.find { it.role == myKey }
    val r = when {
        isAdmin -> Right.ALL
        isBoss(channel) -> mine or Right.SPEAK or Right.WRITE or Right.NO_SILENCE or Right.DELETE or Right.PIN
        rule != null -> (mine and rule.deny.inv()) or rule.allow
        else -> mine
    }
    return r and right != 0L
}

fun Server.mayAt(key: String, right: Long): Boolean =
    if (key.startsWith("c")) mayIn(key.drop(1).toLong(), right) else may(right)

private fun Server.bypassed(channel: Long, right: Long): Boolean {
    val g = guards ?: return isAdmin || may(right)
    return isAdmin || (may(right) && (entryPowers[myKey] ?: ENTRY_POWER) > (g[channel] ?: 0))
}

fun Server.lockOf(channel: Long): List<Int>? = channelRules[channel]?.lock
fun Server.isQuiet(channel: Long) = channelRules[channel]?.quiet == true

fun Server.bannedFrom(channel: Long): Boolean {
    val a = access[channel] ?: return false
    return !isAdmin && !a.admins.has(identity) && a.banned.has(identity)
}

/** Puis-je regarder ce partage ? Le serveur a le dernier mot. */
fun Server.mayWatch(p: Person) = p.id != me && mayIn(p.channel, Right.WATCH)

/** Je n'ai pas le droit d'y entrer, même avec un mot de passe. */
fun Server.lockedOut(channel: Long): Boolean {
    if (bannedFrom(channel)) return true
    if (isAdmin || isWelcome(channel)) return false
    val lock = lockOf(channel) ?: return !may(Right.ENTER) && channel != myChannel
    return myKey !in lock && !bypassed(channel, Right.NO_LOCK)
}

fun Server.needsPassword(c: Channel): Boolean =
    c.hasPassword && !isWelcome(c.id) && !bypassed(c.id, Right.NO_PASSWORD)

fun Server.manages(c: Channel): Boolean = isAdmin || isBoss(c.id) ||
    (may(if (c.permanent) Right.CHANNELS else Right.CHANNELS or Right.TEMPORARY) && !(fine && lockedOut(c.id)))

val Server.mayCreate get() = may(Right.CREATE or Right.CHANNELS)

private fun Server.protection(p: Person) =
    if (p.role == Role.Admin) ADMIN_PROTECTION else roleStyle(roleKey(p))?.protection ?: 0

private fun Server.over(power: Int, p: Person) = p.id != me && !isBot(p) && power > protection(p)
fun Server.canMove(p: Person) = perms.moveUsers && (p.id == me || over(perms.movePower, p))
fun Server.canKick(p: Person) = perms.kick && over(perms.kickPower, p)
fun Server.canBan(p: Person) = perms.ban && over(perms.banPower, p)
fun Server.canMuzzle(p: Person) = fine && may(Right.MUZZLE) && over(perms.kickPower, p)

/** Pourquoi je ne peux pas écrire dans ce fil. Vide : je peux. */
fun Server.closedWhy(key: String): String {
    when (key.first()) {
        'c' -> {
            val id = key.drop(1).toLong()
            if (silences[id]?.text == true && !mayIn(id, Right.NO_SILENCE)) {
                return tr("Les messages sont désactivés dans ce canal")
            }
            if (!mayIn(id, Right.WRITE)) return tr("Ton rôle ne permet pas d'écrire dans ce canal")
        }
        's' -> if (!may(Right.GLOBAL)) return tr("Ton rôle ne permet pas d'écrire dans Global")
        'd' -> {
            val there = people[key.drop(1).toLong()]
            if (!may(Right.PRIVATE) && !(there != null && isBot(there))) {
                return tr("Ton rôle ne permet pas d'envoyer de message privé")
            }
            if (there == null) return tr("Pas connecté à ce serveur : tu pourras lui écrire à son retour")
        }
    }
    return ""
}

/** Pourquoi personne ne m'entend ici. Vide : on m'entend. */
fun Server.unheardWhy(): String = when {
    me in muzzled -> tr("Un modérateur t'a rendu muet : personne ne t'entend.")
    silences[myChannel]?.voice == true -> tr("La voix est désactivée dans ce canal")
    myChannel != 0L && !mayIn(myChannel, Right.SPEAK) -> tr("Ton rôle ne permet pas de parler dans ce canal")
    else -> ""
}

/** Pourquoi je ne peux pas chuchoter à cette personne. */
fun Server.noWhisper(p: Person): String = when {
    p.deafened -> tr("{} a coupé son son et ne t'entend pas", p.nickname)
    noWhispers == null || p.channel == myChannel -> ""
    isQuiet(p.channel) -> tr("{} est dans un canal « Ne pas déranger »", p.nickname)
    p.channel in noWhispers -> tr("{} est dans un canal sans chuchotements", p.nickname)
    else -> ""
}

fun Server.noPoke(p: Person): String = when {
    p.sharing -> tr("Cette personne partage son écran : pas de poke pendant un stream")
    p.channel != myChannel && isQuiet(p.channel) ->
        tr("Cette personne est dans un canal « Ne pas déranger » : seuls ceux qui y sont peuvent la poker")
    else -> ""
}
