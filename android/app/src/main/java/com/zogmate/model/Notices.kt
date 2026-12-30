package com.zogmate.model

import com.zogmate.app.Account

/** Comment une nouvelle se fait entendre, avec les mots du compte partagé. */
const val BY_VOICE = "voice"
const val BY_SOUND = "sound"
const val UNHEARD = "off"

/** Sans parole : aucune voix ne sait les dire. */
private val WORDLESS = setOf("whisper", "gift")
private val SILENT = setOf("shareend", "live", "accepted", "gamefound", "gameover")

/** Restent un son quand le reste passe à la voix. */
private val BRIEF = setOf("message", "private", "mention", "poke", "ring", "error")

fun canSpeak(sound: String) = sound !in WORDLESS

/** Tous les sons, rangés comme on les cherche. */
/** Les ensembles de sons, dans l'ordre où ils se proposent (`chimes.rs`). Le premier s'entend sans avoir choisi. */
val SOUND_SETS = listOf("zogmate", "bruitages", "doux", "cristal", "arcade", "classique")

fun soundSetName(id: String) = when (id) {
    "bruitages" -> tr("Bruitages")
    "doux" -> tr("Doux")
    "cristal" -> tr("Cristal")
    "arcade" -> tr("Arcade")
    "classique" -> tr("Classique")
    else -> "Zogmate"
}

/** L'ensemble d'où vient ce son. */
fun Account.soundSet(sound: String) = (soundChoices[sound] ?: soundSet).takeIf { it in SOUND_SETS } ?: SOUND_SETS[0]

/** L'ensemble de tous les sons, ou rien si je les mélange. */
fun Account.commonSet() = SOUNDS.map(::soundSet).distinct().singleOrNull()

fun notices(): List<Pair<String, List<Pair<String, String>>>> = listOf(
    tr("Dans mon canal") to listOf(
        "join" to tr("Quelqu'un arrive"), "leave" to tr("Quelqu'un s'en va"), "share" to tr("Partage d'écran"),
        "shareend" to tr("Fin d'un partage d'écran"), "live" to tr("Direct sur Twitch"),
    ),
    tr("Amis") to listOf("request" to tr("Demande d'ami"), "accepted" to tr("Demande d'ami acceptée"), "gift" to tr("Objet offert")),
    tr("Messages et pokes") to listOf(
        "message" to tr("Nouveau message"), "private" to tr("Message privé"), "mention" to tr("On me mentionne"),
        "whisper" to tr("On me chuchote"), "whisperfailed" to tr("Chuchotement impossible"), "poke" to tr("Poke"),
    ),
    tr("Appels") to listOf("ring" to tr("Appel"), "missed" to tr("Appel manqué"), "callend" to tr("Fin d'un appel")),
    tr("Jeux") to listOf(
        "gamenew" to tr("On propose une partie"), "gameturn" to tr("À moi de jouer"), "gamedraw" to tr("À moi de dessiner"),
        "gamefound" to tr("Mot trouvé"), "gameover" to tr("Fin de la partie"),
    ),
    tr("Mon micro et mon son") to listOf(
        "mute" to tr("Micro coupé"), "unmute" to tr("Micro ouvert"), "deafen" to tr("Son coupé"), "undeafen" to tr("Son remis"),
        "micblocked" to tr("Un modérateur bloque mon micro"), "micfreed" to tr("Un modérateur débloque mon micro"),
    ),
    tr("Ma connexion") to listOf(
        "connect" to tr("Connexion"), "disconnect" to tr("Déconnexion"), "moved" to tr("Changement de canal"),
        "lost" to tr("Connexion perdue"), "back" to tr("Connexion rétablie"), "kicked" to tr("Expulsion"), "error" to tr("Erreur"),
    ),
)

val SOUNDS: List<String> by lazy { notices().flatMap { g -> g.second.map { it.first } } }

/** Voix, son ou rien : mon choix, sinon ce que l'app conseille, comme sur Windows. */
fun Account.notice(sound: String): String {
    notices[sound]?.let { return if (it == BY_VOICE && !canSpeak(sound)) BY_SOUND else it }
    val on = when (sound) {
        "join", "leave" -> soundPresence
        "message", "private", "mention" -> soundMessages
        else -> sound !in SILENT
    }
    return if (!on) UNHEARD else if (soundVoice && canSpeak(sound) && sound !in BRIEF) BY_VOICE else BY_SOUND
}

fun Account.allNotices(): Map<String, String> = SOUNDS.associateWith(::notice)

/** La façon commune à tout ce qui s'entend. Rien : il y a un peu des deux. */
fun Account.commonNotice(): String? = SOUNDS.filter(::canSpeak).map(::notice).filter { it != UNHEARD }.distinct().singleOrNull()

/** Tout ce qui s'entend passe à la voix, ou au son ; le reste demeure coupé. */
fun Account.noticesBy(way: String): Map<String, String> = allNotices().mapValues { if (it.value == UNHEARD) UNHEARD else way }

/** Les traitements de ma voix réglés d'un coup. */
enum class Voicing { Auto, Natural, Noisy, Custom }

private data class Treatment(val denoise: Boolean, val auto: Boolean, val level: Int, val typing: Boolean, val clarity: Boolean, val echo: Boolean, val lowCut: Boolean, val bass: Int, val treble: Int)

private fun Voicing.treatment() = (this != Voicing.Natural).let { Treatment(it, this == Voicing.Auto, 100, it, it, true, true, 0, 0) }

val Account.eased get() = denoiseAuto ?: (denoiseLevel == 100)

val Account.voicing: Voicing
    get() {
        val now = Treatment(denoise, eased, denoiseLevel, typing, clarity, echo, lowCut, bass, treble)
        fun Treatment.plain() = if (denoise) this else copy(auto = false, level = 0)
        return listOf(Voicing.Auto, Voicing.Natural, Voicing.Noisy).find { it.treatment().plain() == now.plain() } ?: Voicing.Custom
    }

/** Ce qu'il faut changer au compte pour parler ainsi. */
fun Voicing.changes(): Map<String, Any> = treatment().run {
    mapOf(
        "denoise" to denoise, "denoise_level" to level, "denoise_auto" to auto, "typing" to typing, "clarity" to clarity,
        "echo" to echo, "low_cut" to lowCut, "bass" to bass, "treble" to treble,
    )
}
