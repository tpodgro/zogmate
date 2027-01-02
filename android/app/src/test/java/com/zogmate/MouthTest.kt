package com.zogmate.flame

import android.graphics.Bitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import com.zogmate.model.Mood
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import kotlin.math.PI

/** Les bouches qui crachent et qui bullent. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class MouthTest {
    private val closet = Wardrobe(File("../../assets/accessoires.json").readText())

    private fun worn(place: Int, n: Int) = flameForm("thomas", 0x23, List(18) { if (it == place) n else 0 }, closet)

    /** Le feu, l'arc-en-ciel et la bulle se voient à plat comme en volume, et restent dans la tête vue de dos. */
    @Test
    fun mouths_spout() {
        val cell = 300
        val states = listOf(Now(0.0) to Mood.Calm, Now(1.3) to Mood.Calm, Now(2.1, 0.8, gum = Gum(1.0, 0.02)) to Mood.Talking, Now(2.3, 0.8, gum = Gum(1.0, 0.3)) to Mood.Talking)
        val sheet = Bitmap.createBitmap(cell * 5, cell * 6, Bitmap.Config.ARGB_8888)
        val canvas = android.graphics.Canvas(sheet).apply { drawColor(0xff2a2d36.toInt()) }
        fun cell(x: Int, y: Int, draw: DrawScope.() -> Unit) {
            canvas.save()
            canvas.translate(x * cell.toFloat(), y * cell.toFloat())
            canvas.scale(cell / 400f, cell / 400f)
            CanvasDrawScope().draw(
                androidx.compose.ui.unit.Density(1f), androidx.compose.ui.unit.LayoutDirection.Ltr, androidx.compose.ui.graphics.Canvas(canvas), androidx.compose.ui.geometry.Size(400f, 400f), draw,
            )
            canvas.restore()
        }
        for ((y, n) in listOf(15, 45, 46, 28, 29, 30).withIndex()) {
            val form = worn(1, n)
            for ((x, s) in states.withIndex()) cell(x, y) { drawBody(form, 0x6db3a4, s.second, s.first) }
            if (n in listOf(28, 29, 30)) continue
            val (now, mood) = states[1]
            cell(4, y) { for (p in solidParts(form, Depth.Over, mood, now, P(0.0, 0.0), false, 0.8)) paint(p) }
            assertTrue(solidParts(form, Depth.Over, mood, now, P(0.0, 0.0), false, 0.0).size > 10)
            assertTrue(solidParts(form, Depth.Over, mood, now, P(0.0, 0.0), false, PI).isEmpty())
        }
        File("build/ecrans/171-bouches.png").apply { parentFile!!.mkdirs() }.outputStream().use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
