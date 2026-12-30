package com.zogmate.flame

import com.zogmate.model.Mood
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.PI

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
}
