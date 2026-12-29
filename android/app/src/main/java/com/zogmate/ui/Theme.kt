package com.zogmate.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.sp
import com.zogmate.R
import com.zogmate.model.Look
import com.zogmate.model.Server
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

/** Les couleurs de la charte, en sombre et en clair (`style.css`). */
@Immutable
data class Palette(
    val light: Boolean,
    val page: Color, val rail: Color, val panel: Color, val chat: Color, val raised: Color, val hover: Color,
    val strongest: Color, val line: Color, val text: Color, val strong: Color, val dim: Color, val float: Color,
    val field: Color, val accentText: Color, val on: Color, val onInk: Color, val off: Color, val mention: Color,
    val greenText: Color, val red: Color, val redSolid: Color,
) {
    val accent = Color(0xffff502b)
    val ink = Color(0xff141518)
    val green = Color(0xff3ecf7a)
    val gold = Color(0xfff2b84b)
}

val Dark = Palette(
    false, Color(0xff0e0f11), Color(0xff141518), Color(0xff1b1c20), Color(0xff222327), Color(0xff2d2e34), Color(0xff393a42),
    Color(0xff4a4b54), Color(0xff303137), Color(0xffdcdde2), Color.White, Color(0xffa5a7b0), Color(0xff26272c),
    Color(0xff141518), Color(0xffff8a5c), Color(0xfff4f4f6), Color(0xff141518), Color(0xff3b3c44), Color(0xff3a2a25),
    Color(0xff6fe0a0), Color(0xffffa8b8), Color(0xff4a2630),
)
val Light = Palette(
    true, Color(0xffe3e3e8), Color(0xffdadae1), Color(0xfff4f4f6), Color.White, Color(0xffe6e6eb), Color(0xffd8d8df),
    Color(0xffc6c6cf), Color(0xffdcdce3), Color(0xff2d2e34), Color(0xff141518), Color(0xff595b65), Color.White,
    Color(0xffececf0), Color(0xffa52c0b), Color(0xff141518), Color.White, Color(0xffcfcfd7), Color(0xffffede6),
    Color(0xff0f5932), Color(0xff980f32), Color(0xffffdde4),
)

private val LocalPalette = staticCompositionLocalOf { Dark }
val pal: Palette @Composable @ReadOnlyComposable get() = LocalPalette.current

val Rubik = FontFamily(
    Font(R.font.rubik_regular, FontWeight.Normal), Font(R.font.rubik_medium, FontWeight.Medium),
    Font(R.font.rubik_bold, FontWeight.Bold),
)

private fun style(size: Int, line: Int, weight: FontWeight = FontWeight.Normal) = TextStyle(
    fontFamily = Rubik, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight,
    platformStyle = PlatformTextStyle(includeFontPadding = false),
    lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
)

/** Les tailles de texte : rien sous 13. */
object Type {
    val title = style(26, 32, FontWeight.Bold)
    val head = style(19, 24, FontWeight.Bold)
    val label = style(16, 22, FontWeight.Medium)
    val body = style(16, 23)
    val small = style(14, 19)
    val tiny = style(13, 17)
    val tinyBold = style(13, 17, FontWeight.Medium)
}

@Composable
fun ZogTheme(theme: String = "auto", content: @Composable () -> Unit) {
    val light = theme == "clair" || (theme != "sombre" && !isSystemInDarkTheme())
    val p = if (light) Light else Dark
    val base = if (light) lightColorScheme() else darkColorScheme()
    val colors = base.copy(
        primary = p.accent, onPrimary = p.ink, primaryContainer = p.accent, onPrimaryContainer = p.ink,
        background = p.page, onBackground = p.text, surface = p.panel, onSurface = p.text, surfaceVariant = p.raised,
        onSurfaceVariant = p.dim, surfaceContainer = p.panel, surfaceContainerLow = p.panel, surfaceContainerHigh = p.float,
        surfaceContainerHighest = p.raised, surfaceContainerLowest = p.page, outline = p.strongest, outlineVariant = p.line,
        error = p.red, onError = p.ink, secondaryContainer = p.raised, onSecondaryContainer = p.strong,
    )
    val type = Typography().run {
        copy(
            bodyLarge = Type.body, bodyMedium = Type.body, bodySmall = Type.small, titleLarge = Type.head,
            titleMedium = Type.label, labelLarge = Type.label, labelMedium = Type.tiny, labelSmall = Type.tiny,
        )
    }
    CompositionLocalProvider(LocalPalette provides p) {
        MaterialTheme(colorScheme = colors, typography = type, content = content)
    }
}

// --- Couleurs des gens : mêmes règles que `look.rs` et `theme.rs` ---------------------------------

private val FLAMES = intArrayOf(0xff502b, 0xe8b04a, 0x6db3a4, 0x8fa3d9, 0xd98fa6)

private fun luminance(c: Int): Double {
    fun part(at: Int) = (((c shr at) and 255) / 255.0).pow(2.2)
    return 0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

private fun toward(c: Int, to: Int, k: Double): Int = intArrayOf(16, 8, 0).fold(0) { n, at ->
    val v = (c shr at) and 255
    n or ((v + (to - v) * k).roundToInt().coerceIn(0, 255) shl at)
}

/** Une flamme reste visible partout, même choisie presque noire ou presque blanche. */
fun visible(c: Int): Int {
    fun good(c: Int) = luminance(c) in 0.12..0.8
    if (good(c)) return c
    val to = if (luminance(c) < 0.12) 255 else 0
    return (1..12).map { toward(c, to, it * 0.04) }.firstOrNull(::good) ?: c
}

/** Éclaircie ou assombrie juste assez pour se lire sur mon thème. */
fun readable(c: Int, light: Boolean): Color {
    val back = if (light) 0.9 else 0.012
    for (i in 0..10) {
        val d = toward(c, if (light) 0 else 255, i * 0.08)
        val l = luminance(d)
        if ((max(l, back) + 0.05) / (min(l, back) + 0.05) >= 3.5) return Color(0xff000000 or d.toLong())
    }
    return if (light) Color.Black else Color.White
}

fun flameColor(name: String, look: Look?): Int = (look?.badge ?: look?.name)?.let(::visible)
    ?: FLAMES[(name.toByteArray().fold(0) { h, b -> h * 31 + (b.toInt() and 255) }.toUInt() % FLAMES.size.toUInt()).toInt()]

fun Server.colorOf(identity: String, name: String) = flameColor(name, looks[identity])
