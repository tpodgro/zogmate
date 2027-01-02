package com.zogmate

import java.io.File
import android.app.Application
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.zogmate.app.Local
import com.zogmate.app.Store
import com.zogmate.audio.Sound
import com.zogmate.core.Core
import com.zogmate.core.Listener
import com.zogmate.flame.Closet
import com.zogmate.service.Phone
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class App : Application() {
    lateinit var store: Store
        private set
    lateinit var sound: Sound
        private set
    lateinit var phone: Phone
        private set

    override fun onCreate() {
        super.onCreate()
        // Là où le cœur range ce qui ne dure pas.
        runCatching { android.system.Os.setenv("TMPDIR", cacheDir.path, true) }
        app = this
        com.zogmate.app.Report.watch(this)
        Local.open(this)
        sound = Sound(this)
        phone = Phone(this)
        store = Store(Core, phone, cacheDir, File(filesDir, "prives") to com.zogmate.app.PhoneLock)
        sound.onMic = { store.noMic(!it) }
        phone.watch(store)
        store.scope.launch {
            try {
                withContext(Dispatchers.IO) { Core.start(filesDir.path, ears, this@App) }
                store.started()
                if (com.zogmate.app.Report.crashed(this@App)) store.toast(
                    com.zogmate.model.tr("Zogmate s'est arrêté d'un coup la dernière fois."), action = com.zogmate.model.tr("Voir le rapport") to { com.zogmate.ui.Reporting.on = true }, long = true,
                )
            } catch (e: Throwable) {
                Log.e("Zogmate", "démarrage", e)
                store.failed(e.message ?: e.toString())
            }
        }
        store.scope.launch { runCatching { com.zogmate.app.Medals.load(this@App); Closet.load(this@App) } }
        watchNetwork()
    }

    private val ears = object : Listener {
        override fun onEvent(json: String) = store.onEvent(json)
        override fun openAudio(input: Boolean, ticket: Long) = sound.open(input, ticket)
        override fun closeAudio(input: Boolean, ticket: Long) = sound.close(ticket)
    }

    /** Le réseau revient, ou passe du Wi-Fi à la 4G : on n'attend pas le prochain essai. */
    private fun watchNetwork() {
        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val main = Handler(Looper.getMainLooper())
        runCatching {
            manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    main.post { store.retryNow() }
                }
            })
        }
    }

    companion object {
        lateinit var app: App
            private set
    }
}
