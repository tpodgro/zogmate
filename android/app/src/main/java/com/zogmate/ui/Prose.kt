package com.zogmate.ui

import android.util.LruCache
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.produceState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.zogmate.core.json
import com.zogmate.model.Server
import com.zogmate.model.flag
import com.zogmate.model.long
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.decodeFromJsonElement

/** Un message découpé par le cœur : mêmes règles que l'application Windows. */
@Serializable
data class Block(
    val kind: String = "text", val text: String = "", val lang: String? = null, val styles: List<Ink> = emptyList(),
    val links: List<Link> = emptyList(), val mentions: List<Mention> = emptyList(),
)

@Serializable
data class Ink(
    val at: List<Int>, val bold: Boolean = false, val italic: Boolean = false, val underline: Boolean = false,
    val strike: Boolean = false, val code: Boolean = false, val ink: List<Int>? = null, val back: List<Int>? = null, val token: String? = null,
)

@Serializable
data class Link(val at: List<Int>, val url: String? = null, val server: String? = null, val tag: String? = null, val id: Long? = null)

@Serializable
data class Mention(val at: List<Int>, val who: Int)

private val known = LruCache<Pair<String, Int>, List<Block>>(400)

@Composable
fun blocksOf(text: String, names: List<String>): List<Block> {
    val store = LocalStore.current
    val key = text to names.hashCode()
    val made by produceState(known.get(key) ?: listOf(Block(text = text)), key) {
        value = known.get(key) ?: withContext(Dispatchers.Default) {
            runCatching { json.decodeFromJsonElement<List<Block>>(store.blocks(text, names)) }.getOrElse { listOf(Block(text = text)) }
        }.also { known.put(key, it) }
    }
    return made
}

private fun List<Int>.color() = Color(this[0], this[1], this[2])

/** Un message formé seulement de quelques émojis s'affiche en grand. */
private fun onlyEmoji(text: String): Boolean {
    val t = text.trim()
    if (t.isEmpty() || t.length > 24 || t.any { it.isLetterOrDigit() || it.code < 128 && !it.isWhitespace() }) return false
    return t.codePoints().allMatch { Character.getType(it) in EMOJI || it == 0x200D || it in 0xFE00..0xFE0F || Character.isWhitespace(it) || it in 0x1F1E6..0x1F1FF }
}

private val EMOJI = setOf(Character.OTHER_SYMBOL.toInt(), Character.MODIFIER_SYMBOL.toInt(), Character.SURROGATE.toInt(), Character.UNASSIGNED.toInt())

@Composable
fun Prose(blocks: List<Block>, s: Server, modifier: Modifier = Modifier, names: List<String>, person: (String) -> Unit) {
    val hands = LocalHands.current
    val p = pal
    Column(modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (b in blocks) {
            // Un lien vers un message se montre en citation, au-dessus : son adresse ne se lit pas.
            val hidden = b.links.filter { it.server != null }
            val text = remember(b, p, names) {
                val whole = buildAnnotatedString {
                    append(b.text)
                    for (i in b.styles) addStyle(
                        SpanStyle(
                            color = when {
                                i.token != null -> tokenColor(i.token, p)
                                i.ink != null -> i.ink.color().let { c -> readable((c.red * 255).toInt() shl 16 or ((c.green * 255).toInt() shl 8) or (c.blue * 255).toInt(), p.light) }
                                i.back != null -> p.ink
                                else -> Color.Unspecified
                            },
                            fontWeight = if (i.bold) FontWeight.Bold else null,
                            fontStyle = if (i.italic) FontStyle.Italic else null,
                            fontFamily = if (i.code) FontFamily.Monospace else null,
                            background = i.back?.color() ?: if (i.code && b.kind != "code") p.raised else Color.Unspecified,
                            textDecoration = when {
                                i.underline && i.strike -> TextDecoration.combine(listOf(TextDecoration.Underline, TextDecoration.LineThrough))
                                i.underline -> TextDecoration.Underline
                                i.strike -> TextDecoration.LineThrough
                                else -> null
                            },
                        ),
                        i.at[0], i.at[1],
                    )
                    for (l in b.links) l.url?.let { url ->
                        addLink(
                            LinkAnnotation.Clickable("lien", TextLinkStyles(SpanStyle(color = p.accentText, textDecoration = TextDecoration.Underline))) { hands.link(url) },
                            l.at[0], l.at[1],
                        )
                    }
                    for (m in b.mentions) {
                        val name = names.getOrNull(m.who) ?: continue
                        addLink(
                            LinkAnnotation.Clickable("tag", TextLinkStyles(SpanStyle(color = p.accentText, background = p.mention, fontWeight = FontWeight.Medium))) { person(name) },
                            m.at[0], m.at[1],
                        )
                    }
                }
                hidden.sortedByDescending { it.at[0] }.fold(whole) { t, l ->
                    t.subSequence(0, l.at[0]) + t.subSequence(l.at[1], t.length)
                }.trimmed()
            }
            if (text.isEmpty()) continue
            when (b.kind) {
                "code" -> Box(Modifier.fillMaxWidth().clip(Round).background(pal.field).horizontalScroll(rememberScrollState()).padding(14.dp)) {
                    Text(text, style = Type.small.copy(fontFamily = FontFamily.Monospace), color = pal.text, softWrap = false)
                }
                "quote" -> Row(Modifier.height(IntrinsicSize.Min)) {
                    Box(Modifier.width(4.dp).fillMaxHeight().clip(Pill).background(pal.strongest))
                    Text(text, Modifier.padding(start = 10.dp), style = Type.body, color = pal.dim)
                }
                else -> Text(text, style = if (onlyEmoji(b.text)) Type.body.copy(fontSize = 38.sp, lineHeight = 46.sp) else Type.body, color = pal.text)
            }
        }
    }
}

private fun AnnotatedString.trimmed(): AnnotatedString {
    val from = text.indexOfFirst { !it.isWhitespace() }.takeIf { it >= 0 } ?: return AnnotatedString("")
    return subSequence(from, text.indexOfLast { !it.isWhitespace() } + 1)
}

private fun tokenColor(token: String, p: Palette) = when (token) {
    "keyword" -> p.accentText
    "string" -> p.greenText
    "comment" -> p.dim
    "number" -> readable(0xf2b84b, p.light)
    else -> readable(0x8fa3d9, p.light)
}
