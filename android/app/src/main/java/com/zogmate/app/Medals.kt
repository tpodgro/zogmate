package com.zogmate.app

import android.content.Context
import com.zogmate.core.json
import com.zogmate.model.tr
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.util.Calendar
import java.util.TimeZone

/** Un badge d'ancienneté ; `months` à zéro : une semaine d'attente. */
@Serializable
data class Medal(
    @SerialName("nom") val name: String, @SerialName("mois") val months: Int, @SerialName("clair") val light: String,
    @SerialName("sombre") val dark: String, @SerialName("carres") val squares: Int,
) {
    fun wait() = when (months) {
        0 -> tr("Une semaine")
        1 -> tr("1 mois")
        in 2..11 -> tr("{} mois", months)
        12 -> tr("1 an")
        else -> tr("{} ans", months / 12)
    }
}

/** L'ancienneté : « Membre depuis 2 ans », et les badges qu'elle débloque. Mêmes règles que `seniority.rs`. */
object Medals {
    var all = emptyList<Medal>()
        private set

    fun load(context: Context) {
        if (all.isEmpty()) all = json.decodeFromString(context.assets.open("badges.json").bufferedReader().use { it.readText() })
    }

    /** Les jours sont comptés depuis 1970 (UTC). */
    private fun date(day: Long): Calendar = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply { timeInMillis = day * 86_400_000 }
    private fun Calendar.day() = Math.floorDiv(timeInMillis, 86_400_000L)
    private fun today() = System.currentTimeMillis() / 86_400_000

    /** Le 31, plus un mois : le dernier jour du mois suivant. */
    private fun after(since: Long, months: Int) = date(since).apply { add(Calendar.MONTH, months) }.day()

    fun reached(m: Medal, since: Long) = if (m.months == 0) since + 7 else after(since, m.months)
    fun earned(since: Long, now: Long = today()) = all.takeWhile { reached(it, since) <= now }.size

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
