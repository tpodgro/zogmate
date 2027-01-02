package com.zogmate.model

/** Une ligne de discussion : un message, ou ce que l'app a à dire. */
data class Line(val uid: Long, val message: Message? = null, val note: String = "")

data class Dm(val key: String, val name: String, val identity: String)

/** `until` : quand un message éphémère s'efface, en millisecondes (0 : il reste). */
data class Mark(val until: Long, val sensitive: Boolean)

/** Jours que j'ai choisis, et ceux que l'autre a choisis : la plus courte durée l'emporte. */
data class Kept(val mine: Int, val theirs: Int) {
    val days get() = minOf(mine, theirs)
}

fun days(n: Int): String = when (n) {
    1 -> tr("1 jour")
    365 -> tr("1 an")
    else -> tr("{} jours", n)
}

/** Loin des numéros que le serveur distribue, et toujours le même pour une identité. */
fun absentKey(identity: String): String = "d${0xF0000000L + (identity.hashCode() and 0xFFFFFF)}"

data class Presence(val connected: Long, val idle: Long, val at: Long)

data class SearchState(
    val text: String = "",
    val waiting: Boolean = false,
    val results: List<Message> = emptyList(),
    val more: Boolean = false,
)

enum class Mood { Calm, Talking, Mute, Deaf, Away }

/** Tout ce que je sais du serveur où je suis. Ne change jamais : [reduce] en fait un autre. */
data class Server(
    val address: String,
    val fingerprint: String = "",
    val me: Long = 0,
    val protocol: Int = 0,
    val name: String = "",
    val motd: String = "",
    val rules: String = "",
    /** Le règlement attend ma réponse : rien ne part et je n'entends personne. */
    val held: Boolean = false,
    val icon: FileInfo? = null,
    val banner: Banner? = null,
    val tag: String = "",
    val channels: Map<Long, Channel> = emptyMap(),
    val people: Map<Long, Person> = emptyMap(),
    val perms: Permissions = Permissions(),
    val roles: List<RoleStyle> = emptyList(),
    val customRoles: List<CustomRole> = emptyList(),
    val roleKeys: Map<Long, Int> = emptyMap(),
    val rights: Map<Int, Long> = emptyMap(),
    val access: Map<Long, Access> = emptyMap(),
    val guards: Map<Long, Int>? = null,
    val entryPowers: Map<Int, Int> = emptyMap(),
    val channelRules: Map<Long, ChannelRule> = emptyMap(),
    val silences: Map<Long, ChannelSilence> = emptyMap(),
    val hidden: Set<Long> = emptySet(),
    val noWhispers: Set<Long>? = null,
    /** Ceux qui partagent leur écran et refusent qu'on leur chuchote. Rien : ce serveur ne le dit pas. */
    val shareNoWhispers: Set<Long>? = null,
    /** L'alias du serveur, ou le nom de domaine qui suffit pour le rejoindre. */
    val alias: String? = null,
    /** Celui que l'administrateur a demandé, et où il en est. Rien : ce serveur n'en parle pas, ou pas à moi. */
    val wantedAlias: Alias? = null,
    val shorter: String? = null,
    val openChannels: Set<Long> = emptySet(),
    val listening: Map<Long, Long> = emptyMap(),
    val extras: Map<Long, ChannelExtra> = emptyMap(),
    val abouts: Map<Long, String> = emptyMap(),
    val muzzled: Set<Long> = emptySet(),
    val bots: Set<String> = emptySet(),
    val asleep: Set<Long> = emptySet(),
    val afkMinutes: Int = 0,
    val afkChannel: Long? = null,
    /** Le lieu choisi pour chaque canal, et ceux qui s'imposent à tous. Rien : vieux serveur. */
    val places: Map<Long, Int>? = null,
    val lockedPlaces: Set<Long>? = null,
    val presence: Map<Long, Presence> = emptyMap(),
    val profiles: Map<String, Profile> = emptyMap(),
    val looks: Map<String, Look> = emptyMap(),
    val shapes: Map<String, Int> = emptyMap(),
    val skins: Map<String, List<Int>> = emptyMap(),
    /** Les tenues telles qu'elles ont été envoyées, et ce que chacun prouve avoir débloqué. */
    val sent: Map<String, List<Int>> = emptyMap(),
    val proofs: Map<String, Proven> = emptyMap(),
    /** Qui regarde chaque partage. */
    val viewers: Map<Long, List<Long>> = emptyMap(),
    /** Le serveur a fini de se décrire : je peux me présenter. */
    val described: Boolean = false,
    val chats: Map<String, List<Line>> = emptyMap(),
    /** Ce fil a-t-il des messages plus anciens à demander ? */
    val older: Map<String, Boolean> = emptyMap(),
    val unread: Map<String, Int> = emptyMap(),
    val mentioned: Set<String> = emptySet(),
    val activity: Set<Long> = emptySet(),
    /** Canaux lus sans y être. */
    val opened: Set<Long> = emptySet(),
    val dms: List<Dm> = emptyList(),
    val pins: Map<String, List<Message>> = emptyMap(),
    val edited: Set<Long> = emptySet(),
    val marks: Map<Long, Mark> = emptyMap(),
    val cards: Map<Long, Card> = emptyMap(),
    val reactions: Map<Long, List<Reaction>> = emptyMap(),
    /** Messages cités, retrouvés ou non. */
    val quoted: Map<Long, Message?> = emptyMap(),
    val search: SearchState = SearchState(),
    val requests: List<Long> = emptyList(),
    val sentRequests: Set<Long> = emptySet(),
    val friendKeys: Map<Long, String> = emptyMap(),
    /** Les icônes de rôles changées, et ce que le serveur règle de lui-même. Rien : il ne connaît pas. */
    val roleIcons: Map<Int, String> = emptyMap(),
    val idleKick: Int? = null,
    val pokeLimit: Int? = null,
    val bans: List<Ban>? = null,
    val staff: List<Staff>? = null,
    val botList: List<BotInfo>? = null,
    /** Le jeton d'un bot, montré une seule fois : son identité, et lui. */
    val botToken: Pair<String, String>? = null,
    val channelBans: Map<Long, List<Ban>> = emptyMap(),
    /** Les partages montrés à tout le serveur, ceux gardés pour leur canal, et ceux qui emportent les voix. */
    val openShares: List<OpenShare> = emptyList(),
    val narrowShares: Set<Long> = emptySet(),
    val voicedShares: Set<Long> = emptySet(),
    val twitch: Map<String, String> = emptyMap(),
    val twitchLive: Set<String> = emptySet(),
    val screenSizes: Map<Long, Int> = emptyMap(),
    /** Ce qu'on garde des messages privés avec chacun, par identité. Rien : ce serveur ne sait pas en convenir. */
    val kept: Map<String, Kept>? = null,
    /** Le port du client web, par où passent les bots. */
    val webPort: Int = 0,
    val movedBy: Pair<Long, String>? = null,
    val lines: Long = 0,
) {
    val self get() = people[me]
    val myChannel get() = self?.channel ?: 0
    val here get() = "c$myChannel"
    val identity get() = self?.identity ?: ""

    fun isBot(p: Person) = p.identity in bots
    fun textOnly(id: Long) = extras[id]?.textOnly == true
    fun reads(id: Long) = id == myChannel || id in opened

    /** Les canaux de ce parent, dans l'ordre d'affichage. */
    fun children(parent: Long?): List<Channel> =
        channels.values.filter { (it.parent ?: 0L) == (parent ?: 0L) }
            .sortedWith(compareBy({ it.position }, { it.id }))

    fun inside(channel: Long): List<Person> =
        people.values.filter { it.channel == channel && !isBot(it) }.sortedBy { it.nickname.lowercase() }

    fun channelPath(id: Long): String {
        val names = ArrayDeque<String>()
        var at = channels[id]
        while (at != null && names.size < 16) {
            names.addFirst(at.name)
            at = at.parent?.let { channels[it] }
        }
        return names.joinToString("/")
    }

    fun mood(p: Person, talking: Boolean): Mood = when {
        !talking && (p.id in asleep || (afkMinutes > 0 && afkChannel == p.channel)) -> Mood.Away
        p.deafened -> Mood.Deaf
        p.muted -> Mood.Mute
        talking -> Mood.Talking
        else -> Mood.Calm
    }

    fun title(key: String): String = when (key.firstOrNull()) {
        'c' -> channels[key.drop(1).toLong()]?.name ?: ""
        'd' -> dms.find { it.key == key }?.name ?: people[key.drop(1).toLong()]?.nickname ?: ""
        else -> tr("Global")
    }

    fun target(key: String): Target = when (key.firstOrNull()) {
        'c' -> Target.Channel(key.drop(1).toLong())
        'd' -> Target.Client(key.drop(1).toLong())
        else -> Target.Server
    }

    fun note(key: String, text: String): Server {
        val line = Line(-(lines + 1), note = text)
        return copy(lines = lines + 1, chats = chats + (key to (chats[key].orEmpty() + line)))
    }

    /** Dans quel fil va ce message. */
    fun keyOf(m: Message): String = when (val t = m.target) {
        Target.Server -> "s"
        is Target.Channel -> "c${t.id}"
        is Target.Client -> "d${if (m.from == me) t.id else m.from}"
    }
}
