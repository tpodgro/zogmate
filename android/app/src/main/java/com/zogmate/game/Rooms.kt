package com.zogmate.game

import com.zogmate.model.tr

/** Les salles de poker, dans l'ordre du protocole (49). La première a ses images sans nom. */
val ROOMS = listOf("", "plage", "toit", "station", "coffre")

/** Une salle que cette version ne connaît pas encore ressemble au salon. */
fun roomName(n: Int) = when (n) {
    1 -> tr("La plage")
    2 -> tr("Le toit")
    3 -> tr("La station")
    4 -> tr("Le coffre-fort")
    else -> tr("Le salon")
}

/** `roomImage("salle", 1, "mini")` : « salle-plage-mini ». */
fun roomImage(what: String, n: Int, end: String) = listOf(what, ROOMS.getOrElse(n) { "" }, end).filter { it.isNotEmpty() }.joinToString("-")

/** Combien de spectateurs trouvent place dans la salle, des deux côtés. */
private const val BENCH = 12

/** Qui était assis ne bouge pas ; les autres prennent la première place libre. */
fun settleBench(bench: MutableList<Long?>, all: List<Long>) {
    while (bench.size > BENCH) bench.removeAt(bench.lastIndex)
    for (i in bench.indices) if (bench[i] !in all) bench[i] = null
    for (id in all) if (id !in bench) {
        val free = bench.indexOf(null)
        if (free < 0) bench.add(id) else bench[free] = id
    }
}
