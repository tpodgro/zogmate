package com.zogmate

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ImageDecoder
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ApplicationProvider
import com.zogmate.app.Local
import com.zogmate.app.Store
import com.zogmate.audio.Way
import com.zogmate.audio.Ways
import com.zogmate.flame.Closet
import com.zogmate.ui.Hands
import com.zogmate.ui.Root
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import com.zogmate.model.notice
import com.zogmate.model.text
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer

private const val ACCOUNT = """{"terms":1,"nickname":"Thomas","language":"fr","servers":[{"address":"Les-Copains#K7QF2M9XTB","name":"Les Copains","favorite":true},
{"address":"Guilde#A1B2C3D4E5","name":"La Guilde"},{"address":"82.64.10.20","name":""}],"friends":[{"identity":"aa11","name":"Camille","rendezvous":"k","last_server":"x","last_server_name":"La Guilde","last_seen":1766990000},
{"identity":"bb22","name":"Yanis","pending":true}],"asks":[{"identity":"cc33","name":"Manon","rendezvous":"r"}]}"""

/**
 * Prépare le décodeur d'images de Robolectric sur le fil de l'essai. Réveillé par plusieurs
 * fils à la fois, il fait parfois tomber toute la machine Java (robolectric#12044).
 */
private fun wakePictures() {
    val dot = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
    dot.copyPixelsToBuffer(ByteBuffer.allocateDirect(4))
    val png = ByteArrayOutputStream().also { dot.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(png)))
}

/** Chaque écran s'affiche plein sans planter. Les images vont dans `build/ecrans`. */
@RunWith(RobolectricTestRunner::class)
class ScreensTest {
    @get:Rule
    val rule = createComposeRule()
    private lateinit var store: Store
    private lateinit var engine: FakeEngine

    @Before
    fun dress() = runBlocking {
        wakePictures()
        Local.open(ApplicationProvider.getApplicationContext())
        Closet.load(ApplicationProvider.getApplicationContext())
        com.zogmate.app.Medals.load(ApplicationProvider.getApplicationContext())
        // La visite et le test du micro ont leurs essais à eux.
        Local.set { it.copy(toured = true, micChecked = true) }
    }

    private fun show(theme: String = "sombre", account: String = ACCOUNT, shell: com.zogmate.app.Shell = object : com.zogmate.app.Shell {}) {
        engine = FakeEngine(account)
        store = store(engine, shell)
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
        rule.onAllNodesWithText("Mes appareils").onLast().performScrollTo().performClick()
        settle()
        picture("17-appareils")
        rule.onNodeWithText("Sauvegarder mon compte").performScrollTo().performClick()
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

    /** Le lobby de chaque lieu, le jour et la nuit, puis ses réglages. */
    @Test
    @Config(qualifiers = "w800dp-h1280dp-xhdpi")
    fun lobby() {
        show(account = ACCOUNT.dropLast(1) + ""","lobby_place":1,"lobby_light":2}""")
        rule.runOnIdle { store.party() }
        rule.runOnIdle { store.raise(true) }
        tap("Lobby")
        for (place in com.zogmate.scene.Place.entries) {
            val before = store.lobby.ground
            rule.runOnIdle { store.setPlace(place.ordinal + 1, false); store.patch { put("lobby_light", 1 + place.ordinal % 2) } }
            until { rule.mainClock.advanceTimeBy(200); store.lobby.ground !== before || place.ordinal == 0 && before != null }
            settle()
            rule.runOnIdle { if (place.ordinal == 2) store.says("""{"Chat":{"from":2,"target":{"Channel":1},"text":"On lance une partie ?","id":9}}""") }
            picture("30-lobby-${place.ordinal}")
        }
        rule.onNodeWithContentDescription("Réglages de la scène").performClick()
        picture("31-scene")
    }

    /** Mon canal comme un appel : à quatre, puis à douze, et réduit. */
    @Test
    fun vocal() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        picture("141-canaux")
        rule.onAllNodesWithText("Salon").onFirst().performClick()
        settle()
        assertEquals(true, store.now.inVocal)
        picture("142-vocal")
        rule.runOnIdle { for (i in 20..27) store.says("""{"ClientJoined":{"id":$i,"nickname":"${listOf("KiraCHou", "Razed", "Sasa", "Xande", "Karim", "ippo", "1uk4s", "killou")[i - 20]}","channel":1,"identity":"zz$i","sharing":${i == 20}}}""") }
        settle()
        tells("""{"on":"voices","speaking":[20,2],"whisperers":[],"me":false,"whispering":false}""")
        settle()
        picture("143-vocal-plein")
        rule.onNodeWithContentDescription("Écrire").performClick()
        settle()
        assertEquals("c1", store.now.chat)
        rule.runOnIdle { store.openChat(null) }
        assertEquals(true, store.now.inVocal)
        rule.onNodeWithContentDescription("Revenir aux canaux").performClick()
        settle()
        assertEquals(false, store.now.inVocal)
        // Demander un autre canal ouvre son écran une fois dedans, pas avant.
        rule.runOnIdle { store.join(2) }
        settle()
        assertEquals(false, store.now.inVocal)
        rule.runOnIdle { store.says("""{"ClientMoved":{"id":1,"channel":2}}""") }
        settle()
        assertEquals(2L to true, store.now.server!!.myChannel to store.now.inVocal)
        rule.runOnIdle { store.quit() }
        assertEquals(com.zogmate.app.Phase.Off, store.now.phase)
    }

    /** Le code se tape d'une traite, tirets ou non, et part tout seul une fois complet. */
    @Test
    fun code() {
        assertEquals("D93Q5C27G1Q3MJDC251T", com.zogmate.ui.codeIn(" d93q5-c27gl-q3mjd-c25it "))
        show(account = """{"language":"fr"}""")
        tap("J'ai déjà Zogmate sur mon PC")
        settle()
        val field = rule.onNodeWithContentDescription("Code de ton PC")
        field.performTextInput("d93q5c27")
        picture("145-code")
        field.performTextInput("g1q3mjdc251t")
        settle()
        assertEquals("D93Q5C27G1Q3MJDC251T", engine.asked.toList().last { it.first == "claim" }.second.jsonObject["code"].text())
    }

    /** Sur un téléphone avec appareil photo : scanner d'abord, taper reste possible. */
    @Test
    fun scanner() {
        val app = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.app.Application>()
        org.robolectric.Shadows.shadowOf(app.packageManager).setSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_ANY, true)
        show(account = """{"language":"fr"}""")
        tap("J'ai déjà Zogmate sur mon PC")
        settle()
        rule.onNodeWithText("Scanner le QR code").assertExists()
        picture("148-reprendre")
        rule.onNodeWithContentDescription("Code de ton PC").performTextInput("https://zogmate.com/appareil/#D93Q5-C27G1-Q3MJD-C251T")
        settle()
        assertEquals("D93Q5C27G1Q3MJDC251T", engine.asked.toList().last { it.first == "claim" }.second.jsonObject["code"].text())
    }

    /** Le QR code affiché par ce téléphone se relit tel quel, et un lien ne change rien sans mon accord. */
    @Test
    fun scan() {
        val code = "D93Q5C27G1Q3MJDC251T"
        assertEquals(code, com.zogmate.ui.deviceCode("https://zogmate.com/appareil/#D93Q5-C27G1-Q3MJD-C251T"))
        assertEquals(code, com.zogmate.ui.deviceCode("zogmate://appareil/D93Q5-C27G1-Q3MJD-C251T"))
        for (no in listOf("https://zogmate.com.pirate.fr/appareil/#D93Q5-C27G1-Q3MJD-C251T", "zogmate://Les-Copains#K7QF2M9XTB", "https://zogmate.com/appareil/#D93Q5")) assertEquals(null, com.zogmate.ui.deviceCode(no))
        show()
        tap("Toi")
        rule.onAllNodesWithText("Mes appareils").onLast().performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Afficher un code").performScrollTo().performClick()
        settle()
        picture("146-qr")
        val image = android.graphics.BitmapFactory.decodeFile("build/ecrans/146-qr.png")
        val pixels = IntArray(image.width * image.height).also { image.getPixels(it, 0, image.width, 0, 0, image.width, image.height) }
        val read = com.zogmate.ui.readQr(com.google.zxing.RGBLuminanceSource(image.width, image.height, pixels))
        assertEquals("https://zogmate.com/appareil/#D93Q5-C27G1-Q3MJD-C251T", read)
        rule.runOnIdle { store.ask(com.zogmate.app.Ask.Link(code)) }
        settle()
        picture("147-lien")
        assertEquals(0, engine.asked.toList().count { it.first == "claim" })
        tap("Ouvrir ce compte")
        settle()
        assertEquals(code, engine.asked.toList().last { it.first == "claim" }.second.jsonObject["code"].text())
    }

    /** Connecter un PC : rien ne part sans mon accord, et l'autre sorte de QR code n'est pas prise pour celle-ci. */
    @Test
    fun connectPc() {
        val link = "https://zogmate.com/appareil/#PC-" + "D93Q5C27G1Q3MJDC251T".repeat(3).take(52)
        assertEquals(link, com.zogmate.ui.pcLink(link))
        assertEquals(null, com.zogmate.ui.deviceCode(link))
        for (no in listOf("https://zogmate.com/appareil/#D93Q5-C27G1-Q3MJD-C251T", link.replace("zogmate.com", "zogmate.com.pirate.fr"), link.dropLast(1), link + "0", "zogmate://appareil/" + link.substringAfter('#'))) assertEquals(null, com.zogmate.ui.pcLink(no))
        val app = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.app.Application>()
        org.robolectric.Shadows.shadowOf(app.packageManager).setSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_ANY, true)
        show()
        tap("Toi")
        rule.onAllNodesWithText("Mes appareils").onLast().performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Connecter un PC").assertExists()
        picture("149-appareils")
        fun given() = engine.asked.toList().filter { it.first == "give" }
        rule.runOnIdle { store.ask(com.zogmate.app.Ask.Pc(link)) }
        settle()
        picture("150-connecter-pc")
        tap("Annuler")
        settle()
        assertEquals(0, given().size)
        rule.runOnIdle { store.ask(com.zogmate.app.Ask.Pc(link)) }
        settle()
        tap("Connecter ce PC")
        settle()
        assertEquals(link, given().single().second.jsonObject["link"].text())
        assertEquals(false, store.now.giving)
    }

    private fun table(kind: String, setup: String, stage: String, seats: Int, left: Long = 48_000, total: Long = 80_000, robots: Int = 0, scores: Boolean = false): String {
        val ids = listOf(FakeEngine.ME) + (1..11).map(::id)
        val names = PEOPLE.map { it.first } + listOf("Nora", "Hugo", "Sacha", "Lou", "Max", "Inès")
        val all = (0 until seats).joinToString { i ->
            """{"identity":"${if (i >= seats - robots) "robot:$i" else ids[i]}","name":"${names[i]}","here":true,"paid":false,"score":${if (scores) 900 - i * 130 else 0}}"""
        }
        return """{"Table":{"id":"${kind.lowercase()}","channel":1,"setup":{"$kind":$setup},"custom":0,"host":"${FakeEngine.ME}","seats":[$all],"me":0,"stage":$stage,"left":$left,"total":$total}}"""
    }
    private val sketchy = """{"rounds":3,"seconds":80,"english":false,"words":[],"only_mine":false}"""
    private val night = """{"blowers":0,"chores":0,"talk":90,"breath":0,"voices":"Near","reveal":true}"""
    private val village = """{"wolves":0,"seer":true,"witch":true,"hunter":true,"cupid":true,"girl":true,"mayor":true,"reveal":true,"talk":120}"""

    private fun says(what: String) = rule.runOnIdle { store.says(what) }
    private fun images() = settle().also { repeat(6) { rule.mainClock.advanceTimeBy(400); rule.waitForIdle(); Thread.sleep(60) } }

    @Test
    fun sketch() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        says("""{"Games":[]}""")
        picture("40-accueil")
        rule.onNodeWithText("Jouer à un jeu").performClick()
        images()
        picture("41-choix")
        rule.onNodeWithText("Gribouille").performClick()
        settle()
        org.junit.Assert.assertTrue(engine.sent("Game").any { "Open" in it.toString() })
        says(table("Draw", sketchy, "\"Waiting\"", 4))
        images()
        picture("42-attente")
        says(table("Draw", sketchy, """{"Draw":{"phase":"Choosing","round":1,"artist":0,"word":"","choices":["raclette","chat perché","montgolfière"],"found":[],"gains":[]}}""", 5, scores = true))
        images()
        picture("43-mot")
        says(table("Draw", sketchy, """{"Draw":{"phase":"Drawing","round":1,"artist":0,"word":"chat perché","choices":[],"found":[2],"gains":[]}}""", 5, scores = true))
        says("""{"Inked":{"fresh":true,"strokes":[{"Line":{"start":true,"ink":8,"width":24,"points":[[300,300],[500,200],[700,300],[700,600],[300,600],[300,300]]}},{"Fill":{"ink":9,"at":[500,400]}}]}}""")
        says("""{"Said":{"Guess":{"seat":1,"text":"un chien","secret":false}}}""")
        says("""{"Said":{"Found":{"seat":2}}}""")
        images()
        picture("44-dessin")
        rule.onNodeWithContentDescription("Gribouille").performTouchInput { down(center); moveBy(androidx.compose.ui.geometry.Offset(60f, 40f)); up() }
        rule.waitForIdle()
        settle()
        org.junit.Assert.assertTrue(engine.sent("Game").any { "Line" in it.toString() })
        says(table("Draw", sketchy, """{"Draw":{"phase":"Reveal","round":1,"artist":1,"word":"chat perché","choices":[],"found":[0,2],"gains":[[0,120],[2,90],[1,60]]}}""", 5, scores = true))
        says("""{"Cheered":{"seat":2,"emoji":"😂"}}""")
        images()
        picture("45-reponse")
        says(table("Draw", sketchy, """{"Over":[1,0,2,3,4]}""", 5, scores = true))
        images()
        picture("46-podium")
    }

    /** Un coup choisi d'avance, les dernières secondes, et un tournoi qu'on rejoint en cours de route. */
    @Test
    fun premoves() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        registry("\"open\"", wallet(5000))
        says("""{"Games":[]}""")
        fun felt(t: String, entries: String, rebuy: String) =
            """{"Poker":[${t.removePrefix("{\"Table\":").dropLast(1)},{"house":{"rebuy":2,"cash":0},"level":1,"entries":$entries,"rebuy":"$rebuy","last_call":false,"may_show":false,"coming":[0,0,0],"leaving":false,"brought":0,"hand":0,"nets":[]}]}"""
        fun hand(cards: String, bet: Int, last: String = "null", status: String = "Playing") =
            """{"chips":1480,"bet":$bet,"status":"$status","cards":$cards,"last":$last,"won":0,"rank":null,"away":false}"""
        fun view(turn: Int, bet: Int, call: Int, mine: String = hand("[48,45]", 0)) =
            """{"Poker":{"number":3,"button":1,"blinds":[10,20],"raise_in":95000,"board":[50,20,31],"pot":60,"hands":[$mine,${hand("[255,255]", 0, "\"Check\"")},${hand("[255,255]", bet)}],"turn":$turn,"call":$call,"raise":${if (turn == 0) "[${bet * 2 + 20},1480]" else "[0,0]"},"over":false,"best":[]}}"""
        fun seen(stage: String, stake: Int = 0, left: Long = 25_000, change: (String) -> String = { it }, entries: String = "[1,1,1]", rebuy: String = "No") =
            says(felt(change(table("Poker", """{"stake":$stake,"seconds":30,"level":4}""", stage, 3, left, 30_000)), entries, rebuy))
        fun moves() = engine.sent("Game").map { it.toString() }.filter { "Play" in it }
        seen(view(2, 0, 0))
        images()
        tap("Suivre toute mise")
        settle()
        picture("145-coup-avance")
        // L'autre mise : mon choix part tout seul.
        seen(view(0, 100, 100))
        settle()
        org.junit.Assert.assertEquals(listOf("{\"Play\":\"Call\"}"), moves())
        // Se coucher alors que parole est gratuite : à confirmer.
        seen(view(2, 0, 0).replace("\"number\":3", "\"number\":4"))
        settle()
        tap("Se coucher")
        seen(view(0, 0, 0).replace("\"number\":3", "\"number\":4"), left = 7_500)
        images()
        picture("146-coup-confirme")
        org.junit.Assert.assertEquals(1, moves().size)
        tap("Autre choix")
        settle()
        rule.onNodeWithText("Miser").assertExists()
        // Un tournoi en cours, que je regarde.
        val watching: (String) -> String = { it.replace("\"me\":0", "\"me\":null").replace("\"id\":\"poker\"", "\"id\":\"autre\"").replace(FakeEngine.ME + "\",\"name", id(5) + "\",\"name") }
        seen(view(2, 0, 0, hand("[255,255]", 0)), 50, change = watching, rebuy = "Open")
        images()
        rule.runOnIdle { store.games.show(true) }
        images()
        picture("147-rejoindre")
        tap("Rejoindre : 50 Sparks")
        settle()
        org.junit.Assert.assertTrue(engine.sent("Game").any { it.toString() == "\"Join\"" })
        // Assis : ma place attend ma mise, qui part toute seule.
        seen(view(2, 0, 0, hand("[]", 0, status = "Out")), 50, change = { it.replace("\"id\":\"poker\"", "\"id\":\"autre\"") }, entries = "[0,1,1]", rebuy = "Asked")
        settle()
        org.junit.Assert.assertEquals(1, asked("\"stake\":{\"table\":\"autre\",\"amount\":50}"))
    }

    @Test
    fun poker() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        says("""{"Games":[]}""")
        fun felt(t: String) = """{"Poker":[${t.removePrefix("{\"Table\":").dropLast(1)},{"house":{"rebuy":2,"cash":0},"level":1,"entries":[1,1,1,1,1,1],"rebuy":"No","last_call":false,"may_show":false,"coming":[0,0,0,0,0,0],"leaving":false,"brought":0,"hand":0,"nets":[]}]}"""
        val rules = """{"stake":0,"seconds":30,"level":4}"""
        says(felt(table("Poker", rules, "\"Waiting\"", 3)))
        images()
        picture("50-poker-attente")
        fun hand(cards: String, chips: Int, bet: Int, last: String = "null", status: String = "Playing", won: Int = 0, rank: String = "null") =
            """{"chips":$chips,"bet":$bet,"status":"$status","cards":$cards,"last":$last,"won":$won,"rank":$rank,"away":false}"""
        val hands = listOf(
            hand("[48,45]", 1480, 20, rank = "1"), hand("[255,255]", 1200, 60, "{\"Raise\":60}"), hand("[255,255]", 900, 0, "\"Fold\"", "Folded"),
            hand("[255,255]", 2100, 60, "\"Call\""), hand("[255,255]", 700, 60, "\"Call\""), hand("[255,255]", 1620, 60),
        )
        says(felt(table("Poker", rules, """{"Poker":{"number":3,"button":1,"blinds":[10,20],"raise_in":95000,"board":[50,20,31],"pot":240,"hands":[${hands.joinToString()}],"turn":0,"call":40,"raise":[100,1480],"over":false,"best":[]}}""", 6, 18000, 30000)))
        images()
        picture("51-poker")
        rule.onNodeWithText("Se coucher").performClick()
        rule.waitForIdle()
        settle()
        org.junit.Assert.assertTrue(engine.sent("Game").any { "Fold" in it.toString() })
        val end = listOf(hand("[48,45]", 1480, 0, won = 420, rank = "2")) + hand("[12,24]", 1200, 0, rank = "0") + hands.drop(2)
        says(felt(table("Poker", rules, """{"Poker":{"number":3,"button":1,"blinds":[10,20],"raise_in":95000,"board":[50,20,31,7,46],"pot":0,"hands":[${end.joinToString()}],"turn":null,"call":0,"raise":[0,0],"over":true,"best":[48,45,50,46,31]}}""", 6)))
        images()
        picture("52-poker-gain")
        rule.onNodeWithContentDescription("Menu de la partie").performClick()
        picture("53-poker-menu")
        rule.onNodeWithText("Historique des mains").performClick()
        picture("54-poker-mains")
    }

    /** Les salles au choix, et les spectateurs sur les gradins. */
    @Test
    fun pokerRooms() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        says("""{"Games":[]}""")
        fun felt(t: String) = """{"Poker":[${t.removePrefix("{\"Table\":").dropLast(1)},{"house":{"rebuy":0,"cash":0},"level":1,"entries":[1,1,1],"rebuy":"No","last_call":false,"may_show":false,"coming":[0,0,0],"leaving":false,"brought":0,"hand":0,"nets":[]}]}"""
        val rules = """{"stake":0,"seconds":30,"level":4}"""
        says("""{"Room":1}""")
        says(felt(table("Poker", rules, "\"Waiting\"", 3)))
        images()
        rule.onNodeWithText("Le toit").performScrollTo().performClick()
        settle()
        org.junit.Assert.assertTrue(engine.sent("Game").any { it.toString() == """{"Room":2}""" })
        images()
        picture("56-poker-salles")
        fun hand(cards: String, bet: Int) = """{"chips":1480,"bet":$bet,"status":"Playing","cards":$cards,"last":null,"won":0,"rank":null,"away":false}"""
        val stage = """{"Poker":{"number":3,"button":1,"blinds":[10,20],"raise_in":95000,"board":[50,20,31],"pot":240,"hands":[${hand("[48,45]", 20)},${hand("[255,255]", 60)},${hand("[255,255]", 0)}],"turn":0,"call":40,"raise":[100,1480],"over":false,"best":[]}}"""
        says("""{"Stands":[4,5,6]}""")
        for ((n, name) in com.zogmate.game.ROOMS.withIndex()) {
            says("""{"Room":$n}""")
            says(felt(table("Poker", rules, stage, 3, 18000, 30000)))
            images()
            picture("57-salle-${name.ifEmpty { "salon" }}")
        }
        // Sans table, la prochaine partie repart du salon.
        says("""{"Table":null}""")
        org.junit.Assert.assertEquals(0, store.now.play.room)
    }

    @Test
    fun bell() {
        show()
        picture("19-cloche-vide-accueil")
        rule.onNodeWithContentDescription("Notifications").performClick()
        settle()
        picture("20-cloche-vide")
        rule.runOnIdle { store.bell.show(false); store.party() }
        says("""{"Poke":{"from":2,"message":"tu viens jouer ?"}}""")
        rule.runOnIdle { store.toast("Le fichier est trop gros.", error = true) }
        settle()
        org.junit.Assert.assertTrue(store.now.notes.toString(), store.now.notes.any { it.kind == "poke" && !it.seen })
        picture("21-cloche")
        rule.runOnIdle { store.bell.show(true) }
        settle()
        picture("22-cloche-liste")
        org.junit.Assert.assertTrue(store.now.notes.all { it.seen })
        rule.onAllNodesWithText("tu viens jouer ?", substring = true).onLast().performClick()
        settle()
        org.junit.Assert.assertEquals("d2", store.now.chat)
        rule.runOnIdle { store.openChat(null); store.leave(); store.bell.show(true) }
        settle()
        org.junit.Assert.assertTrue(store.now.notes.none { it.go is com.zogmate.app.Go.Chat })
        tap("Vider la liste")
        settle()
        // Vidée, la liste garde son historique.
        org.junit.Assert.assertTrue(store.now.notes.isNotEmpty() && store.now.notes.all { it.away && it.seen })
        picture("22-cloche-rangee")
        // Une nouvelle peut mener à la sauvegarde du compte.
        rule.runOnIdle { store.go(com.zogmate.app.Go.Backup) }
        settle()
        rule.onNodeWithText("Créer mon code de secours").assertExists()
        picture("23-sauvegarde")
        rule.runOnIdle { org.junit.Assert.assertNull(store.now.leading) }
    }

    @Test
    fun wolves() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        says("""{"Games":[]}""")
        fun stage(phase: String, more: String) =
            """{"Wolves":{"phase":"$phase","day":2,"role":"Witch","known":[[0,"Witch"]],"dead":[],"lovers":null,"mayor":null,"acting":null,"may":true,"shown":null,"victim":null,"heal":true,"poison":true,"healed":false,"marks":[],"glimpse":null,"voted":[],"ballots":[],"news":[],"chased":null,"ending":null,"winners":[]""" +
                (if (more.isEmpty()) "" else ",$more") + "}}"
        fun set(phase: String, more: String = "") = says(table("Wolves", village, stage(phase, more), 9, robots = 4).let { t -> dedupe(t) })
        says(table("Wolves", village, "\"Waiting\"", 6, robots = 2))
        images()
        picture("60-village-attente")
        set("Roles")
        images()
        picture("61-village-carte")
        set("Witch", "\"victim\":3")
        images()
        picture("62-village-sorciere")
        set("Seer", "\"may\":false")
        images()
        picture("63-village-dort")
        set("News", "\"news\":[[3,\"Night\"]],\"dead\":[3],\"known\":[[0,\"Witch\"],[3,\"Seer\"]]")
        images()
        picture("64-village-matin")
        set("Vote", "\"dead\":[3],\"mayor\":1,\"voted\":[2,4],\"known\":[[0,\"Witch\"],[3,\"Seer\"]]")
        images()
        picture("65-village-vote")
        set("Over", "\"dead\":[3,2],\"ending\":\"Village\",\"winners\":[0,1,3,4,5],\"known\":[[0,\"Witch\"],[1,\"Villager\"],[2,\"Wolf\"],[3,\"Seer\"],[4,\"Hunter\"],[5,\"Girl\"],[6,\"Wolf\"],[7,\"Cupid\"],[8,\"Villager\"]]")
        images()
        picture("66-village-fin")
    }

    /** Le dernier champ écrit gagne : le lecteur refuse deux fois la même clé. */
    private fun dedupe(t: String) = org.json.JSONObject(t).toString()

    @Test
    fun setup() {
        show()
        rule.runOnIdle { store.party() }
        rule.onNodeWithContentDescription("Menu du serveur").performClick()
        rule.onNodeWithText("Réglages du serveur").performClick()
        rule.runOnIdle { store.says("""{"Settings":{"name":"Les Copains","motd":"Soirée jeux","rules":"","password":null,"max_clients":0,"max_file_mb":100,"icon":"abc","roles":[{"name":"Membre","color":10856368,"protection":0},{"name":"Modérateur","color":7189412,"protection":50},{"name":"Administrateur","color":15904843,"protection":100}]}}""") }
        picture("22-reglages")
        // Un seul réglage change : les autres repartent tels quels.
        tap("Accueil")
        settle()
        rule.onAllNodes(androidx.compose.ui.test.hasSetTextAction()).onFirst().performTextInput("Grande ")
        settle()
        picture("22-reglages-accueil")
        tap("Enregistrer")
        settle()
        val sent = engine.sent("UpdateSettings").single().toString()
        org.junit.Assert.assertTrue(sent, "\"icon\":\"abc\"" in sent && "\"max_file_mb\":100" in sent && "\"password\":null" in sent)
    }

    /** Passer de l'écran à la caméra, ou changer la qualité, n'arrête pas le partage ; la fin d'un partage d'avant non plus. */
    @Test
    fun share_goes_on() {
        var fitted = 0
        show(shell = object : com.zogmate.app.Shell {
            override fun refit() { fitted++ }
        })
        rule.runOnIdle { store.party() }
        fun changes() = engine.asked.toList().filter { it.first == "share" }.map { it.second.jsonObject["change"].text() }
        rule.runOnIdle { store.show(com.zogmate.app.Show.Screen); store.show(com.zogmate.app.Show.Front); store.show(com.zogmate.app.Show.Back) }
        settle()
        assertEquals(listOf("false", "true", "true"), changes())
        rule.runOnIdle { store.raise(true) }
        settle()
        rule.onNodeWithContentDescription("Régler le partage").performClick()
        settle()
        picture("150-qualite")
        tap("1080p")
        settle()
        assertEquals(1 to 1080, fitted to Local.prefs.value.sharp)
        tap("30")
        settle()
        assertEquals("30", engine.asked.toList().last { it.first == "share" }.second.jsonObject["fps"].text())
        assertEquals("true", changes().last())
        // J'arrête et je repars : la fin du premier arrive après.
        rule.runOnIdle { store.hide(); store.show(com.zogmate.app.Show.Front) }
        tells("""{"on":"share_stopped","error":null,"lost":false}""")
        settle()
        assertEquals(com.zogmate.app.Show.Front, store.now.showing)
        tells("""{"on":"share_stopped","error":"le serveur y a mis fin","lost":false}""")
        settle()
        org.junit.Assert.assertNull(store.now.showing)
    }

    /** À deux, chacun a sa moitié de l'écran ; et le choix de la sortie du son se voit en entier. */
    @Test
    fun two() {
        val ways = androidx.compose.runtime.mutableStateOf(Ways(Way.Speaker, listOf(Way.Speaker, Way.Earpiece)))
        engine = FakeEngine(ACCOUNT)
        store = store(engine)
        store.started()
        rule.setContent { Root(store, Hands(ways = ways.value, way = { ways.value = ways.value.copy(now = it) }, battery = {}), "sombre") }
        rule.runOnIdle { store.party() }
        rule.runOnIdle { for (p in store.now.server!!.inside(1).filter { it.id != 1L }.drop(1)) store.says("""{"ClientLeft":{"id":${p.id}}}""") }
        rule.runOnIdle { store.raise(true) }
        settle()
        picture("151-a-deux")
        tap("Écouteur")
        settle()
        assertEquals(Way.Earpiece, ways.value.now)
        rule.onNodeWithText("Écouteur").assertIsSelected()
        rule.runOnIdle { ways.value = Ways(Way.Bluetooth, listOf(Way.Speaker, Way.Earpiece, Way.Bluetooth)) }
        settle()
        picture("152-casque")
    }

    /** L'image d'un serveur reste dans ma liste après l'avoir quitté. */
    @Test
    fun icon_stays() {
        show()
        rule.runOnIdle { store.party() }
        // Neuf à chaque fois : le cache des essais reste sur le disque.
        val id = "abc${System.nanoTime()}"
        val file = """{"id":"$id","name":"icone.png","size":3,"mime":"image/png"}"""
        rule.runOnIdle { store.says("""{"ServerInfo":{"name":"Les Copains","motd":"","roles":[],"icon":$file}}""") }
        settle()
        val dest = File(engine.asked.toList().last { it.first == "download" }.second.jsonObject["dest"].text()!!)
        dest.parentFile!!.mkdirs()
        dest.writeBytes(byteArrayOf(1, 2, 3))
        tells("""{"on":"download_done","id":"$id","file":$file,"path":"${dest.path}"}""")
        until { store.icon(id) != null }
        assertEquals(id, store.now.account.servers.find { com.zogmate.app.sameServer(it.address, store.now.address) }?.icon)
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
        settle()
        org.junit.Assert.assertNull(store.now.showing)
        rule.runOnIdle { store.raise(true) }
        rule.onNodeWithContentDescription("Partager").performClick()
        picture("21-partager")
    }

    private fun tells(event: String) = rule.runOnIdle { store.handle(com.zogmate.core.json.parseToJsonElement(event).jsonObject) }

    private fun together(vararg others: String) = rule.runOnIdle {
        val people = listOf(FakeEngine.ME to "Thomas") + others.map { "aa11" to it }
        store.says(
            """{"Welcome":{"protocol":46,"your_id":1,"server_name":"Appel","motd":"","rules":"","channels":[{"id":1,"parent":null,"name":"Appel","topic":"","permanent":true,"has_password":false,"max_clients":null,"position":1}],
            "clients":[${people.mapIndexed { i, (k, n) -> """{"id":${i + 1},"nickname":"$n","channel":1,"identity":"$k"}""" }.joinToString()}],"permissions":{"screen_share":true},"web_port":0,"roles":[],"icon":null}}""",
        )
    }

    /** J'appelle depuis un serveur, on décroche, on raccroche : je retrouve le serveur. */
    @Test
    fun call() {
        show()
        tells("""{"on":"lounge","ready":true,"address":"${FakeEngine.LOUNGE}"}""")
        rule.runOnIdle { store.party(); store.call("aa11") }
        until { store.now.inCall }
        together()
        tells("""{"on":"call_news","what":"rings","identity":"aa11","name":"Camille"}""")
        rule.onNodeWithText("Ça sonne…").assertExists()
        picture("23-appel")
        rule.runOnIdle { store.says("""{"ClientJoined":{"id":2,"nickname":"Camille","channel":1,"identity":"aa11"}}""") }
        org.junit.Assert.assertTrue(store.now.callSince > 0 && store.now.dials.isEmpty())
        picture("24-en-appel")
        rule.runOnIdle { store.says("""{"ClientJoined":{"id":3,"nickname":"Léa","channel":1,"identity":"bb22"}}""") }
        picture("24b-appel-a-trois")
        rule.onNodeWithContentDescription("Raccrocher").performClick()
        settle()
        rule.waitForIdle()
        org.junit.Assert.assertEquals("Les-Copains#K7QF2M9XTB", store.now.address)
        // Un appel n'est pas un serveur : il ne s'ajoute pas à ma liste.
        org.junit.Assert.assertEquals(3, store.now.account.servers.size)
    }

    @Test
    fun ringing() {
        show()
        tells("""{"on":"call_in","identity":"aa11","name":"Camille"}""")
        picture("25-sonnerie")
        rule.runOnIdle { store.answer() }
        until { store.now.inCall }
        org.junit.Assert.assertNull(store.now.caller)
        tells("""{"on":"call_in","identity":"aa11","name":"Camille"}""")
        rule.onNodeWithContentDescription("Refuser").performClick()
        until { engine.asked.any { it.first == "refuse" } }
    }

    /** Le cœur répond d'un autre fil. */
    private fun until(done: () -> Boolean) {
        repeat(500) {
            rule.waitForIdle()
            if (done()) return
            Thread.sleep(20)
        }
        throw AssertionError("toujours pas")
    }

    /** Les images arrivent d'un autre fil : on leur laisse le temps. */
    /** Laisse finir ce qui part sur d'autres fils, même sur une machine lente. */
    private fun settle() = repeat(10) {
        Thread.sleep(50)
        // Passe après tout ce qui attendait déjà son tour.
        runBlocking { withContext(Dispatchers.IO) {}; withContext(Dispatchers.Default) {} }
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
        // Les noms des objets viennent du cœur, en français eux aussi.
        com.zogmate.model.Lang.choose("en")
        org.junit.Assert.assertEquals("Cap" to "Common", com.zogmate.model.td("Casquette") to com.zogmate.model.td("Commun"))
        com.zogmate.model.Lang.choose("fr")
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

    private fun dusk(blowers: Int) = night.replace("\"blowers\":0", "\"blowers\":$blowers")
    private fun hour(phase: String, more: String = "") =
        """{"Refuge":{"phase":"$phase","blowers":[],"count":1,"gone":[],"chores":[],"done":14,"total":40,"caller":null,"found":null,"voted":[],"ballots":[],"chased":null,"was_blower":null,"breath":0,"trick":0,"trouble":null,"storm":0,"held":[false,false],"bell":true,"flue":null,"ending":null""" +
            (if (more.isEmpty()) "" else ",$more") + "}}"

    @Test
    fun refuge() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        says("""{"Games":[]}""")
        fun set(phase: String, more: String = "") = says(dedupe(table("Refuge", night, hour(phase, more), 7, robots = 2)))
        says(table("Refuge", night, "\"Waiting\"", 5, robots = 1))
        images()
        picture("70-nuit-attente")
        set("Roles")
        images()
        picture("71-nuit-role")
        val mine = "\"chores\":[[0,false],[3,false],[5,true],[8,false],[11,false]]"
        set("Night", mine)
        says("""{"Steps":{"me":[2500,2050],"leap":1,"seen":[[1,[2350,1950]],[2,[2750,2100]]],"ashes":[[3,[2650,1850]]]}}""")
        images()
        picture("72-nuit")
        set("Night", "$mine,\"blowers\":[0],\"breath\":12000,\"trouble\":\"Storm\",\"storm\":31000")
        images()
        picture("73-souffleur-tempete")
        rule.runOnIdle { store.games.night.toggleMap() }
        images()
        picture("74-plan")
        set("Meeting", "\"caller\":1,\"found\":3,\"gone\":[3],\"voted\":[2]")
        rule.runOnIdle { store.games.night.choice = 1 }
        images()
        picture("75-reunion")
        set("Verdict", "\"caller\":1,\"found\":3,\"gone\":[3,1],\"voted\":[0,2,4],\"ballots\":[[0,1],[2,1],[4,1],[5,null]],\"chased\":1,\"was_blower\":true,\"blowers\":[1]")
        images()
        picture("76-verdict")
        set("Over", "\"gone\":[3,1],\"blowers\":[1],\"ending\":\"Chased\"")
        images()
        picture("77-matin")
    }

    /** Les vingt et une corvées, chacune une fois. */
    @Test
    fun chores() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        says("""{"Games":[]}""")
        val seen = HashSet<String>()
        val context = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.content.Context>()
        for ((n, place) in com.zogmate.game.NIGHT_PLACES.withIndex()) {
            val chart = com.zogmate.game.Chart(com.zogmate.ui.gameJson(context, place)!!)
            for ((i, chore) in chart.chores.withIndex()) if (seen.add(chore.move)) {
                says(table("Refuge", dusk(n shl 4), hour("Night", "\"chores\":[[$i,false]]"), 5).replace("\"id\":\"refuge\"", "\"id\":\"$place\""))
                settle()
                rule.runOnIdle { store.games.night.openChore(i) }
                settle()
                rule.mainClock.advanceTimeBy(400)
                Thread.sleep(60)
                picture("80-corvee-${chore.move}")
                rule.runOnIdle { store.games.night.close() }
            }
        }
        org.junit.Assert.assertTrue("$seen", seen.size >= 20)
    }

    private fun wallet(balance: Int, more: String = "", received: String = ""): String {
        val now = System.currentTimeMillis() / 1000
        return """{"balance":$balance,"sponsor_code":"K7QF2M","sponsored":false,"together":0,"firsts":["flame","server","friend"],"more_firsts":["call"],"days":12,"tier":"vip","today":35,"week":2,
        "daily":{"day":${now / 86400},"voice":[true,600],"blocks":2,"share":[false,240],"game":[false,0],"crowd":[false,0],"quests":[["poke",true],["trio",false],["win",false]],"week":false},
        "gains":[],"received":[$received],"presents":[],"sending":{"from":0,"left":300,"limit":[500,2000],"gifts":true},"play":{"limit":200,"left":150,"next":null},"stake":null,
        "pictures":true,"feedbacks":[{"n":1,"at":1766990000,"excerpt":"Ajouter un thème vert","status":"accepted","gains":[[1766990000,50]]}],
        "season":{"n":4,"ends":${now + 40 * 86400},"stars":37,"weekly":[["days",2,3,false],["blocks",5,8,false],["challenges",6,6,true]],
        "rewards":[{"stars":15,"amount":50,"got":true},{"stars":30,"item":[33,3],"got":true},{"stars":45,"item":[3,37],"got":false},{"stars":60,"amount":100,"got":false},{"stars":75,"item":[7,23],"got":false}]}$more}"""
    }

    /** Une réponse du registre. */
    private fun registry(action: String, state: String, owned: String = "[[3,5]]", extra: String = "") = rule.runOnIdle {
        store.handle(com.zogmate.core.json.parseToJsonElement(
            """{"on":"sparks","action":$action,"answer":{"state":$state,"receipt":{"body":"moi","signature":"s$extra"},"ticket":null},"owned":{"identity":"${FakeEngine.ME}","all":false,"items":$owned,"since":20300}}""",
        ) as kotlinx.serialization.json.JsonObject)
    }
    private fun asked(what: String) = synchronized(engine.asked) { engine.asked.filter { it.first == "sparks" }.map { it.second.toString() } }.count { what in it }

    @Test
    fun sparks() {
        show()
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(1240))
        settle()
        tap("Toi")
        settle()
        picture("90-toi")
        rule.onAllNodesWithText("Sparks").onLast().performScrollTo().performClick()
        settle()
        picture("91-sparks")
        rule.onNodeWithText("Une seule fois").performScrollTo()
        picture("92-sparks-une-fois")
        rule.onNodeWithText("Envoyer des Sparks").performScrollTo().performClick()
        settle()
        tap("Camille")
        rule.onNodeWithText("Combien").performTextInput("50")
        settle()
        picture("93-envoyer")
        tap("Envoyer")
        settle()
        tap("Confirmer")
        settle()
        org.junit.Assert.assertEquals(1, asked("\"send\":{\"to\":\"aa11\",\"amount\":50}"))
        registry("""{"send":{"to":"aa11","amount":50}}""", wallet(1190))
        settle()
        rule.onNodeWithText("50 Sparks envoyés à Camille.").assertExists()
        picture("94-envoye")
        tap("Fermer")
        // Un don reçu s'annonce une seule fois.
        val gift = """{"n":1,"at":${System.currentTimeMillis() / 1000},"from":"aa11","amount":20}"""
        repeat(2) { registry("\"open\"", wallet(1210, received = gift)) }
        settle()
        picture("95-gain")
        org.junit.Assert.assertEquals(listOf(20 to "cadeau de Camille"), store.now.toasts.single { it.gains.isNotEmpty() }.gains)
    }

    /** Le code d'un créateur, donné puis partagé. */
    @Test
    fun creators() {
        show()
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(40, ""","invites":true"""))
        tap("Toi")
        settle()
        rule.onAllNodesWithText("Sparks").onLast().performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Avec un code de secours, pour ne rien perdre si ton téléphone a un problème").performScrollTo()
        rule.onNodeWithText("On t'a invité ?").performScrollTo().performClick()
        settle()
        rule.onNode(androidx.compose.ui.test.hasSetTextAction()).performTextInput("Tomazki")
        settle()
        tap("Valider")
        settle()
        org.junit.Assert.assertEquals(1, asked("\"invite\":{\"code\":\"Tomazki\",\"from\":\"other\"}"))
        registry(
            """{"invite":{"code":"Tomazki","from":"other"}}""",
            wallet(40, ""","invites":true,"invited":{"name":"TOMAZKI","days":1,"paid":false},"creator":[{"name":"ZOGFAN","open":true,"monthly":100,"month":{"joined":4,"stayed":2,"rewarded":2,"creator":300},"total":{"joined":31,"stayed":12,"rewarded":12,"creator":1800}}]"""),
        )
        settle()
        picture("97-code-createur")
        rule.onNodeWithText("Code TOMAZKI enregistré", substring = true).assertExists()
        tap("Fermer")
        settle()
        rule.onNodeWithText("Venu avec le code TOMAZKI").performScrollTo()
        picture("98-createur")
    }

    @Test
    fun wardrobe() {
        show()
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(900))
        tap("Toi")
        settle()
        rule.onNodeWithText("Ta flamme").performScrollTo().performClick()
        settle()
        picture("96-atelier-couleur")
        // Les familles, puis les objets.
        fun reveal(list: Int, wanted: String) {
            rule.onAllNodes(androidx.compose.ui.test.hasScrollToNodeAction())[list].performScrollToNode(androidx.compose.ui.test.hasText(wanted))
            tap(wanted)
            settle()
        }
        reveal(0, "Chapeau")
        val hat = com.zogmate.model.Shop.name(com.zogmate.model.Goods.Item(3, 7))
        reveal(1, hat)
        picture("97-atelier-essai")
        // Essayer n'est pas porter.
        org.junit.Assert.assertEquals(0, store.now.account.skin.getOrNull(3) ?: 0)
        tap("Débloquer l'objet")
        settle()
        org.junit.Assert.assertEquals(1, asked("\"buy\":[3,7]"))
        registry("""{"buy":[3,7]}""", wallet(100), "[[3,7],[3,5]]", "2")
        settle()
        // Acheté, il est porté.
        org.junit.Assert.assertEquals(7, store.now.account.skin.getOrNull(3))
        // Un achat de l'instant s'annule, en deux touchers.
        val bought = ""","returns":{"left":2,"purchases":[{"items":[[3,7]],"price":800,"worn":true,"until":${System.currentTimeMillis() / 1000 + 3000}}]}"""
        registry("\"open\"", wallet(100, bought), "[[3,7],[3,5]]", "2")
        settle()
        tap("Annuler l'achat")
        settle()
        rule.onNodeWithText("Tu récupères 800 Sparks. Encore 2 remboursements ce mois-ci.").assertExists()
        picture("97-atelier-rembourser")
        tap("Garder")
        settle()
        org.junit.Assert.assertEquals(0, asked("return"))
        tap("Annuler l'achat")
        settle()
        tap("Rembourser")
        settle()
        org.junit.Assert.assertEquals(1, asked("\"return\":[3,7]"))
        rule.onNodeWithContentDescription("Options").performClick()
        settle()
        picture("98-options")
        tap("Offrir")
        settle()
        picture("98-offrir")
        tap("Annuler")
        settle()
        reveal(0, "Packs")
        images()
        picture("99-packs")
    }

    /** Tatouages, maquillage, costumes et deux objets à la fois. */
    @Test
    fun dressing() {
        // Un costume et des ailes, une épée et un bouclier, un tatouage de chaque côté, un maquillage, une matière Rubis.
        val closet = com.zogmate.flame.Closet
        show(account = ACCOUNT.dropLast(1) + ""","calm":true,"shape":18,"skin":[0,0,0,0,68,9,0,0,0,0,0,0,0,24,14,29,26,29]}""")
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(9000))
        registry("\"open\"", wallet(9000), "[[4,68],[4,29],[5,9],[5,26],[13,24],[13,29],[14,14]]", "2")
        tap("Toi")
        settle()
        rule.onNodeWithText("Ta flamme").performScrollTo().performClick()
        settle()
        images()
        fun page(name: String) {
            rule.onAllNodes(androidx.compose.ui.test.hasScrollToNodeAction())[0].performScrollToNode(androidx.compose.ui.test.hasText(name))
            tap(name)
            settle()
        }
        page("Parure")
        picture("140-atelier-parures")
        page("Outil")
        picture("141-atelier-outils")
        page("Maquillage")
        picture("142-atelier-maquillage")
        page("Tatouage")
        picture("143-atelier-tatouage")
        tap("Dos")
        settle()
        picture("144-atelier-dos")
        val w = closet.wardrobe!!
        org.junit.Assert.assertTrue(w.pairs("outil", 9, 26))
        org.junit.Assert.assertFalse(w.pairs("parure", 14, 13))
    }

    /** Ma flamme se retourne d'un toucher, et s'ouvre en plein écran. */
    @Test
    fun portrait() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true,"shape":35,"skin":[0,34,0,10,26,0,0,0,0,0,0,0,0,14,0,12]}""")
        rule.runOnIdle { store.party() }
        settle()
        tap("Toi")
        settle()
        picture("145-toi")
        rule.onNodeWithContentDescription("Touche ou glisse pour la faire tourner").performClick()
        settle()
        picture("146-toi-de-dos")
        rule.onNodeWithContentDescription("Agrandir ta flamme").performClick()
        settle()
        picture("147-plein-ecran")
        rule.onNodeWithContentDescription("Fermer").performClick()
        settle()
        rule.onNodeWithText("Ta flamme").performScrollTo().assertExists()
    }

    /** Une mise hors poker : je la choisis, je la pose, et les gagnants que dit le serveur partent au registre. */
    @Test
    fun sideBets() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(500))
        says("""{"Games":[]}""")
        says("""{"Wager":{"stake":0,"winners":null}}""")
        says(table("Refuge", night, "\"Waiting\"", 5))
        images()
        rule.onNodeWithText("25").performScrollTo().performClick()
        settle()
        assertTrue(engine.sent("Game").any { it.toString() == "{\"Wager\":25}" })
        says("""{"Wager":{"stake":25,"winners":null}}""")
        says(table("Refuge", night, "\"Waiting\"", 5))
        settle()
        rule.onNodeWithText("Essayer seul, avec des robots").assertDoesNotExist()
        rule.onNodeWithText("Miser 25 Sparks").performScrollTo()
        settle()
        picture("150-mise-refuge")
        rule.onNodeWithText("Miser 25 Sparks").performClick()
        settle()
        assertEquals(1, asked("\"wager\":{\"table\":\"refuge\",\"amount\":25}"))
        val paid = { stage: String -> table("Refuge", night, stage, 5).replace("\"paid\":false", "\"paid\":true") }
        says(paid(hour("Meeting", "\"caller\":1")))
        settle()
        assertTrue(asked("\"playing\":{\"table\":\"refuge\",\"players\":5}") >= 1)
        // La fin : les gagnants arrivent juste avant la table, et la part se dit.
        says("""{"Wager":{"stake":25,"winners":["${FakeEngine.ME}","${id(1)}","${id(2)}"]}}""")
        says(paid(hour("Over", "\"ending\":\"Chased\",\"blowers\":[3,4]")))
        images()
        picture("151-fin-refuge")
        assertTrue(asked("\"ranking\":{\"table\":\"refuge\",\"order\":[\"${FakeEngine.ME}\",\"${id(1)}\",\"${id(2)}\"]}") >= 1)
        assertTrue(asked("\"won\":") == 0) // ce registre ne compte pas encore les victoires
        rule.onNodeWithText("Ta part de 42 Sparks arrive…", substring = true).assertExists()
    }

    /** Un tournoi qui paie deux places : la mise le dit, le podium montre les parts, et le classement part au registre. */
    @Test
    fun sharedPot() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(5000))
        says("""{"Games":[]}""")
        fun felt(t: String) = """{"Poker":[${t.removePrefix("{\"Table\":").dropLast(1)},{"house":{"rebuy":0,"cash":0},"level":1,"entries":[1,1,1,1],"rebuy":"No","last_call":false,"may_show":false,"coming":[0,0,0,0],"leaving":false,"brought":0,"hand":0,"nets":[]}]}"""
        val rules = """{"stake":50,"seconds":30,"level":4}"""
        says("""{"Winners":1}""")
        says(felt(table("Poker", rules, "\"Waiting\"", 4)))
        images()
        rule.onNodeWithText("Les 2 premiers").performScrollTo().performClick()
        settle()
        assertTrue(engine.sent("Game").any { it.toString() == "{\"Winners\":2}" })
        says("""{"Winners":2}""")
        says(felt(table("Poker", rules, "\"Waiting\"", 4)))
        settle()
        rule.onNodeWithText("Places payées").performScrollTo()
        settle()
        picture("152-places-payees")
        // En dessous de l'annonce du haut.
        rule.onNodeWithText("Joueurs (4 sur", substring = true).performScrollTo()
        rule.onNodeWithText("Miser 50 Sparks").performClick()
        settle()
        assertEquals(1, asked("\"stake_shared\":{\"table\":\"poker\",\"amount\":50,\"places\":2}"))
        fun hand(chips: Int, status: String) = """{"chips":$chips,"bet":0,"status":"$status","cards":[],"last":null,"won":0,"rank":null,"away":false}"""
        fun playing(mine: String) = """{"Poker":{"number":9,"button":1,"blinds":[10,20],"raise_in":95000,"board":[],"pot":0,"hands":[$mine,${hand(3000, "Playing")},${hand(3000, "Playing")},${hand(0, "Out")}],"turn":1,"call":0,"raise":[0,0],"over":false,"best":[]}}"""
        val paid = { stage: String -> felt(table("Poker", rules, stage, 4).replace("\"paid\":false", "\"paid\":true")) }
        says(paid(playing(hand(1500, "Playing"))))
        settle()
        says(paid("""{"Over":[1,0,2,3]}"""))
        images()
        picture("153-podium-partage")
        // 200 Sparks : 130 au premier, 70 au deuxième.
        rule.onNodeWithText("130 Sparks").assertExists()
        rule.onNodeWithText("70 Sparks").assertExists()
        assertTrue(asked("\"ranking\":{\"table\":\"poker\",\"order\":[\"${id(1)}\",\"${FakeEngine.ME}\"]}") >= 1)
        assertEquals(0, asked("\"claim\""))
    }

    /** Mes badges, ma carte, et un achat à rendre. */
    @Test
    fun medals() {
        fun owned(badges: List<Int>, shown: List<Int> = emptyList(), since: Long? = null) = com.zogmate.model.Owned(alpha = true, badges = badges, shown = shown, since = since)
        val many = listOf(12, 13, 14, 19, 24, 30, 38, 51)
        assertEquals(listOf(54, 12), com.zogmate.app.Medals.card(owned(listOf(12))))
        assertEquals(listOf(54, 38, 30, 24, 19, 51), com.zogmate.app.Medals.card(owned(many)))
        assertEquals(listOf(14, 12), com.zogmate.app.Medals.card(owned(many, listOf(14, 12, 53))))
        show()
        rule.runOnIdle { store.party() }
        settle()
        val until = System.currentTimeMillis() / 1000 + 5 * 86400
        val state = wallet(1240, ""","badges":true,"returns":{"left":2,"purchases":[{"items":[[3,5]],"price":120,"worn":false,"until":$until}]}""")
        fun told(more: String) = rule.runOnIdle {
            store.handle(com.zogmate.core.json.parseToJsonElement(
                """{"on":"sparks","action":"open","answer":{"state":$state,"receipt":{"body":"moi","signature":"s"},"ticket":null},"owned":{"identity":"${FakeEngine.ME}","all":false,"items":[[3,5]],"since":20300$more}}""",
            ) as kotlinx.serialization.json.JsonObject)
        }
        told(""","alpha":true,"badges":${many}""")
        settle()
        tap("Toi")
        rule.onNodeWithText("Badges").performScrollTo().performClick()
        settle()
        picture("154-badges")
        rule.onNodeWithContentDescription("Bienvenue").performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Mettre sur ma carte").assertExists()
        rule.runOnIdle { store.purse.showMedals(listOf(54, 12)) }
        settle()
        assertEquals(1, asked("\"show\":[54,12]"))
        rule.onNodeWithContentDescription("Revenir").performClick()
        settle()
        rule.onNodeWithText("Sparks").performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Rembourser un achat").performScrollTo().performClick()
        settle()
        rule.onNodeWithText("120 Sparks", substring = true).performClick()
        settle()
        picture("155-rembourser")
        rule.onNodeWithText("Rembourser").performClick()
        settle()
        assertEquals(1, asked("\"return\":[3,5]"))
    }

    @Test
    fun stakes() {
        show(account = ACCOUNT.dropLast(1) + ""","calm":true}""")
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(5000))
        says("""{"Games":[]}""")
        fun felt(t: String, cash: Int) = """{"Poker":[${t.removePrefix("{\"Table\":").dropLast(1)},{"house":{"rebuy":2,"cash":$cash},"level":1,"entries":[1,1,1],"rebuy":"No","last_call":false,"may_show":false,"coming":[0,0,0],"leaving":false,"brought":0,"hand":0,"nets":[]}]}"""
        says(felt(table("Poker", """{"stake":50,"seconds":30,"level":4}""", "\"Waiting\"", 3), 0))
        images()
        picture("55-poker-mise")
        rule.onNodeWithText("Miser 50 Sparks").performScrollTo().performClick()
        settle()
        org.junit.Assert.assertEquals(1, asked("\"stake\":{\"table\":\"poker\",\"amount\":50}"))
        // Un autre joueur tient la table et change la mise : la mienne revient, et on me le dit.
        val other = table("Poker", """{"stake":50,"seconds":30,"level":4}""", "\"Waiting\"", 3).replaceFirst("\"host\":\"${FakeEngine.ME}\"", "\"host\":\"${id(1)}\"")
        says(felt(other.replaceFirst("\"paid\":false", "\"paid\":true"), 0))
        settle()
        says(felt(other.replace("\"id\":\"poker\"", "\"id\":\"poker2\"").replace("\"stake\":50", "\"stake\":100"), 0))
        settle()
        org.junit.Assert.assertTrue(asked("\"unstake\":{\"table\":\"poker\"}") >= 1)
        org.junit.Assert.assertTrue(store.now.toasts.any { "les réglages ont changé" in it.text })
        says(felt(table("Poker", """{"stake":0,"seconds":30,"level":4}""", "\"Waiting\"", 3), 2))
        registry("\"open\"", wallet(5000))
        images()
        picture("56-poker-cashgame")
    }

    /** L'image de ma caméra se règle avant de la montrer, et pas pendant que je montre mon écran. */
    @Test
    fun studio() {
        val asked = mutableListOf<Boolean?>()
        show(shell = object : com.zogmate.app.Shell {
            override fun studio(front: Boolean?) { asked += front }
        })
        rule.runOnIdle { store.party(); store.raise(true) }
        settle()
        rule.onNodeWithContentDescription("Partager").performClick()
        settle()
        tap("L'image de ta caméra")
        settle()
        assertEquals(listOf<Boolean?>(true), asked)
        picture("124-camera")
        tap("Une scène")
        settle()
        tap("Chalet")
        rule.onNodeWithText("Carrée").performScrollTo().performClick()
        settle()
        picture("125-camera-scene")
        rule.onNodeWithContentDescription("Passer à la caméra arrière").performClick()
        settle()
        assertEquals(listOf(true, null, false), asked)
        tap("C'est bon")
        settle()
        assertEquals(null, asked.last())
        val kept = engine.doc["camera_look"]!!.jsonObject
        assertEquals(listOf("scene", "4", "square"), listOf("behind", "place", "shape").map { kept[it].text() ?: kept[it].toString() })
        rule.runOnIdle { store.show(com.zogmate.app.Show.Screen) }
        settle()
        rule.onAllNodesWithText("Arrête d'abord de montrer ton écran").onFirst().assertExists()
    }

    /** Un serveur hébergé par Zogmate : demandé, attendu, puis prêt. */
    @Test
    fun hosted() {
        show()
        fun told(mine: String) = rule.runOnIdle { store.handle(com.zogmate.core.json.parseToJsonElement("""{"on":"offer","action":"offer","seen":{"left":3,"mine":$mine}}""").jsonObject) }
        told("null")
        settle()
        picture("126-offre-accueil")
        tap("Hébergé par Zogmate")
        settle()
        rule.onNodeWithText("Envoyer ma demande").assertIsNotEnabled()
        for ((i, text) in listOf("Les potes", "8", "On joue le soir ensemble.").withIndex()) rule.onAllNodes(androidx.compose.ui.test.hasSetTextAction())[i].performTextInput(text)
        settle()
        picture("127-offre-demande")
        rule.onNodeWithText("Envoyer ma demande").performScrollTo().performClick()
        settle()
        assertEquals(1, asked("ask_server"))
        told("""["Les potes","waiting"]""")
        settle()
        picture("128-offre-attente")
        tap("D'accord")
        told("""["Les potes",{"ready":{"address":"potes.zogmate.com","key":"abc"}}]""")
        settle()
        rule.onNodeWithText("« Les potes » est prêt").assertExists()
        picture("129-offre-prete")
        tap("Plus tard")
        settle()
        rule.onNodeWithText("« Les potes » est prêt").assertDoesNotExist()
        rule.onNodeWithText("Le tien est prêt.").assertExists()
    }

    /** Chaque lieu, tel qu'il se met derrière quelqu'un qui se filme. */
    @Test
    fun behind() {
        val decor = com.zogmate.scene.Decor(ApplicationProvider.getApplicationContext())
        val all = Bitmap.createBitmap(960, 720, Bitmap.Config.ARGB_8888)
        for (p in com.zogmate.scene.Place.entries) {
            val one = decor.behind(p, p.ordinal % 4, 320)
            assertEquals(320 to 180, one.width to one.height)
            // Plein jusqu'aux bords.
            for (x in listOf(0, 160, 319)) for (y in listOf(0, 90, 179)) assertEquals("$p $x $y", 255, one.getPixel(x, y) ushr 24)
            Canvas(all).drawBitmap(one, (p.ordinal % 3) * 320f, (p.ordinal / 3) * 180f, null)
        }
        File("build/ecrans/130-derriere.png").apply { parentFile!!.mkdirs() }.outputStream().use { all.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun pokes() {
        show()
        rule.runOnIdle { store.party() }
        settle()
        registry("\"open\"", wallet(900))
        rule.onAllNodesWithText("Léa").onFirst().performClick()
        settle()
        rule.onNodeWithText("Poker").performScrollTo().performClick()
        settle()
        picture("57-poke")
        tap("Tremblote")
        settle()
        tap("Envoyer")
        rule.waitForIdle()
        settle()
        org.junit.Assert.assertTrue(engine.sent("PokeWith").single().toString().contains("\"style\":1"))
    }

    private fun back() {
        rule.onNodeWithContentDescription("Revenir").performClick()
        settle()
    }

    /** Les pages de réglages, de haut en bas. */
    private fun page(tab: String, name: String) {
        scroll(tab)
        rule.onAllNodesWithText(tab).onFirst().performClick()
        settle()
        picture(name)
    }

    private fun scroll(text: String) = rule.onAllNodesWithText(text, substring = false).onLast().performScrollTo()

    @Test
    fun admin() {
        show()
        rule.runOnIdle {
            store.party()
            store.says("""{"RoleRights":[[0,${0x7fff}],[1,${0x1ffffff}],[2,${(1 shl 30) - 1}],[10,${0x7fff}]]}""")
            store.says("""{"CustomRoles":[{"id":10,"base":"Member","style":{"name":"Habitué","color":15239088,"protection":5},"perms":{"upload":true,"protection":5}}]}""")
            store.says("""{"RoleIcons":[[10,"rocket"]]}""")
            store.says("""{"RoleKeys":[[5,10]]}""")
            store.says("""{"ChannelGuards":[[2,20]]}""")
            store.says("""{"HiddenChannels":[]}""")
            store.says("""{"NoWhispers":[]}""")
            store.says("""{"PokeLimit":5}""")
            store.says("""{"IdleKick":0}""")
        }
        picture("100-serveur-roles")
        rule.onNodeWithContentDescription("Menu du serveur").performClick()
        tap("Réglages du serveur")
        rule.waitForIdle()
        settle()
        assertEquals(1, engine.asked.count { it.first == "send" && it.second.text() == "GetSettings" })
        val perms = """{"upload":true,"screen_share":true,"kick_power":50,"protection":0}"""
        rule.runOnIdle {
            store.says("""{"Settings":{"name":"Les Copains","motd":"Soirée jeux vendredi","rules":"","password":null,"max_clients":0,"max_file_mb":100,"roles":[{"name":"Membre","color":10856368,"protection":0},{"name":"Modérateur","color":7189412,"protection":50},{"name":"Administrateur","color":15904843,"protection":100}],"member":$perms,"moderator":$perms,"icon":null,"perms_version":3}}""")
        }
        settle()
        picture("101-reglages")
        for ((i, tab) in listOf("Identité", "Accueil", "Accès et limites", "Inactivité", "Rôles et droits").withIndex()) {
            page(tab, "${102 + i}-reglage")
            if (i < 4) back()
        }
        // Un droit retiré au rôle de base, puis un rôle ajouté.
        scroll("Chuchoter")
        tap("Chuchoter")
        settle()
        picture("107-droit-retire")
        scroll("Nouveau rôle")
        tap("Nouveau rôle")
        settle()
        picture("108-nouveau-role")
        tap("Enregistrer")
        settle()
        val rights = engine.sent("SetRoleRights").single().jsonArray.associate { it.jsonArray[0].jsonPrimitive.int to it.jsonArray[1].jsonPrimitive.long }
        assertEquals(0x7fffL and com.zogmate.model.Right.WHISPER.inv(), rights[0])
        assertEquals(rights[0], rights[11])
        assertEquals(2, engine.sent("SetCustomRoles").single().jsonObject["roles"]!!.jsonArray.size)
        assertEquals(0, engine.sent("SetServerBanner").size)
        tap("Réglages du serveur enregistrés.")
        back()
        page("Qui a quel rôle", "109-equipe-attente")
        rule.runOnIdle { store.says("""{"Staff":[{"person":{"identity":"${FakeEngine.ME}","name":"Thomas"},"role":2},{"person":{"identity":"${id(1)}","name":"Léa"},"role":1},{"person":{"identity":"ff","name":"Ancien"},"role":1}]}""") }
        settle()
        picture("109-equipe")
        back()
        page("Bannissements", "110-bannis-attente")
        rule.runOnIdle { store.says("""{"Bans":[{"identity":"ab","ip":null,"nickname":"Trouble","reason":"insultes","by":"Léa","until":1799990000}]}""") }
        settle()
        picture("110-bannis")
        tap("Lever")
        settle()
        rule.onAllNodesWithText("Lever").onLast().performClick()
        settle()
        assertEquals("Trouble", engine.sent("LiftBan").single().jsonObject["nickname"].text())
        back()
        page("Bots", "111-bots-attente")
        rule.runOnIdle {
            store.says("""{"Bots":[{"identity":"b0","name":"Barman","role":0,"reads_all":false,"online":true}]}""")
            store.says("""{"BotToken":{"identity":"b0","token":"secret"}}""")
        }
        settle()
        picture("111-bots")
        back()
        page("Accès aux canaux", "112-canaux")
    }

    @Test
    fun rooms() {
        show()
        rule.runOnIdle {
            store.party()
            store.says("""{"RoleRights":[[0,${0x7fff}],[1,${0x1ffffff}],[2,${(1 shl 30) - 1}]]}""")
            store.says("""{"ChannelGuards":[]}""")
            store.says("""{"HiddenChannels":[]}""")
            store.says("""{"NoWhispers":[]}""")
        }
        rule.onNode(androidx.compose.ui.test.hasScrollToNodeAction()).performScrollToNode(androidx.compose.ui.test.hasText("Partie en cours"))
        rule.onAllNodesWithText("Partie en cours").onFirst().performTouchInput { longClick() }
        settle()
        picture("113-canal")
        tap("Régler le canal")
        settle()
        picture("115-canal-reglages")
        page("Général", "116-canal-general")
        back()
        page("Ambiance", "117-canal-ambiance")
        back()
        page("Qui peut entrer", "118-canal-acces")
        tap("Privé")
        settle()
        picture("119-canal-prive")
        back()
        page("Droits des rôles", "120-canal-droits")
        rule.onAllNodesWithText("Refuser").onFirst().performClick()
        settle()
        tap("Enregistrer")
        settle()
        val order = synchronized(engine.asked) { engine.asked.filter { it.first == "send" }.mapNotNull { (it.second as? JsonObject)?.keys?.first() } }
        assertEquals(listOf("SetChannelAccess", "SetChannelRule", "HideChannel"), order.takeLast(3))
        val access = engine.sent("SetChannelAccess").single().jsonObject["access"]!!.jsonObject
        assertEquals(2, access["guests"]!!.jsonArray.size)
        assertEquals("2", access["rules"]!!.jsonArray.single().jsonObject["deny"].text())
        assertEquals(0, engine.sent("EditChannel").size)
        back()
        back()
        rule.onNode(androidx.compose.ui.test.hasScrollToNodeAction()).performScrollToNode(androidx.compose.ui.test.hasText("Partie en cours"))
        rule.onAllNodesWithText("Partie en cours").onFirst().performTouchInput { longClick() }
        settle()
        tap("Déplacer le canal")
        settle()
        picture("114-ranger")
        tap("Descendre")
        settle()
        assertEquals("4", engine.sent("MoveChannel").single().jsonObject["before"].text())
    }

    @Test
    fun shares() {
        show()
        rule.runOnIdle {
            store.party()
            store.says("""{"ShareReaches":{"open":[{"sharer":40,"nickname":"Inconnu","identity":"zz"},{"sharer":5,"nickname":"Zoé","identity":"${id(4)}"}],"narrow":[]}}""")
            store.says("""{"Viewers":{"sharer":5,"viewers":[1,2,3]}}""")
            store.says("""{"Twitch":[{"identity":"${id(2)}","channel":"max_joue"}]}""")
            store.says("""{"TwitchLive":["max_joue"]}""")
        }
        settle()
        picture("121-partages")
        rule.runOnIdle { store.look(5) }
        settle()
        rule.onNodeWithContentDescription("Regarder aussi Inconnu, à côté").performClick()
        settle()
        assertEquals(listOf(40L), store.now.beside)
        picture("122-deux-partages")
        rule.onNodeWithContentDescription("Voir qui regarde", useUnmergedTree = true)
        rule.runOnIdle { store.look(40) }
        assertEquals(40L to listOf(5L), store.now.watching to store.now.beside)
        rule.runOnIdle { store.says("""{"ShareReaches":{"open":[],"narrow":[]}}""") }
        assertEquals(5L to emptyList<Long>(), store.now.watching to store.now.beside)
        // Le son d'un partage se coupe et revient où il était.
        val zoe = store.now.server!!.people.getValue(5)
        rule.onNodeWithContentDescription("Volume du partage").performClick()
        settle()
        rule.runOnIdle { store.shareVolume(zoe, 0.7f) }
        rule.onNodeWithContentDescription("Couper le son de Zoé").performClick()
        settle()
        assertEquals(0f, store.shareGain(zoe))
        picture("122-volume-coupe")
        rule.onNodeWithContentDescription("Rendre le son de Zoé").performClick()
        assertEquals(0.7f, store.shareGain(zoe))
        rule.runOnIdle { store.look(null) }
        settle()
        rule.runOnIdle { store.raise(true) }
        rule.onNodeWithContentDescription("Partager").performClick()
        settle()
        picture("123-partager")
        tap("Mon canal")
        rule.runOnIdle { store.show(com.zogmate.app.Show.Front) }
        settle()
        assertEquals("Channel", engine.asked.toList().last { it.first == "share" }.second.jsonObject["reach"]!!.jsonArray[0].text())
        rule.runOnIdle { store.says("""{"Viewers":{"sharer":1,"viewers":[2]}}""") }
        settle()
    }

    @Test
    fun chat_media() {
        val home = File(System.getProperty("java.io.tmpdir"), "zog-ecran").apply { deleteRecursively() }
        engine = FakeEngine(ACCOUNT)
        store = Store(engine, object : com.zogmate.app.Shell {}, File(home, "cache"), File(home, "prives") to FakeLock())
        store.started()
        rule.setContent { Root(store, Hands(ways = Ways(Way.Speaker, Way.entries), battery = {}), "sombre") }
        rule.runOnIdle {
            store.party()
            fun file(id: Int, name: String, mime: String) =
                store.says("""{"Chat":{"id":$id,"time":1767002000,"from":2,"from_name":"Léa","from_identity":"${id(1)}","target":{"Channel":1},"text":"","file":{"id":"${id(id)}","name":"$name","size":7340032,"mime":"$mime"}}}""")
            file(90, "vacances.mp4", "video/mp4")
            file(91, "chanson.mp3", "audio/mpeg")
            store.openChat("c1")
        }
        settle()
        picture("124-tchat-medias")
        rule.onNodeWithContentDescription("Écouter chanson.mp3").performClick()
        settle()
        assertEquals("chanson.mp3", engine.asked.toList().last { it.first == "download" }.second.jsonObject["file"]!!.jsonObject["name"].text())
        rule.onNodeWithContentDescription("Émojis", useUnmergedTree = true).performClick()
        settle()
        tap("GIF")
        settle()
        picture("125-gif-sans-cle")
        rule.onNodeWithText("La recherche de GIF n'est pas disponible dans cette version.").assertExists()
        rule.runOnIdle { store.openChat("d2") }
    }

    @Test
    fun kept() {
        val home = File(System.getProperty("java.io.tmpdir"), "zog-garde").apply { deleteRecursively() }
        engine = FakeEngine(ACCOUNT)
        store = Store(engine, object : com.zogmate.app.Shell {}, File(home, "cache"), File(home, "prives") to FakeLock())
        store.started()
        rule.setContent { Root(store, Hands(ways = Ways(Way.Speaker, Way.entries), battery = {}), "clair") }
        rule.runOnIdle {
            store.party()
            store.openChat("d2")
            store.says("""{"KeepPrivate":{"from":2,"days":30,"forget":[]}}""")
        }
        settle()
        picture("126-garder-propose")
        tap("Répondre")
        settle()
        tap("7 jours")
        settle()
        picture("127-garder")
        val said = engine.sent("KeepPrivate").last().jsonObject
        assertEquals(2 to 7, said["client"]!!.jsonPrimitive.int to said["days"]!!.jsonPrimitive.int)
        rule.runOnIdle {
            fun say(id: Int, from: Int, to: Int) =
                store.says("""{"Chat":{"id":$id,"time":${System.currentTimeMillis() / 1000},"from":$from,"from_name":"x","from_identity":"${if (from == 1) FakeEngine.ME else id(1)}","target":{"Client":$to},"text":"gardé $id","file":null}}""")
            say(200, 2, 1)
            say(201, 1, 2)
            // Une coupure : tout revient, sans doublon.
            store.party()
            assertEquals(1, store.now.server!!.dms.count { it.identity == id(1) })
            val lines = store.now.server!!.chats.getValue("d2").mapNotNull { it.message?.id }
            assertEquals(listOf(200L, 201L), lines.filter { it >= 200 })
            store.delete(201)
        }
        settle()
        assertEquals(listOf(201L), engine.sent("KeepPrivate").last().jsonObject["forget"]!!.jsonArray.map { it.jsonPrimitive.long })
        assertEquals(emptyList<Any>(), engine.sent("DeleteMessage"))
    }

    @Test
    fun clip() {
        show()
        rule.runOnIdle { store.party(); store.look(5) }
        settle()
        rule.onNodeWithContentDescription("Garder un clip").performClick()
        settle()
        picture("128-clip")
        rule.onNodeWithText("30 s gardées").assertExists()
        tap("Garder ce moment")
        settle()
        val asked = engine.asked.toList().last { it.first == "clip_save" }.second.jsonObject
        assertEquals("44.5" to "74.5", asked["from"].text() to asked["to"].text())
        picture("129-clip-pret")
        rule.onNodeWithText("Ton clip est prêt").assertExists()
        tap("Envoyer dans Salon")
        settle()
        assertEquals(1, engine.asked.toList().count { it.first == "send_file" })
        assertEquals("clip_close", engine.asked.toList().last { it.first.startsWith("clip") }.first)
    }

    @Test
    fun tour() {
        Local.set { it.copy(toured = false, micChecked = false) }
        show()
        rule.runOnIdle { store.party() }
        settle()
        picture("130-visite-proposee")
        tap("Faire la visite")
        settle()
        for (i in 0 until 4) {
            picture("131-visite-$i")
            if (i < 3) tap("Suivant") else tap("Terminer")
            settle()
        }
        rule.onNodeWithText("On t'entend bien ?").assertExists()
        rule.onAllNodesWithText("Tester").onFirst().performClick()
        settle()
        picture("132-micro")
        engine.mic = """{"level":-25.0,"open":true,"part":1.0,"gain":4.5,"vad_db":-47,"noisy":true}"""
        until { rule.mainClock.advanceTimeBy(100); store.now.account.vadDb == -47 }
        settle()
        picture("133-micro-regle")
        assertEquals(4.5f, store.now.account.micGain)
        tap("Terminer")
        settle()
        assertEquals("mic_close", engine.asked.toList().last { it.first.startsWith("mic_") }.first)
        assertEquals(true, Local.prefs.value.micChecked)
    }

    @Test
    fun notice_settings() {
        show(account = ACCOUNT.dropLast(1) + ""","blocked":{"zz":{"name":"Relou","pokes":true,"whispers":true}}}""")
        tap("Toi")
        rule.onNodeWithText("Sons et notifications").performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Une voix").performScrollTo().performClick()
        settle()
        assertEquals("voice", store.now.account.notices["join"])
        assertEquals("off", store.now.account.notices["shareend"])
        assertEquals("sound", store.now.account.notice("whisper"))
        picture("134-sons")
        rule.onNodeWithText("Choisir son par son").performScrollTo().performClick()
        settle()
        tap("Quelqu'un arrive")
        settle()
        picture("135-son-par-son")
        rule.onAllNodesWithText("Rien").onFirst().performClick()
        settle()
        assertEquals("off", store.now.account.notices["join"])
        rule.runOnIdle { store.unblock("zz") }
        settle()
        assertEquals(0, store.now.account.blocked.size)
    }

    @Test
    fun voice_settings() {
        show()
        tap("Toi")
        tap("Voix")
        settle()
        rule.onNodeWithText("Pièce bruyante").performScrollTo().performClick()
        settle()
        assertEquals(false, store.now.account.denoiseAuto)
        rule.onNodeWithText("Régler à la main").performScrollTo().performClick()
        settle()
        picture("136-voix-main")
        rule.onNodeWithText("Naturel").performScrollTo().performClick()
        settle()
        assertEquals(false, store.now.account.denoise)
        rule.onNodeWithText("Presque aucun traitement, pour un bon micro au calme").assertExists()
    }

    @Test
    fun folders_and_report() {
        show()
        rule.onNodeWithContentDescription("Options de La Guilde").performClick()
        settle()
        tap("Ranger dans un dossier")
        settle()
        tap("Nouveau dossier")
        settle()
        rule.onNode(androidx.compose.ui.test.hasSetTextAction()).performTextInput("Jeux")
        tap("Créer")
        settle()
        assertEquals("Jeux" to 1, store.now.account.folders.single().name to store.now.account.servers.count { it.folder == 1 })
        picture("137-dossiers")
        rule.runOnIdle { store.dropFolder(1) }
        settle()
        assertEquals(0, store.now.account.servers.count { it.folder != 0 })
        val scrubbed = com.zogmate.app.Report.scrub("Thomas chez 82.64.10.20 et [2a01:e0a:1:2::9]:9986 à 18:39:02", com.zogmate.app.Report.names(store.now))
        assertEquals("[moi] chez [serveur] et [adresse]:9986 à 18:39:02", scrubbed)
        tap("Toi")
        rule.onNodeWithText("Signaler un problème").performScrollTo().performClick()
        settle()
        settle()
        picture("138-rapport")
    }

    @Test
    fun spoken_pokes() {
        val heard = mutableListOf<Pair<String, Int>>()
        show(shell = object : com.zogmate.app.Shell {
            override fun speak(text: String, voice: Int, volume: Float, after: Long) { heard += text to voice }
        })
        rule.runOnIdle { store.party() }
        settle()
        rule.onAllNodesWithText("Léa").onFirst().performClick()
        settle()
        rule.onNodeWithText("Poker").performScrollTo().performClick()
        settle()
        rule.onAllNodes(androidx.compose.ui.test.hasSetTextAction()).onLast().performTextInput("Tu viens ?")
        settle()
        tap("Voix masculine")
        settle()
        picture("139-poke-voix")
        assertEquals("Tu viens ?" to 2, heard.last())
        tap("Envoyer")
        settle()
        org.junit.Assert.assertTrue("\"voice\":2" in engine.sent("PokeWith").single().toString())
        val lea = store.now.server!!.people.values.first { it.nickname == "Léa" }
        fun poked() = rule.runOnIdle { store.says("""{"Poke":{"from":${lea.id},"message":"Coucou","voice":3}}""") }
        poked()
        assertEquals("Coucou" to 3, heard.last())
        rule.runOnIdle { store.block(lea, com.zogmate.app.Blocked(pokes = true)) }
        settle()
        heard.clear()
        poked()
        assertEquals(0, heard.size)
    }

    @Test
    fun the_scene_comes_back_from_the_settings() {
        show()
        rule.runOnIdle { store.party() }
        settle()
        tap("Toi")
        rule.onNodeWithText("Application").performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Laisser Zogmate tourner écran éteint").performScrollTo().performClick()
        settle()
        picture("140-application")
    }
}
