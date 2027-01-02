package com.zogmate

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.test.core.app.ApplicationProvider
import com.zogmate.app.Local
import com.zogmate.app.Medals
import com.zogmate.app.Shell
import com.zogmate.app.Store
import com.zogmate.audio.Way
import com.zogmate.audio.Ways
import com.zogmate.core.json
import com.zogmate.flame.Closet
import com.zogmate.model.tr
import com.zogmate.ui.Hands
import com.zogmate.ui.Root
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/**
 * Les écrans de la fiche du Play Store, dans `build/fiche`. Ne tourne que si `ZOGMATE_FICHE` vaut
 * `fr` ou `en` : `tools/play-fiche.js` les met ensuite en page.
 */
@RunWith(RobolectricTestRunner::class)
class ListingTest {
    @get:Rule
    val rule = createComposeRule()
    private lateinit var store: Store
    private val lang = System.getenv("ZOGMATE_FICHE").orEmpty()
    private val french get() = lang == "fr"

    private class Guest(val name: String, val color: Int, val shape: Int, val skin: List<Int>)

    private val me = List(18) { mapOf(3 to 9, 1 to 2)[it] ?: 0 }
    private val guests = listOf(
        Guest("Chloé", 0x8B9CF0, 0x21, List(18) { mapOf(2 to 2)[it] ?: 0 }),
        Guest("Samir", 0xF2A93B, 0x14, List(18) { mapOf(3 to 2, 1 to 2)[it] ?: 0 }),
        Guest("Lucas", 0x5FB99D, 0x35, List(18) { mapOf(3 to 4, 4 to 3)[it] ?: 0 }),
        Guest("Léna", 0xE68AA8, 0x42, List(18) { mapOf(3 to 13, 1 to 1)[it] ?: 0 }),
        Guest("Hugo", 0x4FA8E8, 0x17, List(18) { mapOf(8 to 9, 3 to 16)[it] ?: 0 }),
    )

    @Before
    fun dress() = runBlocking {
        assumeTrue(lang == "fr" || lang == "en")
        Local.open(ApplicationProvider.getApplicationContext())
        Closet.load(ApplicationProvider.getApplicationContext())
        Medals.load(ApplicationProvider.getApplicationContext())
        Local.set { it.copy(toured = true, micChecked = true) }
    }

    private fun says(what: String) = rule.runOnIdle { store.says(what) }

    private fun settle() = repeat(10) {
        Thread.sleep(60)
        runBlocking { withContext(Dispatchers.IO) {}; withContext(Dispatchers.Default) {} }
        rule.mainClock.advanceTimeBy(300)
        rule.waitForIdle()
    }

    private fun picture(name: String) {
        settle()
        val view = (rule.onAllNodes(isRoot()).onLast().fetchSemanticsNode().root as ViewRootForTest).view.rootView
        val image = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        rule.runOnUiThread { view.draw(Canvas(image)) }
        File("build/fiche/$lang-$name.png").apply { parentFile!!.mkdirs() }.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    /** Un serveur où il se passe quelque chose, avec des gens habillés et des messages dans la langue de la fiche. */
    private fun open() {
        val engine = FakeEngine(
            """{"terms":1,"nickname":"Alex","language":"$lang","shape":18,"skin":$me,"lobby_place":1,"lobby_light":2,"look":{"name":16732203},"look_set":true,"sparks_receipt":{"body":"avant","signature":"s"},
            "servers":[{"address":"Les-Copains#K7QF2M9XTB","name":"${if (french) "Les Copains" else "The Squad"}","favorite":true}]}""",
        )
        store = store(engine, object : Shell {})
        store.started()
        rule.setContent { Root(store, Hands(ways = Ways(Way.Speaker, listOf(Way.Speaker, Way.Earpiece)), battery = {}), "sombre") }
        val names = if (french) listOf("Accueil", "Salon jeux", "Cinéma", "idées") else listOf("Lounge", "Game room", "Movie night", "ideas")
        rule.runOnIdle {
            store.connect("Les-Copains#K7QF2M9XTB")
            val people = guests.mapIndexed { i, g -> """{"id":${i + 2},"nickname":"${g.name}","channel":${if (i < 3) 1 else 2},"role":"${if (i == 0) "Moderator" else "Member"}","identity":"${id(i + 1)}"}""" }
            store.says(
                """{"Welcome":{"protocol":54,"your_id":1,"server_name":"${if (french) "Les Copains" else "The Squad"}","motd":"","rules":"",
                "channels":[${names.mapIndexed { i, n -> """{"id":${i + 1},"parent":null,"name":"$n","topic":"","permanent":true,"has_password":false,"max_clients":null,"position":${i + 1}}""" }.joinToString()}],
                "clients":[{"id":1,"nickname":"Alex","channel":1,"role":"Admin","identity":"${FakeEngine.ME}"},${people.joinToString()}],
                "permissions":{"upload":true,"screen_share":true,"create_channels":true,"poke":true,"global_chat":true,"max_file_bytes":104857600},
                "roles":[{"name":"${if (french) "Membre" else "Member"}","color":10856368,"protection":0},{"name":"${if (french) "Modérateur" else "Moderator"}","color":7189412,"protection":50},{"name":"Admin","color":15904843,"protection":100}],"icon":null}}""",
            )
            store.says("""{"Extras":{"tag":"K7QF2","banner":null,"channels":[{"id":4,"text_only":true,"banner":null}]}}""")
            store.says("""{"Looks":[{"identity":"${FakeEngine.ME}","name":16732203},${guests.mapIndexed { i, g -> """{"identity":"${id(i + 1)}","name":${g.color}}""" }.joinToString()}]}""")
            store.says("""{"Shapes":[${guests.mapIndexed { i, g -> """["${id(i + 1)}",${g.shape}]""" }.joinToString()}]}""")
            store.says("""{"Skins":[${guests.mapIndexed { i, g -> """["${id(i + 1)}",${g.skin}]""" }.joinToString()}]}""")
            store.says("""{"Receipts":[${guests.indices.joinToString { """{"identity":"${id(it + 1)}","body":"tout","signature":"s"}""" }}]}""")
            store.says("\"Described\"")
        }
        settle()
    }

    private fun talk() = rule.runOnIdle {
        var n = 10
        fun say(from: Int, fr: String, en: String) {
            val name = if (from == 1) "Alex" else guests[from - 2].name
            store.says("""{"Chat":{"id":${++n},"time":${1767000000L + n * 40},"from":$from,"from_name":"$name","from_identity":"${if (from == 1) FakeEngine.ME else id(from - 1)}","target":{"Channel":1},"text":${JsonPrimitive(if (french) fr else en)},"file":null}}""")
        }
        say(2, "Qui est là ce soir ?", "Who's in tonight?")
        say(3, "Moi, je finis de manger et j'arrive", "Me, finishing dinner and I'm in")
        say(4, "On lance une partie de Gribouille ?", "Round of Scribble, anyone?")
        say(1, "Carrément ! Je préviens Léna et Hugo", "Yes! I'll tell Léna and Hugo")
        say(2, "On vote ?", "Shall we vote?")
        val answers = if (french) """"Gribouille","Loup-garou","Poker"""" else """"Scribble","Werewolf","Poker""""
        store.says("""{"Cards":[[15,{"body":{"Poll":{"question":"${if (french) "Ce soir, on joue à…" else "Tonight we play…"}","answers":[$answers],"multiple":false,"duration":86400}},"ends":0,"votes":[{"by":["a","b","c"],"names":["Léna","Samir","Lucas"]},{"by":["d"],"names":["Hugo"]},{"by":[],"names":[]}]}]]}""")
        store.says("""{"Reactions":{"id":14,"reactions":[{"emoji":"🔥","by":["${FakeEngine.ME}","x"],"names":["Alex","Chloé"]},{"emoji":"🎉","by":["y"],"names":["Samir"]}]}}""")
        say(3, "Gribouille, évidemment", "Scribble, obviously")
    }

    private fun call() = rule.runOnIdle {
        store.raise(true)
        store.handle(json.parseToJsonElement("""{"on":"voices","speaking":[2],"whisperers":[],"me":false,"whispering":false}""").jsonObject)
    }

    private fun tap(text: String) = rule.onAllNodesWithText(tr(text)).onFirst().performClick()

    /** La garde-robe : une flamme parée, à la page des chapeaux. */
    private fun wardrobe() {
        val now = System.currentTimeMillis() / 1000
        rule.runOnIdle {
            store.handle(json.parseToJsonElement(
                """{"on":"sparks","action":"open","answer":{"state":{"balance":1240,"sponsor_code":"K7QF2M","sponsored":false,"together":0,"firsts":[],"days":12,"today":35,"week":2,"daily":{"day":${now / 86400},"voice":[true,600],"blocks":2,"share":[false,240],"game":[false,0],"crowd":[false,0],"quests":[],"week":false},"gains":[],"received":[],"presents":[],"stake":null},"receipt":{"body":"moi","signature":"s"},"ticket":null},
                "owned":{"identity":"${FakeEngine.ME}","all":false,"items":[[3,9],[1,2]],"since":${now / 86400}}}""",
            ).jsonObject)
            store.raise(false)
        }
        settle()
        tap("Toi")
        settle()
        rule.onAllNodesWithText(tr("Ta flamme")).onLast().performScrollTo().performClick()
        settle()
        rule.onAllNodes(hasScrollToNodeAction())[0].performScrollToNode(hasText(tr("Chapeau")))
        tap("Chapeau")
    }

    private fun sketch() {
        val seats = (0..3).joinToString { i -> """{"identity":"${if (i == 0) FakeEngine.ME else id(i)}","name":"${if (i == 0) "Alex" else guests[i - 1].name}","here":true,"paid":false,"score":${listOf(310, 420, 180, 250)[i]}}""" }
        says("""{"Games":[]}""")
        says("""{"Table":{"id":"draw","channel":1,"setup":{"Draw":{"rounds":3,"seconds":80,"english":${!french},"words":[],"only_mine":false}},"custom":0,"host":"${FakeEngine.ME}","seats":[$seats],"me":0,"stage":{"Draw":{"phase":"Drawing","round":1,"artist":0,"word":"${if (french) "maison" else "house"}","choices":[],"found":[2],"gains":[]}},"left":48000,"total":80000}}""")
        settle()
        says("""{"Inked":{"fresh":true,"strokes":[
            {"Line":{"start":true,"ink":12,"width":14,"points":[[0,700],[250,680],[600,705],[900,680],[1200,700]]}},{"Fill":{"ink":12,"at":[600,800]}},
            {"Line":{"start":true,"ink":1,"width":14,"points":[[360,700],[360,420],[760,420],[760,700],[360,700]]}},{"Fill":{"ink":9,"at":[420,640]}},
            {"Line":{"start":true,"ink":1,"width":14,"points":[[310,425],[560,210],[810,425],[310,425]]}},{"Fill":{"ink":7,"at":[560,330]}},
            {"Line":{"start":true,"ink":1,"width":12,"points":[[510,698],[510,545],[610,545],[610,698]]}},{"Fill":{"ink":4,"at":[560,620]}},
            {"Line":{"start":true,"ink":1,"width":12,"points":[[400,470],[475,470],[475,540],[400,540],[400,470]]}},{"Fill":{"ink":15,"at":[437,505]}},
            {"Line":{"start":true,"ink":1,"width":12,"points":[[645,470],[720,470],[720,540],[645,540],[645,470]]}},{"Fill":{"ink":15,"at":[682,505]}},
            {"Line":{"start":true,"ink":10,"width":70,"points":[[1000,170],[1030,170]]}},
            {"Line":{"start":true,"ink":4,"width":24,"points":[[960,690],[962,560]]}},
            {"Line":{"start":true,"ink":11,"width":70,"points":[[930,520],[990,500],[960,450],[940,490]]}}]}}""")
        says("""{"Said":{"Guess":{"seat":1,"text":"${if (french) "un garage" else "a garage"}","secret":false}}}""")
        says("""{"Said":{"Found":{"seat":2}}}""")
    }

    private fun wolves() {
        val seats = (0..5).joinToString { i -> """{"identity":"${if (i == 0) FakeEngine.ME else id(i)}","name":"${if (i == 0) "Alex" else guests[i - 1].name}","here":true,"paid":false,"score":0}""" }
        says("""{"Table":{"id":"wolves","channel":1,"setup":{"Wolves":{"wolves":0,"seer":true,"witch":true,"hunter":true,"cupid":true,"girl":true,"mayor":true,"reveal":true,"talk":120}},"custom":0,"host":"${FakeEngine.ME}","seats":[$seats],"me":0,
            "stage":{"Wolves":{"phase":"Roles","day":1,"role":"Witch","known":[[0,"Witch"]],"dead":[],"lovers":null,"mayor":null,"acting":null,"may":true,"shown":null,"victim":null,"heal":true,"poison":true,"healed":false,"marks":[],"glimpse":null,"voted":[],"ballots":[],"news":[],"chased":null,"ending":null,"winners":[]}},"left":48000,"total":80000}}""")
    }

    @Test
    fun phone() = shots("")

    @Test
    @Config(qualifiers = "w800dp-h1280dp-xhdpi")
    fun tablet() = shots("tablette-")

    private fun shots(kind: String) {
        open()
        call()
        picture("${kind}appel")
        // Le lobby ne se propose que sur un grand écran.
        if (kind.isNotEmpty()) {
            tap("Lobby")
            picture("${kind}lobby")
            tap("Appel")
        }
        rule.runOnIdle { store.raise(false) }
        talk()
        rule.runOnIdle { store.openChat("c1") }
        picture("${kind}tchat")
        rule.runOnIdle { store.openChat(null) }
        picture("${kind}serveur")
        wardrobe()
        picture("${kind}garde-robe")
        sketch()
        picture("${kind}jeu")
        wolves()
        picture("${kind}loup")
    }
}
