package com.zogmate.flame

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.RectF
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.GLES20
import android.util.Log
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import com.zogmate.model.Mood
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.withContext
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Executors
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

/** Une flamme en volume à un instant : ce qu'elle porte, et son corps rendu par la carte graphique. */
internal class Shot(
    val form: Form, val color: Int, val mood: Mood, val now: Now, val back: Boolean, val spin: Double,
    val volume: Volume, val body: Bitmap,
)

/**
 * Le corps d'une flamme en volume, calculé par la carte graphique avec le même `flamme.glsl`
 * que Windows et le web, sur un fil à part. Si le téléphone ne sait pas le faire, `shoot` rend
 * `null` et la flamme reste à plat.
 */
internal object Relief {
    private val thread = Executors.newSingleThreadExecutor { Thread(it, "flammes").apply { isDaemon = true } }.asCoroutineDispatcher()
    private const val SIDE = 1024
    private var broken = false
    private var program = 0
    private val at = HashMap<String, Int>()
    private val pixels by lazy { ByteBuffer.allocateDirect(SIDE * SIDE * 4).order(ByteOrder.nativeOrder()) }

    /** Ce que coûte une image, en secondes pour un pixel : un téléphone modeste la calcule moins fine en mouvement. */
    private var cost = 0.0

    /** `dots` : pixels de l'écran pour un rayon du corps. `moving` : l'image suivante arrive tout de suite. */
    suspend fun shoot(context: Context, form: Form, color: Int, mood: Mood, now: Now, turn: Double, dots: Double, moving: Boolean): Shot? = withContext(thread) {
        if (broken) return@withContext null
        try {
            if (program == 0) start(context)
            form.hull
            val (back, spin) = faceOf(turn)
            val v = flameVolume(form, now, back = back, spin = spin)
            val (l, b, r, t) = v.around
            // Au plus 216 points par rayon, comme le web : au-delà, on ne voit plus la différence.
            var sharp = min(dots, min(216.0, (SIDE - 2) / max(r - l, t - b)))
            if (moving && cost > 0) sharp = sharp.coerceAtMost(sqrt(BUDGET / cost / ((r - l) * (t - b)))).coerceAtLeast(min(sharp, 48.0))
            val began = System.nanoTime()
            val body = render(form, color, v, sharp)
            val spent = (System.nanoTime() - began) / 1e9 / (body.width * body.height)
            cost = if (cost == 0.0) spent else mixed(cost, spent, 0.3)
            Shot(form, color, mood, now, back, spin, v, body)
        } catch (e: RuntimeException) {
            // Pas de carte graphique utilisable : la flamme reste à plat.
            Log.w("Zogmate", "flamme en volume : ${e.message}")
            broken = true
            null
        }
    }

    private const val BUDGET = 0.013

    private fun start(context: Context) {
        val display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        val version = IntArray(2)
        check(EGL14.eglInitialize(display, version, 0, version, 1)) { "eglInitialize" }
        val configs = arrayOfNulls<EGLConfig>(1)
        val count = IntArray(1)
        val wanted = intArrayOf(
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT,
            EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_ALPHA_SIZE, 8, EGL14.EGL_NONE,
        )
        check(EGL14.eglChooseConfig(display, wanted, 0, configs, 0, 1, count, 0) && count[0] > 0) { "eglChooseConfig" }
        val surface = EGL14.eglCreatePbufferSurface(display, configs[0], intArrayOf(EGL14.EGL_WIDTH, SIDE, EGL14.EGL_HEIGHT, SIDE, EGL14.EGL_NONE), 0)
        val gl = EGL14.eglCreateContext(display, configs[0], EGL14.EGL_NO_CONTEXT, intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE), 0)
        check(EGL14.eglMakeCurrent(display, surface, surface, gl)) { "eglMakeCurrent" }
        val source = context.assets.open("flamme.glsl").bufferedReader().use { it.readText() }
        val p = GLES20.glCreateProgram()
        for ((kind, text) in listOf(GLES20.GL_VERTEX_SHADER to VERTEX, GLES20.GL_FRAGMENT_SHADER to "precision highp float;\n$source\nvoid main(){gl_FragColor=flame();}")) {
            val s = GLES20.glCreateShader(kind)
            GLES20.glShaderSource(s, text)
            GLES20.glCompileShader(s)
            GLES20.glAttachShader(p, s)
        }
        GLES20.glBindAttribLocation(p, 0, "a_at")
        GLES20.glLinkProgram(p)
        val done = IntArray(1)
        GLES20.glGetProgramiv(p, GLES20.GL_LINK_STATUS, done, 0)
        check(done[0] != 0) { "flamme.glsl ${GLES20.glGetProgramInfoLog(p)}" }
        GLES20.glUseProgram(p)
        val corners = ByteBuffer.allocateDirect(32).order(ByteOrder.nativeOrder()).asFloatBuffer().put(floatArrayOf(0f, 0f, 1f, 0f, 0f, 1f, 1f, 1f))
        corners.position(0)
        val buffer = IntArray(1)
        GLES20.glGenBuffers(1, buffer, 0)
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, buffer[0])
        GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, 32, corners, GLES20.GL_STATIC_DRAW)
        GLES20.glEnableVertexAttribArray(0)
        GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 0, 0)
        GLES20.glDisable(GLES20.GL_DITHER)
        GLES20.glClearColor(0f, 0f, 0f, 0f)
        for (n in listOf("u_place", "u_box", "u_tip", "u_bend", "u_root", "u_count", "u_body", "u_color", "u_sky", "u_fire", "u_power", "u_pixel", "u_floor", "u_ends", "u_foot", "u_cut")) {
            at[n] = GLES20.glGetUniformLocation(p, n)
        }
        program = p
    }

    private fun render(form: Form, color: Int, v: Volume, sharp: Double): Bitmap {
        val (l, b, r, t) = v.around
        val w = ceil((r - l) * sharp).toInt().coerceIn(1, SIDE)
        val h = ceil((t - b) * sharp).toInt().coerceIn(1, SIDE)
        fun u(name: String, vararg n: Double) {
            val i = at.getValue(name)
            val f = FloatArray(n.size) { n[it].toFloat() }
            when (n.size) { 1 -> GLES20.glUniform1fv(i, 1, f, 0); 3 -> GLES20.glUniform3fv(i, 1, f, 0); else -> GLES20.glUniform4fv(i, 1, f, 0) }
        }
        fun shade(c: Int, vararg more: Double) = doubleArrayOf((c shr 16 and 255) / 255.0, (c shr 8 and 255) / 255.0, (c and 255) / 255.0, *more)
        val matter = form.wears("matiere")
        val tint = form.closet?.tint(matter)
        val sx = 2 / (r - l)
        val sy = 2 / (t - b)
        GLES20.glViewport(0, 0, w, h)
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
        // À l'envers : la première ligne lue est celle du haut.
        u("u_place", -1 - l * sx, 1 + b * sy, sx, -sy)
        u("u_box", l, b, r, t)
        GLES20.glUniform4fv(at.getValue("u_tip"), 5, v.tips, 0)
        GLES20.glUniform4fv(at.getValue("u_bend"), 5, v.bends, 0)
        GLES20.glUniform4fv(at.getValue("u_root"), 5, v.roots, 0)
        GLES20.glUniform1i(at.getValue("u_count"), v.count)
        u("u_body", v.body[0], v.body[1], v.body[2], 0.0)
        u("u_color", *shade(if (tint == null) color else blend(color, tint.body, tint.strong)))
        // Une lumière blanche, de face : sa couleur reste celle qu'on lui connaît.
        u("u_sky", 1.0, 1.0, 1.0)
        u("u_fire", 0.0, 0.0, 0.55)
        u("u_power", 1.0, 0.0, OWN, 1.0)
        u("u_ends", *shade(tint?.tip ?: color, tint?.tipStrong ?: 0.0))
        u("u_foot", *shade(tint?.foot ?: color, tint?.footStrong ?: 0.0))
        u("u_cut", sin(v.yaw), cos(v.yaw), (form.closet?.gem(matter) ?: 0).toDouble())
        u("u_floor", v.floor)
        u("u_pixel", 1 / sharp)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
        pixels.clear()
        GLES20.glReadPixels(0, 0, w, h, GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, pixels)
        val wrong = GLES20.glGetError()
        check(wrong == GLES20.GL_NO_ERROR) { "glError $wrong" }
        // Un pilote défaillant rend une image vide : le cœur du corps, lui, est toujours plein.
        val heart = ((t / (t - b) * h).toInt().coerceIn(0, h - 1) * w + (-l / (r - l) * w).toInt().coerceIn(0, w - 1)) * 4
        check(pixels.get(heart + 3).toInt() and 255 > 200) { "image vide" }
        pixels.position(0)
        return Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(pixels) }
    }

    private const val VERTEX = "attribute vec2 a_at;uniform vec4 u_place,u_box;varying vec2 v_at;void main(){v_at=mix(u_box.xy,u_box.zw,a_at);gl_Position=vec4(u_place.xy+v_at*u_place.zw,0.,1.);}"
}

/** Sa lumière propre, quand elle est seule sur une page. */
private const val OWN = 0.35

/** Peint une flamme en volume, dans le repère de 400 de côté. */
internal fun DrawScope.drawShot(shot: Shot, seam: Float) {
    val form = shot.form
    val now = shot.now
    val gaze = P(0.0, 0.0)
    fun dress(depth: Depth, on: Turner) {
        for (p in skinParts(form, depth, shot.mood, now, shot.color, gaze, false, shot.back, shot.spin, true)) {
            for (placed in on.place(p.points, p.tie ?: continue, p.width, p.closed)) {
                if (placed.points.isNotEmpty()) paint(p, placed.points, p.closed && !placed.open, seam, 1 - placed.faded)
            }
        }
    }
    dress(Depth.Behind, Turner(form, now, gaze, shot.back, shot.spin, true))
    val v = shot.volume
    val (l, b, r, t) = v.around
    // Au point près : le corps doit tomber juste sous sa peau.
    drawIntoCanvas {
        val x = (FLAME_X + l * BODY).toFloat()
        val y = (v.middle - t * BODY).toFloat()
        it.nativeCanvas.drawBitmap(shot.body, null, RectF(x, y, x + ((r - l) * BODY).toFloat(), y + ((t - b) * BODY).toFloat()), Paint(Paint.FILTER_BITMAP_FLAG))
    }
    for (c in flameCurves(form, now).drop(1)) {
        val path = Path().apply {
            moveTo(c.from.x.toFloat(), c.from.y.toFloat())
            for ((a, d, p) in c.steps) cubicTo(a.x.toFloat(), a.y.toFloat(), d.x.toFloat(), d.y.toFloat(), p.x.toFloat(), p.y.toFloat())
            close()
        }
        drawPath(path, Color(0xff000000 or blend(shot.color, 0xffe0a0, 0.35).toLong()))
    }
    val on = Turner(form, now, gaze, shot.back, shot.spin, false)
    dress(Depth.Under, on)
    if (!shot.back || shot.spin != 0.0) for (part in flameFace(form, shot.mood, now, gaze, false, true)) {
        val p = part.onSkin(form, shot.color)
        for (placed in on.place(p.points, p.tie ?: FACE, p.width, p.closed)) {
            val at = placed.points
            paint(p, at, p.closed && !placed.open, fade = 1 - placed.faded)
            if (p.color != INK || p.width > 0 || p.points.size != 28) continue
            // Un œil est une bille : la lumière s'y reflète.
            val left = at.minOf { it.x }
            val right = at.maxOf { it.x }
            val top = at.minOf { it.y }
            val h = at.maxOf { it.y } - top
            if (h < 14 || right - left < h * 0.5) continue
            val x = (left + right) / 2 - h * 0.2
            val y = top + h * 0.17
            paint(Stroke(0x8c93a6, 1.0, 0.0, List(20) {
                val a = it / 20.0 * TAU
                val c = cos(a) * h * 0.14
                val s = sin(a) * h * 0.075
                P(x + c * cos(0.4) + s * sin(0.4), y - c * sin(0.4) + s * cos(0.4))
            }))
        }
    }
    dress(Depth.Over, on)
    snores(now).forEach { paint(it) }
}

private val FACE = Tie(Hold.Ball, 1)
