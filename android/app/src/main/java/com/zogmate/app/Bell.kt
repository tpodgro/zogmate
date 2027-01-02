package com.zogmate.app

import com.zogmate.model.Effect
import com.zogmate.model.tr

/** Où mène une nouvelle. */
sealed interface Go {
    data class Chat(val key: String) : Go
    data object Game : Go
    data object Friends : Go
    data object Sparks : Go
    data object Backup : Go

    /** Ne vaut que sur le serveur d'où vient la nouvelle. */
    val here get() = this is Chat || this == Game
}

/** Une nouvelle gardée par la cloche. */
data class Note(
    val id: Long = 0,
    /** L'évènement et de qui il parle ; rien pour un simple message, ou une fois parti du serveur. */
    val kind: String = "",
    val who: String = "",
    val text: String,
    val error: Boolean = false,
    val go: Go? = null,
    /** L'adresse du serveur, et son nom. */
    val place: Pair<String, String>? = null,
    val message: Long = 0,
    /** Quand, en secondes depuis 1970. */
    val at: Long = seconds(),
    /** Combien de fois de suite. */
    val times: Int = 1,
    val seen: Boolean = false,
    /** Pas encore vue quand la liste s'est ouverte : elle y reste marquée. */
    val fresh: Boolean = false,
    /** Enlevée de la cloche : elle n'est plus que dans l'historique. */
    val away: Boolean = false,
    /** Les Sparks gagnés, réunis tant que je ne les ai pas vus. */
    val gains: List<Pair<Int, String>> = emptyList(),
) {
    val game get() = kind.startsWith("game")

    /** La même chose s'est-elle déjà produite ? Une seule ligne suffit alors. */
    fun repeats(old: Note) = kind == old.kind && who == old.who && place == old.place && (text == old.text || (kind.isNotEmpty() && who.isNotEmpty()))
}

/** Au-delà, les plus anciennes déjà vues s'en vont. */
private const val MOST = 100

/** Ce qui s'adresse à moi : la cloche le garde même si sa notification est coupée. */
private val TO_ME = setOf("private", "mention", "poke", "request", "missed", "gift", "gamenew", "gameturn", "gamedraw", "micblocked", "micfreed")

/** Le titre dit qui, et le texte seulement quoi. */
private val TITLED = setOf("private", "message", "mention", "poke", "gift")

/** `open` : la liste est sous mes yeux. */
fun List<Note>.with(new: Note, open: Boolean): List<Note> {
    val old = find { !it.seen && new.repeats(it) }
    var n = if (old != null) new.copy(times = old.times + 1, seen = false) else new
    if (open) n = n.copy(fresh = !n.seen, seen = true)
    // Déjà vue, elle laisse sa place dans la cloche et reste dans l'historique, sauf si elle disait la même chose.
    val rest = filterNot { it === old || (new.repeats(it) && it.text == new.text) }.map { if (new.repeats(it)) it.copy(away = true) else it }
    val all = (listOf(n) + rest).toMutableList()
    while (all.size > MOST) all.removeAt(all.indexOfLast { it.seen && !it.fresh }.takeIf { it >= 0 } ?: all.lastIndex)
    return all
}

/**
 * Le centre de notifications : la cloche garde ce qui s'est annoncé, pour retrouver ce à côté de
 * quoi on est passé. Rien n'est écrit sur le téléphone. Comme `gui/bell.rs`.
 */
class Bell(private val store: Store, private val set: ((State) -> State) -> Unit) {
    private var count = 0L
    private val now get() = store.now
    private fun notes(change: (List<Note>) -> List<Note>) = set { it.copy(notes = change(it.notes)) }
    private fun place() = now.server?.let { now.address to it.name.ifEmpty { now.address.substringBefore('#') } }
    private fun add(n: Note) = set { it.copy(notes = it.notes.with(n.copy(id = ++count), it.belling)) }

    /** Ce qui est fréquent n'allume la cloche que si je n'étais pas là. */
    fun alert(e: Effect.Alert, wanted: Boolean) {
        val mine = e.kind in TO_ME
        if (!mine && !wanted) return
        val go = when {
            e.about == "jeu" -> Go.Game
            e.kind == "gift" -> Go.Sparks
            e.kind == "request" || e.kind == "accepted" || e.kind == "missed" -> Go.Friends
            else -> e.chat?.let(Go::Chat)
        }
        val text = if (e.kind !in TITLED) e.text else if (e.text.isEmpty()) e.title else if (e.kind == "mention" && e.message == 0L) "${e.title} ${e.text}" else "${e.title.trimEnd(' ', '!')} : ${e.text}"
        add(Note(kind = e.kind, who = e.about, text = text, go = go, place = place().takeIf { go?.here != false }, message = e.message, seen = !mine && store.shell.visible))
    }

    fun error(text: String, go: Go? = null) = add(Note(text = text, error = true, go = go, seen = store.shell.visible && go == null))

    fun gains(new: List<Pair<Int, String>>) {
        val old = now.notes.find { it.gains.isNotEmpty() && !it.seen }
        val all = (old?.gains.orEmpty() + new).groupBy { it.second }.map { (why, of) -> of.sumOf { it.first } to why }
        if (old != null) notes { it - old }
        add(Note(text = tr("+{} Sparks : {}", all.sumOf { it.first }, all.joinToString(", ") { it.second }), go = Go.Sparks, gains = all, seen = store.shell.visible && old == null))
    }

    fun see(which: (Note) -> Boolean) {
        if (now.notes.any { !it.seen && which(it) }) notes { all -> all.map { if (which(it)) it.copy(seen = true) else it } }
    }

    /** Ce qu'elles annonçaient n'est plus vrai. */
    fun drop(stale: (Note) -> Boolean) {
        if (now.notes.any(stale)) notes { it.filterNot(stale) }
    }

    fun gone(messages: Set<Long>) = drop { it.message != 0L && it.message in messages && it.place?.first == now.address }

    /** La liste s'ouvre ou se ferme : tout ce qu'elle montre est vu. */
    fun show(on: Boolean) = set { s ->
        if (on == s.belling) s else s.copy(belling = on, notes = s.notes.map { it.copy(fresh = on && !it.seen, seen = it.seen || on) })
    }

    /** Enlève celles-ci de la cloche, sans toucher à l'historique. */
    fun putAway(which: (Note) -> Boolean = { true }) = notes { all -> all.map { if (which(it)) it.copy(seen = true, away = true) else it } }

    /** Enlève celle-ci de l'historique aussi. */
    fun forget(id: Long) = drop { it.id == id }
    fun clear() = notes { emptyList() }

    /**
     * Je quitte ce serveur : les numéros des gens et des parties y changent. Un message dans un canal
     * garde le sien. Un message éphémère, dont je ne saurai plus la fin, s'en va tout de suite.
     */
    fun leave() {
        val s = now.server ?: return
        val address = now.address
        if (now.notes.none { it.place?.first == address }) return
        notes { all ->
            all.filterNot { it.place?.first == address && (it.game || (s.marks[it.message]?.until ?: 0) > 0) }.map { n ->
                if (n.place?.first != address) n
                else n.copy(kind = "", who = "", go = n.go.takeUnless { it is Go.Chat && it.key.startsWith("d") })
            }
        }
    }

    /** Où cette nouvelle mène encore, d'ici. */
    fun way(n: Note): Go? = n.go?.takeIf { !it.here || (now.online && n.place?.first == now.address) }
}
