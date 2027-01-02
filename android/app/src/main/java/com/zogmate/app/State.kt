package com.zogmate.app

import com.zogmate.model.Bookmark
import com.zogmate.model.Friend
import com.zogmate.model.FriendAsk
import com.zogmate.model.Invite
import com.zogmate.model.Look
import com.zogmate.model.Receipt
import com.zogmate.model.Server
import com.zogmate.model.text
import com.zogmate.model.tr
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonElement

@Serializable
data class Folder(val id: Int, val name: String = "", val open: Boolean = false)

/** Ce que je change à l'image de ma caméra (`camera::effects::Look`). */
@Serializable
data class Lens(
    val filter: String = "none", val light: Int = 0, val contrast: Int = 0, val shape: String = "whole", val zoom: Int = 100,
    /** Comme dans un miroir, pour tout le monde. */
    val mirror: Boolean = false,
    val at: List<Int> = listOf(5000, 5000), val behind: String = "real", val place: Int = 1, val moment: String = "now", val moving: Boolean = true,
) {
    /** Inverse l'image, et garde le même morceau de la pièce en vue. */
    fun flipped() = copy(mirror = !mirror, at = listOf(10_000 - at.getOrElse(0) { 5000 }, at.getOrElse(1) { 5000 }))

    val cropped get() = shape != "whole" || zoom > 100

    /** La lumière du lieu, de 0 (le matin) à 3 (la nuit), quand il est `clock` heures. Comme `Moment::hour`. */
    fun hour(clock: Int) = when (moment) {
        "morning" -> 0
        "day" -> 1
        "sunset" -> 2
        "night" -> 3
        else -> when (clock) {
            in 6..8 -> 0
            in 9..17 -> 1
            in 18..20 -> 2
            else -> 3
        }
    }

    /** Ce qui est montré d'une image de `w` × `h`. Comme `Look::view`. */
    fun view(w: Int, h: Int): Pair<Float, Float> {
        val own = w.toFloat() / h
        val ratio = when (shape) {
            "square" -> 1f
            "tall" -> 3f / 4
            else -> own
        }
        val k = zoom.coerceIn(100, 300) / 100f
        return (if (own > ratio) h * ratio / k else w / k) to (if (own > ratio) h / k else w / ratio / k)
    }

    /** L'image suit le doigt : le cadre va dans l'autre sens. `dx` et `dy` : en parts de ce qu'on voit. */
    fun slid(dx: Float, dy: Float, w: Int, h: Int): Lens {
        val (vw, vh) = view(w, h)
        fun slide(part: Int, moved: Float, view: Float, whole: Int) =
            if (whole - view < 1) part else Math.round(part - moved * view / (whole - view) * 10_000).coerceIn(0, 10_000)
        return copy(at = listOf(slide(at.getOrElse(0) { 5000 }, dx, vw, w), slide(at.getOrElse(1) { 5000 }, dy, vh, h)))
    }
}

/** Une tenue gardée sous un nom : tout ce que montre ma flamme (`closet::Kept`). */
@Serializable
data class Attire(val name: String = "", val color: Int? = null, val shape: Int = 0, val skin: List<Int> = emptyList())

/** Les conditions d'utilisation : à augmenter quand elles changent, pour les redemander. */
const val TERMS = 1

/** Où en est la suppression de mon compte : faite chez Zogmate, ou à recommencer. */
enum class Clearing { Done, Offline }

@Serializable
data class Blocked(val name: String = "", val pokes: Boolean = false, val whispers: Boolean = false, val tosses: Boolean = false)

/**
 * Ce que mes appareils partagent, avec les noms et les valeurs de départ de l'application
 * Windows (`Settings`). Ce qui manque ici reste dans le document, intact.
 */
@Serializable
data class Account(
    val nickname: String = "",
    val servers: List<Bookmark> = emptyList(),
    val folders: List<Folder> = emptyList(),
    val friends: List<Friend> = emptyList(),
    val invites: List<Invite> = emptyList(),
    val asks: List<FriendAsk> = emptyList(),
    val refused: List<String> = emptyList(),
    val rendezvous: String = "",
    @SerialName("direct_calls") val directCalls: Boolean = true,
    val mode: String = "Vad",
    @SerialName("vad_db") val vadDb: Int = -45,
    val gate: String = "hybrid",
    @SerialName("mic_gain") val micGain: Float = 0f,
    val denoise: Boolean = true,
    @SerialName("denoise_level") val denoiseLevel: Int = 100,
    /** Zogmate choisit la force contre le bruit. Rien : jamais choisi. */
    @SerialName("denoise_auto") val denoiseAuto: Boolean? = null,
    val bass: Int = 0,
    val treble: Int = 0,
    /** Baisse les autres quand je parle, de tant de décibels. */
    val duck: Boolean = false,
    @SerialName("duck_db") val duckDb: Int = 10,
    @SerialName("low_cut") val lowCut: Boolean = true,
    val clarity: Boolean = true,
    val typing: Boolean = true,
    val echo: Boolean = true,
    val volume: Float = 1f,
    @SerialName("voice_volume") val voiceVolume: Float = 1f,
    @SerialName("even_voices") val evenVoices: Boolean = true,
    val bitrate: Int = 64_000,
    val sounds: Boolean = true,
    @SerialName("sound_volume") val soundVolume: Float = 0.8f,
    val notices: Map<String, String> = emptyMap(),
    @SerialName("sound_presence") val soundPresence: Boolean = true,
    @SerialName("sound_messages") val soundMessages: Boolean = true,
    @SerialName("sound_voice") val soundVoice: Boolean = false,
    @SerialName("sound_speaker") val soundSpeaker: String = "",
    /** L'ensemble de sons choisi, et ceux qui viennent d'un autre, son par son. */
    @SerialName("sound_set") val soundSet: String = "",
    @SerialName("sound_choices") val soundChoices: Map<String, String> = emptyMap(),
    @SerialName("quiet_deaf") val quietDeaf: Boolean = true,
    @SerialName("alert_choices") val alertChoices: Map<String, Boolean> = emptyMap(),
    @SerialName("accept_pokes") val acceptPokes: Boolean = true,
    @SerialName("poke_voice") val pokeVoice: Int = 1,
    @SerialName("poke_speech") val pokeSpeech: Boolean = true,
    @SerialName("user_volumes") val userVolumes: Map<String, Float> = emptyMap(),
    val blocked: Map<String, Blocked> = emptyMap(),
    /** Ceux que je ne veux plus ni lire ni entendre, et leur pseudo. Un PC qui ne connaît pas ce réglage le garde intact. */
    @SerialName("shut_out") val shutOut: Map<String, String> = emptyMap(),
    /** La version des conditions d'utilisation que j'ai acceptée. */
    val terms: Int = 0,
    @SerialName("accepted_rules") val acceptedRules: Map<String, String> = emptyMap(),
    @SerialName("lobby_place") val lobbyPlace: Int = 0,
    @SerialName("lobby_light") val lobbyLight: Int = 0,
    val calm: Boolean = false,
    val language: String = "auto",
    @SerialName("sync_devices") val syncDevices: Boolean = false,
    @SerialName("check_updates") val checkUpdates: Boolean = true,
    @SerialName("auto_download_images") val showImages: Boolean = true,
    @SerialName("recent_emojis") val recentEmojis: List<String> = emptyList(),
    @SerialName("last_server") val lastServer: String = "",
    @SerialName("profile_set") val profileSet: Boolean = false,
    val about: String = "",
    val look: Look = Look(),
    @SerialName("look_set") val lookSet: Boolean = false,
    val shape: Int = 0,
    val skin: List<Int> = emptyList(),
    /** Ma chaîne Twitch. Rien : je n'en ai jamais parlé. */
    val twitch: String? = null,
    /** Mon partage : gardé pour mon canal, emportant ses voix, et la mienne même micro coupé. */
    @SerialName("share_to_channel") val shareToChannel: Boolean = false,
    @SerialName("share_voices") val shareVoices: Boolean = true,
    @SerialName("clip_seconds") val clipSeconds: Int = 30,
    @SerialName("stream_voice") val streamVoice: Boolean = true,
    @SerialName("poke_limit") val pokeLimit: Int? = null,
    @SerialName("skin_set") val skinSet: Boolean = false,
    @SerialName("poke_style") val pokeStyle: Int = 0,
    @SerialName("share_hides_sparks") val shareHidesSparks: Boolean = false,
    @SerialName("sparks_off") val sparksOff: Boolean = false,
    @SerialName("sparks_erased") val sparksErased: Boolean = false,
    @SerialName("sparks_receipt") val sparksReceipt: Receipt? = null,
    @SerialName("sparks_gift_seen") val giftSeen: Int = 0,
    @SerialName("sparks_present_seen") val presentSeen: Int = 0,
    @SerialName("sparks_feedback_seen") val feedbackSeen: Long = 0,
    /** Le numéro d'une saison, et le dernier palier annoncé. */
    @SerialName("sparks_season_seen") val seasonSeen: List<Int> = listOf(0, 0),
    @SerialName("sparks_medal_seen") val medalSeen: Int = 0,
    @SerialName("sparks_badges_seen") val badgesSeen: List<Int> = emptyList(),
    /** On peut me chuchoter pendant que je montre mon écran. */
    @SerialName("share_whispers") val shareWhispers: Boolean = true,
    @SerialName("sparks_hidden") val sparksHidden: List<String> = emptyList(),
    @SerialName("backed_up") val backedUp: Boolean = false,
    /** Mon code de secours. Vide : je n'en ai pas. */
    val rescue: String = "",
    /** Mes tenues, et mes objets favoris : leur famille et leur numéro. */
    val outfits: List<Attire> = emptyList(),
    val favorites: List<List<Int>> = emptyList(),
    /** Le dernier jour où une envie m'a été annoncée dans la vitrine. */
    /** Le code d'un ami ou d'un créateur, tapé au premier lancement, tant que le registre n'a pas répondu. */
    @SerialName("sponsor_code") val sponsorCode: String = "",
    @SerialName("sparks_shop_seen") val shopSeen: Long = 0,
    /** Les serveurs que j'administre, vus en y étant. */
    @SerialName("admin_of") val adminOf: List<String> = emptyList(),
    /** Ce que j'ai réussi et que le registre n'a peut-être pas encore payé, avec son jour. */
    val deeds: Map<String, Long> = emptyMap(),
    /** J'ai demandé un serveur à Zogmate, et la réponse n'est pas réglée. */
    @SerialName("offer_asked") val offerAsked: Boolean = false,
    /** Le volume du partage de chacun, et celui à rendre à ceux que j'ai coupés d'un toucher. */
    @SerialName("share_volumes") val shareVolumes: Map<String, Float> = emptyMap(),
    @SerialName("muted_shares") val mutedShares: Map<String, Float> = emptyMap(),
    /** Combien de jours je garde mes messages privés, par conversation : la date du choix, puis les jours. */
    val kept: Map<String, List<Long>> = emptyMap(),
    @SerialName("camera_look") val cameraLook: Lens = Lens(),
    /** Quand le rappel de sauvegarde s'est montré, en secondes. */
    @SerialName("backup_told") val backupTold: Long = 0,
)

data class Me(val tag: String = "", val code: String = "", val identity: String = "", val version: String = "")

/** Où en est la connexion. */
enum class Phase { Off, Connecting, Online, Waiting }

/** Ce que mon téléphone montre aux autres. */
enum class Show { Screen, Front, Back }

/** Une coupure : on retente seul, de moins en moins souvent. */
data class Retry(val attempt: Int, val since: Long, val at: Long, val channel: String?)

data class Voices(
    val speaking: Set<Long> = emptySet(),
    val whisperers: Set<Long> = emptySet(),
    val me: Boolean = false,
    val whispering: Boolean = false,
)

data class Transfer(val id: String, val name: String, val done: Long, val total: Long, val upload: Boolean)

/** `gains` : des Sparks reçus, et pourquoi. */
data class Toast(val id: Long, val text: String, val error: Boolean, val action: Pair<String, () -> Unit>? = null, val gains: List<Pair<Int, String>> = emptyList())

/** Un ami qui m'appelle. */
data class Caller(val identity: String, val name: String)

/** Le serveur quitté pour un appel : on y retourne en raccrochant. */
data class Back(val address: String, val name: String, val channel: String?)

/** Un serveur que je regarde sans y être, et pourquoi on n'en voit rien. */
data class Peek(val address: String, val name: String, val seen: com.zogmate.model.Glance? = null, val problem: String = "")

/** Ce que je veux faire en arrivant sur ce serveur : entrer dans un canal, ou ouvrir ses réglages. */
data class Landing(val address: String, val channel: Long? = null, val textOnly: Boolean = false, val setup: Boolean = false)

/** Une question posée par-dessus l'écran. */
sealed interface Ask {
    data class ChannelKey(val channel: Long, val read: Boolean, val wrong: Boolean) : Ask
    data class ServerKey(val address: String, val wrong: Boolean) : Ask

    /** Ce serveur n'est plus celui que je connaissais. */
    data class Changed(val address: String) : Ask
    data class Join(val address: String, val name: String) : Ask
    /** Un lien demande d'ouvrir ici le compte d'un autre appareil. */
    data class Link(val code: String) : Ask
    /** Un PC dont je viens de scanner le QR code demande mon compte. */
    data class Pc(val link: String) : Ask
    data class Release(val version: String, val url: String) : Ask
}

data class State(
    val ready: Boolean = false,
    /** Ce que garde la cloche, la plus récente d'abord, et si sa liste est ouverte. */
    val notes: List<Note> = emptyList(),
    val belling: Boolean = false,
    /** La page où une nouvelle m'emmène. */
    val leading: Go? = null,
    val failure: String = "",
    /** Mon compte est en route vers un PC. */
    val giving: Boolean = false,
    val me: Me = Me(),
    val account: Account = Account(),
    val phase: Phase = Phase.Off,
    val address: String = "",
    val retry: Retry? = null,
    val server: Server? = null,
    /** Pourquoi je ne suis plus connecté. */
    val ended: String = "",
    /** La discussion affichée. */
    val chat: String? = null,
    val micCut: Boolean = false,
    val soundCut: Boolean = false,
    val whisperTo: Long? = null,
    /** Le partage que je regarde. */
    val watching: Long? = null,
    /** Les autres partages posés à côté, trois au plus. */
    val beside: List<Long> = emptyList(),
    val showing: Show? = null,
    /** Les réglages du serveur, tels qu'il les a donnés. */
    val setup: JsonObject? = null,
    /** Les jeux de ce serveur, et la partie que j'ai sous les yeux. */
    val play: com.zogmate.game.Play = com.zogmate.game.Play(),
    /** L'adresse de mon salon d'appel, quand il est ouvert. */
    val lounge: String = "",
    val caller: Caller? = null,
    /** Les amis que j'appelle ; vrai quand leur téléphone sonne. */
    val dials: Map<String, Boolean> = emptyMap(),
    /** L'heure où quelqu'un a décroché. */
    val callSince: Long = 0,
    /** L'écran d'appel est réduit. */
    val lowered: Boolean = false,
    /** L'écran du vocal est ouvert, par-dessus les canaux. */
    val raised: Boolean = false,
    /** L'heure où je suis entré dans ce canal. */
    val vocalSince: Long = 0,
    val back: Back? = null,
    /** L'app tient dans un coin de l'écran, par-dessus une autre. */
    val small: Boolean = false,
    /** Le micro n'a pas pu s'ouvrir. */
    val noMic: Boolean = false,
    val transfers: List<Transfer> = emptyList(),
    val toasts: List<Toast> = emptyList(),
    val ask: Ask? = null,
    val downloaded: Map<String, String> = emptyMap(),
    val sparks: Sparks = Sparks(),
    val offer: Offer = Offer(),
    val peek: Peek? = null,
    /** Mon code de secours, quand un autre de mes appareils l'a changé ou supprimé : il ne vaut plus rien. */
    val spoiled: String = "",
    /** Les réglages du serveur s'ouvrent dès qu'il s'est décrit. */
    val desk: Boolean = false,
) {
    /** Je suis dans un appel entre amis, pas sur un serveur. */
    val inCall get() = phase != Phase.Off && isCall(address)
    /** Mon canal vocal est à l'écran, comme un appel. */
    val inVocal get() = raised && phase != Phase.Off && !inCall && server != null && chat == null && watching == null
    fun isCall(place: String) = place.startsWith("appel:") || (lounge.isNotEmpty() && place == lounge)
    val online get() = phase == Phase.Online && server != null
}

/** Dans `Nom#CODE`, seul le code compte : le nom change avec le serveur. */
fun sameServer(a: String, b: String): Boolean = a.trim() == b.trim() || (codeIn(a) != null && codeIn(a) == codeIn(b))

private val IP = Regex("(?:\\d{1,3}\\.){3}\\d{1,3}(?::\\d{1,5})?|\\[[0-9a-fA-F:.]+](?::\\d{1,5})?|[0-9a-fA-F]{0,4}(?::[0-9a-fA-F]{0,4}){2,7}")
private val DOMAIN = Regex("(?:[\\p{L}\\p{N}-]+\\.)+[\\p{L}\\p{N}-]*\\p{L}[\\p{L}\\p{N}-]*(?::\\d{1,5})?")

/**
 * L'adresse du serveur dans un lien de site collé à sa place : des messageries ajoutent « http:// » devant un nom de
 * domaine, et Steam fait passer les liens par une page à lui. Rien : ce n'est pas un lien seul. Comme `address_in_link`.
 */
fun addressInLink(pasted: String): String? {
    val (rest) = Regex("^https?://(\\S+)$", RegexOption.IGNORE_CASE).find(pasted.trim())?.destructured ?: return null
    val host = rest.takeWhile { it !in "/?#" }
    val tail = rest.drop(host.length)
    // « exemple.fr@ailleurs.fr » mène ailleurs qu'il n'en a l'air. « Nom#CODE » se lit déjà très bien tel quel.
    if (host.isEmpty() || '@' in host || tail.startsWith('#')) return null
    fun param(name: String): String? {
        val raw = tail.substringAfter('?', "").substringBefore('#').split('&').find { it.startsWith("$name=") }?.substringAfter('=') ?: return null
        if (Regex("%(?![0-9a-fA-F]{2})").containsMatchIn(raw)) return null
        return android.net.Uri.decode(raw).ifEmpty { null }
    }
    val site = host.lowercase().removePrefix("www.")
    val inside = when {
        site == "steamcommunity.com" && tail.startsWith("/linkfilter") -> param("u") ?: param("url")
        site == "app.zogmate.com" -> param("s")
        else -> return host
    } ?: return null
    return addressInLink(inside) ?: inside
}

/** L'adresse dans ce que quelqu'un a collé : un lien d'invitation, ou des mots autour. */
fun addressIn(text: String): String {
    val t = text.trim()
    addressInLink(t)?.let { return it }
    Regex("https://app\\.zogmate\\.com/\\S*[?&#]s=([^&\\s]+)").find(t)?.let { return android.net.Uri.decode(it.groupValues[1]) }
    Regex("zogmate://(\\S+)").find(t)?.let { return android.net.Uri.decode(it.groupValues[1]).substringBefore("/m/").trimEnd('/') }
    Regex("[^\\s«»\"]+#[0-9A-Za-z-]{8,14}").find(t)?.let { return it.value }
    // Une invitation entière, sans nom publié : une IP, sinon le dernier nom de domaine. Celui du serveur, cité avant, peut aussi en avoir l'air.
    val words = t.split(Regex("\\s+")).map { it.trim(' ', '«', '»', '"', '\'', '“', '”', '(', ')', '<', '>', ',', ';', '.', '!', '/') }
    words.find { IP.matches(it) }?.let { return it }
    words.findLast { DOMAIN.matches(it) }?.let { return it }
    return t.trim('/', '"', '«', '»', ' ', '.')
}

fun shownName(b: Bookmark) = b.name.ifBlank { b.address.substringBefore('#') }

fun JsonElement?.said(): String = text()?.let { com.zogmate.model.td(it).replaceFirstChar { c -> c.uppercase() } } ?: ""
