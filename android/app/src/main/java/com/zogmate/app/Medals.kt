package com.zogmate.app

import android.content.Context
import com.zogmate.core.json
import com.zogmate.model.Owned
import com.zogmate.model.tr
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.util.Calendar
import java.util.TimeZone

/** Un badge ; `n` : son numéro, qui ne change jamais. `months` : l'attente de ceux de l'ancienneté, zéro pour une semaine. */
@Serializable
data class Medal(val n: Int, @SerialName("nom") val name: String, @SerialName("but") val goal: String, @SerialName("mois") val months: Int? = null)

@Serializable
data class MedalFamily(val id: String, @SerialName("nom") val name: String, @SerialName("badges") val medals: List<Medal>)

/** L'ancienneté : « Membre depuis 2 ans », et tous les badges. Mêmes règles que `seniority.rs` et `badges.rs`. */
object Medals {
    /** Le badge des premiers, que la preuve donne à part. */
    private const val ALPHA = 54

    /** Badges montrés sur une carte. */
    const val SHOWN = 6
    private val ORDER = listOf("special", "anciennete", "contributeur", "joueur", "quetes", "vocal", "bande", "garde-robe", "scene", "arrivee")

    var families = emptyList<MedalFamily>()
        private set
    private val ages get() = families.firstOrNull()?.medals.orEmpty()

    fun load(context: Context) {
        if (families.isEmpty()) families = json.decodeFromString(context.assets.open("badges.json").bufferedReader().use { it.readText() })
    }

    fun find(n: Int) = families.firstNotNullOfOrNull { f -> f.medals.find { it.n == n } }

    /** Tous les badges de quelqu'un, le plus parlant d'abord : le dernier de chaque famille, puis l'avant-dernier... */
    fun of(owned: Owned, now: Long = today()): List<Int> {
        val aged = earned(owned.since, now)
        val rows = ORDER.map { id ->
            families.find { it.id == id }?.medals.orEmpty().filter { if (it.months != null) it.n <= aged else if (it.n == ALPHA) owned.alpha else it.n in owned.badges }.map { it.n }.reversed()
        }
        return (0 until (rows.maxOfOrNull { it.size } ?: 0)).flatMap { rank -> rows.mapNotNull { it.getOrNull(rank) } }
    }

    /** Ceux de sa carte : tous s'ils tiennent, sinon ceux que la personne a choisis. */
    fun card(owned: Owned, now: Long = today()): List<Int> {
        val all = of(owned, now)
        return if (all.size <= SHOWN) all else owned.shown.filter { it in all }.ifEmpty { all }.take(SHOWN)
    }

    /** Le prochain badge de l'ancienneté. */
    fun next(since: Long) = ages.getOrNull(earned(since))

    /** Les jours sont comptés depuis 1970 (UTC). */
    private fun date(day: Long): Calendar = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply { timeInMillis = day * 86_400_000 }
    private fun Calendar.day() = Math.floorDiv(timeInMillis, 86_400_000L)
    private fun today() = System.currentTimeMillis() / 86_400_000

    /** Le 31, plus un mois : le dernier jour du mois suivant. */
    private fun after(since: Long, months: Int) = date(since).apply { add(Calendar.MONTH, months) }.day()

    fun reached(m: Medal, since: Long) = (m.months ?: 0).let { if (it == 0) since + 7 else after(since, it) }
    fun earned(since: Long?, now: Long = today()) = if (since == null) 0 else ages.takeWhile { reached(it, since) <= now }.size

    fun member(since: Long, now: Long = today()): String {
        val days = now - since
        val (a, b) = date(since) to date(now)
        var months = (b[Calendar.YEAR] - a[Calendar.YEAR]) * 12 + b[Calendar.MONTH] - a[Calendar.MONTH]
        // Le mois en cours ne compte qu'une fois son jour atteint.
        if (months > 0 && after(since, months) > now) months--
        return when {
            days <= 0 -> tr("Membre depuis aujourd'hui")
            days == 1L -> tr("Membre depuis 1 jour")
            months <= 0 -> tr("Membre depuis {} jours", days)
            months == 1 -> tr("Membre depuis 1 mois")
            months < 12 -> tr("Membre depuis {} mois", months)
            months < 24 -> tr("Membre depuis 1 an")
            else -> tr("Membre depuis {} ans", months / 12)
        }
    }

    /** « 24 décembre 2026 ». */
    fun written(day: Long): String = java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG, if (com.zogmate.model.Lang.english) java.util.Locale.UK else java.util.Locale.FRANCE).apply { timeZone = TimeZone.getTimeZone("UTC") }
        .format(java.util.Date(day * 86_400_000))
}
