package com.zogmate.model

import com.zogmate.core.json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject

/** Ce qu'un évènement demande à l'app de faire, en plus de changer l'écran. */
sealed interface Effect {
    /** Un son, par sa clé dans `sounds.rs`. */
    data class Play(val sound: String) : Effect
    data class Toast(val text: String, val error: Boolean = false) : Effect

    /** Des preuves à vérifier : le serveur les transmet sans les lire. */
    data class Proofs(val all: List<Proof>) : Effect

    /** De quoi faire une notification. `chat` : ce qu'elle ouvre. */
    data class Alert(
        val kind: String,
        val about: String,
        val title: String,
        val text: String,
        val chat: String? = null,
        val message: Long = 0,
    ) : Effect

    /** Ces messages n'existent plus. */
    data class Gone(val messages: Set<Long>) : Effect

    /** Le mot de passe demandé pour ce canal n'était pas le bon. */
    data object WrongPassword : Effect
    data class Seen(val person: Person, val add: Boolean = false) : Effect

    /** Il est déjà mon ami : on confirme sans redemander. */
    data class Befriend(val person: Person) : Effect
    data class Rejected(val reason: String) : Effect
    data object Described : Effect
    data class Found(val message: Message?) : Effect
    data class Friendship(val person: Person) : Effect
}

/** Ce que l'écran montre au moment où l'évènement arrive. */
data class Watching(
    /** La discussion affichée, ou rien. */
    val chat: String? = null,
    val friends: Set<String> = emptySet(),
    val pokes: Boolean = true,
    /** Ceux dont je ne veux plus de pokes. */
    val unwanted: Set<String> = emptySet(),
    /** Ceux que je ne veux plus lire du tout, et leur pseudo. */
    val shut: Map<String, String> = emptyMap(),
    /** Le retour d'une coupure : rien n'est à annoncer. */
    val now: Long = System.currentTimeMillis(),
)

const val MAX_LINES = 300
const val WRONG_PASSWORD = "mot de passe du canal incorrect"

private inline fun <reified T> JsonElement?.read(): T = json.decodeFromJsonElement(this ?: JsonObject(emptyMap()))
private inline fun <reified T> JsonElement?.list(): List<T> =
    if (this is JsonArray) json.decodeFromJsonElement(this) else emptyList()

/** Les listes de paires de Rust : `[[clé, valeur], …]`. */
private fun JsonElement?.pairs(): List<Pair<JsonElement, JsonElement>> =
    (this as? JsonArray).orEmpty().map { it.jsonArray[0] to it.jsonArray[1] }

private fun JsonElement?.ids(): Set<Long> = (this as? JsonArray).orEmpty().mapNotNull { it.long() }.toSet()

fun plain(text: String): String = text.replace(Regex("[*_~`]{1,3}|\\[/?(c|bg)(=\\w+)?]"), "").trim()

class Reducer(private var s: Server, private val on: Watching) {
    private val effects = mutableListOf<Effect>()

    private fun play(sound: String) = effects.add(Effect.Play(sound))
    private fun alert(kind: String, about: Any, title: String, text: String, chat: String? = null, message: Long = 0) =
        effects.add(Effect.Alert(kind, about.toString(), title, text, chat, message))

    private fun note(key: String, text: String) {
        s = s.note(key, text)
    }

    fun run(message: JsonElement): Pair<Server, List<Effect>> {
        if (message is JsonObject) {
            val (kind, v) = message.entries.first()
            apply(kind, v)
        } else {
            message.text()?.let { apply(it, null) }
        }
        return s to effects
    }

    private fun apply(kind: String, v: JsonElement?) {
        val o = v as? JsonObject ?: JsonObject(emptyMap())
        when (kind) {
            "Welcome" -> welcome(v.read())
            "ServerInfo" -> s = s.copy(
                name = o["name"].text() ?: s.name,
                motd = o["motd"].text() ?: "",
                roles = o["roles"].list(),
                icon = o["icon"]?.takeIf { it is JsonObject }?.read(),
            )
            "ChannelCreated", "ChannelUpdated" -> {
                val c: Channel = v.read()
                s = s.copy(channels = s.channels + (c.id to c))
            }
            "ChannelDeleted" -> {
                val id = o["id"].long() ?: return
                forget(id)
                s = s.copy(channels = s.channels - id, activity = s.activity - id)
            }
            "ClientJoined" -> joined(v.read())
            "ClientLeft" -> left(o["id"].long() ?: return, o["reason"].text() ?: "")
            "ClientMoved" -> moved(o["id"].long() ?: return, o["channel"].long() ?: return)
            "MovedBy" -> movedBy(o)
            "ClientState" -> person(o["id"].long()) {
                it.copy(muted = o["muted"].flag(), deafened = o["deafened"].flag())
            }
            "ClientUpdated" -> updated(v.read())
            "Permissions" -> s = s.copy(perms = v.read())
            "Chat" -> chat(v.read())
            "History" -> history(o["channel"].long() ?: return, o["messages"].list())
            "Older" -> older(o)
            "MessageEdited" -> {
                val id = o["id"].long() ?: return
                val text = o["text"].text() ?: ""
                s = s.copy(edited = s.edited + id)
                message(id) { it.copy(text = text) }
            }
            "Edited" -> s = s.copy(edited = s.edited + o["ids"].ids())
            "MessageDeleted" -> {
                val gone = setOf(o["id"].long() ?: return)
                drop(gone)
                effects.add(Effect.Gone(gone))
            }
            "Reactions" -> {
                val id = o["id"].long() ?: return
                val list: List<Reaction> = o["reactions"].list()
                s = s.copy(reactions = if (list.isEmpty()) s.reactions - id else s.reactions + (id to list))
            }
            "Marked" -> s = s.copy(
                marks = s.marks + v.pairs().associate { (id, m) ->
                    val mark: Marks = m.read()
                    val until = if (mark.lifetime > 0) on.now + mark.lifetime * 1000 else 0
                    (id.long() ?: 0) to Mark(until, mark.sensitive)
                },
            )
            "Cards" -> s = s.copy(cards = s.cards + v.pairs().associate { (id, c) -> (id.long() ?: 0) to c.read() })
            "Pins" -> {
                val key = o["channel"].long()?.let { "c$it" } ?: "s"
                s = s.copy(pins = s.pins + (key to o["messages"].list()))
            }
            "Found" -> {
                val found: Message? = o["message"]?.takeIf { it is JsonObject }?.read()
                s = s.copy(quoted = s.quoted + ((o["id"].long() ?: return) to found))
                effects.add(Effect.Found(found))
            }
            "SearchResults" -> {
                val more: List<Message> = o["messages"].list()
                val old = s.search
                if (old.text == o["text"].text()) {
                    s = s.copy(
                        search = old.copy(
                            waiting = false,
                            results = (old.results + more).distinctBy { it.id },
                            more = o["more"].flag(),
                        ),
                    )
                }
            }
            "Extras" -> s = s.copy(
                tag = o["tag"].text() ?: "",
                banner = o["banner"]?.takeIf { it is JsonObject }?.read(),
                extras = o["channels"].list<ChannelExtra>().associateBy { it.id },
            )
            "Activity" -> {
                val id = o["channel"].long() ?: return
                if (!s.reads(id)) s = s.copy(activity = s.activity + id)
            }
            "ReadEnded" -> {
                val id = o["channel"].long() ?: return
                val name = s.channels[id]?.name
                forget(id)
                if (name != null) {
                    effects.add(Effect.Toast(tr("« {} » n'est plus accessible en lecture.", name)))
                }
            }
            "Mentioned" -> {
                val id = o["channel"].long() ?: return
                val from = o["from_name"].text() ?: ""
                if (from in on.shut.values) return
                s = s.copy(activity = s.activity + id, mentioned = s.mentioned + "c$id")
                val where = s.channels[id]?.name ?: ""
                alert("mention", id, tr("{} t'a tagué", from), "« $where »", "c$id")
                if (!s.isQuiet(s.myChannel)) play("mention")
            }
            "Profiles" -> s = s.copy(profiles = s.profiles + v.list<Profile>().associateBy { it.identity })
            "Looks" -> s = s.copy(looks = s.looks + v.list<Look>().associateBy { it.identity })
            "Shapes" -> s = s.copy(shapes = s.shapes + v.pairs().associate { (id, n) -> (id.text() ?: "") to n.count() })
            "Skins" -> s = s.wear(v.pairs().associate { (id, n) -> (id.text() ?: "") to n.jsonArray.map { it.count() } })
            "Receipts" -> effects.add(Effect.Proofs(v.list()))
            "Viewers" -> s = s.copy(viewers = s.viewers + ((o["sharer"].long() ?: return) to (o["viewers"] as? JsonArray).orEmpty().mapNotNull { it.long() }))
            "Described" -> {
                val first = !s.described
                s = s.copy(described = true)
                if (first) effects.add(Effect.Described)
            }
            "Presence" -> {
                val id = o["client"].long() ?: return
                val p = Presence(o["connected"].long() ?: 0, o["idle"].long() ?: 0, on.now)
                s = s.copy(presence = s.presence + (id to p))
            }
            "ChannelAbout" -> s = s.copy(abouts = s.abouts + ((o["channel"].long() ?: 0) to (o["about"].text() ?: "")))
            "CustomRoles" -> s = s.copy(customRoles = v.list())
            "RoleKeys" -> s = s.copy(
                roleKeys = s.roleKeys + v.pairs().associate { (id, k) -> (id.long() ?: 0) to k.count() },
            )
            "RoleRights" -> s = s.copy(rights = v.pairs().associate { (k, r) -> k.count() to (r.long() ?: 0) })
            "ChannelAccesses" -> s = s.copy(
                access = (v as? JsonArray).orEmpty().associate {
                    (it.jsonObject["channel"].long() ?: 0) to it.jsonObject["access"].read()
                },
            )
            "ChannelGuards" -> s = s.copy(guards = v.pairs().associate { (id, g) -> (id.long() ?: 0) to g.count() })
            "EntryPowers" -> s = s.copy(entryPowers = v.pairs().associate { (k, p) -> k.count() to p.count() })
            "ChannelRules" -> s = s.copy(channelRules = v.list<ChannelRule>().associateBy { it.channel })
            "ChannelSilences" -> s = s.copy(silences = v.list<ChannelSilence>().associateBy { it.channel })
            "HiddenChannels" -> s = s.copy(hidden = v.ids())
            "NoWhispers" -> s = s.copy(noWhispers = v.ids())
            "ShareNoWhispers" -> s = s.copy(shareNoWhispers = v.ids())
            "Alias" -> s = s.copy(wantedAlias = Alias(o["name"].text(), o["standing"]?.takeIf { it !is kotlinx.serialization.json.JsonNull }, o["able"].flag()))
            "OpenAlias" -> s = s.copy(alias = v.text())
            "OpenChannels" -> s = s.copy(openChannels = o["ids"].ids())
            "Listening" -> {
                val id = o["client"].long() ?: return
                val to = o["channel"].long()
                s = s.copy(listening = if (to == null) s.listening - id else s.listening + (id to to))
            }
            "Muzzled" -> muzzled(v.ids())
            "MuzzledBy" -> muzzledBy(o)
            "BotIdentities" -> s = s.copy(bots = (v as? JsonArray).orEmpty().mapNotNull { it.text() }.toSet())
            "Asleep" -> s = s.copy(asleep = v.ids())
            "Afk" -> s = s.copy(afkMinutes = o["minutes"].count(), afkChannel = o["channel"].long())
            "Places" -> s = s.copy(places = (v as? JsonArray).orEmpty().mapNotNull { p -> (p as? JsonArray)?.let { (it[0].long() ?: 0L) to it[1].count() } }.toMap())
            "LockedPlaces" -> s = s.copy(lockedPlaces = v.ids())
            "Bans" -> s = s.copy(bans = v.list())
            "ChannelBans" -> s = s.copy(channelBans = s.channelBans + ((o["channel"].long() ?: return) to o["bans"].list()))
            "Staff" -> s = s.copy(staff = v.list())
            "Bots" -> s = s.copy(botList = v.list())
            "BotToken" -> s = s.copy(botToken = (o["identity"].text() ?: return) to (o["token"].text() ?: return))
            "RoleIcons" -> s = s.copy(roleIcons = v.pairs().associate { (k, i) -> k.count() to (i.text() ?: "") })
            "IdleKick" -> s = s.copy(idleKick = v.count())
            "PokeLimit" -> s = s.copy(pokeLimit = v.count())
            "ShareReaches" -> {
                val old = s
                s = s.copy(openShares = o["open"].list(), narrowShares = o["narrow"].ids())
                if (s.isClosed(s.myChannel)) for (p in s.inside(s.myChannel)) if (p.id != s.me && p.sharing && s.showsAll(p.id) && !old.showsAll(p.id)) {
                    note(s.here, tr("{} montre son écran à tout le serveur. Ceux qui ne peuvent pas entrer ici n'entendent pas ta voix.", p.nickname))
                }
            }
            "VoicedShares" -> {
                val old = s.carriers.map { it.id }
                s = s.copy(voicedShares = v.ids())
                for (p in s.carriers) if (p.id !in old) {
                    note(s.here, tr("Le partage de {} fait aussi entendre les voix de ce canal à ceux qui le regardent d'ailleurs", p.nickname))
                }
            }
            "Twitch" -> s = s.copy(
                twitch = v.list<TwitchLink>().fold(s.twitch) { all, l -> if (l.channel.isEmpty()) all - l.identity else all + (l.identity to l.channel) },
            )
            "TwitchLive" -> {
                val old = s
                s = s.copy(twitchLive = (v as? JsonArray).orEmpty().mapNotNull { it.text() }.toSet())
                // En arrivant, ceux qui sont déjà en direct ne sont pas une nouvelle.
                if (old.described) for (p in s.inside(s.myChannel)) if (p.id != s.me && s.onTwitch(p) && !old.onTwitch(p)) {
                    val text = tr("{} est en direct sur Twitch", p.nickname)
                    note(s.here, text)
                    play("live")
                    alert("live", p.id, p.nickname, text, s.here)
                }
            }
            "ScreenSizes" -> s = s.copy(screenSizes = v.pairs().associate { (id, n) -> (id.long() ?: 0) to n.count() })
            "Notice" -> effects.add(Effect.Toast(said(o)))
            "Error" -> {
                if (o["message"].text() == WRONG_PASSWORD) {
                    effects.add(Effect.WrongPassword)
                } else {
                    play("error")
                    effects.add(Effect.Toast(said(o), error = true))
                }
            }
            "Rejected" -> effects.add(Effect.Rejected(o["reason"].text() ?: ""))
            "Poke" -> poke(o)
            "FriendRequest" -> asked(o)
            "FriendAnswer" -> answered(o)
        }
    }

    private fun said(o: JsonObject) = td(o["message"].text() ?: "").replaceFirstChar { it.uppercase() }

    private fun person(id: Long?, change: (Person) -> Person) {
        val p = s.people[id ?: return] ?: return
        s = s.copy(people = s.people + (id to change(p)))
    }

    private fun message(id: Long, change: (Message) -> Message) {
        fun fix(m: Message) = if (m.id == id) change(m) else m
        s = s.copy(
            chats = s.chats.mapValues { (_, lines) ->
                if (lines.none { it.message?.id == id }) lines
                else lines.map { l -> l.message?.let { l.copy(message = fix(it)) } ?: l }
            },
            pins = s.pins.mapValues { (_, list) -> list.map(::fix) },
            quoted = s.quoted[id]?.let { s.quoted + (id to fix(it)) } ?: s.quoted,
        )
    }

    fun drop(ids: Set<Long>): Server {
        s = s.copy(
            chats = s.chats.mapValues { (_, lines) ->
                if (lines.none { it.message?.id in ids }) lines else lines.filter { it.message?.id !in ids }
            },
            pins = s.pins.mapValues { (_, list) -> list.filter { it.id !in ids } },
            quoted = s.quoted + s.quoted.keys.filter { it in ids }.associateWith { null },
            marks = s.marks - ids,
            cards = s.cards - ids,
            reactions = s.reactions - ids,
        )
        return s
    }

    private fun forget(channel: Long) {
        val key = "c$channel"
        s = s.copy(
            opened = s.opened - channel, chats = s.chats - key, unread = s.unread - key,
            older = s.older - key, mentioned = s.mentioned - key,
        )
    }

    private fun welcome(w: Welcome) {
        // Après une coupure, les discussions restent ; les numéros des gens ont changé.
        val back = s.me != 0L
        val people = w.clients.associateBy { it.id }
        val old = s
        s = Server(
            address = old.address, fingerprint = old.fingerprint, me = w.me, protocol = w.protocol, name = w.name,
            motd = w.motd, rules = w.rules, icon = w.icon, channels = w.channels.associateBy { it.id },
            people = people, perms = w.permissions, roles = w.roles, webPort = w.webPort, lines = old.lines, held = old.held,
        )
        if (back) {
            val byIdentity = w.clients.associateBy { it.identity }
            val names = old.dms.associate { it.key to (byIdentity[it.identity]?.let { p -> "d${p.id}" } ?: absentKey(it.identity)) }
            fun <T> follow(all: Map<String, T>) = all.mapKeys { (k, _) -> names[k] ?: k }
            s = s.copy(
                chats = follow(old.chats), unread = follow(old.unread), mentioned = old.mentioned,
                dms = old.dms.map { it.copy(key = names.getValue(it.key)) },
                opened = old.opened.filter { it in s.channels }.toSet(),
                older = old.older,
            )
        } else if (w.motd.isNotBlank()) {
            note(s.here, w.motd)
        }
        people.values.filter { it.identity in on.friends }.forEach { effects.add(Effect.Seen(it)) }
    }

    private fun resume(p: Person) {
        val key = "d${p.id}"
        val old = s.dms.find { it.identity == p.identity && it.key != key } ?: return
        if (s.dms.any { it.key == key }) return
        fun <T> follow(all: Map<String, T>) = all.mapKeys { (k, _) -> if (k == old.key) key else k }
        s = s.copy(
            dms = s.dms.map { if (it == old) Dm(key, p.nickname, p.identity) else it },
            chats = follow(s.chats), unread = follow(s.unread),
        )
    }

    private fun joined(p: Person) {
        resume(p)
        s = s.copy(people = s.people + (p.id to p))
        if (p.channel == s.myChannel && !s.isBot(p) && p.id != s.me) {
            play("join")
            alert("join", p.id, p.nickname, tr("{} a rejoint le canal", p.nickname), s.here)
        }
        if (p.identity in on.friends) effects.add(Effect.Seen(p))
    }

    private fun left(id: Long, reason: String) {
        val p = s.people[id] ?: return
        val near = p.channel == s.myChannel && id != s.me && !s.isBot(p)
        s = s.copy(
            people = s.people - id, roleKeys = s.roleKeys - id, presence = s.presence - id,
            listening = s.listening - id, requests = s.requests - id, sentRequests = s.sentRequests - id,
        )
        if (near) {
            play("leave")
            alert("leave", id, p.nickname, tr("{} a quitté le canal", p.nickname), s.here)
            val sent = Regex("^(expulsé|banni) par ").containsMatchIn(reason)
            note(s.here, if (sent) tr("{} a été {}", p.nickname, reason) else tr("{} est parti", p.nickname))
        }
        if (s.dms.any { it.key == "d$id" }) note("d$id", tr("{} s'est déconnecté", p.nickname))
    }

    private fun moved(id: Long, to: Long) {
        val p = s.people[id] ?: return
        val mine = s.myChannel
        val from = p.channel
        val by = s.movedBy?.takeIf { it.first == id }?.second
        s = s.copy(movedBy = null, people = s.people + (id to p.copy(channel = to)))
        if (id == s.me) {
            if (from !in s.opened) forget(from)
            s = s.copy(activity = s.activity - to)
            play("moved")
            return
        }
        if (s.isBot(p)) return
        if (to == mine) {
            play("join")
            val text = when {
                by == null -> tr("{} a rejoint le canal", p.nickname)
                by.isEmpty() -> tr("{} a été déplacé ici", p.nickname)
                else -> tr("{} a été déplacé ici par {}", p.nickname, by)
            }
            alert("join", id, p.nickname, text, s.here)
            note(s.here, text)
        } else if (from == mine) {
            play("leave")
            val place = s.channels[to]?.name ?: ""
            val text = when {
                by == null -> tr("{} a quitté le canal", p.nickname)
                by.isEmpty() -> tr("{} a été déplacé vers « {} »", p.nickname, place)
                else -> tr("{} a été déplacé vers « {} » par {}", p.nickname, place, by)
            }
            alert("leave", id, p.nickname, text, s.here)
            note(s.here, text)
        }
    }

    private fun movedBy(o: JsonObject) {
        val id = o["client"].long() ?: return
        val by = o["by"].text() ?: ""
        if (id != s.me) {
            s = s.copy(movedBy = id to by)
            return
        }
        val from = s.channels[o["from"].long()]?.name
        val to = s.channels[s.myChannel]?.name ?: ""
        val text = if (from != null) tr("{} t'a déplacé de « {} » vers « {} »", by, from, to)
        else tr("{} t'a déplacé vers « {} »", by, to)
        note(s.here, text)
        effects.add(Effect.Toast(text))
    }

    private fun updated(p: Person) {
        val old = s.people[p.id]
        s = s.copy(people = s.people + (p.id to p))
        if (old == null) return
        val near = p.channel == s.myChannel
        if (old.nickname != p.nickname) {
            if (near) note(s.here, tr("{} s'appelle maintenant {}", old.nickname, p.nickname))
            s = s.copy(dms = s.dms.map { if (it.key == "d${p.id}") it.copy(name = p.nickname) else it })
            if (p.identity in on.friends) effects.add(Effect.Seen(p))
        }
        if (!near || p.id == s.me || old.sharing == p.sharing) return
        val text = if (p.sharing) tr("{} partage son écran", p.nickname) else tr("{} ne partage plus son écran", p.nickname)
        play(if (p.sharing) "share" else "shareend")
        alert(if (p.sharing) "share" else "shareend", p.id, p.nickname, text, s.here)
        note(s.here, text)
    }

    /** Suis-je tagué ? Le plus simple suffit ici : le serveur le dit pour les autres canaux. */
    private fun mentionsMe(text: String): Boolean {
        val name = s.self?.nickname ?: return false
        return Regex("(?<![\\p{L}\\p{N}])@${Regex.escape(name)}(?![\\p{L}\\p{N}])", RegexOption.IGNORE_CASE)
            .containsMatchIn(text)
    }

    private fun chat(m: Message) {
        val key = s.keyOf(m)
        val mine = m.from == s.me
        if (m.id != 0L && s.chats[key].orEmpty().any { it.uid == m.id }) return
        if (key.startsWith("d")) {
            val id = key.drop(1).toLong()
            val p = s.people[id] ?: Person(id, m.fromName, identity = m.fromIdentity)
            resume(p)
            if (s.dms.none { it.key == key }) s = s.copy(dms = s.dms + Dm(key, p.nickname, p.identity))
        }
        var lines = s.chats[key].orEmpty() + Line(m.id.takeIf { it != 0L } ?: -(s.lines + 1), m)
        s = s.copy(lines = s.lines + 1)
        // Les fils très longs perdent leurs plus vieux messages, sauf celui qu'on lit.
        if (!key.startsWith("d") && lines.size > MAX_LINES + 50 && key != on.chat) {
            lines = lines.takeLast(MAX_LINES)
            s = s.copy(older = s.older + (key to true))
        }
        s = s.copy(chats = s.chats + (key to lines))
        if (mine || key == on.chat || m.fromIdentity in on.shut) return
        s = s.copy(unread = s.unread + (key to (s.unread[key] ?: 0) + 1))
        val veiled = s.marks[m.id]?.sensitive == true
        val words = when {
            veiled -> tr("Message sensible")
            m.text.isBlank() && m.file != null -> m.file.name
            else -> plain(m.text)
        }
        val tagged = mentionsMe(m.text)
        if (tagged) s = s.copy(mentioned = s.mentioned + key)
        val kind = if (tagged) "mention" else if (key.startsWith("d")) "private" else "message"
        val title = if (key.startsWith("d")) m.fromName else "${m.fromName} · ${s.title(key)}"
        // Un canal lu sans y être, et Global, restent silencieux.
        val loud = tagged || key.startsWith("d") || key == s.here
        if (loud) {
            alert(kind, key, title, words, key, m.id)
            if (!tagged || key == s.here || !s.isQuiet(s.myChannel)) play(kind)
        }
    }

    private fun history(channel: Long, messages: List<Message>) {
        val key = "c$channel"
        if (!s.reads(channel)) s = s.copy(opened = s.opened + channel)
        val kept = s.chats[key].orEmpty().filter { it.message == null }.takeIf { it.size == 1 }.orEmpty()
        s = s.copy(
            chats = s.chats + (key to kept + messages.map { Line(it.id, it) }),
            older = s.older + (key to messages.isNotEmpty()),
            activity = s.activity - channel,
        )
    }

    private fun older(o: JsonObject) {
        val key = o["channel"].long()?.let { "c$it" } ?: "s"
        val lines = s.chats[key] ?: if (key == "s") emptyList() else return
        val first = lines.firstOrNull { it.message != null }?.message?.id ?: Long.MAX_VALUE
        val more = o["messages"].list<Message>().filter { it.id < first }.map { Line(it.id, it) }
        val at = lines.indexOfFirst { it.message != null }.let { if (it < 0) lines.size else it }
        s = s.copy(
            chats = s.chats + (key to lines.take(at) + more + lines.drop(at)),
            older = s.older + (key to o["more"].flag()),
        )
    }

    private fun muzzled(now: Set<Long>) {
        val before = s.me in s.muzzled
        s = s.copy(muzzled = now)
        if (before == s.me in now) return
        play(if (before) "micfreed" else "micblocked")
        val text = if (before) tr("Un modérateur a débloqué ton micro.") else tr("Un modérateur a bloqué ton micro.")
        effects.add(Effect.Toast(text))
        alert(if (before) "micfreed" else "micblocked", "", s.name, text)
    }

    private fun muzzledBy(o: JsonObject) {
        val name = s.people[o["client"].long()]?.nickname ?: return
        val by = o["by"].text() ?: ""
        note(
            s.here,
            when {
                o["on"].flag() && by.isNotEmpty() -> tr("{} a été rendu muet par {}", name, by)
                o["on"].flag() -> tr("{} a été rendu muet", name)
                by.isNotEmpty() -> tr("{} a rendu la parole à {}", by, name)
                else -> tr("{} a retrouvé la parole", name)
            },
        )
    }

    private fun poke(o: JsonObject) {
        val p = s.people[o["from"].long()] ?: return
        if (!on.pokes || p.identity in on.unwanted) return
        val words = o["message"].text().orEmpty()
        // Depuis le protocole 32, l'animation qui suit a son propre bruit.
        if (s.protocol < 32) play("poke")
        val text = if (words.isEmpty()) tr("{} t'a poké !", p.nickname) else tr("{} t'a poké : {}", p.nickname, words)
        alert("poke", p.id, tr("{} t'a poké !", p.nickname), words, "d${p.id}")
        note(s.here, text)
        effects.add(Effect.Toast(text))
    }

    private fun asked(o: JsonObject) {
        val id = o["from"].long() ?: return
        val p = s.people[id] ?: return
        s = s.copy(friendKeys = s.friendKeys + (id to (o["rendezvous"].text() ?: "")))
        if (p.identity in on.friends) {
            effects.add(Effect.Befriend(p))
        } else if (id !in s.requests) {
            s = s.copy(requests = s.requests + id)
            play("request")
            alert("request", id, p.nickname, tr("{} veut t'ajouter en ami", p.nickname))
        }
    }

    private fun answered(o: JsonObject) {
        val id = o["from"].long() ?: return
        val p = s.people[id] ?: return
        s = s.copy(friendKeys = s.friendKeys + (id to (o["rendezvous"].text() ?: "")))
        if (id !in s.sentRequests) return
        s = s.copy(sentRequests = s.sentRequests - id)
        if (o["accept"].flag()) {
            play("accepted")
            alert("accepted", id, p.nickname, tr("{} a accepté ta demande d'ami.", p.nickname))
            effects.add(Effect.Friendship(p))
        } else {
            effects.add(Effect.Toast(tr("{} a refusé ta demande d'ami.", p.nickname)))
        }
    }
}
