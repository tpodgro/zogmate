package com.zogmate

import com.zogmate.app.Book
import com.zogmate.app.Lock
import com.zogmate.model.FileInfo
import com.zogmate.model.Mark
import com.zogmate.model.Message
import com.zogmate.model.Person
import com.zogmate.model.Server
import com.zogmate.model.Target
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** Une clé qui se perd quand on change `turn`, comme en changeant de téléphone. */
class FakeLock(private val turn: Byte = 7) : Lock {
    override fun seal(key: ByteArray) = byteArrayOf(turn) + key.map { (it.toInt() xor turn.toInt()).toByte() }
    override fun open(sealed: ByteArray) = if (sealed[0] != turn) null else sealed.drop(1).map { (it.toInt() xor turn.toInt()).toByte() }.toByteArray()
}

@RunWith(RobolectricTestRunner::class)
class BookTest {
    private var now = 1_800_000_000L
    private val home = File(System.getProperty("java.io.tmpdir"), "zog-prives")
    private val bob = Person(7, "Bob", identity = "bob")

    @Before
    fun clean() { home.deleteRecursively() }

    private fun open(lock: Lock = FakeLock()) = Book { now }.apply {
        load(home, lock) { File(home, "clair-${it.id}") }
        enter("srv")
    }

    private fun Book.say(id: Long, mine: Boolean = false, mark: Mark? = null, file: FileInfo? = null, time: Long = now) =
        save(7, "bob", mine, Message(id, time, 7, "Bob", "bob", Target.Client(1), "secret $id", file), mark)

    private fun Book.ids(): List<Long> = restore(Server("x", me = 1), "bob").chats.values.flatten().map { it.uid }

    /** Le choix le plus récent l'emporte, sur tous mes appareils. */
    @Test
    fun choices_follow_me() {
        val phone = open()
        phone.choose("bob", "Bob", 30)
        phone.heard(bob, 30, emptySet())
        phone.say(1)
        val key = com.zogmate.app.choiceKey("srv", "bob")
        val first = phone.choices()
        assertEquals(mapOf(key to listOf(now, 30L)), first)
        assertNull("rien de neuf", phone.follow("bob", "Bob", first))
        // Plus vieux que le mien : ignoré.
        assertNull(phone.follow("bob", "Bob", mapOf(key to listOf(now - 10, 0L))))
        assertEquals(listOf(1L), phone.ids())
        // L'ordinateur a dit « ne rien garder », après.
        val later = mapOf(key to listOf(now + 10, 0L))
        assertEquals(setOf(1L), phone.follow("bob", "Bob", later))
        assertEquals(later, phone.choices())
    }

    @Test
    fun nothing_without_both() {
        val b = open()
        b.say(1)
        b.choose("bob", "Bob", 30)
        b.say(2)
        assertEquals(emptyList<Long>(), b.ids())
        assertEquals(0 to emptySet<Long>(), b.heard(bob, 7, emptySet()))
        assertTrue(b.say(3))
        assertFalse("un éphémère n'est jamais gardé", b.say(4, mark = Mark(9, false)))
        assertEquals(7, b.kept().getValue("bob").days)
        b.settle()
        assertTrue("rien en clair", home.walk().filter { it.isFile }.none { "secret" in it.readText() })

        // Relancée, l'app retrouve la conversation, mais attend l'annonce pour garder du nouveau.
        val again = open()
        assertEquals(listOf("bob"), again.opened())
        assertEquals(listOf(3L), again.ids())
        assertFalse(again.say(5))
        assertEquals(7 to setOf(3L), again.heard(bob, 0, emptySet()))
        again.settle()
        assertEquals(emptyList<Long>(), open().ids())
    }

    @Test
    fun leaves_on_time_and_on_demand() {
        val b = open()
        b.choose("bob", "Bob", 30)
        b.heard(bob, 30, emptySet())
        b.say(1, time = now - 10 * 86_400)
        b.say(2, mine = true)
        b.say(3)
        assertEquals(1, b.wouldErase("bob", 7))
        assertEquals("personne n'efface mes messages", 30 to setOf(3L), b.heard(bob, 30, setOf(2, 3)))
        assertEquals("bob", b.delete(2))
        assertNull(b.delete(1))
        assertEquals(30 to listOf(2L), b.announce("bob"))
        now += 20 * 86_400
        assertEquals(setOf(1L), b.tick())
    }

    @Test
    fun images_enter_the_vault() {
        val b = open()
        b.choose("bob", "Bob", 30)
        b.heard(bob, 30, emptySet())
        val f = FileInfo("0123456789abcdef0123456789abcdef", "photo.png", 5, "image/png")
        b.say(1, file = f)
        assertEquals(listOf(f), b.missing())
        val clear = File(home, "clair-${f.id}").apply { writeText("image") }
        b.shelve(f.id, clear)
        b.settle()
        assertEquals("image", b.image(f.id)!!.decodeToString())
        val again = open()
        assertFalse("la copie en clair s'efface au lancement", clear.exists())
        assertEquals("image", again.image(f.id)!!.decodeToString())
        again.remove(1)
        again.settle()
        assertEquals(0, File(home, "images").list()!!.size)
    }

    @Test
    fun another_phone_starts_afresh() {
        val b = open()
        b.choose("bob", "Bob", 30)
        b.heard(bob, 30, emptySet())
        b.say(1)
        b.settle()
        assertEquals(emptyList<Long>(), open(FakeLock(9)).ids())
    }
}
