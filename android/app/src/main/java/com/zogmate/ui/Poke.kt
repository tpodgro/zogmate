package com.zogmate.ui

import androidx.compose.foundation.lazy.itemsIndexed
import android.graphics.Paint
import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.zogmate.app.State
import com.zogmate.app.balance
import com.zogmate.app.veil
import com.zogmate.app.veiled
import com.zogmate.flame.Closet
import com.zogmate.flame.Now
import com.zogmate.flame.Pose
import com.zogmate.flame.drawBody
import com.zogmate.flame.flameForm
import com.zogmate.game.amount
import com.zogmate.model.Goods
import com.zogmate.model.Lang
import com.zogmate.model.Mood
import com.zogmate.model.Person
import com.zogmate.model.Server
import com.zogmate.model.Shop
import com.zogmate.model.Speaker
import com.zogmate.model.td
import com.zogmate.model.tr
import com.zogmate.scene.HOP
import com.zogmate.scene.Startle
import com.zogmate.scene.drawBolt
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put
import kotlin.math.abs
import kotlin.math.cos

/** La flamme de quelqu'un qui reçoit un poke ; `start` : quand il est parti. */
@Composable
private fun PokedFlame(key: String, color: Int, shape: Int, skin: List<Int>, style: Int, start: Long, modifier: Modifier) {
    val closet = Closet.wardrobe.takeIf { skin.isNotEmpty() }
    val form = remember(key, shape, skin, closet) { flameForm(key, shape, skin, closet) }
    var poke by remember { mutableStateOf(Startle.REST) }
    val fill = remember { Paint(Paint.ANTI_ALIAS_FLAG) }
    LaunchedEffect(start) {
        while (start > 0) {
            val now = Startle.at(style, start, SystemClock.uptimeMillis()) ?: break
            poke = now
            withFrameNanos { }
        }
        poke = Startle.REST
    }
    Canvas(modifier.clip(Big)) {
        val size = 96.dp.toPx()
        val x = this.size.width / 2
        val y = this.size.height - 14.dp.toPx()
        val c = drawContext.canvas.nativeCanvas
        withTransform({
            translate((x + poke.shift * size).toFloat(), (y - (poke.hop * HOP + 0.42 * poke.tall) * size).toFloat())
            rotate(Math.toDegrees(poke.roll).toFloat(), Offset.Zero)
            translate(0f, (0.42 * poke.tall * size).toFloat())
            scale((poke.wide * abs(cos(poke.spin)).coerceAtLeast(0.05)).toFloat() * size / 400, poke.tall.toFloat() * size / 400, Offset.Zero)
            translate(-200f, -368f)
        }) { drawBody(form, color, Mood.Calm, Now(0.0, 0.0, Pose.CALM, lean = poke.lean, shock = poke.shock), back = cos(poke.spin) < 0) }
        for (d in poke.dots()) {
            fill.color = d.color
            fill.alpha = (255 * d.force).toInt().coerceIn(0, 255)
            c.drawCircle((x + d.x * size).toFloat(), (y + d.y * size).toFloat(), (d.r * size).toFloat(), fill)
        }
        if (poke.bolt > 0) drawBolt(c, fill, x, y, size.toDouble(), poke.bolt)
    }
}

@Composable
private fun Chip(name: String, on: Boolean, pick: () -> Unit) = Box(
    Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.RadioButton, onClick = pick).heightIn(min = 44.dp).padding(horizontal = 14.dp), Alignment.Center,
) { Txt(name, style = Type.small, color = if (on) pal.onInk else pal.strong) }

/** Poker quelqu'un : un mot si on veut, et une animation, qui se voit avant de partir. */
@Composable
fun PokeSheet(state: State, s: Server, p: Person, close: () -> Unit) {
    val store = LocalStore.current
    val family = Shop.pokeFamily
    var text by rememberSaveable { mutableStateOf("") }
    var style by rememberSaveable { mutableIntStateOf(state.account.pokeStyle.takeIf { store.purse.owns(family, it) } ?: 0) }
    var start by remember { mutableLongStateOf(0L) }
    val owned = store.purse.owns(family, style)
    val goods = Goods.Item(family, style)
    val price = Shop.cost(goods, state.sparks.owned)
    val balance = state.balance
    var voice by rememberSaveable { mutableIntStateOf(state.account.pokeVoice.coerceIn(0, 4)) }
    fun go() { store.poke(p, text.trim(), style, voice); close() }
    Sheet(close) {
        SheetTitle(tr("Poker {}", p.nickname), tr("Son application sonne et vibre, avec ton message si tu en mets un."))
        Field(text, { text = it }, limit = 200, hint = tr("Message (facultatif)"), done = if (owned) ::go else null)
        if (text.isNotBlank()) {
            Dim(tr("Lu à voix haute"), Modifier.padding(start = 8.dp, top = 10.dp, bottom = 6.dp), Type.tinyBold)
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                itemsIndexed(listOf(tr("Sans voix"), tr("Voix féminine"), tr("Voix masculine"), tr("Voix grave"), tr("Voix aiguë"))) { i, name ->
                    // Une voix choisie s'écoute aussitôt.
                    Chip(name, i == voice) { voice = i; store.shell.speak(text.trim(), i, state.account.soundVolume) }
                }
            }
        }
        if (s.protocol >= 32) {
            PokedFlame(
                p.identity.ifEmpty { p.nickname }, s.colorOf(p.identity, p.nickname), s.shapes[p.identity] ?: 0, s.skins[p.identity].orEmpty(), style, start,
                Modifier.padding(top = 10.dp).fillMaxWidth().height(190.dp).clip(Big).background(pal.rail),
            )
            LazyRow(Modifier.padding(vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(Shop.pokes.size) { i ->
                    val on = i == style
                    val cost = Shop.cost(Goods.Item(family, i), state.sparks.owned)
                    Row(
                        Modifier.clip(Pill).background(if (on) pal.on else pal.raised).selectable(on, role = Role.RadioButton) { style = i; start = SystemClock.uptimeMillis(); store.purse.hush(); store.tellCore("play") { put("style", i); put("preview", true) } }
                            .heightIn(min = 44.dp).padding(horizontal = 14.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
                    ) {
                        Txt(td(Shop.pokes[i].first), style = Type.small, color = if (on) pal.onInk else pal.strong)
                        if (cost != null) {
                            Coin(16.dp)
                            Txt("$cost", style = Type.tinyBold, color = if (on) pal.onInk else pal.text)
                        }
                    }
                }
            }
        }
        if (!owned) {
            Dim(purseHint(state, price), Modifier.padding(horizontal = 8.dp))
        } else Undo(state, goods)
        SaidLine(state, "buy", "return")
        Actions {
            Button(tr("Annuler"), close)
            if (owned) Button(tr("Envoyer"), ::go, icon = Icon.Poke, main = true)
            else Button(tr("Débloquer"), { store.purse.buy(goods) }, main = true, enabled = price != null && balance != null && balance >= price && !state.sparks.busy)
        }
    }
}

/** Sous un objet à débloquer : ce que j'ai, ou ce qui me manque. */
@Composable
fun purseHint(state: State, price: Int?): String {
    val balance = state.balance
    return when {
        !Shop.live -> tr("Les Sparks arrivent bientôt. En attendant, essaie les objets.")
        price == null -> tr("Il se gagne pendant sa saison.")
        state.account.sparksOff -> tr("Pour en gagner, réactive les Sparks dans leur page.")
        balance == null -> tr("Je demande ton solde…")
        state.veiled -> veil()
        balance < price -> tr("Il t'en manque {}.", amount((price - balance).toLong()))
        else -> tr("Tu en as {}.", amount(balance.toLong()))
    }
}

/** La voix des annonces : s'écoute avant de se choisir, et avant de se débloquer. */
@Composable
fun VoicesSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val scope = rememberCoroutineScope()
    val english = Lang.english
    val all = Shop.speakers.filter { it.english == english }
    val chosen = all.find { it.id == state.account.soundSpeaker && owned(state, it) } ?: all.firstOrNull()
    var at by rememberSaveable { mutableStateOf(chosen?.id ?: "") }
    val v = all.find { it.id == at }
    Sheet(close) {
        SheetTitle(tr("La voix des annonces"), tr("Touche une voix pour l'écouter."))
        for (x in all) {
            val mine = owned(state, x)
            val cost = x.number?.let { Shop.cost(Goods.Item(Shop.voiceFamily, it), state.sparks.owned) }
            Item(
                x.name, sub = if (mine) "" else tr("À débloquer"), icon = if (x.id == at) Icon.Volume else Icon.Play,
                modifier = if (x.id == at) Modifier.clip(Round).border(2.dp, pal.on, Round) else Modifier,
                onClick = {
                    at = x.id
                    store.purse.hush()
                    scope.launch { store.quietly("try_voice") { put("voice", x.id); put("english", english); put("volume", state.account.soundVolume) } }
                    if (mine) store.patch { put("sound_speaker", x.id) }
                },
                after = {
                    if (!mine && cost != null) {
                        Coin(20.dp)
                        Txt("$cost", Modifier.padding(start = 6.dp), Type.label, pal.strong)
                    } else if (x.id == chosen?.id) Glyph(Icon.Check, tint = pal.accentText, label = tr("Choisi"))
                },
            )
        }
        if (v?.number != null && !owned(state, v)) {
            val g = Goods.Item(Shop.voiceFamily, v.number)
            val price = Shop.cost(g, state.sparks.owned)
            val balance = state.balance
            Dim(purseHint(state, price), Modifier.padding(horizontal = 8.dp, vertical = 6.dp))
            SaidLine(state, "buy")
            Button(
                tr("Débloquer la voix de {}", v.name), { store.purse.buy(g) }, Modifier.fillMaxWidth(), main = true,
                enabled = price != null && balance != null && balance >= price && !state.sparks.busy,
            )
        } else if (v?.number != null) {
            Undo(state, Goods.Item(Shop.voiceFamily, v.number))
            SaidLine(state, "return")
        }
    }
}

private fun owned(state: State, v: Speaker) = v.number == null || !Shop.live || state.sparks.owned?.has(Shop.voiceFamily, v.number) == true

/** Le nom de la voix choisie, pour la page des sons. */
@Composable
fun voiceChosen(state: State): String {
    val all = Shop.speakers.filter { it.english == Lang.english }
    return (all.find { it.id == state.account.soundSpeaker && owned(state, it) } ?: all.firstOrNull())?.name ?: ""
}

/** Des gains, un par ligne, dans une même bulle. */
@Composable
fun GainLines(gains: List<Pair<Int, String>>, modifier: Modifier) = Row(modifier, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Coin(34.dp)
    Column {
        val sum = gains.sumOf { it.first }
        Txt(if (sum > 0) tr("+{} Sparks", amount(sum.toLong())) else tr("Ta saison avance"), style = Type.label, color = pal.strong)
        for ((n, why) in gains) Dim(if (gains.size > 1 && n > 0) "$why · +$n" else why)
    }
}
