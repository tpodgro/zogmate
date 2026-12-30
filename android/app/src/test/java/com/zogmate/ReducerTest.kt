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
}
