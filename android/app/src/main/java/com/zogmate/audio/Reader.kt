package com.zogmate.audio

import android.content.Context
import android.media.AudioAttributes
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import java.util.Locale

/** Le téléphone lit un petit mot à voix haute, avec la voix qu'on lui a demandée. */
class Reader(private val context: Context) {
    private val main = Handler(Looper.getMainLooper())
    private var speech: TextToSpeech? = null
    private var ready = false
    private var next: (() -> Unit)? = null

    /** `voice` : 1 féminine, 2 masculine, 3 grave, 4 aiguë. */
    fun read(text: String, voice: Int, english: Boolean, volume: Float, after: Long = 0) {
        if (text.isBlank() || voice !in 1..4) return
        main.postDelayed({
            next = { say(text.take(200), voice, if (english) Locale.ENGLISH else Locale.FRENCH, volume.coerceIn(0f, 1f)) }
            if (speech == null) speech = TextToSpeech(context) { got ->
                main.post {
                    ready = got == TextToSpeech.SUCCESS
                    // Sans moteur de lecture, le poke reste écrit. On réessaiera au suivant.
                    if (ready) go() else { speech?.shutdown(); speech = null }
                }
            } else if (ready) go()
        }, after)
    }

    private fun go() = next?.also { next = null }?.invoke()

    private fun say(text: String, voice: Int, tongue: Locale, volume: Float) {
        val tts = speech ?: return
        if (tts.setLanguage(tongue) < TextToSpeech.LANG_AVAILABLE) return
        tts.setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
        // Les moteurs ne disent pas si une voix est d'homme ou de femme : la hauteur et le débit le font.
        val (pitch, rate) = listOf(1.15f to 1f, 0.75f to 0.97f, 0.5f to 0.85f, 1.7f to 1.15f)[voice - 1]
        tts.setPitch(pitch)
        tts.setSpeechRate(rate)
        tts.speak(text, TextToSpeech.QUEUE_FLUSH, Bundle().apply { putFloat(TextToSpeech.Engine.KEY_PARAM_VOLUME, volume) }, "poke")
    }
}
