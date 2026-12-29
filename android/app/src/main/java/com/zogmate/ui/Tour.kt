package com.zogmate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateRectAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zogmate.app.Local
import com.zogmate.app.State
import com.zogmate.model.tr

/** La visite guidée : une bulle montre chaque partie de l'écran. Elle ne démarre que si on la demande. */
object Tour {
    var on by mutableStateOf(false)

    /** Où se trouve ce qu'on montre, en ce moment. */
    val marks = mutableStateMapOf<String, Rect>()

    fun start() {
        Local.set { it.copy(toured = true) }
        on = true
    }
}

fun Modifier.mark(name: String) = onGloballyPositioned { at -> at.boundsInRoot().let { if (it.height > 0 && Tour.marks[name] != it) Tour.marks[name] = it } }

private class Step(val mark: String, val title: String, val text: String)

private fun steps() = listOf(
    Step("lobby", tr("Le lobby"), tr("Chaque flamme est une personne. Quand elle s'anime, elle parle.")),
    Step("voix", tr("Ta voix"), tr("Coupe ton micro ou le son d'un doigt, et choisis par où sort le son. Ta flamme bouge quand on t'entend.")),
    Step("canal", tr("Les canaux"), tr("Chaque canal est une pièce. Touche-le pour y entrer : on s'entend entre personnes du même canal.")),
    Step("gens", tr("Les autres"), tr("Touche quelqu'un pour régler son volume, lui chuchoter ou lui écrire.")),
    Step("canal", tr("Le tchat"), tr("Touche le canal où tu es pour lire et écrire. Les messages privés sont dans l'onglet Messages.")),
).filter { it.mark in Tour.marks }

@Composable
fun TourVeil() {
    if (!Tour.on) return
    val all = remember { steps() }
    var at by remember { mutableIntStateOf(0) }
    val step = all.getOrNull(at) ?: run { Tour.on = false; return }
    val last = at == all.lastIndex
    BackHandler { if (at > 0) at-- else Tour.on = false }
    val hole by animateRectAsState(Tour.marks[step.mark] ?: Rect.Zero, tween(260), label = "visite")
    BoxWithConstraints(Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, null) {}) {
        Canvas(Modifier.fillMaxSize().graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)) {
            drawRect(Color(0xcc0c0d10))
            val room = 6.dp.toPx()
            drawRoundRect(Color.Black, hole.topLeft - androidx.compose.ui.geometry.Offset(room, room), Size(hole.width + room * 2, hole.height + room * 2), CornerRadius(26.dp.toPx()), blendMode = BlendMode.Clear)
        }
        // La bulle reste du côté libre.
        val low = hole.center.y > constraints.maxHeight / 2
        Column(
            Modifier.align(if (low) Alignment.TopCenter else Alignment.BottomCenter).safeDrawingPadding().padding(12.dp).widthIn(max = 480.dp).fillMaxWidth()
                .clip(Big).background(pal.float).padding(18.dp).semantics { liveRegion = LiveRegionMode.Polite },
            Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Txt(step.title, Modifier.weight(1f).semantics { heading() }, Type.head, pal.strong)
                Dim(tr("{} sur {}", at + 1, all.size), style = Type.tiny)
            }
            Txt(step.text)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                for (i in all.indices) Box(Modifier.size(8.dp).clip(Pill).background(if (i == at) pal.accent else pal.strongest))
            }
            Actions {
                if (!last) Button(tr("Passer"), { Tour.on = false })
                if (at > 0) Button(tr("Précédent"), { at-- })
                Button(if (last) tr("Terminer") else tr("Suivant"), { if (last) Tour.on = false else at++ }, main = true)
            }
        }
    }
}

/** En arrivant : la visite d'abord, le micro ensuite. Chacun ne se propose qu'une fois. */
@Composable
fun Offers(state: State, modifier: Modifier) {
    val prefs by Local.prefs.collectAsState()
    var testing by remember { mutableStateOf(false) }
    if (testing) MicTest(state) { testing = false; Local.set { it.copy(micChecked = true) } }
    if (!state.online || Tour.on || state.inCall) return
    if (!prefs.toured) Offer(tr("Envie de faire le tour ?"), tr("Une minute, cinq étapes."), tr("Faire la visite"), modifier, { Local.set { it.copy(toured = true) } }, Tour::start)
    else if (!prefs.micChecked && !state.noMic) Offer(
        tr("On t'entend bien ?"), tr("Dix secondes pour régler ton micro sur ta voix."), tr("Tester"), modifier, { Local.set { it.copy(micChecked = true) } },
    ) { testing = true }
}

@Composable
private fun Offer(title: String, text: String, action: String, modifier: Modifier, later: () -> Unit, go: () -> Unit) = Column(modifier.fillMaxWidth().clip(Big).background(pal.panel).padding(16.dp)) {
    Txt(title, style = Type.label, color = pal.strong)
    Dim(text)
    Actions {
        Button(tr("Plus tard"), later)
        Button(action, go, main = true)
    }
}
