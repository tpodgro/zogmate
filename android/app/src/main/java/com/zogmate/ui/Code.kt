package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import com.zogmate.model.tr

/** Un code de secours : vingt-quatre lettres, par quatre. */
const val RESCUE_LENGTH = 24

private val RESCUE = Regex("^(?:[0-9A-Za-z]{4}[- ]?){5}[0-9A-Za-z]{4}$")

/** Un code de secours seul, ou rien. */
fun rescueIn(text: String): String? = text.trim().takeIf(RESCUE::matches)?.let { codeIn(it, RESCUE_LENGTH) }

/** Comme il se note : par quatre, avec des tirets. */
fun grouped(code: String) = codeIn(code, RESCUE_LENGTH).chunked(4).joinToString("-")

private const val PART = 5
const val CODE_LENGTH = PART * 4

/** Ce qui compte dans un code tapé ou collé : sans tirets, et les lettres qu'on confond remplacées. */
fun codeIn(text: String, most: Int = CODE_LENGTH): String = text.uppercase().filter { it in 'A'..'Z' || it in '0'..'9' }
    .map { when (it) { 'O' -> '0'; 'I', 'L' -> '1'; 'U' -> 'V'; else -> it } }.joinToString("").take(most)

/** Un code en plusieurs cases : on tape d'une traite, chaque case pleine passe à la suivante. */
@Composable
fun CodeField(
    code: String, focus: Boolean, change: (String) -> Unit, done: () -> Unit, length: Int = CODE_LENGTH, part: Int = PART, row: Int = 4, label: String = tr("Code de ton PC"),
) {
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (focus) runCatching { first.requestFocus() } }
    var focused by remember { mutableStateOf(false) }
    BasicTextField(
        TextFieldValue(code, TextRange(code.length)), { change(codeIn(it.text.substringAfterLast('#').substringAfterLast('/'), length)) },
        Modifier.fillMaxWidth().focusRequester(first).onFocusChanged { focused = it.isFocused }.semantics { contentDescription = label },
        singleLine = true, textStyle = Type.body,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Characters, autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { done() }),
        decorationBox = { inner ->
            Box {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    val at = (code.length / part).coerceAtMost(length / part - 1)
                    for (cases in (0 until length / part).chunked(row)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                        for (i in cases) Box(
                            Modifier.weight(1f).clip(Round).background(pal.field)
                                .border(2.dp, if (focused && i == at) pal.accent else Color.Transparent, Round).heightIn(min = 58.dp),
                            Alignment.Center,
                        ) {
                            val typed = code.drop(i * part).take(part)
                            Txt(typed.ifEmpty { "•".repeat(part) }, style = Type.label, color = if (typed.isEmpty()) pal.strongest else pal.strong, lines = 1)
                        }
                    }
                }
                Box(Modifier.matchParentSize().alpha(0f)) { inner() }
            }
        },
    )
}
