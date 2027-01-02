package com.zogmate.flame

import com.zogmate.model.Mood
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.PI
import kotlin.math.abs

/** Une flamme en volume, sous tous les angles. */
class TurnTest {
    private val closet = Wardrobe(File("../../assets/accessoires.json").readText())

    private fun worn(place: Int, n: Int) = flameForm("thomas", 0x23, List(18) { if (it == place) n else 0 }, closet)

    private fun placed(form: Form, turn: Double, depth: Depth): List<Placed> {
        val (back, spin) = faceOf(turn)
        val on = Turner(form, Now(0.0), P(0.0, 0.0), back, spin, depth == Depth.Behind)
        return skinParts(form, depth, Mood.Calm, Now(0.0), 0x6db3a4, back = back, spin = spin, solid = true).flatMap { on.place(it.points, it.tie!!, it.width, it.closed) }
    }

    /** Aucun objet ne part au loin ni ne disparaît dans un calcul impossible. */
    @Test
    fun every_object_turns() {
        for ((place, slot) in SLOTS.withIndex()) {
            if (slot.isEmpty()) continue
            for (n in 1..closet.count(slot)) for (turn in listOf(0.0, 0.7, PI / 2, 2.4, PI, -1.2)) for (depth in Depth.entries) {
                for (p in placed(worn(place, n), turn, depth)) for (q in p.points) {
                    assertTrue("$slot $n à $turn : ${q.x} ${q.y}", q.x in -120.0..520.0 && q.y in -160.0..520.0)
                }
            }
        }
    }

    /** Une barbe s'ouvre autour de la bouche, qui la suit quand la tête tourne. Une moustache la laisse libre. */
    @Test
    fun a_mouth_stays_in_its_beard() {
        for (n in listOf(1, 2, 3, 16)) assertFalse("barbe $n", worn(8, n).mouthInBeard())
        for (beard in closet.bearded) for (mouth in 1..closet.count("bouche")) {
            val form = flameForm("thomas", 0x23, List(18) { if (it == 8) beard else if (it == 1) mouth else 0 }, closet)
            val opening = flameFace(form, Mood.Calm, Now(0.0), solid = true).first { it.tie != null }
            assertEquals(0x6db3a4, opening.onSkin(form, 0x6db3a4).color)
            for (turn in listOf(0.0, 0.7, 1.2, -1.2)) {
                val seen = Turner(form, Now(0.0), P(0.0, 0.0), false, turn, false).place(opening.points, opening.tie!!, 0.0, true)
                val bare = Turner(form, Now(0.0), P(0.0, 0.0), false, turn, false).place(opening.points, Tie(Hold.Ball, 1), 0.0, true)
                fun far(all: List<Placed>) = all.flatMap { it.points }.maxOf { abs(it.x - FLAME_X) }
                assertTrue("barbe $beard, bouche $mouth à $turn", far(seen) > 0 && (abs(turn) < 1 || far(seen) >= far(bare)))
            }
        }
    }

    /** Un tatouage du visage est dans la peau : on ne le voit plus de dos, et il ne dépasse jamais du corps. */
    @Test
    fun tattoos_stay_in_the_skin() {
        for (n in 1..closet.count("tatouage")) {
            val form = worn(13, n)
            assertEquals(emptyList<Placed>(), placed(form, PI, Depth.Under))
            for (turn in listOf(0.0, 0.7, PI / 2, -1.2)) {
                val v = flameVolume(form, Now(0.0), spin = turn)
                val edge = v.body[0] * BODY + 3
                for (p in placed(form, turn, Depth.Under)) for (q in p.points) assertTrue("tatouage $n", q.x in FLAME_X - edge..FLAME_X + edge)
            }
        }
    }

    /** Une pipe est un objet : ses faces changent de forme et de lumière quand elle tourne. */
    @Test
    fun the_pipe_is_solid() {
        val pipe = worn(1, 34)
        assertTrue(solidParts(pipe, Depth.Over, Mood.Calm, Now(0.0), P(0.0, 0.0), false, 0.0).size > 80)
        assertTrue(solidParts(pipe, Depth.Over, Mood.Calm, Now(0.0), P(0.0, 0.0), false, PI).isEmpty())
    }

    /** Le chewing-gum éclate quand on parle, puis se regonfle dans le silence. */
    @Test
    fun the_gum_pops_and_grows_back() {
        val c = Chewing()
        assertEquals(Gum(), c.step(false, 0.1))
        assertEquals(0.0, c.step(true, 0.1).burst!!, 0.0)
        repeat(10) { c.step(true, 0.1) }
        assertEquals(Gum(0.0), c.gum)
        repeat(8) { c.step(false, 0.1) }
        assertEquals(Gum(0.0), c.gum)
        repeat(30) { c.step(false, 0.1) }
        assertEquals(Gum(), c.gum)
    }

    @Test
    fun the_finger_turns_it() {
        val turn = Turn(calm = false)
        turn.half()
        repeat(200) { turn.step(0.016) }
        assertEquals(PI, turn.at, 1e-9)
        assertFalse(turn.moving)
        turn.by(0.4)
        turn.to(false)
        repeat(200) { turn.step(0.016) }
        assertEquals(true to 0.0, faceOf(PI))
        assertEquals(false to 0.0, faceOf(turn.at))
    }

    /** Les pierres sont toutes taillées par `flamme.glsl`, chacune de sa couleur. */
    @Test
    fun every_gem_is_cut() {
        val gems = (1..closet.count("matiere")).filter { closet.gem(it) == 1 }
        assertTrue(gems.size >= 6)
        assertEquals(gems.size, gems.map { closet.tint(it)!!.body }.toSet().size)
    }

    /** Une invitation copiée en entier donne l'adresse du serveur, jamais celle du site. */
    @Test
    fun a_whole_invitation() {
        for (address in listOf("Les-Copains#K7QF2M9XTB", "82.64.1.2", "82.64.1.2:9988", "[2a01:e0a::1]:9988", "zm.zogma.club:9988", "vocal.exemple.fr")) {
            val text = "Rejoins-moi sur le nouveau vocal Zogmate, dans « zogma.club » !\nSi tu ne l'as pas encore, télécharge-le ici : https://zogmate.com\nIP du serveur : $address\nIl faut aussi un mot de passe : demande-le-moi."
            assertEquals(address, com.zogmate.app.addressIn(text))
            assertEquals(address, com.zogmate.app.addressIn(address))
        }
        assertEquals("monpc:9988", com.zogmate.app.addressIn("monpc:9988"))
    }
}
