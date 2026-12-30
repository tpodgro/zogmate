package com.zogmate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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

private const val PART = 5
const val CODE_LENGTH = PART * 4

/** Ce qui compte dans un code tapé ou collé : sans tirets, et les lettres qu'on confond remplacées. */
fun codeIn(text: String): String = text.uppercase().filter { it in 'A'..'Z' || it in '0'..'9' }
    .map { when (it) { 'O' -> '0'; 'I', 'L' -> '1'; 'U' -> 'V'; else -> it } }.joinToString("").take(CODE_LENGTH)

/** Un code en quatre cases : on tape d'une traite, chaque case pleine passe à la suivante. */
@Composable
fun CodeField(code: String, focus: Boolean, change: (String) -> Unit, done: () -> Unit) {
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (focus) runCatching { first.requestFocus() } }
    var focused by remember { mutableStateOf(false) }
    val label = tr("Code de ton PC")
    BasicTextField(
        TextFieldValue(code, TextRange(code.length)), { change(codeIn(it.text.substringAfterLast('#').substringAfterLast('/'))) },
        Modifier.fillMaxWidth().focusRequester(first).onFocusChanged { focused = it.isFocused }.semantics { contentDescription = label },
        singleLine = true, textStyle = Type.body,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Characters, autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { done() }),
        decorationBox = { inner ->
            Box {
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    val at = (code.length / PART).coerceAtMost(3)
                    for (i in 0 until 4) Box(
                        Modifier.weight(1f).clip(Round).background(pal.field)
                            .border(2.dp, if (focused && i == at) pal.accent else Color.Transparent, Round).heightIn(min = 58.dp),
                        Alignment.Center,
                    ) {
                        val part = code.drop(i * PART).take(PART)
                        Txt(part.ifEmpty { "•••••" }, style = Type.label, color = if (part.isEmpty()) pal.strongest else pal.strong, lines = 1)
                    }
                }
                Box(Modifier.matchParentSize().alpha(0f)) { inner() }
            }
        },
    )
}
