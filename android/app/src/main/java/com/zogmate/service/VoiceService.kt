package com.zogmate.service

import android.Manifest
import android.app.Activity
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjectionManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.RemoteInput
import androidx.core.app.ServiceCompat
import com.zogmate.App
import androidx.core.content.IntentCompat
import com.zogmate.app.Phase
import com.zogmate.app.Show
import com.zogmate.model.tr
import kotlinx.coroutines.launch

/** Garde le vocal vivant écran éteint ou dans une autre app. */
class VoiceService : Service() {
    private var cpu: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var up = false
    private var capture: Capture? = null
    private var shown: Show? = null

    /** Le numéro du partage en cours. */
    private var turn = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as App
        val store = app.store
        val action = intent?.action ?: ""
        // Un bouton de notification arrive écran éteint : redemander le micro à ce moment est refusé
        // depuis Android 14. Le type n'est donc déclaré qu'au départ, et quand l'app est devant.
        if (!up || action.isEmpty()) foreground(app)
        self = this
        when {
            action == SHOW -> show(app, intent!!)
            action == MIC -> store.cutMic()
            action == SOUND -> store.cutSound()
            action == LEAVE -> store.leave()
            action.startsWith(REPLY) -> {
                val chat = intent?.getStringExtra("chat")
                val text = intent?.let(RemoteInput::getResultsFromIntent)?.getCharSequence("text")?.toString()
                if (chat != null && !text.isNullOrBlank()) store.say(chat, text)
                chat?.let(app.phone::read)
            }
        }
        if (store.now.phase == Phase.Off) stopSelf()
        return START_NOT_STICKY
    }

    /** Commence à donner les images de l'écran ou d'une caméra. */
    private fun show(app: App, intent: Intent) {
        val what = Show.valueOf(intent.getStringExtra("quoi") ?: return)
        capture?.close()
        shown = what
        // Le système veut savoir ce qu'on capte avant qu'on commence.
        val ok = foreground(app) && runCatching {
            val mine = ++turn
            val lost = {
                app.store.scope.launch {
                    // Celui d'avant n'arrête pas celui qui l'a remplacé.
                    if (mine == turn && shown != null) {
                        app.store.hide()
                        app.store.toast(if (what == Show.Screen) tr("Le partage de ton écran s'est arrêté.") else tr("La caméra ne répond plus."), error = true)
                    }
                }
                Unit
            }
            capture = if (what == Show.Screen) {
                val data = IntentCompat.getParcelableExtra(intent, "accord", Intent::class.java)!!
                val projection = getSystemService(MediaProjectionManager::class.java).getMediaProjection(Activity.RESULT_OK, data)!!
                ScreenCapture(this, projection, lost)
            } else CameraCapture(this, what == Show.Front, lost)
        }.onFailure { Log.w("Zogmate", "partage", it) }.isSuccess
        when {
            !ok -> {
                hide()
                app.store.hide()
                app.store.toast(if (what == Show.Screen) tr("Ton téléphone refuse de partager l'écran.") else tr("La caméra ne s'ouvre pas."), error = true)
            }
            else -> app.store.show(what)
        }
    }

    /** La qualité a changé : le partage continue avec elle. */
    fun refit() = capture?.refit()

    fun hide() {
        shown = null
        turn++
        capture?.close()
        capture = null
        if (up) foreground(application as App)
    }

    /** Vrai si le système accepte tout ce qu'on lui déclare. */
    private fun foreground(app: App): Boolean {
        var type = 0
        if (Build.VERSION.SDK_INT >= 29) {
            type = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            // Sans la permission, on écoute sans parler.
            if (Build.VERSION.SDK_INT >= 30 && app.granted(Manifest.permission.RECORD_AUDIO)) {
                type = type or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            }
            if (shown == Show.Screen) type = type or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            else if (shown != null && Build.VERSION.SDK_INT >= 30) type = type or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
        }
        val full = runCatching { ServiceCompat.startForeground(this, VOICE_NOTE, app.phone.voiceNote(), type) }
        // Le système exige une réponse à chaque départ, même s'il refuse la caméra ou l'écran.
        if (full.isFailure) Log.w("Zogmate", "service", full.exceptionOrNull())
        if (full.isFailure && up) runCatching {
            val plain = type and (ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA).inv()
            ServiceCompat.startForeground(this, VOICE_NOTE, app.phone.voiceNote(), plain)
        }
        // Déjà lancé, il garde ce qu'il a. Sinon, mieux vaut écouter sans parler que rien.
        if (full.isFailure && !up) {
            val quiet = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
            up = runCatching { ServiceCompat.startForeground(this, VOICE_NOTE, app.phone.voiceNote(), quiet) }.isSuccess
        } else {
            up = true
        }
        if (cpu == null) {
            cpu = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "zogmate:vocal")
                .apply { setReferenceCounted(false); acquire(12 * 60 * 60_000L) }
            @Suppress("DEPRECATION")
            val mode = if (Build.VERSION.SDK_INT >= 29) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
            wifi = (applicationContext.getSystemService(WIFI_SERVICE) as? WifiManager)?.createWifiLock(mode, "zogmate:vocal")
                ?.apply { setReferenceCounted(false); runCatching { acquire() } }
        }
        return full.isSuccess
    }

    override fun onDestroy() {
        capture?.close()
        if (self === this) self = null
        cpu?.let { if (it.isHeld) it.release() }
        wifi?.let { if (it.isHeld) it.release() }
        super.onDestroy()
    }

    /** L'app est balayée des apps récentes : c'est la fermer, donc quitter le vocal. */
    override fun onTaskRemoved(rootIntent: Intent?) = (application as App).store.quit()

    companion object {
        /** Le service en cours. On n'y touche que du fil de l'écran. */
        var self: VoiceService? = null
            private set

        const val SHOW = "com.zogmate.MONTRER"
        const val MIC = "com.zogmate.MICRO"
        const val SOUND = "com.zogmate.SON"
        const val LEAVE = "com.zogmate.QUITTER"
        const val REPLY = "com.zogmate.REPONDRE."
    }
}
