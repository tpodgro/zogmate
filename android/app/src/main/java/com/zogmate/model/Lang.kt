package com.zogmate.model

import java.util.Locale

/**
 * Les textes s'écrivent en français dans le code, comme dans l'application Windows et
 * le client web. L'anglais vient d'une table, vérifiée par un essai.
 */
object Lang {
    @Volatile
    var english: Boolean = false

    /** `auto`, `fr` ou `en`. */
    fun choose(language: String) {
        english = when (language) {
            "fr" -> false
            "en" -> true
            else -> Locale.getDefault().language != "fr"
        }
    }
}

fun tr(text: String): String = if (Lang.english) ENGLISH[text] ?: text else text

/** Avec des morceaux à placer, dans l'ordre : `{}`. */
fun tr(text: String, vararg parts: Any?): String {
    val pieces = tr(text).split("{}")
    return buildString {
        pieces.forEachIndexed { i, p ->
            append(p)
            if (i < pieces.lastIndex) append(parts.getOrNull(i) ?: "")
        }
    }
}

private val exact by lazy { SERVER_ENGLISH.filter { "{}" !in it.first }.toMap() }
private val shaped by lazy {
    SERVER_ENGLISH.filter { "{}" in it.first }.sortedByDescending { it.first.length }.map { (fr, en) ->
        Regex(fr.split("{}").joinToString("(.*?)") { Regex.escape(it) }, RegexOption.DOT_MATCHES_ALL) to en
    }
}

/** Un texte écrit par le serveur ou le cœur : exact, ou autour de ce qui change. */
fun td(text: String): String {
    if (!Lang.english || text.isEmpty()) return text
    (exact[text] ?: ENGLISH[text])?.let { return it }
    for ((shape, english) in shaped) {
        val parts = shape.matchEntire(text)?.groupValues?.drop(1) ?: continue
        val pieces = english.split("{}")
        return pieces.withIndex().joinToString("") { (i, p) -> p + if (i < pieces.lastIndex) exact[parts.getOrElse(i) { "" }] ?: parts.getOrElse(i) { "" } else "" }
    }
    return text
}
