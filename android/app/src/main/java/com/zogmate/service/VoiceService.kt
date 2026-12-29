package com.zogmate.service

import android.Manifest
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.RemoteInput
import androidx.core.app.ServiceCompat
import com.zogmate.App
import com.zogmate.app.Phase

/** Garde le vocal vivant écran éteint ou dans une autre app. */
class VoiceService : Service() {
    private var cpu: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var up = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as App
        val store = app.store
        val action = intent?.action ?: ""
        // Un bouton de notification arrive écran éteint : redemander le micro à ce moment est refusé
        // depuis Android 14. Le type n'est donc déclaré qu'au départ, et quand l'app est devant.
        if (!up || action.isEmpty()) foreground(app)
        when {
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

    private fun foreground(app: App) {
        var type = 0
        if (Build.VERSION.SDK_INT >= 29) {
            type = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            // Sans la permission, on écoute sans parler.
            if (Build.VERSION.SDK_INT >= 30 && app.granted(Manifest.permission.RECORD_AUDIO)) {
                type = type or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            }
        }
        val full = runCatching { ServiceCompat.startForeground(this, VOICE_NOTE, app.phone.voiceNote(), type) }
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
    }

    override fun onDestroy() {
        cpu?.let { if (it.isHeld) it.release() }
        wifi?.let { if (it.isHeld) it.release() }
        super.onDestroy()
    }

    /** L'app est balayée des apps récentes : comme une app d'appel, le vocal continue. */
    override fun onTaskRemoved(rootIntent: Intent?) = Unit

    companion object {
        const val MIC = "com.zogmate.MICRO"
        const val SOUND = "com.zogmate.SON"
        const val LEAVE = "com.zogmate.QUITTER"
        const val REPLY = "com.zogmate.REPONDRE."
    }
}
