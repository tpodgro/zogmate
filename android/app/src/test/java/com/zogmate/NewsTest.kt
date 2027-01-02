package com.zogmate

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ApplicationProvider
import com.zogmate.app.Local
import com.zogmate.app.Store
import com.zogmate.audio.Way
import com.zogmate.audio.Ways
import com.zogmate.core.json
import com.zogmate.flame.Closet
import com.zogmate.model.Goods
import com.zogmate.model.Move
import com.zogmate.model.Shop
import com.zogmate.model.text
import com.zogmate.ui.Hands
import com.zogmate.ui.Root
import com.zogmate.ui.Sort
import com.zogmate.ui.sort
import com.zogmate.ui.told
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

private const val CODE = "ABCD-EFGH-JKMN-PQRS-TVWX-YZ23"

/** Ce qui est venu avec les versions 0.49.0 à 0.51.0 de l'application Windows. */
@RunWith(RobolectricTestRunner::class)
class NewsTest {
    @get:Rule
    val rule = createComposeRule()
    private lateinit var store: Store
    private lateinit var engine: FakeEngine

    @Before
    fun dress() = runBlocking {
        Local.open(ApplicationProvider.getApplicationContext())
        Closet.load(ApplicationProvider.getApplicationContext())
        com.zogmate.app.Medals.load(ApplicationProvider.getApplicationContext())
        Local.set { it.copy(toured = true, micChecked = true) }
    }

    private fun show(more: String = "", joined: MutableList<String> = mutableListOf(), account: String = """{"terms":1,"nickname":"Thomas","language":"fr",
        "servers":[{"address":"Les-Copains#K7QF2M9XTB","name":"Les Copains","favorite":true},{"address":"Guilde#A1B2C3D4E5","name":"La Guilde"}]$more}""") {
        engine = FakeEngine(account)
        store = store(engine)
        store.started()
        rule.setContent { Root(store, Hands(ways = Ways(Way.Speaker, Way.entries), battery = {}, join = { joined += it }), "sombre") }
    }

    private fun settle() = repeat(10) { rule.waitForIdle(); Thread.sleep(25); org.robolectric.shadows.ShadowLooper.idleMainLooper() }
    private fun tap(text: String) { rule.onAllNodesWithText(text).onFirst().performClick(); settle() }
    private fun open(text: String) { rule.onAllNodesWithText(text).onLast().performScrollTo().performClick(); settle() }
    private fun tells(event: String) { rule.runOnIdle { store.handle(json.parseToJsonElement(event).jsonObject) }; settle() }
    private fun picture(name: String) {
        rule.waitForIdle()
        val view = (rule.onAllNodes(isRoot()).onLast().fetchSemanticsNode().root as ViewRootForTest).view.rootView
        val image = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        rule.runOnUiThread { view.draw(Canvas(image)) }
        File("build/ecrans/$name.png").apply { parentFile!!.mkdirs() }.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun asked(what: String) = synchronized(engine.asked) { engine.asked.filter { it.first == "sparks" }.map { it.second.toString() } }.count { what in it }
    /** Une barbe qui se vend. */
    private val paid by lazy { (1..40).first { (Shop.price(8, it) ?: 0) > 0 } }
    private val day = System.currentTimeMillis() / 86_400_000
    private fun registry(action: String, balance: Int = 900, more: String = "", owned: String = "[[3,5]]", wishes: String = "[]") = tells(
        """{"on":"sparks","action":$action,"answer":{"state":{"balance":$balance,"sponsor_code":"K7QF2M","sponsored":false,"firsts":[],"sending":{"from":0,"left":300,"gifts":true},
        "history":true,"invites":true,"shop":{"day":$day,"items":[[[3,7],560],[[8,$paid],210]]}$more},"receipt":{"body":"moi","signature":"s$owned$wishes"},"ticket":null},
        "owned":{"identity":"${FakeEngine.ME}","all":false,"items":$owned,"since":20300,"wishes":$wishes}}""",
    )

    @Test
    fun rescue_code_is_read_however_it_comes() {
        assertEquals(CODE.replace("-", ""), com.zogmate.ui.rescueIn(CODE.lowercase()))
        assertEquals(CODE, com.zogmate.ui.grouped(CODE.replace("-", "")))
        // Son image se relit, même réduite.
        val sheet = com.zogmate.ui.rescueSheet("Thomas#7QK2M", CODE)
        File("build/ecrans/160-secours-image.png").apply { parentFile!!.mkdirs() }.outputStream().use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
        assertEquals(CODE.replace("-", ""), com.zogmate.ui.rescueImage(sheet))
        assertEquals(CODE.replace("-", ""), com.zogmate.ui.rescueImage(Bitmap.createScaledBitmap(sheet, 760, 440, true)))
        show(account = """{"language":"fr"}""")
        tap("J'ai déjà Zogmate sur mon PC")
        open("J'ai un code de secours")
        rule.onNodeWithContentDescription("Ton code de secours").performTextInput(CODE.take(13))
        picture("161-secours-saisie")
        rule.onNodeWithContentDescription("Ton code de secours").performTextInput(CODE.drop(13))
        settle()
        assertEquals(CODE, engine.asked.toList().last { it.first == "claim" }.second.jsonObject["code"].text())
    }

    @Test
    fun rescue_section() {
        show(""","rescue":"$CODE"""")
        tap("Toi")
        open("Mes appareils")
        rule.onNodeWithText("Voir mon code").performScrollTo()
        picture("162-secours")
        open("Voir mon code")
        picture("163-secours-code")
        tap("C'est noté")
        assertEquals("true", engine.doc["backed_up"].text())
    }

    @Test
    fun invitation_code_at_first_launch() {
        show(account = """{"language":"fr"}""")
        rule.onNodeWithText("Ton pseudo").performTextInput("Thomas")
        rule.onNodeWithText("Celui d'un ami ou d'un créateur").performTextInput("to")
        settle()
        rule.onNodeWithText("Ce code n'est pas complet. Corrige-le, ou laisse vide.").assertExists()
        rule.onNodeWithText("to").performTextInput("mazki")
        settle()
        picture("164-bienvenue-code")
        open("C'est parti")
        assertEquals("tomazki".toSet(), engine.doc["sponsor_code"].text()!!.toSet())
    }

    @Test
    fun another_server_at_a_glance() {
        val joined = mutableListOf<String>()
        show(joined = joined)
        rule.runOnIdle { store.party() }
        settle()
        rule.runOnIdle { store.peek(store.now.account.servers.find { it.address.startsWith("Guilde") }!!) }
        settle()
        assertEquals("Guilde#A1B2C3D4E5", engine.asked.toList().last { it.first == "glance" }.second.jsonObject["server"].text())
        tells("""{"on":"glance","server":"Guilde#A1B2C3D4E5","seen":{"name":"La Guilde","channels":[
            {"id":1,"parent":null,"name":"Taverne","topic":"","permanent":true,"has_password":false,"max_clients":null,"position":1},
            {"id":2,"parent":null,"name":"Annonces","topic":"","permanent":true,"has_password":false,"max_clients":null,"position":2},
            {"id":3,"parent":null,"name":"Bureau","topic":"","permanent":true,"has_password":false,"max_clients":null,"position":3}],
            "clients":[{"id":4,"nickname":"Camille","channel":1,"muted":true,"deafened":false,"role":"Member","sharing":false,"identity":"${id(40)}"}],"text_only":[2],"shut":[3],"shapes":[],"looks":[]}}""")
        picture("165-coup-oeil")
        rule.onNodeWithText("Camille").assertExists()
        tap("Taverne")
        picture("166-coup-oeil-canal")
        tap("Entrer dans le canal")
        assertEquals(listOf("Guilde#A1B2C3D4E5"), joined)
        // Un serveur d'avant le dit.
        tells("""{"on":"glance","server":"Guilde#A1B2C3D4E5","error":"x","old":true}""")
        rule.onNodeWithText("Ce serveur est trop ancien pour montrer ses canaux sans y entrer.").assertExists()
    }

    @Test
    fun history() {
        fun move(change: Long, what: String) = Move(1_766_990_000, change, json.parseToJsonElement(what))
        val all = listOf(
            move(10, """{"gain":"voice"}""") to Sort.Earned, move(100, """{"gain":{"code":"vip"}}""") to Sort.Received, move(5, "\"season\"") to Sort.Earned,
            move(20, """{"received":"aa11"}""") to Sort.Received, move(-20, """{"sent":"aa11"}""") to Sort.Sent, move(-90, """{"offered":{"to":"aa11","items":[[3,7]]}}""") to Sort.Sent,
            move(-800, """{"bought":[3,7]}""") to Sort.Spent, move(800, """{"returned":[[3,7],[4,1]]}""") to Sort.Spent, move(-50, "\"bet\"") to Sort.Played,
            move(-5, "\"adjusted\"") to Sort.Spent, move(5, "\"unknown\"") to Sort.Received, move(5, """{"plus_tard":1}""") to Sort.Received,
        )
        for ((m, sort) in all) { assertEquals("${m.what}", sort, m.sort()); assertTrue(m.told { "Camille" }.first.isNotBlank()) }
        show()
        rule.runOnIdle { store.party() }
        registry("\"open\"")
        tap("Toi")
        open("Sparks")
        open("Historique de tes Sparks")
        assertTrue(asked("history") > 0)
        registry("\"history\"", more = ""","moves":[${all.mapIndexed { i, (m, _) -> """{"at":${1_766_990_000 + i * 20_000},"change":${m.change},"what":${m.what}}""" }.joinToString()}]""")
        picture("167-historique")
        rule.onNodeWithText("Achat", substring = true).assertExists()
        rule.onAllNodes(hasScrollToNodeAction()).onLast().performScrollToNode(hasText("Jeux"))
        rule.onAllNodesWithText("Jeux").onLast().performClick()
        settle()
        rule.onNodeWithText("Mise dans une partie").assertExists()
        rule.onAllNodesWithText("Achat", substring = true).fetchSemanticsNodes().let { assertEquals(0, it.size) }
    }

    /** La vitrine, les envies, les favoris et les tenues. */
    @Test
    fun closet() {
        show()
        rule.runOnIdle { store.party() }
        registry("\"open\"")
        val hat = Goods.Item(3, 7)
        assertEquals(560, Shop.cost(hat, null))
        tap("Toi")
        open("Ta flamme")
        fun reveal(list: Int, text: String) { rule.onAllNodes(hasScrollToNodeAction())[list].performScrollToNode(hasText(text)); tap(text) }
        reveal(0, "Vitrine")
        picture("168-vitrine")
        reveal(1, Shop.name(hat))
        tap("Débloquer l'objet")
        assertEquals(1, asked("""{"deal":{"item":[3,7],"price":560}}"""))
        registry("""{"deal":{"item":[3,7],"price":560}}""", 340, owned = "[[3,5],[3,7]]")
        assertEquals(7, store.now.account.skin.getOrNull(3))
        // Un appui long garde un objet, ou l'ajoute aux envies.
        val beard = Shop.name(Goods.Item(8, paid))
        rule.onAllNodes(hasScrollToNodeAction())[1].performScrollToNode(hasText(beard))
        rule.onAllNodesWithText(beard).onFirst().performTouchInput { longClick() }
        settle()
        picture("169-options")
        tap("Ajouter à mes favoris")
        assertEquals("[[8,$paid]]", engine.doc["favorites"].toString())
        rule.onAllNodesWithText(beard).onFirst().performTouchInput { longClick() }
        settle()
        tap("Ajouter à ma liste d'envies")
        assertEquals(1, asked("""{"wish":{"item":[8,$paid],"on":true}}"""))
        registry("""{"wish":{"item":[8,$paid],"on":true}}""", 340, owned = "[[3,5],[3,7]]", wishes = "[[8,$paid]]")
        picture("170-envies")
        reveal(0, "Favoris")
        rule.onAllNodesWithText(beard).onFirst().assertExists()
        picture("171-favoris")
        reveal(0, "Mes tenues")
        tap("Enregistrer cette tenue")
        tap("Enregistrer")
        assertEquals(listOf("Tenue 1"), store.now.account.outfits.map { it.name })
        assertEquals(7, store.now.account.outfits[0].skin[3])
        picture("172-tenues")
        // Tout enlever, puis remettre la tenue d'un toucher.
        // Une bulle passe devant ce bouton pendant l'essai.
        rule.onNodeWithContentDescription("Tout enlever").performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick)
        settle()
        assertEquals(0, store.now.account.skin.getOrNull(3) ?: 0)
        reveal(1, "Tenue 1")
        assertEquals(7, store.now.account.skin.getOrNull(3))
        rule.onNodeWithContentDescription("Modifier « Tenue 1 »").performClick()
        settle()
        picture("173-tenue")
        tap("Supprimer")
        assertEquals(0, store.now.account.outfits.size)
    }

    @Test
    fun notes() {
        for (english in listOf(false, true)) {
            val all = com.zogmate.ui.notes(ApplicationProvider.getApplicationContext<android.content.Context>().assets, english)
            assertTrue(all.size >= 20)
            val sorted = all.map { n -> n.version.split('.').map { it.toInt() } }
            assertEquals(sorted.sortedWith(compareBy({ -it[0] }, { -it[1] }, { -it[2] })), sorted)
            for (n in all) assertTrue(n.version, n.title.isNotBlank() && n.lines.isNotEmpty())
        }
        show()
        tap("Toi")
        open("Nouveautés")
        picture("174-nouveautes")
    }

    @Test
    fun addresses_in_links() {
        val guild = "Guilde#K7QF2M9XTB"
        for ((text, address) in listOf(
            "http://vocal.exemple.fr" to "vocal.exemple.fr", "https://vocal.exemple.fr:9988/" to "vocal.exemple.fr:9988",
            "https://steamcommunity.com/linkfilter/?u=http%3A%2F%2Fvocal.exemple.fr" to "vocal.exemple.fr",
            "https://app.zogmate.com/?s=Guilde%23K7QF2M9XTB" to guild, guild to guild, "zogmate://Guilde%23K7QF2M9XTB" to guild,
        )) assertEquals(text, address, com.zogmate.app.addressIn(text))
        assertEquals(null, com.zogmate.app.addressInLink("https://exemple.fr@ailleurs.fr"))
        assertNotNull(com.zogmate.app.Lens().flipped())
    }

    // --- Conditions, blocage, signalement, suppression ------------------------------------------

    @Test
    fun terms_come_first() {
        show(account = """{"nickname":"Thomas","language":"fr"}""")
        picture("175-conditions")
        rule.onNodeWithText("Serveurs").assertDoesNotExist()
        rule.onNodeWithText("J'accepte").performScrollTo().performClick()
        settle()
        assertEquals(com.zogmate.app.TERMS, store.now.account.terms)
        rule.onAllNodesWithText("Serveurs").onFirst().assertExists()
    }

    @Test
    fun starting_accepts_the_terms() {
        show(account = """{"language":"fr"}""")
        picture("176-bienvenue")
        rule.onAllNodes(androidx.compose.ui.test.hasSetTextAction())[0].performTextInput("Zoé")
        open("C'est parti")
        assertEquals(com.zogmate.app.TERMS, store.now.account.terms)
    }

    @Test
    fun a_blocked_person_is_gone() {
        show(""","friends":[{"name":"Léa","identity":"${com.zogmate.id(1)}"}]""")
        rule.runOnIdle { store.party() }
        settle()
        val lea = store.now.server!!.people.values.first { it.nickname == "Léa" }
        val said = store.now.server!!.chats.size
        rule.runOnIdle { store.shutOut(lea.identity, lea.nickname) }
        settle()
        val tuned = synchronized(engine.asked) { engine.asked.last { it.first == "person" && it.second.jsonObject["client"].text() == "${lea.id}" } }.second.jsonObject
        assertEquals("0.0", tuned["volume"].text())
        assertEquals(emptyList<Any>(), store.now.account.friends.filter { it.identity == lea.identity })
        rule.runOnIdle {
            store.says("""{"Chat":{"id":9001,"from":${lea.id},"from_name":"Léa","from_identity":"${lea.identity}","target":{"Client":${store.now.server!!.me}},"text":"Réponds !","time":1799990000}}""")
            store.says("""{"FriendRequest":{"from":${lea.id},"rendezvous":"x"}}""")
        }
        settle()
        assertEquals(said, store.now.server!!.chats.size)
        org.junit.Assert.assertTrue(store.now.server!!.requests.isEmpty())
        tap("Toi")
        open("Sons et notifications")
        rule.onNodeWithText("Tout").performScrollTo()
        open("Débloquer")
        assertEquals(emptyMap<String, String>(), store.now.account.shutOut)
    }

    @Test
    fun someone_is_reported() {
        show()
        rule.runOnIdle { store.party() }
        settle()
        registry(""""open"""")
        val lea = store.now.server!!.people.values.first { it.nickname == "Léa" }
        rule.onAllNodesWithText("Léa").onFirst().performScrollTo().performClick()
        settle()
        rule.onNodeWithText("Bloquer cette personne").performScrollTo()
        picture("177-fiche")
        open("Signaler")
        open("Haine ou discrimination")
        picture("178-signaler")
        open("Envoyer")
        assertEquals(1, asked("SIGNALEMENT : Haine ou discrimination"))
        assertEquals(1, asked(lea.identity))
        registry("""{"feedback":{"topic":"other","text":"x","version":"1","name":"Thomas"}}""")
        assertEquals("Léa", store.now.account.shutOut[lea.identity])
        rule.onNodeWithText("Signaler Léa").assertDoesNotExist()
    }

    @Test
    fun the_account_is_deleted() {
        show(""","rescue":"$CODE"""")
        registry(""""open"""")
        tap("Toi")
        open("Supprimer mon compte")
        picture("179-supprimer")
        open("Tout supprimer")
        assertEquals(1, asked("erase"))
        registry(""""erase"""", 0)
        settle()
        assertEquals(1, synchronized(engine.asked) { engine.asked.count { it.first == "rescue_drop" } })
        org.junit.Assert.assertTrue(store.now.account.sparksErased)
    }
}
