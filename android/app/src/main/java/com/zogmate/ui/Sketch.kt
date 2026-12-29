package com.zogmate.ui

import android.graphics.RectF
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.game.Dealer
import com.zogmate.game.DrawPhase
import com.zogmate.game.DrawView
import com.zogmate.game.INKS
import com.zogmate.game.Ink
import com.zogmate.game.Kind
import com.zogmate.game.Line
import com.zogmate.game.Play
import com.zogmate.game.SHEET_H
import com.zogmate.game.SHEET_W
import com.zogmate.game.Table
import com.zogmate.game.WIDTHS
import com.zogmate.game.write
import com.zogmate.model.tr
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

private const val MAX_POINTS = 256
private const val PACE = 60L

/** Mon trait : dessiné chez moi tout de suite, envoyé par petits morceaux. */
private class Pen(private val games: Dealer, private val scope: CoroutineScope) {
    var tool by mutableStateOf("brush")
    var ink by mutableIntStateOf(1)
    var width by mutableIntStateOf(12)
    private val points = ArrayList<Int>()
    private var start = true
    private var timer: Job? = null

    fun put(ink: Ink) {
        games.sheet.add(ink)
        if (ink is Ink.Fill) games.effect("remplit") else if (ink == Ink.Clear) games.effect("efface")
        games.act("Ink", JsonArray(listOf(ink.write())))
    }

    fun down(x: Int, y: Int) {
        if (tool == "fill") return put(Ink.Fill(ink, x, y))
        start = true
        points.clear()
        points += listOf(x, y)
        cut()
    }

    fun move(x: Int, y: Int) {
        if (tool == "fill") return
        val n = points.size
        if (n < 2 || points[n - 2] != x || points[n - 1] != y) points += listOf(x, y)
        if (points.size >= MAX_POINTS * 2) cut()
        if (timer?.isActive != true) timer = scope.launch {
            delay(PACE)
            cut()
        }
    }

    fun cut() {
        timer?.cancel()
        if (points.isEmpty()) return
        val line = Ink.Line(start, ink, width, points.toIntArray())
        points.clear()
        start = false
        put(line)
    }

    fun stop() {
        timer?.cancel()
        points.clear()
    }
}

/** « Gribouille » : la feuille, qui joue, ce qui se dit, et mes pinceaux quand c'est mon tour. */
@Composable
fun Sketch(state: State, p: Play, t: Table, d: DrawView) {
    val games = LocalStore.current.games
    val scope = rememberCoroutineScope()
    val pen = remember { Pen(games, scope) }
    val drawing = d.phase == DrawPhase.Drawing && t.me == d.artist && !p.paused
    LaunchedEffect(drawing) { if (!drawing) pen.stop() }
    val typing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    BoxWithConstraints(Modifier.fillMaxSize().motif().padding(10.dp)) {
        val across = maxWidth
        val high = maxHeight
        val wide = across > high * 1.2f && across >= 560.dp
        if (wide) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp)) {
            val side = (across * 0.2f).coerceIn(120.dp, 180.dp)
            if (!drawing || across > 760.dp) Players(state, t, d, true, Modifier.width(side).fillMaxHeight())
            Column(Modifier.weight(1f).fillMaxHeight(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
                Box(Modifier.weight(1f), Alignment.Center) { Paper(state, p, t, d, pen, drawing, false) }
                if (drawing) Tools(pen, true)
            }
            if (!drawing || across > 760.dp) Talk(state, p, t, d, Modifier.width((across * 0.26f).coerceIn(170.dp, 300.dp)).fillMaxHeight())
        } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            if (!typing) Players(state, t, d, false, Modifier.fillMaxWidth().height(60.dp))
            // Avec le clavier ouvert, la feuille laisse la place à ce qu'on écrit.
            val most = high * if (typing) 0.62f else if (drawing) 0.66f else 0.6f
            Box(Modifier.heightIn(max = most), Alignment.Center) { Paper(state, p, t, d, pen, drawing, true) }
            if (drawing) Tools(pen, false)
            if (!drawing || high > 620.dp) Talk(state, p, t, d, Modifier.fillMaxWidth().weight(1f))
        }
    }
}

/** Du premier au dernier ; à égalité, le même rang. */
private fun ranking(t: Table): List<Pair<Int, Int>> {
    val order = t.seats.indices.filter { t.seats[it].here || t.seats[it].score > 0 }.sortedByDescending { t.seats[it].score }
    val out = ArrayList<Pair<Int, Int>>()
    order.forEachIndexed { n, i -> out += (out.lastOrNull()?.takeIf { t.seats[it.second].score == t.seats[i].score }?.first ?: (n + 1)) to i }
    return out
}

@Composable
private fun Players(state: State, t: Table, d: DrawView, tall: Boolean, modifier: Modifier) {
    val all = ranking(t)
    @Composable
    fun one(rank: Int, i: Int, m: Modifier) {
        val seat = t.seats[i]
        val found = i in d.found
        Row(
            m.clip(Round).background(pal.panel).border(1.5.dp, if (found) pal.greenText else if (i == t.me) pal.accentText else LocalStyle.current.edge, Round).padding(horizontal = 8.dp, vertical = 6.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
        ) {
            SeatFlame(state, t, i, 38.dp)
            Column(if (tall) Modifier.weight(1f) else Modifier.widthIn(max = 110.dp)) {
                Txt(seat.name, style = Type.tinyBold, color = pal.strong, lines = 1)
                Txt(tr("{} points", seat.score), style = Type.tiny, lines = 1)
            }
            if (i == d.artist) Glyph(Icon.Brush, size = 20.dp, tint = pal.accentText, label = tr("Dessine"))
            else if (found) Glyph(Icon.Check, size = 20.dp, tint = pal.greenText, label = tr("A trouvé"))
            else if (seat.score > 0) Txt("$rank", style = Type.tinyBold, color = pal.dim)
        }
    }
    if (tall) LazyColumn(modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) { items(all, key = { it.second }) { (rank, i) -> one(rank, i, Modifier.animateItem().fillMaxWidth()) } }
    else LazyRow(modifier, horizontalArrangement = Arrangement.spacedBy(6.dp)) { items(all, key = { it.second }) { (rank, i) -> one(rank, i, Modifier.animateItem()) } }
}

@Composable
private fun Paper(state: State, p: Play, t: Table, d: DrawView, pen: Pen, drawing: Boolean, tall: Boolean, modifier: Modifier = Modifier) {
    val sheet = LocalStore.current.games.sheet
    val focus = LocalFocusManager.current
    // La lumière baisse sur la feuille quand la page est sombre : le blanc n'éblouit plus.
    val dim = remember { android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG) }
    val low = !pal.light
    Box(modifier.aspectRatio(if (tall && d.phase == DrawPhase.Choosing) 1.06f else 4f / 3f).clip(Round).border(2.dp, LocalStyle.current.edge, Round).background(if (low) Color(0xffd1d1d1) else Color.White)) {
        Canvas(
            Modifier.fillMaxSize().semantics { contentDescription = Kind.Draw.title }.pointerInput(drawing) {
                if (!drawing) return@pointerInput
                fun at(o: Offset) = (o.x / size.width * SHEET_W).toInt().coerceIn(0, SHEET_W - 1) to (o.y / size.height * SHEET_H).toInt().coerceIn(0, SHEET_H - 1)
                awaitEachGesture {
                    val first = awaitFirstDown()
                    focus.clearFocus()
                    first.consume()
                    at(first.position).let { pen.down(it.first, it.second) }
                    while (true) {
                        val event = awaitPointerEvent()
                        val move = event.changes.find { it.id == first.id } ?: break
                        for (h in move.historical) at(h.position).let { pen.move(it.first, it.second) }
                        at(move.position).let { pen.move(it.first, it.second) }
                        move.consume()
                        if (!move.pressed) break
                    }
                    pen.cut()
                }
            },
        ) {
            sheet.version
            dim.colorFilter = if (low) android.graphics.LightingColorFilter(0xd1d1d1, 0) else null
            drawContext.canvas.nativeCanvas.drawBitmap(sheet.show(), null, RectF(0f, 0f, size.width, size.height), dim)
        }
        sheet.version
        if (drawing && sheet.blank) Txt(tr("Dessine ici, sans lettres ni chiffres"), Modifier.align(Alignment.Center), Type.label, Color(0xff4a4b54), align = TextAlign.Center)
        if (d.phase == DrawPhase.Choosing) Atelier(state, p, t, d, Modifier.fillMaxSize())
        if (d.phase == DrawPhase.Reveal) Box(Modifier.fillMaxSize().background(Color(0x73141518)).padding(10.dp), Alignment.Center) {
            Column(
                Modifier.widthIn(max = 320.dp).clip(Big).background(pal.panel).semantics { liveRegion = LiveRegionMode.Polite }.padding(horizontal = 20.dp, vertical = 12.dp),
                Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally,
            ) {
                Dim(tr("Le mot était"))
                Txt(d.word, style = titleOf(Kind.Draw, Type.title), color = pal.accentText, align = TextAlign.Center)
                if (d.gains.isEmpty()) Txt(tr("Personne n'a trouvé."), style = Type.small)
                for ((i, points) in d.gains.sortedByDescending { it[1] }.take(5)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    SeatFlame(state, t, i.toInt(), 24.dp, aim = false)
                    Txt(t.name(i.toInt()), Modifier.weight(1f), Type.small, pal.strong, 1)
                    Txt("+$points", style = Type.tinyBold, color = pal.greenText)
                }
            }
        }
    }
}

@Composable
private fun Tools(pen: Pen, wide: Boolean) {
    @Composable
    fun tool(icon: Icon, label: String, on: Boolean = false, go: () -> Unit) = RoundButton(icon, label, go, back = if (on) pal.on else pal.raised, tint = if (on) pal.onInk else pal.strong, size = 44.dp)
    @Composable
    fun inks(m: Modifier) = Column(m, Arrangement.spacedBy(5.dp)) {
        for (row in 0..1) Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            for (n in 0..9) {
                val i = row * 10 + n
                val on = pen.ink == i
                Box(
                    Modifier.weight(1f).height(30.dp).clip(RoundedShape).background(Color(0xff000000 or INKS[i].toLong())).border(if (on) 3.dp else 1.dp, if (on) pal.accentText else pal.strongest, RoundedShape)
                        .selectable(on, role = Role.RadioButton) { pen.ink = i }.semantics { contentDescription = if (i == 0) tr("Blanc : la gomme") else tr("Couleur du pinceau") + " ${i + 1}" },
                )
            }
        }
    }
    @Composable
    fun widths() {
        WIDTHS.forEachIndexed { i, w ->
            val on = pen.width == w
            Box(
                Modifier.size(40.dp, 44.dp).clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.RadioButton) { pen.width = w; pen.tool = "brush" }
                    .semantics { contentDescription = tr("Épaisseur du trait") + " ${i + 1}" },
                Alignment.Center,
            ) { Box(Modifier.size(listOf(5, 8, 12, 17, 22)[i].dp).clip(Pill).background(if (on) pal.onInk else pal.strong)) }
        }
    }
    Column(Modifier.fillMaxWidth().widthIn(max = 640.dp), Arrangement.spacedBy(8.dp)) {
        inks(Modifier.fillMaxWidth())
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            tool(Icon.Brush, tr("Pinceau"), pen.tool == "brush") { pen.tool = "brush" }
            tool(Icon.Fill, tr("Remplir"), pen.tool == "fill") { pen.tool = "fill" }
            Row(horizontalArrangement = Arrangement.spacedBy(if (wide) 6.dp else 2.dp)) { widths() }
            tool(Icon.Undo, tr("Annuler le dernier trait")) { pen.put(Ink.Undo) }
            tool(Icon.Delete, tr("Effacer toute la feuille")) { pen.put(Ink.Clear) }
        }
    }
}

private val RoundedShape = androidx.compose.foundation.shape.RoundedCornerShape(10.dp)

@Composable
private fun Talk(state: State, p: Play, t: Table, d: DrawView, modifier: Modifier) {
    val games = LocalStore.current.games
    val list = rememberLazyListState()
    LaunchedEffect(p.lines.size) { if (p.lines.isNotEmpty()) list.animateScrollToItem(p.lines.lastIndex) }
    Column(modifier.clip(Round).background(pal.panel).border(1.5.dp, LocalStyle.current.edge, Round).padding(8.dp)) {
        LazyColumn(Modifier.weight(1f).fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }, list, verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.Bottom)) {
            if (p.lines.isEmpty()) item { Dim(tr("Les propositions s'affichent ici."), Modifier.padding(4.dp)) }
            itemsIndexed(p.lines) { _, l ->
                when (l) {
                    is Line.Found -> Txt(tr("{} a trouvé !", l.name), Modifier.padding(horizontal = 4.dp), Type.tinyBold, pal.greenText)
                    is Line.Near -> Txt(tr("« {} » : tu y es presque !", l.text), Modifier.padding(horizontal = 4.dp), Type.tinyBold, LocalStyle.current.gold)
                    is Line.Word -> Txt(tr("Le mot était : {}", l.word), Modifier.padding(horizontal = 4.dp), Type.tinyBold, pal.accentText)
                    is Line.Guess -> {
                        val ink = nameColor(state.server, l.identity, l.name)
                        androidx.compose.material3.Text(
                            buildAnnotatedString {
                                withStyle(SpanStyle(color = ink, fontWeight = FontWeight.Medium)) { append(l.name) }
                                append(" ${l.text}")
                            },
                            Modifier.padding(horizontal = 4.dp), color = if (l.secret) pal.dim else pal.text, style = Type.small,
                        )
                    }
                }
            }
        }
        if (t.me != null) {
            var text by rememberSaveable { mutableStateOf("") }
            val knows = t.me == d.artist || t.me in d.found
            val say = {
                if (text.isNotBlank()) games.act("Guess", JsonPrimitive(text.trim()))
                text = ""
            }
            Field(
                text, { text = it }, Modifier.padding(top = 6.dp), if (knows && d.phase == DrawPhase.Drawing) tr("En secret") else tr("Ta proposition"), limit = 60, done = say,
                keyboard = KeyboardOptions(KeyboardCapitalization.None, imeAction = ImeAction.Send),
            ) { RoundButton(Icon.Send, tr("Envoyer"), say, tint = pal.accentText, size = 44.dp) }
        }
    }
}
