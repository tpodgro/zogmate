package com.zogmate.ui

import com.zogmate.model.Lang
import com.zogmate.model.tr
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

private val locale: Locale get() = if (Lang.english) (Locale.getDefault().takeIf { it.language == "en" } ?: Locale.UK) else Locale.FRANCE
private fun at(seconds: Long): ZonedDateTime = Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault())

fun hour(seconds: Long): String = at(seconds).format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale))
fun dayOf(seconds: Long): LocalDate = at(seconds).toLocalDate()

fun day(date: LocalDate): String = when (date) {
    LocalDate.now() -> tr("Aujourd'hui")
    LocalDate.now().minusDays(1) -> tr("Hier")
    else -> date.format(DateTimeFormatter.ofPattern(if (date.year == LocalDate.now().year) "EEEE d MMMM" else "d MMMM yyyy", locale))
        .replaceFirstChar { it.uppercase() }
}

fun moment(seconds: Long): String = "${day(dayOf(seconds))} ${hour(seconds)}"

fun span(s: Long): String = when {
    s < 60 -> tr("{} s", s)
    s < 3600 -> tr("{} min", (s + 59) / 60)
    s < 86400 -> tr("{} h", (s + 3599) / 3600)
    else -> tr("{} j", (s + 86399) / 86400)
}

fun ago(seconds: Long): String {
    val s = System.currentTimeMillis() / 1000 - seconds
    return if (seconds == 0L) "" else if (s < 60) tr("à l'instant") else tr("il y a {}", span(s - s % (if (s < 3600) 60 else if (s < 86400) 3600 else 86400)))
}

fun size(bytes: Long): String = when {
    bytes < 1024 -> tr("{} o", bytes)
    bytes < 1024 * 1024 -> tr("{} Ko", bytes / 1024)
    else -> tr("{} Mo", "%.1f".format(locale, bytes / 1048576.0))
}
