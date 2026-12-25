package net.sidenav.app.core

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Bundle
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import net.sidenav.app.BuildConfig
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger

/** What the voice can do: [ready] with an installed offline German voice; [problem] says what is missing. */
data class VoiceStatus(val ready: Boolean = false, val voiceName: String? = null, val problem: String? = null)

/**
 * Spoken announcements with Android's text-to-speech, German offline voices only (never one that needs the
 * network). Music and other audio get quieter while it speaks (transient audio focus, may duck).
 */
class Voice(context: Context) {
    private val app = context.applicationContext
    private val audio = app.getSystemService(AudioManager::class.java)
    private val attrs = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_ASSISTANCE_NAVIGATION_GUIDANCE)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
        .setAudioAttributes(attrs)
        .setWillPauseWhenDucked(false)
        .build()
    private val pending = AtomicInteger(0)
    private val ids = AtomicInteger(0)
    private val _status = MutableStateFlow(VoiceStatus())
    val status: StateFlow<VoiceStatus> = _status

    private var tts: TextToSpeech? = null

    init {
        start()
    }

    private fun start() {
        tts = TextToSpeech(app) { result ->
            val t = tts ?: return@TextToSpeech
            if (result != TextToSpeech.SUCCESS) {
                _status.value = VoiceStatus(problem = "Keine Sprachausgabe auf diesem Telefon")
                return@TextToSpeech
            }
            t.setAudioAttributes(attrs)
            t.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(id: String) {}
                override fun onDone(id: String) = finished()
                @Deprecated("Deprecated in Java")
                override fun onError(id: String) = finished()
                override fun onError(id: String, code: Int) = finished()
            })
            _status.value = pickVoice(t)
        }
    }

    /** The best installed German voice that works offline (Germany first). */
    private fun pickVoice(t: TextToSpeech): VoiceStatus {
        val voices = runCatching { t.voices }.getOrNull().orEmpty().filter {
            it.locale.language == "de" && !it.isNetworkConnectionRequired &&
                TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features
        }
        val v = voices.sortedWith(compareBy({ it.locale.country != "DE" }, { -it.quality })).firstOrNull()
            ?: return VoiceStatus(problem = "Keine deutsche Offline-Stimme installiert")
        // setVoice only: setting the language afterwards could switch back to the engine's default (online) voice
        t.setVoice(v)
        return VoiceStatus(ready = true, voiceName = v.locale.getDisplayName(Locale.GERMANY))
    }

    /** Speaks [text]; [interrupt] drops what is still being said (a newer announcement replaces it). */
    fun say(text: String, interrupt: Boolean = false) {
        val t = tts ?: return
        if (!_status.value.ready || text.isBlank()) return
        if (pending.getAndIncrement() == 0) audio.requestAudioFocus(focus)
        val mode = if (interrupt) TextToSpeech.QUEUE_FLUSH else TextToSpeech.QUEUE_ADD
        if (interrupt) pending.set(1)
        t.speak(text, mode, Bundle(), "say-${ids.incrementAndGet()}")
        if (BuildConfig.DEBUG) Log.d("Voice", "queued: $text")
    }

    fun stop() {
        tts?.stop()
        pending.set(0)
        audio.abandonAudioFocusRequest(focus)
    }

    /** After installing a voice in the system settings. */
    fun refresh() {
        tts?.let { _status.value = pickVoice(it) }
    }

    fun shutdown() {
        stop()
        tts?.shutdown()
        tts = null
    }

    private fun finished() {
        if (pending.decrementAndGet() <= 0) {
            pending.set(0)
            audio.abandonAudioFocusRequest(focus)
        }
    }
}
