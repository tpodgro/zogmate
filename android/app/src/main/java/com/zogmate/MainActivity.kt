package com.zogmate

import android.Manifest
import android.annotation.SuppressLint
import android.app.KeyguardManager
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
import android.view.ViewGroup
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
import com.zogmate.audio.Way
import com.zogmate.service.ANSWER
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
    /** Ce qui attend la réponse aux permissions. */
    private var next: (() -> Unit)? = null
    private var tight by mutableStateOf(false)

    private val asking = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        next?.invoke()
        next = null
    }
    private val askingMic = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) { if (app.store.now.phase != com.zogmate.app.Phase.Off) app.phone.connected() }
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

    /** Fait ceci une fois la caméra permise. */
    private fun camera(go: () -> Unit) {
        fun ok() = granted(Manifest.permission.CAMERA)
        if (ok()) return go()
        next = { if (ok()) go() else app.store.toast(tr("Zogmate n'a pas accès à la caméra."), error = true) }
        asking.launch(arrayOf(Manifest.permission.CAMERA))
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
        if (Build.VERSION.SDK_INT < 28) findViewById<ViewGroup>(android.R.id.content).run {
            // Avant Android 9, le premier champ prend le curseur tout seul et le clavier cache l'écran.
            isFocusableInTouchMode = true
            descendantFocusability = ViewGroup.FOCUS_BEFORE_DESCENDANTS
        }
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
            val phone = state.caller != null || (state.inCall && !state.lowered && state.chat == null)
            LaunchedEffect(phone) { overLock(phone) }
            val ear = (state.inCall || state.inVocal) && ways.now == Way.Earpiece
            LaunchedEffect(ear) { close(ear) }
            Root(
                app.store,
                Hands(
                    ::join, { askingMic.launch(Manifest.permission.RECORD_AUDIO) },
                    { who -> voiced { app.store.call(who) } }, ::answer, ::unlocked, ::proven, ways, app.sound::choose, ::share, ::openFile, ::saveFile,
                    { go(Intent(Intent.ACTION_VIEW, Uri.parse(it))) }, if (tight) ::battery else null, ::show, ::sideways, ::alone, ::camera,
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
        if (intent.action == ANSWER) return answer()
        intent.getStringExtra("chat")?.let { store.openChat(it) }
        val link = intent.data?.toString()
        if (intent.action == Intent.ACTION_VIEW && link != null) lifecycleScope.launch {
            // Un lien peut venir de n'importe qui : mon compte ne part que vers un QR code scanné ici même.
            if (link.contains("/appareil") && link.contains("#PC-")) {
                store.whenReady { store.toast(tr("Pour connecter un PC, va dans Toi, Mes appareils, puis « Connecter un PC ».")) }
                return@launch
            }
            com.zogmate.ui.deviceCode(link)?.let { code ->
                store.whenReady { store.ask(com.zogmate.app.Ask.Link(code)) }
                return@launch
            }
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

    private fun join(address: String) = voiced { app.store.connect(address) }
    private fun answer() = voiced { app.store.answer() }

    /** Demande le micro et les notifications s'il le faut, puis agit. */
    private fun voiced(then: () -> Unit) {
        val wanted = buildList {
            if (!granted(Manifest.permission.RECORD_AUDIO)) add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 33 && !granted(Manifest.permission.POST_NOTIFICATIONS)) add(Manifest.permission.POST_NOTIFICATIONS)
        }
        if (wanted.isEmpty()) return then()
        next = then
        asking.launch(wanted.toTypedArray())
    }

    private fun unlocked(then: () -> Unit) {
        val guard = getSystemService(KeyguardManager::class.java)
        if (Build.VERSION.SDK_INT < 26 || !guard.isKeyguardLocked) return then()
        guard.requestDismissKeyguard(this, object : KeyguardManager.KeyguardDismissCallback() {
            override fun onDismissSucceeded() = then()
        })
    }

    private val proving = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val then = proved
        proved = null
        if (r.resultCode == RESULT_OK) then?.invoke()
    }
    private var proved: (() -> Unit)? = null

    /** Redemande le verrou du téléphone : un téléphone prêté ouvert ne donne pas mon compte. Sans verrou, rien à demander. */
    private fun proven(then: () -> Unit) {
        @Suppress("DEPRECATION") // Le remplaçant demande une bibliothèque de plus, et Android 10.
        val lock = getSystemService(KeyguardManager::class.java).createConfirmDeviceCredentialIntent(tr("Connecter ce PC"), tr("Confirme que c'est bien toi."))
        if (lock == null) return then()
        proved = then
        proving.launch(lock)
    }

    /** Un appel se prend et se tient sans déverrouiller le téléphone ; le reste de l'app, non. */
    private fun overLock(on: Boolean) {
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(on)
            setTurnScreenOn(on)
        } else {
            @Suppress("DEPRECATION")
            val flags = WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON
            if (on) window.addFlags(flags) else window.clearFlags(flags)
        }
    }

    private val ear by lazy {
        val power = getSystemService(PowerManager::class.java)
        val kind = PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK
        if (power.isWakeLockLevelSupported(kind)) power.newWakeLock(kind, "zogmate:oreille").apply { setReferenceCounted(false) } else null
    }

    /** Contre l'oreille, l'écran s'éteint pour que la joue ne touche rien. */
    @SuppressLint("WakelockTimeout") // Rendu dès que l'appel finit ou que l'app s'efface.
    private fun close(on: Boolean) {
        if (on) ear?.acquire() else ear?.let { if (it.isHeld) it.release() }
    }

    override fun onDestroy() {
        close(false)
        super.onDestroy()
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
        // Le Play Store réserve la demande directe à peu d'apps : on ouvre la liste du téléphone.
        if (BuildConfig.PLAY) return go(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        val direct = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.fromParts("package", packageName, null))
        try {
            startActivity(direct)
        } catch (_: ActivityNotFoundException) {
            go(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }
    }
}
