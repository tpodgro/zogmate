package com.zogmate

import com.zogmate.app.Store
import com.zogmate.app.codeIn
import com.zogmate.app.codeOf
import com.zogmate.app.newer
import com.zogmate.app.sameServer
import com.zogmate.app.tagOf
import com.zogmate.model.Lang
import com.zogmate.model.may
import com.zogmate.model.Right
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Ce que les évènements du serveur font de l'état de l'app. */
@RunWith(RobolectricTestRunner::class)
class ReducerTest {
    private val engine = FakeEngine("""{"nickname":"Thomas","language":"fr"}""")
    private lateinit var store: Store
    private val s get() = store.now.server!!

    /** Une capture part toujours assez légère. */
    @Test
    @org.robolectric.annotation.GraphicsMode(org.robolectric.annotation.GraphicsMode.Mode.NATIVE)
    fun lightPictures() {
        val dice = java.util.Random(1)
        val noise = android.graphics.Bitmap.createBitmap(1500, 3000, android.graphics.Bitmap.Config.ARGB_8888)
        noise.setPixels(IntArray(1500 * 3000) { dice.nextInt() or (0xff shl 24) }, 0, 1500, 0, 0, 1500, 3000)
        val jpeg = com.zogmate.ui.lightJpeg(noise)!!
        assertTrue(jpeg.size <= com.zogmate.model.Rules.PICTURE_MAX)
        val small = com.zogmate.ui.lightJpeg(android.graphics.Bitmap.createBitmap(360, 640, android.graphics.Bitmap.Config.ARGB_8888))!!
        val sent = android.graphics.BitmapFactory.decodeByteArray(small, 0, small.size)
        assertEquals(360 to 640, sent.width to sent.height)
    }

    @Before
    fun party() {
        store = store(engine)
        store.started()
        store.party()
    }

    @Test
    fun welcome_fills_the_tree() {
        assertEquals(listOf("Salon", "Partie en cours", "idées", "Bureau"), s.children(null).map { it.name })
        assertEquals(listOf("Équipe bleue"), s.children(2).map { it.name })
        assertEquals(listOf("Léa", "Max", "Nour", "Thomas"), s.inside(1).map { it.nickname })
        assertTrue(s.may(Right.BAN))
        assertEquals("Les Copains", store.now.account.servers.single().name)
    }

    @Test
    fun messages_go_where_they_belong() {
        assertEquals(1, s.unread["s"])
        assertEquals(1, s.unread["d2"])
        assertEquals("Léa", s.dms.single().name)
        store.openChat("d2")
        assertNull(s.unread["d2"])
        store.says("""{"MessageDeleted":{"id":11}}""")
        assertFalse(s.chats.getValue("c1").any { it.message?.id == 11L })
    }

    @Test
    fun people_come_move_and_leave() {
        store.says("""{"ClientMoved":{"id":2,"channel":5}}""")
        assertEquals(5L, s.people[2]?.channel)
        store.says("""{"ClientLeft":{"id":2,"reason":""}}""")
        assertNull(s.people[2])
        // Elle revient sous un autre numéro : sa discussion la suit.
        store.says("""{"ClientJoined":{"id":40,"nickname":"Léa","channel":1,"muted":false,"deafened":false,"role":"Member","sharing":false,"identity":"${s.dms.single().identity}"}}""")
        assertEquals("d40", s.dms.single().key)
        assertEquals(1, s.unread["d40"])
    }

    @Test
    fun codes_read_like_everywhere_else() {
        assertEquals("K7QF2M9XTB", codeIn("Les-Copains#k7qf2m9xtb"))
        assertNull(codeIn("82.64.10.20"))
        assertTrue(sameServer("Avant#K7QF2M9XTB", "Après#K7QF2M9XTB"))
        assertEquals(10, codeOf(FakeEngine.ME).length)
        assertEquals(codeOf(FakeEngine.ME).take(5), tagOf(FakeEngine.ME))
        assertTrue(newer("0.34.0", "0.33.9"))
        assertFalse(newer("0.33.0", "0.33.0"))
        Lang.english = false
    }

    /** Le cadre suit le doigt, comme sur PC, sans jamais sortir de l'image. */
    @Test
    fun framing() {
        val plain = com.zogmate.app.Lens()
        assertEquals(1280f to 720f, plain.view(1280, 720))
        assertEquals(720f to 720f, plain.copy(shape = "square").view(1280, 720))
        assertEquals(640f to 360f, plain.copy(zoom = 200).view(1280, 720))
        assertEquals("rien à glisser", plain, plain.slid(0.5f, 0.5f, 1280, 720))
        val near = plain.copy(zoom = 200)
        assertEquals(listOf(4000, 5000), near.slid(0.1f, 0f, 1280, 720).at)
        assertEquals(listOf(0, 10_000), near.slid(5f, -5f, 1280, 720).at)
        assertEquals(listOf(3, 3, 0, 1, 2, 3), listOf(0, 5, 6, 9, 20, 21).map(plain::hour))
        assertEquals(2, plain.copy(moment = "sunset").hour(3))
    }

    /** Une demande de serveur incomplète ne part pas. */
    @Test
    fun wishes() {
        val about = "On joue\nle \"soir\" ensemble."
        val w = com.zogmate.app.wish(" Les  potes ", "8", about, "Zoé")!!
        assertEquals("""{"name":"Les potes","people":8,"about":"On joue le 'soir' ensemble.","nickname":"Zoé"}""", w.toString())
        for ((name, people, text) in listOf(Triple("", "8", about), Triple("A", "0", about), Triple("A", "51", about), Triple("A", "huit", about), Triple("A", "8", "court"))) {
            assertNull(com.zogmate.app.wish(name, people, text, "Zoé"))
        }
    }

    /** Une quête payée pendant que la réponse se perdait s'annonce quand même, une fois. */
    @Test
    fun lostQuests() {
        fun wallet(firsts: String, done: Boolean, gains: String = "") = com.zogmate.core.json.decodeFromString<com.zogmate.model.Wallet>(
            """{"balance":1,"sponsor_code":"A","sponsored":false,"together":0,"firsts":[$firsts],"days":1,"today":0,"week":0,"gains":[$gains],
            "daily":{"day":5,"voice":[false,0],"blocks":0,"share":[false,0],"game":[false,0],"crowd":[false,0],"quests":[["poke",$done]],"week":false}}""",
        )
        val before = wallet("", false)
        val after = wallet("\"flame\"", true)
        assertEquals(2, com.zogmate.app.unannounced(before, after).size)
        assertEquals(emptyList<Pair<Int, String>>(), com.zogmate.app.unannounced(after, after))
        assertEquals("la première fois, tout est déjà connu", emptyList<Pair<Int, String>>(), com.zogmate.app.unannounced(null, after))
    }
}
