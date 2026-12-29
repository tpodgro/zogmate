package com.zogmate.audio

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.util.Log
import com.zogmate.core.Native
import kotlinx.coroutines.flow.MutableStateFlow
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

private const val TAG = "ZogmateSon"

enum class Way { Speaker, Earpiece, Wired, Bluetooth }

/** Par où passe le son, et par où il pourrait passer. */
data class Ways(val now: Way = Way.Speaker, val all: List<Way> = listOf(Way.Speaker))

/**
 * Le micro et la sortie du téléphone. Le cœur demande de les ouvrir ; le son passe dix
 * millisecondes à la fois, chacun sur son fil.
 */
class Sound(private val context: Context) {
    val ways = MutableStateFlow(Ways())
    private val manager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    private val main = Handler(Looper.getMainLooper())
    private val streams = ConcurrentHashMap<Long, Stream>()

    /** Un appel téléphonique a pris le son : je n'envoie ni n'entends rien. */
    @Volatile
    private var paused = false
    private var chosen: Way? = null
    private var near = false
    @Volatile
    private var active = false

    /** Le micro n'a pas pu s'ouvrir : permission refusée, ou pris par une autre app. */
    var onMic: (Boolean) -> Unit = {}

    // --- Ouvrir et fermer ---------------------------------------------------------------------

    fun open(input: Boolean, ticket: Long): Int {
        if (input) return listen(ticket)
        val stream = runCatching { Speaker(ticket) }.onFailure { Log.w(TAG, "sortie impossible", it) }.getOrNull() ?: return -1
        streams[ticket] = stream
        stream.start()
        return stream.rate
    }

    /** Un seul micro pour tout le monde : le vocal et le test l'écoutent ensemble, un vieil Android n'en ouvre pas deux. */
    private var mic: Mic? = null

    @Synchronized
    private fun listen(ticket: Long): Int {
        val open = mic?.takeIf { it.join(ticket) }
        val now = open ?: runCatching { Mic(ticket) }.onFailure { Log.w(TAG, "micro impossible", it) }.getOrNull()
        main.post { onMic(now != null) }
        if (now == null) return -1
        mic = now
        streams[ticket] = now
        if (open == null) now.start()
        return now.rate
    }

    fun close(ticket: Long) {
        val stream = streams.remove(ticket) ?: return
        if (stream !is Mic) return stream.stop()
        val last = synchronized(this) { stream.quit(ticket).also { if (it && mic === stream) mic = null } }
        if (last) stream.stop()
    }

    private abstract inner class Stream(val ticket: Long, name: String) {
        abstract val rate: Int

        @Volatile
        protected var on = true
        private val worker = thread(start = false, name = name) {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            try {
                run()
            } catch (e: Exception) {
                Log.w(TAG, "$name arrêté", e)
            }
            release()
            // L'appareil a disparu (casque débranché) : le cœur en rouvre un.
            if (on) broke()
        }

        fun start() = worker.start()

        fun stop() {
            on = false
            if (Thread.currentThread() !== worker) worker.join(400)
        }

        protected open fun broke() = Native.broke(ticket)
        protected abstract fun run()
        protected abstract fun release()
    }

    @SuppressLint("MissingPermission") // Refusée, l'ouverture échoue et on le dit.
    private inner class Mic(ticket: Long) : Stream(ticket, "zogmate-micro") {
        private val record: AudioRecord
        private var echo: AcousticEchoCanceler? = null

        /** Ceux qui l'écoutent. */
        private val tickets = java.util.concurrent.CopyOnWriteArraySet(listOf(ticket))

        fun join(ticket: Long) = on && record.recordingState == AudioRecord.RECORDSTATE_RECORDING && tickets.add(ticket)

        /** Vrai si plus personne ne l'écoute. */
        fun quit(ticket: Long): Boolean {
            tickets.remove(ticket)
            return tickets.isEmpty()
        }

        override fun broke() = tickets.forEach(Native::broke)

        init {
            // Avec le traitement d'appel d'abord : c'est lui qui retire l'écho du haut-parleur.
            val sources = listOf(MediaRecorder.AudioSource.VOICE_COMMUNICATION, MediaRecorder.AudioSource.MIC)
            record = sources.firstNotNullOfOrNull { source -> listOf(48000, 44100, 16000).firstNotNullOfOrNull { make(source, it) } }
                ?: error("aucun micro")
            if (AcousticEchoCanceler.isAvailable()) {
                echo = runCatching { AcousticEchoCanceler.create(record.audioSessionId)?.apply { enabled = true } }.getOrNull()
            }
            record.startRecording()
            if (record.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
                record.release()
                error("micro occupé")
            }
        }

        override val rate = record.sampleRate

        private fun make(source: Int, rate: Int): AudioRecord? {
            val least = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
            if (least <= 0) return null
            val r = runCatching {
                AudioRecord(source, rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(least, rate / 100 * 2 * 4))
            }.getOrNull() ?: return null
            if (r.state == AudioRecord.STATE_INITIALIZED) return r
            r.release()
            return null
        }

        override fun run() {
            val chunk = ShortArray(rate / 100)
            while (on) {
                val n = record.read(chunk, 0, chunk.size)
                if (n < 0) error("lecture $n")
                if (paused) chunk.fill(0)
                if (n > 0) for (t in tickets) Native.capture(t, chunk, n)
            }
        }

        override fun release() {
            echo?.release()
            runCatching { record.stop() }
            record.release()
        }
    }

    private inner class Speaker(ticket: Long) : Stream(ticket, "zogmate-sortie") {
        private val track: AudioTrack = listOf(48000, 44100).firstNotNullOfOrNull(::make) ?: error("aucune sortie")

        init {
            track.play()
        }

        override val rate = track.sampleRate

        private fun make(rate: Int): AudioTrack? {
            val least = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)
            if (least <= 0) return null
            val attributes = AudioAttributes.Builder()
                // Hors du vocal, un son d'appel sortirait par l'écouteur, tout bas.
                .setUsage(if (active) AudioAttributes.USAGE_VOICE_COMMUNICATION else AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
            val format = AudioFormat.Builder().setSampleRate(rate).setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT).build()
            val builder = AudioTrack.Builder().setAudioAttributes(attributes).setAudioFormat(format)
                .setBufferSizeInBytes(maxOf(least, rate / 100 * 4 * 3)).setTransferMode(AudioTrack.MODE_STREAM)
            if (Build.VERSION.SDK_INT >= 26) builder.setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
            val t = runCatching { builder.build() }.getOrNull() ?: return null
            if (t.state == AudioTrack.STATE_INITIALIZED) return t
            t.release()
            return null
        }

        override fun run() {
            val chunk = ShortArray(rate / 100 * 2)
            while (on) {
                Native.play(ticket, chunk, chunk.size)
                if (paused) chunk.fill(0)
                val n = track.write(chunk, 0, chunk.size)
                if (n < 0) error("écriture $n")
            }
        }

        override fun release() {
            runCatching { track.pause(); track.flush() }
            track.release()
        }
    }

    // --- Le mode du téléphone -------------------------------------------------------------------

    private val devices = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) {
            // Un casque qu'on branche prend le son, comme pour un appel.
            if (added.any { it.isSink && wayOf(it) in HEADSETS }) chosen = null
            route()
        }

        override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) = route()
    }

    private val onFocus = AudioManager.OnAudioFocusChangeListener { change ->
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> {
                paused = false
                if (active) manager.mode = AudioManager.MODE_IN_COMMUNICATION
                route()
            }
            // Un appel arrive, dans le téléphone ou une autre app.
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> paused = true
            // Une musique qui démarre ne doit pas couper le vocal.
            AudioManager.AUDIOFOCUS_LOSS -> paused = inCall()
        }
    }
    private var focus: AudioFocusRequest? = null

    private fun inCall() = manager.mode == AudioManager.MODE_IN_CALL || manager.mode == AudioManager.MODE_RINGTONE

    fun enter() {
        if (active) return
        active = true
        paused = false
        manager.mode = AudioManager.MODE_IN_COMMUNICATION
        if (Build.VERSION.SDK_INT >= 26) {
            focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(
                    AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build(),
                ).setOnAudioFocusChangeListener(onFocus, main).build().also(manager::requestAudioFocus)
        } else {
            @Suppress("DEPRECATION")
            manager.requestAudioFocus(onFocus, AudioManager.STREAM_VOICE_CALL, AudioManager.AUDIOFOCUS_GAIN)
        }
        manager.registerAudioDeviceCallback(devices, main)
        route()
    }

    fun exit() {
        if (!active) return
        active = false
        chosen = null
        manager.unregisterAudioDeviceCallback(devices)
        if (Build.VERSION.SDK_INT >= 31) {
            manager.clearCommunicationDevice()
        } else {
            @Suppress("DEPRECATION")
            if (manager.isBluetoothScoOn) {
                manager.isBluetoothScoOn = false
                manager.stopBluetoothSco()
            }
            @Suppress("DEPRECATION")
            manager.isSpeakerphoneOn = false
        }
        if (Build.VERSION.SDK_INT >= 26) focus?.let(manager::abandonAudioFocusRequest)
        else @Suppress("DEPRECATION") manager.abandonAudioFocus(onFocus)
        manager.mode = AudioManager.MODE_NORMAL
    }

    fun choose(way: Way) {
        chosen = way
        route()
    }

    /** Un appel entre amis se prend à l'oreille, un vocal sur le haut-parleur. */
    fun near(on: Boolean) {
        if (near == on) return
        near = on
        chosen = null
        route()
    }

    private fun wayOf(d: AudioDeviceInfo): Way? = when (d.type) {
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> Way.Speaker
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> Way.Earpiece
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET,
        AudioDeviceInfo.TYPE_USB_DEVICE,
        -> Way.Wired
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_HEARING_AID -> Way.Bluetooth
        else -> null
    }

    private fun route() {
        if (!active) return
        runCatching { if (Build.VERSION.SDK_INT >= 31) routeNew() else routeOld() }.onFailure { Log.w(TAG, "chemin du son", it) }
    }

    private fun pick(all: List<Way>): Way = chosen?.takeIf { it in all }
        ?: all.firstOrNull { it == Way.Bluetooth } ?: all.firstOrNull { it == Way.Wired }
        ?: all.firstOrNull { near && it == Way.Earpiece } ?: Way.Speaker

    @androidx.annotation.RequiresApi(31)
    private fun routeNew() {
        val list = manager.availableCommunicationDevices
        val all = Way.entries.filter { w -> list.any { wayOf(it) == w } }
        val way = pick(all)
        list.firstOrNull { wayOf(it) == way }?.let(manager::setCommunicationDevice)
        ways.value = Ways(way, all.ifEmpty { listOf(Way.Speaker) })
    }

    @Suppress("DEPRECATION")
    private fun routeOld() {
        val found = manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS).mapNotNull(::wayOf).toSet()
        // Un casque filaire remplace l'écouteur.
        val all = Way.entries.filter { it in found || it == Way.Speaker }.filter { it != Way.Earpiece || Way.Wired !in found }
        val way = pick(all)
        if (way == Way.Bluetooth) {
            manager.isSpeakerphoneOn = false
            manager.startBluetoothSco()
            manager.isBluetoothScoOn = true
        } else {
            if (manager.isBluetoothScoOn) {
                manager.isBluetoothScoOn = false
                manager.stopBluetoothSco()
            }
            manager.isSpeakerphoneOn = way == Way.Speaker
        }
        ways.value = Ways(way, all)
    }

    private companion object {
        val HEADSETS = setOf(Way.Wired, Way.Bluetooth)
    }
}
