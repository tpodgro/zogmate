package com.zogmate.service

import com.zogmate.model.Lang
import com.zogmate.audio.Reader
import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import com.zogmate.App
import com.zogmate.MainActivity
import com.zogmate.R
import com.zogmate.app.Caller
import com.zogmate.app.Lens
import com.zogmate.app.Local
import com.zogmate.core.Native
import com.zogmate.scene.Decor
import com.zogmate.scene.Place
import com.zogmate.app.State
import com.zogmate.app.Phase
import com.zogmate.app.Shell
import com.zogmate.app.Show
import com.zogmate.app.Store
import com.zogmate.model.Effect
import com.zogmate.model.tr
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

fun Context.granted(permission: String) =
    ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED

const val VOICE_NOTE = 1
private const val VOICE = "vocal"
private const val TALK = "messages"
private const val FRIENDS = "amis"
private const val PRESENCE = "presence"
private const val GAMES = "jeux"

/** Le téléphone autour de l'app : service du vocal, notifications, écran devant ou non. */
class Phone(private val app: App) : Shell {
    override fun wipe() = runCatching { (app.getSystemService(Context.ACTIVITY_SERVICE) as android.app.ActivityManager).clearApplicationUserData() }.getOrDefault(false)

    private val notes = NotificationManagerCompat.from(app)
    private var shown = 0
    private val ringer = Ringer(app)
    private val reader = Reader(app)
    override val visible get() = shown > 0

    init {
        channels()
        app.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityStarted(activity: Activity) {
                shown++
                app.store.looked()
                app.store.retryNow()
                app.store.looking()
            }

            override fun onActivityStopped(activity: Activity) {
                shown--
                app.store.looking()
            }

            override fun onActivityCreated(activity: Activity, state: Bundle?) = Unit
            override fun onActivityResumed(activity: Activity) = Unit
            override fun onActivityPaused(activity: Activity) = Unit
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) = Unit
            override fun onActivityDestroyed(activity: Activity) = Unit
        })
    }

    private fun channels() {
        if (Build.VERSION.SDK_INT < 26) return
        fun channel(id: String, name: String, importance: Int, silent: Boolean = false) =
            NotificationChannel(id, name, importance).apply {
                if (silent) setSound(null, null)
                if (id == VOICE || id == REACH) setShowBadge(false)
            }
        // En vocal, l'app joue déjà ses propres sons : ces notifications n'en ajoutent pas.
        app.getSystemService(NotificationManager::class.java).createNotificationChannels(
            listOf(
                channel(VOICE, tr("Vocal en cours"), NotificationManager.IMPORTANCE_LOW, silent = true),
                channel(TALK, tr("Messages et tags"), NotificationManager.IMPORTANCE_HIGH, silent = true),
                channel(CALLS, tr("Appels de tes amis"), NotificationManager.IMPORTANCE_HIGH, silent = true),
                channel(REACH, tr("Rester joignable"), NotificationManager.IMPORTANCE_MIN, silent = true),
                channel(FRIENDS, tr("Demandes d'ami"), NotificationManager.IMPORTANCE_DEFAULT),
                channel(GAMES, tr("Parties et tours de jeu"), NotificationManager.IMPORTANCE_DEFAULT),
                channel(PRESENCE, tr("Arrivées, départs et partages"), NotificationManager.IMPORTANCE_LOW, silent = true),
            ),
        )
    }

    /** La notification du vocal suit l'état du micro, du canal et de la connexion. */
    fun watch(store: Store) {
        store.scope.launch {
            combine(store.state, Local.prefs) { s, _ -> s }
                .map { listOf(it.phase, it.server?.name, it.server?.let { v -> v.channels[v.myChannel]?.name }, it.micCut, it.soundCut) }
                .distinctUntilChanged().collect {
                    if (store.now.phase != Phase.Off) post(VOICE_NOTE, voiceNote())
                }
        }
        store.scope.launch {
            Local.prefs.map { it.reachable }.distinctUntilChanged().collect {
                ReachService.follow(app)
                store.looking()
            }
        }
    }

    override fun connected() {
        app.sound.enter()
        val intent = Intent(app, VoiceService::class.java)
        // Interdit depuis l'arrière-plan : on se connecte toujours depuis l'écran, sauf une reprise.
        runCatching { ContextCompat.startForegroundService(app, intent) }
    }

    override fun left() {
        app.sound.exit()
        app.stopService(Intent(app, VoiceService::class.java))
        notes.cancel(VOICE_NOTE)
    }

    /** `accord` : ce que le système a rendu quand la personne a accepté de montrer son écran. */
    fun show(what: Show, accord: Intent? = null) {
        val intent = Intent(app, VoiceService::class.java).setAction(VoiceService.SHOW).putExtra("quoi", what.name).putExtra("accord", accord)
        runCatching { ContextCompat.startForegroundService(app, intent) }
    }

    override fun ringing(caller: Caller?) {
        if (caller == null) {
            ringer.stop()
            return notes.cancel(CALL_NOTE)
        }
        ringer.ring()
        // Devant l'app, l'écran d'appel suffit.
        if (!visible) post(CALL_NOTE, callNote(app, caller))
    }

    override fun waiting(on: Boolean) = if (on) ringer.await() else ringer.quiet()

    override fun near(on: Boolean) = app.sound.near(on)

    override fun hide() {
        VoiceService.self?.hide()
    }

    override fun refit() {
        VoiceService.self?.refit()
        mirror?.refit()
    }

    /** La caméra qui filme pour moi seul. */
    private var mirror: CameraCapture? = null

    override fun studio(front: Boolean?) {
        mirror?.close()
        mirror = null
        // Ce que je montre déjà se voit tel quel.
        if (front == null || app.store.now.showing != null || !app.granted(Manifest.permission.CAMERA)) return
        lateinit var mine: CameraCapture
        mine = CameraCapture(app, front) {
            app.store.scope.launch {
                if (mirror !== mine) return@launch
                studio(null)
                app.store.toast(tr("La caméra ne s'ouvre pas."), error = true)
            }
        }
        mirror = mine
    }

    private val decor by lazy { Decor(app) }
    private var placed: Pair<Place, Int>? = null

    @Synchronized
    override fun backdrop(lens: Lens) {
        val place = Place.entries.getOrElse(lens.place - 1) { Place.Salon }
        val want = place to lens.hour(java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY))
        if (want == placed) return
        runCatching {
            val image = decor.behind(place, want.second)
            val data = java.nio.ByteBuffer.allocateDirect(image.byteCount)
            image.copyPixelsToBuffer(data)
            Native.backdrop(data, image.width, image.height)
            image.recycle()
            placed = want
        }.onFailure { Log.w("Zogmate", "décor", it) }
    }

    private fun others(s: State): String {
        val me = s.server?.me
        val here = s.server?.people?.values.orEmpty().filter { it.id != me }.map { it.nickname }
        return here.ifEmpty { s.account.friends.filter { it.identity in s.dials }.map { it.name } }.joinToString()
    }

    private fun open(chat: String?): PendingIntent {
        val intent = Intent(app, MainActivity::class.java).setAction("chat.${chat ?: ""}")
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        chat?.let { intent.putExtra("chat", it) }
        return PendingIntent.getActivity(app, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    private fun act(action: String): PendingIntent = PendingIntent.getService(
        app, action.hashCode(), Intent(app, VoiceService::class.java).setAction(action),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    fun voiceNote() = app.store.now.let { s ->
        val server = s.server
        val place = server?.channels?.get(server.myChannel)?.name
        val text = when (s.phase) {
            Phase.Waiting -> tr("Connexion perdue. On réessaie tout seul.")
            Phase.Connecting -> tr("Connexion…")
            else -> server?.name ?: ""
        }
        NotificationCompat.Builder(app, VOICE)
            .setSmallIcon(R.drawable.flamme)
            .setColor(0xffff502b.toInt())
            .setContentTitle(if (s.inCall) tr("Appel en cours") else place?.takeIf { s.phase == Phase.Online } ?: "Zogmate")
            .setContentText(if (s.inCall) others(s) else text)
            .setContentIntent(open(null))
            .setOngoing(true).setSilent(true).setOnlyAlertOnce(true).setShowWhen(false)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(0, if (s.micCut) tr("Rendre le micro") else tr("Couper le micro"), act(VoiceService.MIC))
            .addAction(0, if (s.soundCut) tr("Rendre le son") else tr("Couper le son"), act(VoiceService.SOUND))
            .addAction(0, if (s.inCall) tr("Raccrocher") else tr("Quitter"), act(VoiceService.LEAVE))
            .build()
    }

    @SuppressLint("MissingPermission") // Vérifiée juste avant.
    fun post(id: Int, note: android.app.Notification) {
        if (Build.VERSION.SDK_INT >= 33 && !app.granted(Manifest.permission.POST_NOTIFICATIONS)) return
        runCatching { notes.notify(id, note) }
    }

    override fun speak(text: String, voice: Int, volume: Float, after: Long) = reader.read(text, voice, Lang.english, volume, after)

    private fun idOf(key: String) = 100 + (key.hashCode() and 0xffffff)

    override fun alert(effect: Effect.Alert) {
        val game = effect.about == "jeu"
        val key = effect.chat ?: if (game) "jeu" else effect.kind
        if (visible && (effect.chat == null || app.store.now.chat == effect.chat)) return
        val channel = when (effect.kind) {
            "message", "private", "mention", "poke", "micblocked", "micfreed" -> TALK
            "request", "accepted", "missed" -> FRIENDS
            "gamenew", "gameturn", "gamedraw", "gameover", "gamefound" -> GAMES
            else -> PRESENCE
        }
        // Dans l'app, seules les paroles qu'on ne voit pas s'annoncent.
        if (visible && channel != TALK) return
        if (game && effect.kind == "gamefound") return
        val hidden = !Local.prefs.value.preview && channel == TALK
        val note = NotificationCompat.Builder(app, channel)
            .setSmallIcon(R.drawable.flamme)
            .setColor(0xffff502b.toInt())
            .setContentTitle(if (hidden) "Zogmate" else effect.title)
            .setContentText(if (hidden) tr("Nouveau message") else effect.text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(if (hidden) tr("Nouveau message") else effect.text))
            .setContentIntent(open(effect.chat.takeIf { effect.kind != "missed" }))
            .setAutoCancel(true)
            .setGroup(channel)
            .setCategory(if (channel == TALK) NotificationCompat.CATEGORY_MESSAGE else NotificationCompat.CATEGORY_SOCIAL)
            .setPriority(if (channel == TALK) NotificationCompat.PRIORITY_HIGH else NotificationCompat.PRIORITY_LOW)
        if (Local.prefs.value.vibrate && channel == TALK) note.setVibrate(longArrayOf(0, 60))
        if (effect.chat != null && channel == TALK && effect.kind != "poke") {
            val reply = RemoteInput.Builder("text").setLabel(tr("Répondre")).build()
            val intent = Intent(app, VoiceService::class.java).setAction(VoiceService.REPLY + key).putExtra("chat", key)
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
            val pending = PendingIntent.getService(app, idOf(key), intent, flags)
            note.addAction(NotificationCompat.Action.Builder(0, tr("Répondre"), pending).addRemoteInput(reply).build())
        }
        post(idOf(key), note.build())
    }

    override fun buzz() {
        if (!Local.prefs.value.vibrate) return
        val motor = app.getSystemService(android.content.Context.VIBRATOR_SERVICE) as? android.os.Vibrator ?: return
        val beat = longArrayOf(0, 120, 80, 120)
        runCatching {
            @Suppress("DEPRECATION")
            if (Build.VERSION.SDK_INT >= 26) motor.vibrate(android.os.VibrationEffect.createWaveform(beat, -1)) else motor.vibrate(beat, -1)
        }
    }

    override fun read(chat: String) = notes.cancel(idOf(chat))
    override fun quiet(about: String) = notes.cancel(idOf(about))
}
