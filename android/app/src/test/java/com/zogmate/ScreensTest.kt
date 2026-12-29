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
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

private const val ACCOUNT = """{"nickname":"Thomas","language":"fr","servers":[{"address":"Les-Copains#K7QF2M9XTB","name":"Les Copains","favorite":true},
{"address":"Guilde#A1B2C3D4E5","name":"La Guilde"},{"address":"82.64.10.20","name":""}],"friends":[{"identity":"aa11","name":"Camille","rendezvous":"k","last_server":"x","last_server_name":"La Guilde","last_seen":1766990000},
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
        com.zogmate.app.Medals.load(ApplicationProvider.getApplicationContext())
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

    /** Le lobby de chaque lieu, le jour et la nuit, puis ses réglages. */
    @Test
    fun lobby() {
        show(account = ACCOUNT.dropLast(1) + ""","lobby_place":1,"lobby_light":2}""")
        rule.runOnIdle { store.party() }
        rule.onNodeWithContentDescription("Voir le lobby en grand").performClick()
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
        org.junit.Assert.assertTrue(engine.sent("Game").any { "Line" in it.toString() })
        says(table("Draw", sketchy, """{"Draw":{"phase":"Reveal","round":1,"artist":1,"word":"chat perché","choices":[],"found":[0,2],"gains":[[0,120],[2,90],[1,60]]}}""", 5, scores = true))
        says("""{"Cheered":{"seat":2,"emoji":"😂"}}""")
        images()
        picture("45-reponse")
        says(table("Draw", sketchy, """{"Over":[1,0,2,3,4]}""", 5, scores = true))
        images()
        picture("46-podium")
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
        rule.onNodeWithContentDescription("Raccrocher").performClick()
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
        repeat(100) {
            rule.waitForIdle()
            if (done()) return
            Thread.sleep(20)
        }
        throw AssertionError("toujours pas")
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
        "feedbacks":[{"n":1,"at":1766990000,"excerpt":"Ajouter un thème vert","status":"accepted","gains":[[1766990000,50]]}],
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
        rule.onNodeWithContentDescription("Offrir").performClick()
        settle()
        picture("98-offrir")
        tap("Annuler")
        settle()
        reveal(0, "Packs")
        images()
        picture("99-packs")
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
        org.junit.Assert.assertEquals(1, asked("\"stake\":{\"table\":\"poker\",\"amount\":50}"))
        says(felt(table("Poker", """{"stake":0,"seconds":30,"level":4}""", "\"Waiting\"", 3), 2))
        registry("\"open\"", wallet(5000))
        images()
        picture("56-poker-cashgame")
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
        org.junit.Assert.assertTrue(engine.sent("PokeWith").single().toString().contains("\"style\":1"))
    }
}
