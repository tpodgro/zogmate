package com.zogmate.game

import com.zogmate.flame.P
import com.zogmate.flame.clamp
import kotlin.math.PI
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max

private const val MY_STEPS = 0.55
private const val THEIR_STEPS = 0.4
private const val STEP_EARS = 8.0

private fun fades(d: Double, near: Double, away: Double) = clamp(1 - (d - near) / (away - near))

/**
 * Ce qu'on entend de la nuit sans que rien ne se passe à la table : le vent, le feu, la pièce où
 * l'on est, et les pas de ceux qu'on voit. Comme `gui/murmur.rs`.
 */
class Murmur(private val games: Dealer) {
    private val steps = HashMap<Int, Int>()
    private var breath = 0L
    private var storm = 0L
    private var said: Map<String, Float>? = null

    /** `secs` : les mêmes secondes que le dessin, un pas s'entend quand il touche le sol. */
    fun tick(p: Play, t: Table, secs: Double) {
        val v = t.night
        val night = games.night
        if (p.paused) return beds(mapOf("nuit" to 0.5))
        if (v == null) return beds(mapOf("nuit" to 0.6, "feu" to 0.7))
        val chart = night.chart
        val at = night.at.takeIf { t.me != null }
        val out = fond(v, chart, at, v.gone(t.me))
        if (night.pours && night.doing != null) out["remplit"] = 1.0
        beds(out)
        if (v.phase != NightPhase.Night) return
        countDown(v, t.me, p.age())
        if (t.me != null && chart != null) walks(v, chart, t.me, secs)
    }

    fun hush() = beds(emptyMap())

    private fun beds(wanted: Map<String, Double>) {
        val next = wanted.mapValues { Math.round(it.value * 50) / 50f }.filterValues { it > 0 }
        if (next == said) return
        said = next
        games.beds(next)
    }

    /** Les fonds de cette vue. `at` : où je suis ; personne, je regarde de haut. */
    private fun fond(v: NightView, chart: Chart?, at: P?, ghost: Boolean): HashMap<String, Double> {
        when (v.phase) {
            NightPhase.Roles -> return hashMapOf("nuit" to 1.0, "feu" to 0.5)
            NightPhase.Meeting, NightPhase.Verdict -> return hashMapOf("reunion" to 0.8, "feu" to 0.6)
            NightPhase.Over -> return hashMapOf("nuit" to 0.5, "feu" to 0.9)
            else -> Unit
        }
        val out = HashMap<String, Double>()
        if (chart == null) return out
        // Le feu grandit avec les corvées.
        val near = at?.let { fades(apart(it, chart.fire), 2.0, 13.0) } ?: 0.5
        out["feu"] = near * near * (0.65 + 0.35 * v.done / max(1, v.total))
        if (at != null) for (r in chart.rooms) if (r.bed.isNotEmpty()) {
            val d = fades(hypot(max(max(r.x - at.x, at.x - r.x - r.w), 0.0), max(max(r.y - at.y, at.y - r.y - r.h), 0.0)), 0.0, 4.0)
            out[r.bed] = max(out[r.bed] ?: 0.0, d * d)
        }
        when (v.trouble) {
            "Storm" -> out["tempete_fond"] = 1.0
            "Gust" -> { out["bourrasque_fond"] = 1.0; out["nuit"] = 0.4 }
            else -> out["nuit"] = 1.0
        }
        // Éteint, ou caché dans un conduit, le monde s'éloigne.
        val part = if (ghost) 0.45 else if (v.flue != null) 0.4 else 1.0
        for (name in out.keys.toList()) out[name] = out.getValue(name) * part
        if (ghost) out["fantome"] = 1.0
        return out
    }

    private fun walks(v: NightView, chart: Chart, me: Int, secs: Double) {
        val night = games.night
        val all = night.others.filter { (i, o) -> apart(o.at, o.to) > 0.06 && !v.gone(i) }.mapValues { it.value.at }.toMutableMap()
        if (night.moving && !v.gone(me)) all[me] = night.at
        steps.keys.retainAll(all.keys)
        for ((i, at) in all) {
            val n = floor((secs * 11 + i) / PI).toInt()
            if (steps.put(i, n) == n) continue
            val level = if (i == me) MY_STEPS else THEIR_STEPS * fades(apart(night.at, at), 1.0, STEP_EARS)
            if (level > 0.02) games.effect("pas_${chart.room(at)?.floor?.ifEmpty { null } ?: "bois"}${(n + i) % 4 + 1}", level = level.toFloat())
        }
    }

    /** Mon souffle revient, et les dernières secondes de la tempête s'entendent. */
    private fun countDown(v: NightView, me: Int?, age: Long) {
        fun secs(ms: Long) = (max(0, ms - age) + 999) / 1000
        val (b, s) = secs(v.breath) to if (v.trouble == "Storm") secs(v.storm) else 0
        if (v.blows(me) && !v.gone(me) && breath > 0 && b == 0L) games.effect("pret")
        if (s in 1..10 && s != storm) games.effect("tic")
        breath = b
        storm = s
    }
}
