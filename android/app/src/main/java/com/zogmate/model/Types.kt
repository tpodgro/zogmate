package com.zogmate.model

import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive

// Les mêmes mots que `zogmate-proto`. Ce que cette version de l'app ne connaît
// pas est ignoré à la lecture.

enum class Role { Member, Moderator, Admin }

@Serializable
data class RoleStyle(val name: String = "", val color: Int = 0, val protection: Int = 0)

@Serializable
data class CustomRole(val id: Int, val base: Role = Role.Member, val style: RoleStyle = RoleStyle(), val perms: RolePerms = RolePerms())

/** Ce qu'un rôle peut faire, pour les serveurs qui ne règlent pas chaque droit, et ses forces. */
@Serializable
data class RolePerms(
    val upload: Boolean = false,
    @SerialName("screen_share") val screenShare: Boolean = false,
    @SerialName("create_channels") val createChannels: Boolean = false,
    val poke: Boolean = false,
    @SerialName("move_users") val moveUsers: Boolean = false,
    val kick: Boolean = false,
    val ban: Boolean = false,
    @SerialName("delete_messages") val deleteMessages: Boolean = false,
    @SerialName("manage_channels") val manageChannels: Boolean = false,
    @SerialName("global_chat") val globalChat: Boolean = false,
    @SerialName("kick_power") val kickPower: Int = 0,
    @SerialName("ban_power") val banPower: Int = 0,
    @SerialName("move_power") val movePower: Int = 0,
    val protection: Int = 0,
    @SerialName("max_ban_hours") val maxBanHours: Long = 0,
)

@Serializable
data class Staff(val person: Someone, val role: Int = 0)

@Serializable
data class BotInfo(
    val identity: String,
    val name: String = "",
    val role: Int = 0,
    @SerialName("reads_all") val readsAll: Boolean = false,
    val online: Boolean = false,
)

/** Un partage montré à tout le serveur, même par quelqu'un dont je ne vois pas le canal. */
@Serializable
data class OpenShare(val sharer: Long, val nickname: String = "", val identity: String = "")

@Serializable
data class TwitchLink(val identity: String, val channel: String = "")

@Serializable
data class Permissions(
    val upload: Boolean = false,
    @SerialName("screen_share") val screenShare: Boolean = false,
    @SerialName("create_channels") val createChannels: Boolean = false,
    val poke: Boolean = false,
    @SerialName("move_users") val moveUsers: Boolean = false,
    val kick: Boolean = false,
    val ban: Boolean = false,
    @SerialName("delete_messages") val deleteMessages: Boolean = false,
    @SerialName("max_file_bytes") val maxFileBytes: Long = 0,
    @SerialName("manage_channels") val manageChannels: Boolean = false,
    @SerialName("global_chat") val globalChat: Boolean = false,
    @SerialName("kick_power") val kickPower: Int = 0,
    @SerialName("ban_power") val banPower: Int = 0,
    @SerialName("move_power") val movePower: Int = 0,
    @SerialName("max_ban_hours") val maxBanHours: Long = 0,
)

@Serializable
data class Channel(
    val id: Long,
    val parent: Long? = null,
    val name: String = "",
    val topic: String = "",
    val permanent: Boolean = true,
    @SerialName("has_password") val hasPassword: Boolean = false,
    @SerialName("max_clients") val maxClients: Long? = null,
    val position: Long = 0,
)

@Serializable
data class Person(
    val id: Long,
    val nickname: String = "",
    val channel: Long = 0,
    val muted: Boolean = false,
    val deafened: Boolean = false,
    val role: Role = Role.Member,
    val sharing: Boolean = false,
    val identity: String = "",
)

@Serializable
data class FileInfo(val id: String, val name: String = "", val size: Long = 0, val mime: String = "") {
    val isImage get() = mime in setOf("image/png", "image/jpeg", "image/gif", "image/webp", "image/bmp")
}

/** À qui va un message. Sur le fil : `"Server"`, `{"Channel":1}` ou `{"Client":2}`. */
@Serializable(TargetSerializer::class)
sealed interface Target {
    data object Server : Target
    data class Channel(val id: Long) : Target
    data class Client(val id: Long) : Target
}

object TargetSerializer : KSerializer<Target> {
    override val descriptor: SerialDescriptor = JsonElement.serializer().descriptor

    override fun deserialize(decoder: Decoder): Target {
        val e = (decoder as JsonDecoder).decodeJsonElement()
        if (e !is JsonObject) return Target.Server
        e["Channel"]?.let { return Target.Channel(it.jsonPrimitive.content.toLong()) }
        e["Client"]?.let { return Target.Client(it.jsonPrimitive.content.toLong()) }
        return Target.Server
    }

    override fun serialize(encoder: Encoder, value: Target) =
        (encoder as JsonEncoder).encodeJsonElement(
            when (value) {
                Target.Server -> JsonPrimitive("Server")
                is Target.Channel -> JsonObject(mapOf("Channel" to JsonPrimitive(value.id)))
                is Target.Client -> JsonObject(mapOf("Client" to JsonPrimitive(value.id)))
            },
        )
}

@Serializable
data class Message(
    val id: Long = 0,
    val time: Long = 0,
    val from: Long = 0,
    @SerialName("from_name") val fromName: String = "",
    @SerialName("from_identity") val fromIdentity: String = "",
    val target: Target = Target.Server,
    val text: String = "",
    val file: FileInfo? = null,
)

@Serializable
data class Marks(val lifetime: Long = 0, val sensitive: Boolean = false)

@Serializable
data class Banner(val image: FileInfo, val link: String = "")

@Serializable
data class ChannelExtra(
    val id: Long,
    @SerialName("text_only") val textOnly: Boolean = false,
    val banner: Banner? = null,
)

@Serializable
data class Profile(val identity: String, val avatar: FileInfo? = null, val about: String = "")

@Serializable
data class Look(val identity: String = "", val name: Int? = null, val badge: Int? = null, val mark: String = "")

@Serializable
data class Reaction(val emoji: String, val by: List<String> = emptyList(), val names: List<String> = emptyList())

@Serializable
data class ChannelRule(val channel: Long, val quiet: Boolean = false, val lock: List<Int>? = null)

@Serializable
data class ChannelSilence(val channel: Long, val text: Boolean = false, val voice: Boolean = false)

@Serializable
data class Someone(val identity: String, val name: String = "")

@Serializable
data class RoleRule(val role: Int, val allow: Long = 0, val deny: Long = 0)

@Serializable
data class Access(
    val admins: List<Someone> = emptyList(),
    val guests: List<Someone> = emptyList(),
    val banned: List<Someone> = emptyList(),
    val rules: List<RoleRule> = emptyList(),
)

@Serializable
data class Poll(
    val question: String = "",
    val answers: List<String> = emptyList(),
    val multiple: Boolean = false,
    val duration: Long = 0,
)

@Serializable
data class Meeting(
    val name: String = "",
    val about: String = "",
    val start: Long = 0,
    val end: Long = 0,
    val place: String = "",
)

/** Un seul des deux est là. */
@Serializable
data class CardBody(
    @SerialName("Poll") val poll: Poll? = null,
    @SerialName("Event") val event: Meeting? = null,
)

@Serializable
data class Votes(val by: List<String> = emptyList(), val names: List<String> = emptyList())

@Serializable
data class Card(val body: CardBody, val ends: Long = 0, val votes: List<Votes> = emptyList())

@Serializable
data class Ban(
    val identity: String? = null,
    val ip: String? = null,
    val nickname: String = "",
    val reason: String = "",
    val by: String = "",
    val until: Long? = null,
)

@Serializable
data class Welcome(
    val protocol: Int,
    @SerialName("your_id") val me: Long,
    @SerialName("server_name") val name: String = "",
    val motd: String = "",
    val rules: String = "",
    val channels: List<Channel> = emptyList(),
    val clients: List<Person> = emptyList(),
    val permissions: Permissions = Permissions(),
    @SerialName("web_port") val webPort: Int = 0,
    val roles: List<RoleStyle> = emptyList(),
    val icon: FileInfo? = null,
)

/** Ce qu'on voit d'un serveur sans y être. `shut` : là où je ne peux pas entrer. */
@Serializable
data class Glance(
    val name: String = "",
    val channels: List<Channel> = emptyList(),
    val clients: List<Person> = emptyList(),
    @SerialName("text_only") val textOnly: List<Long> = emptyList(),
    val shut: List<Long> = emptyList(),
    val shapes: List<JsonArray> = emptyList(),
    val looks: List<Look> = emptyList(),
)

/** Un serveur enregistré, un ami : comme dans l'application Windows. */
@Serializable
data class Bookmark(
    val address: String,
    val name: String = "",
    val password: String? = null,
    val favorite: Boolean = false,
    val hosted: Boolean = false,
    val icon: String? = null,
    val folder: Int = 0,
)

@Serializable
data class Friend(
    val identity: String,
    val name: String = "",
    @SerialName("last_server") val lastServer: String = "",
    @SerialName("last_server_name") val lastServerName: String = "",
    @SerialName("last_seen") val lastSeen: Long = 0,
    val rendezvous: String = "",
    val pending: Boolean = false,
    val waiting: Boolean = false,
) {
    /** Il n'a pas encore accepté ma demande. */
    val awaited get() = waiting || (pending && rendezvous.isEmpty() && lastServer.isEmpty())
}

@Serializable
data class FriendAsk(val identity: String, val name: String = "", val rendezvous: String = "")

@Serializable
data class Invite(val code: String, val name: String = "")

fun JsonElement?.long(): Long? = (this as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content?.toLongOrNull()
fun JsonElement?.text(): String? = (this as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content
fun JsonElement?.flag(): Boolean = (this as? JsonPrimitive)?.content == "true"
fun JsonElement?.count(): Int = (this as? JsonPrimitive)?.int ?: 0
