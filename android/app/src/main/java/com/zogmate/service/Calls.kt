package com.zogmate.service

import android.app.KeyguardManager
import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.VibrationEffect
import android.os.Vibrator
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.Person
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.zogmate.App
import com.zogmate.MainActivity
import com.zogmate.R
import com.zogmate.app.Caller
import com.zogmate.app.Local
import com.zogmate.core.Core
import com.zogmate.core.call
import com.zogmate.model.tr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.io.File

const val CALL_NOTE = 2
const val REACH_NOTE = 3
const val CALLS = "appels"
const val REACH = "joignable"

/** La sonnerie de mon téléphone, et celle que j'entends quand j'appelle. */
class Ringer(private val app: App) {
    private var player: MediaPlayer? = null
    private var tone: Job? = null
    @Suppress("DEPRECATION")
    private val motor = app.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator

    /** Le son choisi pour les appels, écrit par le cœur. */
    private suspend fun sound(back: Boolean): File? = withContext(Dispatchers.IO) {
        val file = File(app.cacheDir, if (back) "attente.wav" else "sonnerie.wav")
        runCatching { Core.call("ringtone") { put("path", file.path); put("back", back) } }
            .onFailure { Log.w("Zogmate", "sonnerie", it) }.getOrNull()?.let { file }
    }

    private fun play(file: File, usage: Int) = runCatching {
        player?.release()
        player = MediaPlayer().apply {
            setAudioAttributes(AudioAttributes.Builder().setUsage(usage).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
            setDataSource(file.path)
            prepare()
            start()
        }
    }.onFailure { Log.w("Zogmate", "sonnerie", it) }

    /** Sonne et vibre, selon le mode du téléphone. */
    fun ring() {
        stop()
        val mode = app.getSystemService(AudioManager::class.java).ringerMode
        if (mode != AudioManager.RINGER_MODE_SILENT) runCatching {
            val beat = longArrayOf(0, 700, 500, 700, 1600)
            val kind = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build()
            @Suppress("DEPRECATION")
            if (Build.VERSION.SDK_INT >= 26) motor?.vibrate(VibrationEffect.createWaveform(beat, 0), kind) else motor?.vibrate(beat, 0, kind)
        }
        if (mode == AudioManager.RINGER_MODE_NORMAL && app.store.now.account.sounds) loop(false, AudioAttributes.USAGE_NOTIFICATION_RINGTONE, 700)
    }

    /** « Ça sonne » chez l'autre. */
    fun await() {
        stop()
        loop(true, AudioAttributes.USAGE_VOICE_COMMUNICATION, 2600)
    }

    private fun loop(back: Boolean, usage: Int, pause: Long) {
        tone = app.store.scope.launch {
            val file = sound(back) ?: return@launch
            while (isActive) {
                play(file, usage)
                delay((player?.duration ?: 1000).toLong().coerceIn(300, 20_000) + pause)
            }
        }
    }

    /** On a décroché, ou j'ai raccroché. Une sonnerie en cours garde la parole. */
    fun quiet() {
        if (app.store.now.caller == null) stop()
    }

    fun stop() {
        tone?.cancel()
        tone = null
        player?.release()
        player = null
        motor?.cancel()
    }
}

fun Context.locked() = getSystemService(KeyguardManager::class.java).isKeyguardLocked

/** Un ami appelle : la même annonce que pour un appel téléphonique, par-dessus l'écran verrouillé. */
fun callNote(app: App, caller: Caller): Notification {
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    fun open(action: String) = PendingIntent.getActivity(
        app, action.hashCode(),
        Intent(app, MainActivity::class.java).setAction(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP), flags,
    )
    val no = PendingIntent.getBroadcast(app, 0, Intent(app, CallReceiver::class.java).setAction(CallReceiver.REFUSE), flags)
    val who = Person.Builder().setName(caller.name.ifEmpty { tr("Ami") }).setImportant(true).build()
    return NotificationCompat.Builder(app, CALLS)
        .setSmallIcon(R.drawable.flamme)
        .setColor(0xffff502b.toInt())
        .setContentTitle(caller.name)
        .setContentText(tr("t'appelle sur Zogmate"))
        .setContentIntent(open(CALLED))
        .setFullScreenIntent(open(CALLED), true)
        .setStyle(NotificationCompat.CallStyle.forIncomingCall(who, no, open(ANSWER)))
        .setCategory(NotificationCompat.CATEGORY_CALL)
        .setPriority(NotificationCompat.PRIORITY_MAX)
        .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
        .setOngoing(true).setSilent(true)
        .build()
}

const val CALLED = "com.zogmate.APPEL"
const val ANSWER = "com.zogmate.DECROCHER"

/** Le bouton « Refuser », et le retour après un redémarrage du téléphone. */
class CallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as App
        when (intent.action) {
            REFUSE -> app.store.refuse()
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> ReachService.follow(app)
        }
    }

    companion object {
        const val REFUSE = "com.zogmate.REFUSER"
    }
}

/**
 * Garde l'app éveillée pour entendre les appels des amis quand elle est fermée. Aucun
 * serveur ne peut réveiller le téléphone à notre place : c'est un choix, coupé au départ.
 */
class ReachService : Service() {
    private var cpu: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as App
        val note = NotificationCompat.Builder(app, REACH)
            .setSmallIcon(R.drawable.flamme).setColor(0xffff502b.toInt())
            .setContentTitle(tr("Tes amis peuvent t'appeler"))
            .setContentIntent(PendingIntent.getActivity(app, 9, Intent(app, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE))
            .setOngoing(true).setSilent(true).setShowWhen(false).setPriority(NotificationCompat.PRIORITY_MIN)
            .setVisibility(NotificationCompat.VISIBILITY_SECRET)
            .build()
        val type = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
        val ok = runCatching { ServiceCompat.startForeground(this, REACH_NOTE, note, type) }.onFailure { Log.w("Zogmate", "joignable", it) }.isSuccess
        if (!ok || !Local.prefs.value.reachable) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (cpu == null) cpu = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "zogmate:joignable")
            .apply { setReferenceCounted(false) }
        // Rendu tout seul si le service meurt sans prévenir.
        @Suppress("WakelockTimeout")
        cpu?.acquire()
        return START_STICKY
    }

    override fun onDestroy() {
        cpu?.let { if (it.isHeld) it.release() }
        super.onDestroy()
    }

    companion object {
        /** Lance ou arrête le service selon le réglage. */
        fun follow(app: App) {
            val intent = Intent(app, ReachService::class.java)
            if (Local.prefs.value.reachable) runCatching { ContextCompat.startForegroundService(app, intent) }
                .onFailure { Log.w("Zogmate", "joignable", it) }
            else app.stopService(intent)
        }
    }
}
