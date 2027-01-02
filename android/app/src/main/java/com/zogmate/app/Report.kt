package com.zogmate.app

import android.content.Context
import android.os.Build
import android.os.Process
import com.zogmate.BuildConfig
import com.zogmate.model.Lang
import com.zogmate.model.tr
import java.io.File

/** Un rapport à relire, puis à transmettre soi-même : rien ne part tout seul. */
object Report {
    private const val LINES = 150
    private fun crash(context: Context) = File(context.filesDir, "arret.txt")

    /** Garde pourquoi l'app s'est arrêtée, pour le dire au prochain lancement. */
    fun watch(context: Context) {
        val before = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            runCatching { crash(context).writeText(e.stackTraceToString().take(20_000)) }
            before?.uncaughtException(thread, e)
        }
    }

    /** L'app s'est-elle arrêtée d'un coup la dernière fois ? Ne le dit qu'une fois ; le rapport, lui, s'en souvient. */
    fun crashed(context: Context) = crash(context).renameTo(told(context))
    private fun told(context: Context) = File(context.filesDir, "arret-dit.txt")
    fun forget(context: Context) = told(context).delete()

    /** `sound` : où en est le son que j'entends, d'après le cœur. */
    fun write(context: Context, state: State, sound: String = ""): String {
        val a = state.account
        val s = state.server
        fun yes(on: Boolean) = if (on) "oui" else "non"
        val power = context.getSystemService(Context.POWER_SERVICE) as android.os.PowerManager
        val facts = listOf(
            "Version" to "${BuildConfig.VERSION_NAME} (cœur ${state.me.version})",
            "Téléphone" to "${Build.MANUFACTURER} ${Build.MODEL}, ${Build.SUPPORTED_ABIS.firstOrNull()}",
            "Système" to "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
            "Langue" to if (Lang.english) "En" else "Fr",
            "Batterie sans restriction" to yes(power.isIgnoringBatteryOptimizations(context.packageName)),
            "Voix" to "${a.mode}, seuil ${a.vadDb} dB, bruit ${yes(a.denoise)} (${a.denoiseLevel}), écho ${yes(a.echo)}, débit ${a.bitrate / 1000} kbit/s",
            "Son" to sound.ifEmpty { "inconnu" },
            "Serveur" to if (s == null || !state.online) "non connecté" else "connecté, ${s.people.size} personnes, ${s.channels.size} canaux",
            "Je partage" to yes(state.showing != null),
        )
        val journal = runCatching {
            ProcessBuilder("logcat", "-d", "-v", "time", "-t", "$LINES", "--pid=${Process.myPid()}").redirectErrorStream(true).start().inputStream.bufferedReader().readText()
        }.getOrDefault("")
        val stop = told(context).takeIf { it.exists() }?.readText().orEmpty()
        return buildString {
            append(tr("Ce qui s'est passé")).append(" :\n\n\n")
            for ((k, v) in facts) append("$k : $v\n")
            if (stop.isNotEmpty()) append("\nDernier arrêt :\n").append(scrub(stop, names(state))).append('\n')
            append("\nJournal :\n").append(scrub(journal, names(state)))
        }
    }

    /** Ce qui ne doit pas se lire dans un rapport, et ce qu'on écrit à la place. */
    fun names(state: State): List<Pair<String, String>> {
        val a = state.account
        return buildList {
            add(a.nickname to "[moi]")
            add(state.me.identity to "[moi]")
            add(state.me.code to "[moi]")
            a.friends.forEach { add(it.name to "[ami]"); add(it.identity to "[ami]") }
            state.server?.people?.values?.forEach { add(it.nickname to "[personne]"); add(it.identity to "[personne]") }
            a.servers.forEach { add(it.address to "[serveur]"); add(it.name to "[serveur]") }
            add(state.address to "[serveur]")
            state.server?.name?.let { add(it to "[serveur]") }
        }.filter { it.first.length >= 3 }.sortedByDescending { it.first.length }
    }

    fun scrub(text: String, names: List<Pair<String, String>>): String {
        val plain = names.fold(text) { t, (name, mask) -> t.replace(name, mask, ignoreCase = true) }
        return plain.replace(Regex("""\b\d{1,3}(\.\d{1,3}){3}\b"""), "[adresse]")
            .replace(Regex("""(?i)\[?\b(?=[0-9a-f:]*::|(?:[0-9a-f]{1,4}:){4})[0-9a-f]{1,4}(:[0-9a-f]{0,4}){2,7}]?"""), "[adresse]")
    }
}
