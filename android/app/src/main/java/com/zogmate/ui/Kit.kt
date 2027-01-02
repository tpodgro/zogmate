package com.zogmate.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.zogmate.model.tr
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.takeOrElse
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

val Pill = CircleShape
val Round = RoundedCornerShape(16.dp)
val Big = RoundedCornerShape(24.dp)

@Composable
fun Txt(
    text: String, modifier: Modifier = Modifier, style: TextStyle = Type.body, color: Color = Color.Unspecified,
    lines: Int = Int.MAX_VALUE, align: TextAlign? = null,
) = Text(
    text, modifier, color = color.takeOrElse { pal.text }, style = style, maxLines = lines, overflow = TextOverflow.Ellipsis,
    textAlign = align,
)

@Composable
fun Dim(text: String, modifier: Modifier = Modifier, style: TextStyle = Type.small, lines: Int = Int.MAX_VALUE, align: TextAlign? = null) =
    Txt(text, modifier, style, pal.dim, lines, align)

@Composable
fun Glyph(icon: Icon, modifier: Modifier = Modifier, size: Dp = 22.dp, tint: Color = Color.Unspecified, label: String? = null) {
    val color = tint.takeOrElse { pal.dim }
    Canvas(modifier.size(size).then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier)) {
        val k = this.size.width / 960f
        scale(k, k, Offset.Zero) { translate(0f, 960f) { drawPath(icon.path, color) } }
    }
}

/** Un bouton : un seul orange par écran, les autres sont discrets. */
@Composable
fun Button(
    text: String, onClick: () -> Unit, modifier: Modifier = Modifier, icon: Icon? = null, main: Boolean = false,
    danger: Boolean = false, enabled: Boolean = true,
) {
    val back = if (danger) pal.redSolid else if (main) pal.accent else pal.raised
    val ink = if (danger) pal.red else if (main) pal.ink else pal.strong
    Row(
        modifier.clip(Pill).background(back.copy(alpha = if (enabled) 1f else 0.4f))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .defaultMinSize(minHeight = 48.dp).padding(horizontal = 20.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Glyph(icon, size = 20.dp, tint = ink)
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = Type.label, color = ink.copy(alpha = if (enabled) 1f else 0.6f), textAlign = TextAlign.Center)
    }
}

/** Un rond de 48, avec une icône et ce qu'elle fait pour les lecteurs d'écran. */
@Composable
fun RoundButton(
    icon: Icon, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, back: Color = Color.Transparent,
    tint: Color = Color.Unspecified, size: Dp = 48.dp, enabled: Boolean = true,
) = Box(
    modifier.size(size).clip(Pill).background(back)
        .clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick)
        .semantics { contentDescription = label },
    contentAlignment = Alignment.Center,
) { Glyph(icon, size = maxOf(23.dp, size * 0.42f), tint = tint.takeOrElse { pal.text }.copy(alpha = if (enabled) 1f else 0.4f)) }

@Composable
fun Field(
    value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier, hint: String = "", icon: Icon? = null,
    secret: Boolean = false, lines: Int = 1, limit: Int = 200, done: (() -> Unit)? = null,
    keyboard: KeyboardOptions = KeyboardOptions.Default, back: Color = Color.Unspecified, trailing: @Composable (RowScope.() -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }
    BasicTextField(
        value, { onChange(it.take(limit)) }, modifier.fillMaxWidth(), textStyle = Type.body.copy(color = pal.strong),
        singleLine = lines == 1, maxLines = lines, cursorBrush = SolidColor(pal.accent),
        keyboardOptions = if (done != null) keyboard.copy(imeAction = ImeAction.Done) else keyboard,
        keyboardActions = KeyboardActions(onDone = { done?.invoke() }),
        visualTransformation = if (secret && !open) PasswordVisualTransformation() else VisualTransformation.None,
        decorationBox = { inner ->
            Row(
                Modifier.clip(if (lines == 1) Pill else Big).background(back.takeOrElse { pal.field })
                    .heightIn(min = 50.dp).padding(horizontal = 18.dp, vertical = if (lines == 1) 4.dp else 14.dp),
                verticalAlignment = if (lines == 1) Alignment.CenterVertically else Alignment.Top,
            ) {
                if (icon != null) {
                    Glyph(icon, size = 20.dp)
                    Spacer(Modifier.width(10.dp))
                }
                Box(Modifier.weight(1f), contentAlignment = if (lines == 1) Alignment.CenterStart else Alignment.TopStart) {
                    if (value.isEmpty()) Dim(hint, style = Type.body, lines = lines)
                    inner()
                }
                trailing?.invoke(this)
                // Vérifier ce qu'on a tapé, le temps qu'on veut.
                if (secret && value.isNotEmpty()) RoundButton(Icon.Eye, if (open) tr("Cacher le mot de passe") else tr("Voir le mot de passe"), { open = !open }, tint = if (open) pal.accentText else Color.Unspecified)
            }
        },
    )
}

/** Une ligne qu'on touche : icône, titre, précision. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Item(
    title: String, modifier: Modifier = Modifier, sub: String = "", icon: Icon? = null, danger: Boolean = false,
    enabled: Boolean = true, onLong: (() -> Unit)? = null, onClick: (() -> Unit)? = null, before: @Composable (() -> Unit)? = null,
    after: @Composable (RowScope.() -> Unit)? = null,
) {
    val ink = if (danger) pal.red else pal.strong
    Row(
        modifier.fillMaxWidth().clip(Round).then(
            if (onClick != null && enabled) Modifier.combinedClickable(onLongClick = onLong, onClick = onClick) else Modifier,
        ).heightIn(min = 52.dp).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (before != null) {
            before()
            Spacer(Modifier.width(12.dp))
        } else if (icon != null) {
            Glyph(icon, tint = if (danger) pal.red else pal.dim)
            Spacer(Modifier.width(14.dp))
        }
        Column(Modifier.weight(1f)) {
            Txt(title, color = ink.copy(alpha = if (enabled) 1f else 0.5f), lines = 2, style = Type.label)
            if (sub.isNotEmpty()) Dim(sub, lines = 4)
        }
        if (after != null) {
            Spacer(Modifier.width(10.dp))
            after()
        }
    }
}

@Composable
fun Toggle(title: String, on: Boolean, sub: String = "", icon: Icon? = null, enabled: Boolean = true, change: (Boolean) -> Unit) {
    val haptic = LocalHapticFeedback.current
    Row(
        Modifier.fillMaxWidth().clip(Round).toggleable(on, enabled, Role.Switch) {
            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            change(it)
        }.heightIn(min = 52.dp).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Glyph(icon)
            Spacer(Modifier.width(14.dp))
        }
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Txt(title, style = Type.label, color = pal.strong)
            if (sub.isNotEmpty()) Dim(sub)
        }
        Switch(
            on, null, enabled = enabled,
            colors = SwitchDefaults.colors(
                checkedThumbColor = pal.onInk, checkedTrackColor = pal.on, checkedBorderColor = Color.Transparent,
                uncheckedThumbColor = pal.dim, uncheckedTrackColor = pal.off, uncheckedBorderColor = Color.Transparent,
            ),
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Gauge(title: String, value: Float, range: ClosedFloatingPointRange<Float>, shown: String, sub: String = "", done: () -> Unit = {}, change: (Float) -> Unit) {
    Column(Modifier.padding(horizontal = 12.dp, vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Txt(title, Modifier.weight(1f), Type.label, pal.strong)
            Dim(shown)
        }
        if (sub.isNotEmpty()) Dim(sub)
        Slide(title, value, range, done = done, change = change)
    }
}

/** Le curseur seul. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun Slide(title: String, value: Float, range: ClosedFloatingPointRange<Float>, modifier: Modifier = Modifier, enabled: Boolean = true, done: () -> Unit = {}, change: (Float) -> Unit) {
    Slider(
        value, change, modifier.semantics { contentDescription = title }, enabled = enabled, valueRange = range, onValueChangeFinished = done,
        colors = SliderDefaults.colors(thumbColor = pal.on, activeTrackColor = pal.on, inactiveTrackColor = pal.off),
        thumb = { Box(Modifier.size(24.dp).clip(Pill).background(pal.on)) },
        track = { s ->
            val k = (s.value - range.start) / (range.endInclusive - range.start)
            Box(Modifier.fillMaxWidth().height(8.dp).clip(Pill).background(pal.off)) {
                Box(Modifier.fillMaxWidth(k.coerceIn(0f, 1f)).height(8.dp).background(pal.on))
            }
        },
    )
}

/** Choisir une chose parmi quelques-unes. */
@Composable
fun <T> Choice(choices: List<Pair<T, String>>, chosen: T, modifier: Modifier = Modifier, pick: (T) -> Unit) {
    Row(modifier.fillMaxWidth().clip(Pill).background(pal.field).padding(4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        for ((value, name) in choices) {
            val on = value == chosen
            val back by animateColorAsState(if (on) pal.on else Color.Transparent, label = "choix")
            Box(
                Modifier.weight(1f).clip(Pill).background(back).selectable(on, role = Role.RadioButton) { pick(value) }
                    .heightIn(min = 44.dp).padding(horizontal = 6.dp, vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) { Txt(name, style = Type.tinyBold, color = if (on) pal.onInk else pal.text, lines = 2, align = TextAlign.Center) }
        }
    }
}

@Composable
fun Section(title: String, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth().padding(bottom = 14.dp)) {
        if (title.isNotEmpty()) {
            Txt(title, Modifier.padding(start = 12.dp, bottom = 6.dp, top = 4.dp).semantics { heading() }, Type.tinyBold, pal.dim)
        }
        Column(Modifier.fillMaxWidth().clip(Big).background(pal.panel).padding(6.dp), content = content)
    }
}

/** Une feuille qui monte du bas. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(close: () -> Unit, full: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = full), containerColor = pal.panel,
        contentColor = pal.text, shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp), sheetMaxWidth = 560.dp,
        dragHandle = { Box(Modifier.padding(vertical = 10.dp).size(40.dp, 5.dp).clip(Pill).background(pal.strongest)) },
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).imePadding().navigationBarsPadding()
                .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
            content = content,
        )
    }
}

@Composable
fun SheetTitle(text: String, sub: String = "") {
    Txt(text, Modifier.padding(horizontal = 6.dp).semantics { heading() }, Type.head, pal.strong)
    if (sub.isNotEmpty()) Dim(sub, Modifier.padding(start = 6.dp, end = 6.dp, top = 6.dp))
    Spacer(Modifier.height(14.dp))
}

@Composable
fun Actions(content: @Composable RowScope.() -> Unit) = Row(
    Modifier.fillMaxWidth().padding(top = 18.dp), horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
    verticalAlignment = Alignment.CenterVertically, content = content,
)

@Composable
fun Count(n: Int, hot: Boolean = true) {
    if (n <= 0) return
    Box(
        Modifier.defaultMinSize(22.dp, 22.dp).clip(Pill).background(if (hot) pal.accent else pal.strongest).padding(horizontal = 6.dp),
        contentAlignment = Alignment.Center,
    ) { Txt(if (n > 99) "99+" else "$n", style = Type.tinyBold, color = if (hot) pal.ink else pal.strong) }
}

/** Rien à montrer : dire quoi faire. */
@Composable
fun Empty(title: String, text: String, modifier: Modifier = Modifier, art: @Composable (() -> Unit)? = null, action: @Composable (() -> Unit)? = null) {
    Column(modifier.fillMaxWidth().padding(28.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        art?.invoke()
        Spacer(Modifier.height(14.dp))
        Txt(title, style = Type.head, color = pal.strong, align = TextAlign.Center)
        Spacer(Modifier.height(6.dp))
        Dim(text, Modifier.widthIn(max = 420.dp), Type.body, align = TextAlign.Center)
        if (action != null) {
            Spacer(Modifier.height(18.dp))
            action()
        }
    }
}

@Composable
fun BoxScope.Dot(color: Color, size: Dp = 12.dp, ring: Color = pal.panel) = Box(
    Modifier.align(Alignment.BottomEnd).size(size + 4.dp).clip(Pill).background(ring).padding(2.dp).clip(Pill).background(color),
)
