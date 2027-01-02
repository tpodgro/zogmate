package com.zogmate

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import androidx.test.uiautomator.By
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.zogmate.app.Phase
import com.zogmate.app.PhoneLock
import com.zogmate.app.Show
import com.zogmate.flame.Closet
import com.zogmate.flame.Now
import com.zogmate.flame.Relief
import com.zogmate.flame.drawShot
import com.zogmate.flame.flameForm
import com.zogmate.model.Mood
import com.zogmate.ui.Jukebox
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.put
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * L'app entière sur un vrai Android, avec un vrai serveur à côté (`android.yml`).
 * Sans l'argument `serveur`, l'essai s'arrête au premier écran.
 */
@RunWith(AndroidJUnit4::class)
class PhoneTest {
    @get:Rule
    val permissions: GrantPermissionRule = GrantPermissionRule.grant(
        *listOfNotNull(
            Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA, Manifest.permission.POST_NOTIFICATIONS.takeIf { Build.VERSION.SDK_INT >= 33 },
        ).toTypedArray(),
    )

    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val store get() = App.app.store

    private fun <T> onMain(act: () -> T): T {
        var out: Result<T>? = null
        InstrumentationRegistry.getInstrumentation().runOnMainSync { out = runCatching(act) }
        return out!!.getOrThrow()
    }

    private fun until(what: String, seconds: Int = 30, test: () -> Boolean) {
        val end = System.currentTimeMillis() + seconds * 1000
        while (System.currentTimeMillis() < end) {
            if (onMain(test)) return
            Thread.sleep(200)
        }
        val s = store.now
        throw AssertionError("$what : ${s.phase}, « ${s.ended} », ${s.failure}, ${s.ask}, ${s.toasts.map { it.text }}")
    }

    /** Touche un bouton. S'il part avec l'écran qui se ferme, on prend celui du nouvel écran. */
    private fun press(label: String) {
        repeat(5) {
            val button = device.wait(Until.findObject(By.desc(label)), 10_000)
            assertNotNull(label, button)
            try {
                return button.click()
            } catch (_: StaleObjectException) {
                device.waitForIdle(2000)
            }
        }
        throw AssertionError("« $label » change sans cesse")
    }

    /** Mon propre aperçu change : le téléphone donne ses images et le cœur les prépare. */
    private fun moving(what: String) {
        var room = ByteBuffer.allocateDirect(4)
        val size = IntArray(2)
        var first = 0L
        until(what, 40) {
            val got = store.picture(0, false, first, room, size)
            if (got == 0L) room = ByteBuffer.allocateDirect(size[0] * size[1] * 4)
            if (got > 0 && first == 0L) first = got
            got > 0 && got != first
        }
    }

    private fun picture(name: String) {
        val dir = File(context.getExternalFilesDir(null), "ecrans").apply { mkdirs() }
        device.waitForIdle(3000)
        device.takeScreenshot(File(dir, "${Build.VERSION.SDK_INT}-$name.png"))
    }

    private fun onScreen() = java.io.ByteArrayOutputStream().also(device::dumpWindowHierarchy).toString()
        .let { Regex("(?:text|content-desc)=\"([^\"]+)\"").findAll(it).joinToString(" | ") { m -> m.groupValues[1] } }

    private fun touch(text: String) {
        val button = device.wait(Until.findObject(By.text(text)), 20_000)
        if (button == null) throw AssertionError("« $text » absent, à l'écran : ${onScreen()}")
        button.click()
    }

    /** L'appareil photo s'ouvre pour scanner, et le lien d'un QR code demande avant de changer le compte. */
    private fun scan() {
        if (context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            touch("J'ai déjà Zogmate sur mon PC")
            touch("Scanner le QR code")
            val aim = By.text("Vise le QR code affiché sur ton autre appareil.")
            assertNotNull("le scan", device.wait(Until.findObject(aim), 20_000))
            Thread.sleep(3000)
            picture("1-scan")
            assertNotNull("l'appareil photo reste ouvert", device.findObject(aim))
            press("Fermer")
            touch("Annuler")
        }
        val link = Intent(Intent.ACTION_VIEW, Uri.parse("zogmate://appareil/D93Q5-C27G1-Q3MJD-C251T"))
        context.startActivity(link.setPackage(context.packageName).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        assertNotNull("la confirmation", device.wait(Until.findObject(By.text("Ouvrir ce compte")), 20_000))
        touch("Annuler")
        until("la confirmation se ferme") { store.now.ask == null }
    }

    @Test
    fun a_whole_evening() {
        context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        until("démarrage", 60) { store.now.ready }
        // Avant d'avoir un pseudo : sans Sparks, aucun compte d'essai n'arrive au vrai registre.
        onMain { store.patch { put("language", "fr"); put("sparks_off", true) } }
        assertTrue("les Sparks sont coupés", onMain { store.now.account.nickname.isBlank() && store.now.account.sparksOff })
        assertNotNull(device.wait(Until.findObject(By.pkg(context.packageName)), 20_000))
        picture("1-bienvenue")
        scan()
        onMain { store.patch { put("nickname", "Testeur"); put("terms", 1) } }
        assertNotNull("l'accueil", device.wait(Until.findObject(By.text("Rejoindre un serveur")), 20_000))
        picture("2-accueil")
        // Tourner sa flamme du doigt, dans « Toi ».
        touch("Toi")
        val mine = device.wait(Until.findObject(By.desc("Touche ou glisse pour la faire tourner")), 10_000)
        assertNotNull("ma flamme", mine)
        val at = mine.visibleBounds
        picture("10-toi")
        device.drag(at.centerX(), at.centerY(), at.centerX() + at.width() / 3, at.centerY(), 20)
        device.waitForIdle(3000)
        picture("11-toi-tournee")
        touch("Serveurs")
        // Un nom de domaine : le cœur demande ses serveurs DNS au téléphone, et l'app reste debout.
        onMain { store.connect("serveur.invalid") }
        until("un domaine inconnu se dit", 60) { store.now.phase == Phase.Off && store.now.ended.isNotEmpty() }
        val server = InstrumentationRegistry.getArguments().getString("serveur") ?: return

        onMain { store.connect(server) }
        until("connexion", 60) { store.now.online && store.now.server?.described == true }
        until("micro") { !store.now.noMic }
        assertNotNull("le bouton du micro", device.wait(Until.findObject(By.desc("Couper le micro")), 20_000))
        picture("3-serveur")

        onMain { store.openChat(store.now.server!!.here); store.say(store.now.server!!.here, "Bonjour depuis Android **${Build.VERSION.RELEASE}**") }
        until("message") { store.now.server!!.chats[store.now.server!!.here].orEmpty().any { it.message?.text?.contains("Bonjour") == true } }
        assertNotNull("le message", device.wait(Until.findObject(By.textContains("Bonjour depuis Android")), 20_000))
        picture("4-discussion")

        // Un fichier part et revient.
        val file = File(context.cacheDir, "envois/essai.txt").apply { parentFile!!.mkdirs(); writeText("coucou") }
        onMain { store.sendFile(store.now.server!!.here, file.path, "") }
        until("fichier") { store.now.server!!.chats[store.now.server!!.here].orEmpty().any { it.message?.file?.name == "essai.txt" } }
        var back: String? = null
        onMain { store.fetchFile(store.now.server!!.chats[store.now.server!!.here]!!.last { it.message?.file != null }.message!!.file!!) { back = it.readText() } }
        until("retour du fichier") { back == "coucou" }

        // Montrer sa caméra, puis tout son écran, comme avec le doigt.
        onMain { store.openChat(null) }
        assertTrue("la discussion se ferme", device.wait(Until.gone(By.textContains("Bonjour depuis Android")), 10_000))
        device.waitForIdle(3000)
        // L'écran d'appel s'ouvre depuis la barre du bas.
        val bar = device.wait(Until.findObject(By.text("Voir tout le monde")), 10_000)
        assertNotNull("la barre du vocal", bar)
        bar.click()
        until("l'écran d'appel") { store.now.inVocal }
        device.waitForIdle(3000)
        picture("9-appel")
        if (context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            press("Partager")
            device.wait(Until.findObject(By.text("Ma caméra")), 10_000).click()
            until("caméra") { store.now.showing == Show.Front }
            moving("images de la caméra")
            picture("6-camera")
            // De l'autre côté, et retour : l'image continue sans que le partage s'arrête.
            for (side in listOf(Show.Back, Show.Front, Show.Back)) {
                press("Changer de caméra")
                until("caméra $side") { store.now.showing == side }
                moving("images de la caméra $side")
            }
            onMain { store.quality(sharp = 480) }
            moving("images après la qualité")
            onMain { store.quality(sharp = 720) }
            press("Régler le partage")
        } else press("Partager")
        device.wait(Until.findObject(By.text("Mon écran")), 10_000).click()
        val accept = device.wait(Until.findObject(By.res("android:id/button1")), 15_000)
        picture("7-accord")
        assertNotNull("l'accord du téléphone", accept)
        accept.click()
        until("écran") { store.now.showing == Show.Screen }
        moving("images de l'écran")
        picture("8-partage")
        if (context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            // De l'écran à la caméra : rien ne plante, et la fin de l'écran n'arrête pas la caméra.
            press("Régler le partage")
            device.wait(Until.findObject(By.text("Ma caméra")), 10_000).click()
            until("de l'écran à la caméra") { store.now.showing == Show.Front }
            moving("images de la caméra après l'écran")
            Thread.sleep(3000)
            assertEquals(Show.Front, onMain { store.now.showing })
            moving("images de la caméra, toujours")
        }
        onMain { store.hide() }
        device.waitForIdle(3000)
        assertNull("aucun compte au registre", onMain { store.now.sparks.wallet })

        // Couper le micro depuis l'écran, puis partir ailleurs, écran éteint.
        press("Couper le micro")
        until("micro coupé") { store.now.micCut }
        onMain { store.cutMic(false) }
        device.pressHome()
        device.sleep()
        Thread.sleep(20_000)
        assertEquals(Phase.Online, onMain { store.now.phase })
        val running = device.executeShellCommand("dumpsys activity services ${context.packageName}")
        assertTrue(running, "isForeground=true" in running)
        device.wakeUp()
        device.executeShellCommand("wm dismiss-keyguard")
        device.openNotification()
        assertNotNull("la notification du vocal", device.wait(Until.findObject(By.textContains("Quitter")), 15_000) ?: device.findObject(By.pkg("com.android.systemui")))
        picture("5-notification")
        device.pressBack()

        // Balayer l'app des apps récentes la ferme : le vocal s'arrête avec elle.
        context.getSystemService(android.app.ActivityManager::class.java).appTasks.forEach { it.finishAndRemoveTask() }
        until("départ") { store.now.phase == Phase.Off }
    }

    /** La vraie carte graphique dessine les flammes en volume, sous tous les angles. */
    @Test
    fun flames_in_volume() {
        runBlocking {
            Closet.load(context)
            val dressed = listOf(mapOf(1 to 34), mapOf(13 to 14, 15 to 26, 14 to 12), mapOf(4 to 26, 8 to 9), mapOf(7 to 8, 3 to 9), mapOf(7 to 19, 2 to 12, 5 to 3), mapOf(7 to 4, 3 to 10, 8 to 4))
            val sheet = Bitmap.createBitmap(5 * 400, dressed.size * 420, Bitmap.Config.ARGB_8888)
            val turns = listOf(0.0, 0.7, Math.PI / 2, 2.4, Math.PI)
            val spent = mutableListOf<Long>()
            dressed.forEachIndexed { row, worn ->
                val form = flameForm("thomas", 0x23, List(18) { worn[it] ?: 0 }, Closet.wardrobe)
                turns.forEachIndexed { col, turn ->
                    val began = System.nanoTime()
                    val shot = Relief.shoot(context, form, 0x6db3a4, Mood.Calm, Now(0.0), turn, 143.0, false)
                    spent += (System.nanoTime() - began) / 1_000_000
                    assertNotNull("volume $worn à $turn", shot)
                    CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(sheet.asImageBitmap()), Size(2000f, 2520f)) {
                        translate(col * 400f, row * 420f + 20) { drawShot(shot!!, 1f) }
                    }
                }
            }
            android.util.Log.i("Zogmate", "flammes en volume : $spent ms")
            File(context.getExternalFilesDir(null), "ecrans").apply { mkdirs() }.resolve("${Build.VERSION.SDK_INT}-volumes.png").outputStream().use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    /** Ce que les essais de la machine imitent : le coffre du téléphone et le lecteur de sons. */
    @Test
    fun the_phone_itself() {
        val key = ByteArray(32) { it.toByte() }
        val sealed = PhoneLock.seal(key)
        assertArrayEquals(key, PhoneLock.open(sealed))
        assertNull(PhoneLock.open(sealed.apply { this[size - 1] = (this[size - 1] + 1).toByte() }))

        // Une seconde de la, à 8 kHz.
        val sound = File(context.cacheDir, "la.wav")
        val wave = ByteBuffer.allocate(44 + 16_000).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        wave.put("RIFF".toByteArray()).putInt(36 + 16_000).put("WAVEfmt ".toByteArray()).putInt(16).putShort(1).putShort(1)
            .putInt(8000).putInt(16_000).putShort(2).putShort(16).put("data".toByteArray()).putInt(16_000)
        repeat(8000) { wave.putShort((Math.sin(it * 440 * 2 * Math.PI / 8000) * 9000).toInt().toShort()) }
        sound.writeBytes(wave.array())
        onMain { Jukebox.start(context, "la", sound, video = false, alone = true) }
        until("lecture d'un son") { check(!Jukebox.broken) { "le lecteur refuse le son" }; Jukebox.ended }
        onMain { Jukebox.stop() }

        // Lire un poke ne fait rien tomber, même sans moteur de lecture.
        onMain { store.shell.speak("Tu viens ?", 1, 0.5f) }
        Thread.sleep(3000)
    }
}
