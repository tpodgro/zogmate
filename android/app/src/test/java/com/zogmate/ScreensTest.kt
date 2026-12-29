package com.zogmate

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ApplicationProvider
import com.zogmate.app.Local
import com.zogmate.app.Store
import com.zogmate.audio.Way
import com.zogmate.audio.Ways
import com.zogmate.flame.Closet
import com.zogmate.ui.Hands
import com.zogmate.ui.Root
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

private const val ACCOUNT = """{"nickname":"Thomas","language":"fr","servers":[{"address":"Les-Copains#K7QF2M9XTB","name":"Les Copains","favorite":true},
{"address":"Guilde#A1B2C3D4E5","name":"La Guilde"},{"address":"82.64.10.20","name":""}],"friends":[{"identity":"aa11","name":"Camille","last_server":"x","last_server_name":"La Guilde","last_seen":1766990000},
{"identity":"bb22","name":"Yanis","pending":true}],"asks":[{"identity":"cc33","name":"Manon","rendezvous":"r"}]}"""

/** Chaque écran s'affiche plein sans planter. Les images vont dans `build/ecrans`. */
@RunWith(RobolectricTestRunner::class)
class ScreensTest {
    @get:Rule
    val rule = createComposeRule()
    private lateinit var store: Store
    private lateinit var engine: FakeEngine

    @Before
    fun dress() = runBlocking {
        Local.open(ApplicationProvider.getApplicationContext())
        Closet.load(ApplicationProvider.getApplicationContext())
    }

    private fun show(theme: String = "sombre", account: String = ACCOUNT) {
        engine = FakeEngine(account)
        store = store(engine)
        store.started()
        rule.setContent { Root(store, Hands(ways = Ways(Way.Speaker, Way.entries), battery = {}), theme) }
    }

    private fun picture(name: String) {
        rule.waitForIdle()
        // La dernière racine : l'écran, ou la feuille posée dessus.
        val view = (rule.onAllNodes(isRoot()).onLast().fetchSemanticsNode().root as ViewRootForTest).view.rootView
        val image = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        rule.runOnUiThread { view.draw(Canvas(image)) }
        val file = File("build/ecrans/$name.png").apply { parentFile!!.mkdirs() }
        file.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun tap(text: String) = rule.onAllNodesWithText(text).onFirst().performClick()

    @Test
    fun welcome() {
        show(account = "{}")
        picture("01-bienvenue")
    }

    @Test
    fun home() {
        show()
        picture("02-serveurs")
        tap("Amis")
        picture("03-amis")
        tap("Toi")
        picture("04-toi")
        tap("Voix")
        picture("05-voix")
    }

    @Test
    fun look() {
        show()
        tap("Toi")
        rule.onAllNodesWithText("Ta flamme").onLast().performClick()
        picture("06-flamme")
    }

    @Test
    fun devices() {
        show()
        tap("Toi")
        rule.onAllNodesWithText("Mes appareils").onLast().performClick()
        picture("17-appareils")
        rule.onNodeWithText("Exporter mon compte").performClick()
        picture("18-export")
    }

    @Test
    fun server() {
        show()
        rule.runOnIdle { store.party() }
        picture("07-serveur")
        rule.onNodeWithText("Léa").performClick()
        picture("08-personne")
    }

    @Test
    fun setup() {
        show()
        rule.runOnIdle { store.party() }
        rule.onNodeWithContentDescription("Menu du serveur").performClick()
        rule.onNodeWithText("Réglages du serveur").performClick()
        rule.runOnIdle { store.says("""{"Settings":{"name":"Les Copains","motd":"Soirée jeux","rules":"","password":null,"max_clients":0,"max_file_mb":100,"icon":"abc"}}""") }
        picture("22-reglages")
        rule.onNodeWithText("Enregistrer").performScrollTo().performClick()
        rule.waitForIdle()
        val sent = engine.sent("UpdateSettings").single().toString()
        org.junit.Assert.assertTrue(sent, "\"icon\":\"abc\"" in sent && "\"max_file_mb\":100" in sent && "\"password\":null" in sent)
    }

    @Test
    fun watch() {
        show()
        rule.runOnIdle { store.party(); store.show(com.zogmate.app.Show.Front) }
        picture("19-camera")
        rule.runOnIdle { store.look(5) }
        settle()
        picture("20-partage")
        rule.runOnIdle { store.look(null) }
        rule.onAllNodesWithText("Arrêter").onFirst().performClick()
        org.junit.Assert.assertNull(store.now.showing)
        rule.onNodeWithContentDescription("Partager").performClick()
        picture("21-partager")
    }

    /** Les images arrivent d'un autre fil : on leur laisse le temps. */
    private fun settle() = repeat(10) {
        Thread.sleep(50)
        rule.mainClock.advanceTimeBy(16)
        rule.waitForIdle()
    }

    @Test
    fun chat() {
        show()
        rule.runOnIdle { store.party(); store.openChat("c1") }
        picture("09-discussion")
        rule.onAllNodesWithText("On joue à quoi ?").onFirst().performTouchInput { longClick(topCenter + androidx.compose.ui.geometry.Offset(0f, 20f)) }
        picture("10-message")
    }

    @Test
    fun talk() {
        show()
        rule.runOnIdle { store.party() }
        tap("Messages")
        picture("11-messages")
    }

    @Test
    fun english_says_everything() {
        // Chaque texte du code a sa traduction.
        val french = File("src/main/java").walk().filter { it.extension == "kt" && !it.name.endsWith("English.kt") }
            .flatMap { Regex("\\btr\\(\\s*\"((?:[^\"\\\\]|\\\\.)*)\"").findAll(it.readText()).map { m -> m.groupValues[1] } }
            .filter { it.isNotEmpty() }.toSet()
        org.junit.Assert.assertTrue(french.size > 300)
        org.junit.Assert.assertEquals(emptySet<String>(), french - com.zogmate.model.ENGLISH.keys)
    }

    @Test
    fun light() {
        show("clair")
        rule.runOnIdle { store.party() }
        picture("12-serveur-clair")
        rule.runOnIdle { store.openChat("c1") }
        picture("13-discussion-claire")
    }

    @Test
    @Config(qualifiers = "w320dp-h568dp-xhdpi")
    fun small() {
        show()
        rule.runOnIdle { store.party() }
        picture("14-petit")
        rule.runOnIdle { store.openChat("c1") }
        picture("15-petit-discussion")
    }

    @Test
    @Config(qualifiers = "w1000dp-h700dp-land-hdpi")
    fun tablet() {
        show()
        rule.runOnIdle { store.party(); store.openChat("c1") }
        picture("16-tablette")
    }
}
