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
