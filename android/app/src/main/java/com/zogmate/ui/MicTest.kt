package com.zogmate.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.core.json
import com.zogmate.flame.FlameView
import com.zogmate.model.Mood
import com.zogmate.model.td
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

/** Ce que le micro donne pendant le test. */
@Serializable
private data class Take(
    val level: Float = -90f, val open: Boolean = false, val part: Float = 0f, val off: Float? = null,
    val gain: Float? = null, @SerialName("vad_db") val vad: Int? = null, val noisy: Boolean = false,
    val live: Boolean = false, val playing: Boolean = false, val error: String? = null,
)

/** On parle, on voit qu'on est entendu, et Zogmate règle le volume et le déclenchement d'après la voix. */
@Composable
fun MicTest(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val hands = LocalHands.current
    val context = LocalContext.current
    var take by remember { mutableStateOf(Take()) }
    var turn by remember { mutableStateOf(0) }
    val before = remember { state.account.micGain to state.account.vadDb }
    val allowed = { ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED }
    LaunchedEffect(turn) {
        store.quietly("mic_open")
        val had = allowed()
        while (true) {
            (store.quietly("mic_read") as? JsonObject)?.let { take = json.decodeFromJsonElement(it) }
            delay(60)
            // On vient de l'autoriser : on recommence.
            if (!had && allowed()) turn++
        }
    }
    DisposableEffect(Unit) { onDispose { store.tellCore("mic_close") {} } }
    val tuned = take.gain != null && take.vad != null
    LaunchedEffect(take.gain, take.vad) {
        if (tuned && (take.gain != store.now.account.micGain || take.vad != store.now.account.vadDb)) store.patch { put("mic_gain", take.gain); put("vad_db", take.vad) }
    }
    val a = state.account
    val mute = take.error != null
    Sheet(close) {
        SheetTitle(tr("Dis quelques mots"), tr("Personne ne t'entend pendant ce réglage."))
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
            FlameView(
                state.me.identity.ifEmpty { a.nickname }, myColor(a), 150.dp, shape = a.shape, skin = a.skin,
                mood = if (mute) Mood.Mute else if (take.open) Mood.Talking else Mood.Calm, level = { ((take.level + 60) / 50).coerceIn(0f, 1f) },
            )
            Txt(
                when {
                    mute -> tr("Ce micro ne s'ouvre pas")
                    tuned -> tr("On t'entend bien.")
                    take.part > 0 -> tr("Continue, encore quelques mots…")
                    else -> tr("On t'écoute…")
                },
                style = Type.label, color = pal.strong,
            )
            Box(Modifier.fillMaxWidth().height(12.dp).clip(Pill).background(pal.field)) {
                Box(Modifier.fillMaxHeight().fillMaxWidth(if (tuned) 1f else take.part).clip(Pill).background(pal.accent))
            }
            val hint = when {
                mute && !allowed() -> tr("Ton téléphone attend ton accord pour ouvrir le micro.")
                mute -> td(take.error ?: "").replaceFirstChar { it.uppercase() }
                take.noisy -> tr("La pièce est bruyante : un casque avec micro aiderait.")
                tuned -> tr("Zogmate a réglé ton micro d'après ta voix. Plus tu parles, plus c'est juste.")
                else -> tr("Parle comme d'habitude pendant une dizaine de secondes.")
            }
            Dim(hint, Modifier.padding(horizontal = 12.dp), align = TextAlign.Center)
            if (mute) Button(tr("Autoriser le micro"), hands.askMic, icon = Icon.Mic)
            else Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(if (take.playing) tr("Arrêter l'écoute") else tr("Me réécouter"), { store.tellCore("mic_play") {} }, icon = if (take.playing) Icon.Stop else Icon.Play)
                Button(if (take.live) tr("Arrêter le retour") else tr("M'écouter"), { store.tellCore("mic_live") { put("on", !take.live) } }, icon = Icon.Headset)
            }
            if (!mute) Dim(tr("« M'écouter » demande un casque : sur haut-parleur, le son tourne en boucle."), Modifier.padding(horizontal = 12.dp), Type.tiny, align = TextAlign.Center)
        }
        Actions {
            Button(tr("Annuler"), { store.patch { put("mic_gain", before.first); put("vad_db", before.second) }; close() })
            Button(tr("Terminer"), { Local.set { it.copy(micChecked = true) }; store.toast(tr("Ton micro est réglé.")); close() }, main = true)
        }
    }
}
