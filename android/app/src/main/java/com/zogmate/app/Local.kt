package com.zogmate.app

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.flow.MutableStateFlow

/** Ce qui ne regarde que ce téléphone. */
data class Prefs(
    /** `auto`, `sombre` ou `clair`. */
    val theme: String = "auto",
    /** Le contenu des messages se lit dans les notifications. */
    val preview: Boolean = true,
    val awake: Boolean = false,
    val vibrate: Boolean = true,
    val batteryTold: Boolean = false,
    /** Rester joignable quand l'app est fermée. */
    val reachable: Boolean = false,
    /** J'ai fait la visite, ou je n'en veux pas ; pareil pour le test du micro. */
    val toured: Boolean = false,
    val micChecked: Boolean = false,
    /** Le volume des jeux, en pour cent. */
    val gameVolume: Int = 100,
    /** Le vocal se montre comme un lobby, et non comme un appel. */
    val lobby: Boolean = false,
    /** Ménager la connexion. */
    val thrift: Boolean = false,
    /** Me rappeler au poker quand mon temps s'achève. */
    val pokerCall: Boolean = true,
    /** Ce que je montre : son petit côté en points, ou 0 si je n'ai rien choisi, et ses images par seconde. */
    val height: Int = 0,
    val rate: Int = 0,
    /** La mèche de mon tour, autour de la table de poker. */
    val pokerFuse: Boolean = true,
) {
    val sharp get() = if (height != 0) height else if (thrift) 480 else 720
    val pace get() = if (rate != 0) rate else if (thrift) 15 else 24
}

/** Mon écran tel quel, sans le réduire. */
const val NATIVE = 8640

object Local {
    private lateinit var file: SharedPreferences
    val prefs = MutableStateFlow(Prefs())

    fun open(context: Context) {
        file = context.getSharedPreferences("telephone", Context.MODE_PRIVATE)
        prefs.value = Prefs(
            file.getString("theme", "auto") ?: "auto", file.getBoolean("preview", true), file.getBoolean("awake", false),
            file.getBoolean("vibrate", true), file.getBoolean("batteryTold", false), file.getBoolean("reachable", false),
            file.getBoolean("toured", false), file.getBoolean("micChecked", false), file.getInt("gameVolume", 100),
            file.getBoolean("lobby", false), file.getBoolean("thrift", false), file.getBoolean("pokerCall", true),
            file.getInt("sharp", 0), file.getInt("pace", 0), file.getBoolean("pokerFuse", true),
        )
    }

    fun set(change: (Prefs) -> Prefs) {
        val p = change(prefs.value)
        prefs.value = p
        file.edit().putString("theme", p.theme).putBoolean("preview", p.preview).putBoolean("awake", p.awake)
            .putBoolean("vibrate", p.vibrate).putBoolean("batteryTold", p.batteryTold).putBoolean("reachable", p.reachable)
            .putBoolean("toured", p.toured).putBoolean("micChecked", p.micChecked).putInt("gameVolume", p.gameVolume).putBoolean("lobby", p.lobby)
            .putBoolean("thrift", p.thrift).putBoolean("pokerCall", p.pokerCall).putBoolean("pokerFuse", p.pokerFuse)
            .putInt("sharp", p.height).putInt("pace", p.rate).apply()
    }
}
