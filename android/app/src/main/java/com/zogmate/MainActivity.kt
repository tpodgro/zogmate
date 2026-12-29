package com.zogmate

import android.Manifest
import android.annotation.SuppressLint
import android.app.PictureInPictureParams
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.util.Rational
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.zogmate.app.Show
import android.content.ActivityNotFoundException
import android.content.ContentValues
import android.content.Intent
import android.content.res.Configuration
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.PowerManager
import android.provider.MediaStore
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import androidx.core.content.IntentCompat
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import com.zogmate.app.Local
import com.zogmate.app.addressIn
import com.zogmate.model.tr
import com.zogmate.service.granted
import com.zogmate.ui.Hands
import com.zogmate.ui.Root
import com.zogmate.ui.Shared
import com.zogmate.ui.copyIn
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

class MainActivity : ComponentActivity() {
    private val app get() = application as App
    private var joining: String? = null
    private var tight by mutableStateOf(false)

    private val asking = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        joining?.let { address -> app.store.connect(address) }
        joining = null
    }
    private val askingMic = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) app.phone.connected()
        // Refusé pour de bon : seul l'écran des réglages peut le rendre.
        else if (!shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)) {
            go(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
    }

    private val projecting = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == RESULT_OK && r.data != null) app.phone.show(Show.Screen, r.data)
    }
    private var wantedCamera = Show.Front
    private val askingCamera = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) app.phone.show(wantedCamera)
        else app.store.toast(tr("Sans l'accès à la caméra, personne ne peut te voir."), error = true)
    }

    private fun show(what: Show) {
        if (what == Show.Screen) {
            val manager = getSystemService(MediaProjectionManager::class.java)
            // Tout l'écran : c'est ce qu'annonce le bouton.
            projecting.launch(
                if (Build.VERSION.SDK_INT >= 34) manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
                else manager.createScreenCaptureIntent(),
            )
        } else if (granted(Manifest.permission.CAMERA)) app.phone.show(what)
        else {
            wantedCamera = what
            askingCamera.launch(Manifest.permission.CAMERA)
        }
    }

    private fun sideways(on: Boolean) {
        requestedOrientation = if (on) ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
    }

    private fun alone(on: Boolean) = WindowCompat.getInsetsController(window, window.decorView).run {
        systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (on) hide(WindowInsetsCompat.Type.systemBars()) else show(WindowInsetsCompat.Type.systemBars())
    }

    private val canShrink get() = Build.VERSION.SDK_INT >= 26 && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)

    /** En partant pendant un partage, il reste visible dans un coin. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (canShrink && Build.VERSION.SDK_INT in 26..30 && app.store.now.watching != null) {
            runCatching { enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).build()) }
        }
    }

    override fun onPictureInPictureModeChanged(small: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(small, newConfig)
        app.store.small(small)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        val splash = installSplashScreen()
        super.onCreate(savedInstanceState)
        splash.setKeepOnScreenCondition { app.store.now.let { !it.ready && it.failure.isEmpty() } }
        volumeControlStream = AudioManager.STREAM_VOICE_CALL
        if (savedInstanceState == null) opened(intent)
        setContent {
            val prefs by Local.prefs.collectAsStateWithLifecycle()
            val state by app.store.state.collectAsStateWithLifecycle()
            val ways by app.sound.ways.collectAsStateWithLifecycle()
            val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
            val light = prefs.theme == "clair" || (prefs.theme == "auto" && !night)
            LaunchedEffect(light) {
                val clear = android.graphics.Color.TRANSPARENT
                val bar = if (light) SystemBarStyle.light(clear, clear) else SystemBarStyle.dark(clear)
                enableEdgeToEdge(bar, bar)
            }
            LaunchedEffect(prefs.awake, state.online, state.watching != null) {
                if ((prefs.awake && state.online) || state.watching != null) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            LaunchedEffect(state.watching != null) {
                if (canShrink && Build.VERSION.SDK_INT >= 31) runCatching {
                    setPictureInPictureParams(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).setAutoEnterEnabled(state.watching != null).build())
                }
            }
            Root(
                app.store,
                Hands(
                    ::join, { askingMic.launch(Manifest.permission.RECORD_AUDIO) }, ways, app.sound::choose, ::share, ::openFile, ::saveFile,
                    { go(Intent(Intent.ACTION_VIEW, Uri.parse(it))) }, if (tight) ::battery else null, ::show, ::sideways, ::alone,
                ),
                prefs.theme,
            )
        }
    }

    override fun onResume() {
        super.onResume()
        tight = !getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        opened(intent)
    }

    /** Une notification, un lien d'invitation, ou ce qu'une autre app partage. */
    private fun opened(intent: Intent) {
        val store = app.store
        intent.getStringExtra("chat")?.let { store.openChat(it) }
        val link = intent.data?.toString()
        if (intent.action == Intent.ACTION_VIEW && link != null) lifecycleScope.launch {
            val message = Regex("/m/[^-/]+-(\\d+)").find(link)?.groupValues?.get(1)?.toLongOrNull()
            val address = addressIn(link)
            store.whenReady {
                if (store.now.online && message != null && com.zogmate.app.sameServer(address, store.now.address)) store.find(message)
                else store.ask(com.zogmate.app.Ask.Join(address, address.substringBefore('#')))
            }
        }
        if (intent.action == Intent.ACTION_SEND) lifecycleScope.launch {
            Shared.text = intent.getStringExtra(Intent.EXTRA_TEXT)
            IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)?.let { uri ->
                Shared.file = withContext(Dispatchers.IO) { runCatching { copyIn(this@MainActivity, uri) }.getOrNull() }
            }
            store.toast(tr("Choisis la discussion où l'envoyer."))
        }
    }

    private fun join(address: String) {
        val wanted = buildList {
            if (!granted(Manifest.permission.RECORD_AUDIO)) add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 33 && !granted(Manifest.permission.POST_NOTIFICATIONS)) add(Manifest.permission.POST_NOTIFICATIONS)
        }
        if (wanted.isEmpty()) return app.store.connect(address)
        joining = address
        asking.launch(wanted.toTypedArray())
    }

    private fun go(intent: Intent) {
        try {
            startActivity(intent)
        } catch (_: ActivityNotFoundException) {
            app.store.toast(tr("Aucune application ne sait ouvrir ça."), error = true)
        }
    }

    private fun share(text: String) =
        go(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null))

    private fun openFile(file: File, mime: String) {
        val uri = FileProvider.getUriForFile(this, "$packageName.fichiers", file)
        go(Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime.ifEmpty { "*/*" }).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    }

    /** Range un fichier dans Téléchargements, sans demander de permission. */
    private fun saveFile(file: File, name: String, mime: String) {
        lifecycleScope.launch {
            val ok = withContext(Dispatchers.IO) {
                runCatching {
                    if (Build.VERSION.SDK_INT >= 29) {
                        val values = ContentValues().apply {
                            put(MediaStore.Downloads.DISPLAY_NAME, name)
                            if (mime.isNotEmpty()) put(MediaStore.Downloads.MIME_TYPE, mime)
                            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Zogmate")
                        }
                        val uri = contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)!!
                        contentResolver.openOutputStream(uri)!!.use { out -> file.inputStream().use { it.copyTo(out) } }
                    } else {
                        val dir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS)!!
                        file.copyTo(File(dir, com.zogmate.app.safeName(name)), overwrite = true)
                    }
                }.isSuccess
            }
            if (ok) app.store.toast(tr("« {} » enregistré.", name)) else app.store.toast(tr("Impossible d'enregistrer ce fichier."), error = true)
        }
    }

    @SuppressLint("BatteryLife") // Le vocal écran éteint est la raison d'être de l'app.
    private fun battery() {
        val direct = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.fromParts("package", packageName, null))
        try {
            startActivity(direct)
        } catch (_: ActivityNotFoundException) {
            go(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }
    }
}
