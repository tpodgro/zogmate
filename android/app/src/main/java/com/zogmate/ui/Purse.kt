package com.zogmate.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zogmate.app.Go
import com.zogmate.model.Creator
import com.zogmate.app.Medal
import com.zogmate.app.Medals
import com.zogmate.app.State
import com.zogmate.app.balance
import com.zogmate.app.clean
import com.zogmate.app.firstName
import com.zogmate.app.itemName
import com.zogmate.app.questName
import com.zogmate.app.seconds
import com.zogmate.app.veil
import com.zogmate.app.veiled
import com.zogmate.app.weeklyName
import com.zogmate.flame.Closet
import com.zogmate.flame.FlameView
import com.zogmate.flame.SLOTS
import com.zogmate.game.amount
import com.zogmate.model.DAY
import com.zogmate.model.Goods
import com.zogmate.model.Reward
import com.zogmate.model.Rules
import com.zogmate.model.Season
import com.zogmate.model.Shop
import com.zogmate.model.Wallet
import com.zogmate.model.count
import com.zogmate.model.flag
import com.zogmate.model.td
import com.zogmate.model.text
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

private var coin: ImageBitmap? = null

/** La pièce des Sparks. */
@Composable
fun Coin(size: Dp, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val image = remember { coin ?: context.assets.open("sparks-96.png").use { BitmapFactory.decodeStream(it).asImageBitmap() }.also { coin = it } }
    Image(image, null, modifier.size(size))
}

/** La réponse du registre à ma dernière demande, si elle parlait de ça. */
@Composable
fun SaidLine(state: State, vararg about: String) {
    val said = state.sparks.said?.takeIf { about.isEmpty() || it.about in about } ?: return
    Txt(said.text, Modifier.padding(horizontal = 8.dp, vertical = 6.dp), Type.small, if (said.bad) pal.red else pal.greenText)
}

/** Dans combien de jours je pourrai donner. */
fun waitDays(state: State): Long = ((state.sparks.wallet?.sending?.from ?: 0) - seconds()).coerceAtLeast(0).let { (it + DAY - 1) / DAY }

private fun seasonName(n: Int) = when (n % 4) {
    0 -> tr("Saison d'hiver")
    1 -> tr("Saison de printemps")
    2 -> tr("Saison d'été")
    else -> tr("Saison d'automne")
}

private fun tierName(tier: String) = when (tier.lowercase()) {
    "vip" -> "VIP"
    "ambassadeur" -> tr("Ambassadeur")
    "moderateur" -> tr("Modérateur")
    else -> tier.replaceFirstChar { it.uppercase() }
}

private fun known(key: String) = when (key) {
    "flame", "server", "friend", "call", "backup", "host", "share", "game", "win", "clip" -> key.replaceFirstChar { it.uppercase() }
    else -> key
}

/** Un nombre qui se tape, sans rien d'autre. */
@Composable
fun NumberField(value: String, change: (String) -> Unit, modifier: Modifier = Modifier, hint: String = "", back: Color = Color.Unspecified) =
    Field(value, { v -> change(v.filter(Char::isDigit)) }, modifier, hint, limit = 9, keyboard = KeyboardOptions(keyboardType = KeyboardType.Number), back = back)

@Composable
fun ColumnScope.SparksPage(state: State) {
    val store = LocalStore.current
    val a = state.account
    val on = !a.sparksOff
    val w = state.sparks.wallet?.takeIf { on }
    var sheet by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(state.notes) { store.bell.see { it.go == Go.Sparks } }
    LaunchedEffect(Unit) {
        store.purse.hush()
        while (true) {
            store.purse.refresh()
            delay(5000)
        }
    }
    fun open(name: String) { store.purse.hush(); sheet = name }
    if (!Shop.live) Dim(tr("Les Sparks arrivent bientôt. En attendant, essaie les objets."), Modifier.padding(12.dp))
    Row(Modifier.padding(horizontal = 6.dp, vertical = 10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Coin(68.dp)
        Column {
            Txt(if (w != null && !state.veiled) tr("{} Sparks", amount(w.balance.toLong())) else "Sparks", style = Type.title, color = pal.strong)
            Dim(
                when {
                    !on -> tr("Ils débloquent les objets de ta flamme.")
                    w == null -> tr("Je demande ton solde…")
                    state.veiled -> veil()
                    else -> tr("{} sur {} aujourd'hui", w.today, Rules.DAILY)
                },
            )
        }
    }
    if (w == null) SaidLine(state)
    if (state.sparks.owned?.all == true) Dim(tr("Tous les objets sont à toi, ceux à venir aussi."), Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
    w?.season?.let { SeasonCards(state, it) }
    Daily(w)
    Once(state, w)
    if (w != null) Section(tr("Tes Sparks")) {
        w.sending?.let { s ->
            val wait = waitDays(state)
            Item(
                tr("Envoyer des Sparks"), icon = Icon.Send, enabled = wait == 0L, onClick = { open("send") },
                sub = if (wait > 0) tr("Possible une semaine après ton arrivée : encore {} j", wait) else tr("Encore {} aujourd'hui au plus", amount(s.left.toLong())),
            )
            s.limit?.let { (mine, _) -> Item(tr("Ta limite d'envoi par jour"), sub = tr("{} Sparks", amount(mine.toLong())), icon = Icon.Tune, onClick = { open("send_limit") }) }
        }
        w.play?.let { p -> Item(tr("Limite de jeu"), sub = playHint(p.limit, p.left, p.next), icon = Icon.Cards, onClick = { open("play_limit") }) }
        Item(tr("J'ai un code cadeau"), sub = w.tier?.let { tr("Ton avantage : {}", tierName(it)) } ?: "", icon = Icon.Key, onClick = { open("redeem") })
    }
    w?.creator?.forEach { CreatorCode(it) }
    if (w != null) Sponsor(state, w) { open("sponsor") }
    Section(tr("Tes données")) {
        Toggle(
            tr("Gagner des Sparks"), on,
            tr("Pour les compter, Zogmate envoie à son registre l'identité de ton compte, tes minutes de vocal à plusieurs, si tu y joues ou partages ton écran, et tes parrainages. Jamais tes messages, ta voix, ni le nom des serveurs."),
        ) { store.purse.refuse(!it) }
        Toggle(tr("Cacher mon solde quand je partage mon écran"), a.shareHidesSparks, icon = Icon.Eye) { store.patch { put("share_hides_sparks", it) } }
        if (!a.sparksErased && a.sparksReceipt != null) Item(
            tr("Effacer ton compte Sparks"), sub = tr("Le registre oublie ton solde, tes objets et tes parrainages."), icon = Icon.Delete, danger = true, onClick = { open("erase") },
        )
    }
    val shut = { sheet = "" }
    when (sheet) {
        "send" -> SendSheet(state, shut)
        "send_limit" -> w?.sending?.limit?.let { (mine, most) ->
            LimitSheet(state, tr("Ta limite d'envoi par jour"), tr("Tu la choisis, jusqu'à {}. Elle vaut tout de suite.", amount(most.toLong())), mine, most, false, "send_limit", shut) { store.purse.sendLimit(it ?: 0) }
        }
        "play_limit" -> w?.play?.let { p ->
            LimitSheet(
                state, tr("Limite de jeu"), tr("Ce que tu peux perdre au plus par jour. Tes mises comptent jusqu'à ce qu'elles te reviennent. Baisser la limite vaut tout de suite, l'augmenter ou l'enlever attend demain."),
                if (p.next != null) p.next[0].text()?.toIntOrNull() else p.limit, Rules.DAILY_MOST, true, "play_limit", shut, store.purse::playLimit,
            )
        }
        "redeem" -> CodeSheet(state, tr("Code cadeau"), "", "redeem", shut, store.purse::redeem)
        "sponsor" -> CodeSheet(state, tr("Code d'invitation"), tr("Celui d'un ami ou d'un créateur"), if (w?.invites == true) "invite" else "sponsor", shut, store.purse::sponsor)
        "erase" -> Confirm(tr("Effacer ton compte Sparks ?"), tr("Ton solde et tes objets seront perdus pour de bon."), tr("Tout effacer"), shut) { store.purse.erase() }
    }
}

private fun playHint(limit: Int?, left: Int?, next: JsonArray?): String {
    if (next != null) return next[0].text()?.toLongOrNull()?.let { tr("Elle passe à {} demain.", amount(it)) } ?: tr("Elle s'arrête demain.")
    return if (limit == null || left == null) tr("Aucune") else tr("Encore {} à miser aujourd'hui au plus", amount(left.toLong()))
}

// --- La saison -----------------------------------------------------------------------------------

@Composable
private fun Bar(part: Float) = Box(Modifier.fillMaxWidth().height(8.dp).clip(Pill).background(pal.raised)) {
    if (part > 0) Box(Modifier.fillMaxHeight().fillMaxWidth(part.coerceIn(0.03f, 1f)).clip(Pill).background(pal.accent))
}

@Composable
private fun SeasonCards(state: State, s: Season) {
    Section(tr("{} · encore {}", seasonName(s.n), span((s.ends - seconds()).coerceAtLeast(60)))) {
        val goal = s.rewards.find { !it.got }?.stars
        val from = s.rewards.filter { it.got }.maxOfOrNull { it.stars } ?: 0
        Row(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Glyph(Icon.Star, tint = pal.accent)
            Txt(tr("{} étoiles", s.stars), style = Type.label, color = pal.strong)
            Dim(if (goal == null) tr("Tu as tout gagné cette saison") else tr("Encore {} pour le prochain palier", (goal - s.stars).coerceAtLeast(0)), Modifier.weight(1f))
        }
        Box(Modifier.padding(horizontal = 12.dp)) { Bar(if (goal == null) 1f else (s.stars - from).toFloat() / (goal - from).coerceAtLeast(1)) }
        LazyRow(Modifier.padding(vertical = 12.dp, horizontal = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            items(s.rewards.size) { i -> Tier(state, s, i, s.rewards[i]) }
        }
    }
    Section(tr("Défis de la semaine")) {
        for (q in s.weekly) {
            val kind = q[0].text()
            val (at, goal, paid) = Triple(q[1].count(), q[2].count(), q[3].flag())
            Paid(
                weeklyName(kind),
                if (paid || goal < 2) "" else if (kind == "blocks") tr("{} demi-heures sur {}", at, goal) else tr("{} sur {}", at, goal),
                Rules.STARS_WEEKLY, paid, star = true,
            )
        }
    }
}

@Composable
private fun Tier(state: State, s: Season, i: Int, r: Reward) {
    val next = !r.got && r.stars - s.stars <= Rules.TIER_STARS
    val name = r.item?.let(::itemName) ?: tr("{} Sparks", r.amount)
    val said = tr("Palier {} : {}", i + 1, name)
    val got = if (r.got) tr("Gagné") else tr("{} étoiles", r.stars)
    Column(
        Modifier.width(104.dp).clip(Round).background(pal.raised).then(if (next) Modifier.border(2.dp, pal.accent, Round) else Modifier)
            .semantics(true) { contentDescription = said; stateDescription = got }.padding(8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(Modifier.align(Alignment.Start), Arrangement.spacedBy(3.dp), Alignment.CenterVertically) {
            Glyph(if (r.got) Icon.Check else Icon.Star, size = 16.dp, tint = if (r.got) pal.greenText else pal.dim)
            if (!r.got) Txt("${r.stars}", style = Type.tinyBold, color = pal.dim)
        }
        Box(Modifier.height(66.dp), Alignment.Center) {
            val item = r.item
            val a = state.account
            val closet = Closet.wardrobe
            val key = state.me.identity.ifEmpty { a.nickname }
            when {
                item == null -> Coin(42.dp)
                item[0] < SLOTS.size && closet != null -> Outfit(a.shape, a.skin).trying(Goods.Item(item[0], item[1]), key, closet).let { FlameView(key, myColor(a), 64.dp, shape = it.shape, skin = it.skin) }
                item[0] == Shop.pokeFamily -> Glyph(Icon.Poke, size = 36.dp, tint = pal.strong)
                else -> Glyph(Icon.Megaphone, size = 36.dp, tint = pal.strong)
            }
        }
        Txt(name, Modifier.padding(top = 4.dp), Type.tiny, if (r.got) pal.dim else pal.strong, lines = 1)
    }
}

// --- Ce qui rapporte -------------------------------------------------------------------------------

/** Ce qui rapporte, et si c'est fait. */
@Composable
private fun Paid(name: String, hint: String, n: Int, done: Boolean, star: Boolean = false, hide: (() -> Unit)? = null) = Item(name, sub = hint, after = {
    if (done) {
        Glyph(Icon.Check, tint = pal.greenText, label = tr("Gagné"))
        if (hide != null) RoundButton(Icon.Close, tr("Masquer {}", name), hide)
    } else Row(Modifier.semantics(true) {}, Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
        Txt("+$n", style = Type.label, color = pal.strong)
        if (star) Glyph(Icon.Star, size = 20.dp, tint = pal.accent, label = tr("étoiles")) else Coin(20.dp)
    }
})

@Composable
private fun Daily(w: Wallet?) {
    val now = seconds()
    val day = now / DAY
    val d = w?.daily?.takeIf { it.day == day }
    Section(tr("Chaque jour · nouveaux défis dans {}", span(DAY - now % DAY))) {
        @Composable
        fun timed(name: String, hint: String, n: Int, of: JsonArray?) {
            val done = of?.get(0).flag()
            val spent = (of?.get(1).count()).coerceAtMost(600) / 60
            Paid(name, if (done || spent == 0) hint else "$hint · " + tr("{} min sur {}", spent, 10), n, done)
        }
        timed(tr("Premier vocal"), tr("Dix minutes avec quelqu'un"), Rules.FIRST_VOICE, d?.voice)
        val blocks = d?.blocks ?: 0
        Paid(
            tr("Rester en vocal"), if (d == null) tr("Chaque demi-heure avec quelqu'un, quatre fois par jour") else tr("Chaque demi-heure avec quelqu'un : {} sur {}", blocks, Rules.BLOCKS),
            Rules.BLOCK, blocks >= Rules.BLOCKS,
        )
        timed(tr("Partager ton écran"), tr("Dix minutes regardées par quelqu'un"), Rules.SHARE, d?.share)
        timed(tr("Jouer ensemble"), tr("Dix minutes à un jeu de Zogmate"), Rules.GAME, d?.game)
        timed(tr("Venir en bande"), tr("Dix minutes de vocal à {} ou plus", Rules.CROWD_PEOPLE), Rules.CROWD, d?.crowd)
        for (q in d?.quests.orEmpty()) Paid(
            questName(q[0].text()), if (w?.season != null) tr("Défi du jour, avec une étoile pour ta saison") else tr("Défi du jour"), Rules.QUEST, q[1].flag(),
        )
    }
    Section(tr("Chaque semaine · recommence dans {}", span(Rules.monday(day) * DAY - now))) {
        Paid(tr("Revenir dans la semaine"), tr("Du vocal {} jours différents : {} pour l'instant", Rules.WEEK_DAYS, (w?.week ?: 0).coerceAtMost(Rules.WEEK_DAYS)), Rules.WEEK, d?.week == true)
    }
}

private class Once(val key: String, val name: String, val hint: String, val n: Int, val done: Boolean)

/** Ce qui ne rapporte qu'une fois. Un gain reçu se masque, comme une notification. */
@Composable
private fun Once(state: State, w: Wallet?) {
    val store = LocalStore.current
    val days = w?.days
    val all = buildList {
        for ((first, n) in Rules.FIRSTS) add(Once(known(first), firstName(first), "", n, w?.did(first) == true))
        for ((n, pay) in Rules.MILESTONES) {
            val done = days != null && days >= n
            add(Once("Days$n", tr("{} jours de vocal", n), if (days != null && !done) tr("Tu en es à {}", days) else "", pay, done))
            // Le palier suivant attend son tour.
            if (!done) break
        }
    }.sortedBy { !it.done }
    val hidden = state.account.sparksHidden
    fun hide(keys: List<String>) = store.patch { put("sparks_hidden", JsonArray(keys.distinct().map(::JsonPrimitive))) }
    val (gone, shown) = all.partition { it.done && it.key in hidden }
    Section(tr("Une seule fois")) {
        for (o in shown) if (o.key == known("backup") && !o.done) Item(
            o.name, sub = tr("Dans un fichier, pour ne rien perdre si ton téléphone a un problème"), onClick = { store.go(Go.Backup) },
            after = { Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) { Txt("+${o.n}", style = Type.label, color = pal.strong); Coin(20.dp); Glyph(Icon.Next) } },
        ) else Paid(o.name, o.hint, o.n, o.done, hide = { hide(hidden + o.key) })
        val done = shown.filter { it.done }
        if (done.size > 1) Item(tr("Masquer les gains reçus"), icon = Icon.Done, onClick = { hide(hidden + done.map { it.key }) })
        if (gone.isNotEmpty()) Item(tr("Revoir les gains masqués ({})", gone.size), icon = Icon.Recent, onClick = { hide(emptyList()) })
    }
}

/** Mes codes créateur, et ce qu'ils ont rapporté. Jamais qui les a donnés. */
@Composable
private fun CreatorCode(c: Creator) = Section(tr("Code créateur")) {
    val clipboard = LocalClipboardManager.current
    val store = LocalStore.current
    @Composable
    fun count(name: String, hint: String, n: Int) = Item(name, sub = hint, after = { Txt(amount(n.toLong()), style = Type.head, color = pal.strong) })
    Item(
        c.name, sub = if (c.open) tr("Touche-le pour copier le lien à partager.") else tr("Fermé aux nouveaux"), icon = Icon.Copy, enabled = c.open,
        onClick = { clipboard.setText(AnnotatedString("https://zogmate.com/?code=${c.name}")); store.toast(tr("Copié")) },
    )
    count(tr("Inscrits avec ton code"), "", c.total.joined)
    count(tr("Restés"), tr("{} jours de vocal chacun", Rules.CREATOR_DAYS), c.total.stayed)
    count(tr("Sparks gagnés ce mois-ci"), tr("{} nouveaux récompensés sur {} au plus", c.month.rewarded, c.monthly), c.month.creator)
}

// --- Parrainage, envois, limites ------------------------------------------------------------------------

@Composable
private fun Sponsor(state: State, w: Wallet, enter: () -> Unit) = Section(tr("Parrainage")) {
    val clipboard = LocalClipboardManager.current
    val store = LocalStore.current
    Item(
        tr("Ton code de parrain : {}", w.sponsorCode), icon = Icon.Copy,
        sub = tr("Un ami le donne en arrivant. Après {} jours de vocal ensemble, tu gagnes {} Sparks et lui {}.", Rules.SPONSOR_DAYS, Rules.SPONSOR, Rules.SPONSORED),
        onClick = { clipboard.setText(AnnotatedString(w.sponsorCode)); store.toast(tr("Copié")) },
    )
    // Un code de chaque sorte. Le second ne se propose qu'à l'arrivée.
    val new = state.sparks.owned?.since?.let { seconds() / DAY - it <= 7 } == true
    if (!w.sponsored || (w.invites && w.invited == null && new)) Item(tr("On t'a invité ?"), sub = tr("À donner dans la semaine, une seule fois"), icon = Icon.Handshake, onClick = enter)
    w.invited?.let {
        Item(
            tr("Venu avec le code {}", it.name), icon = Icon.Handshake,
            sub = if (it.paid) tr("Tu as reçu tes {} Sparks.", Rules.WELCOMED) else tr("{} jours de vocal sur {}, puis {} Sparks", it.days, Rules.CREATOR_DAYS, Rules.WELCOMED),
        )
    }
    if (w.sponsored) Item(
        tr("Tu as un parrain"), icon = Icon.Handshake,
        sub = if (w.together < Rules.SPONSOR_DAYS) tr("{} jours de vocal ensemble sur {}", w.together, Rules.SPONSOR_DAYS) else tr("Vous avez tous les deux reçu vos Sparks."),
    )
}

/** Une demande dont on attend la réponse avant de fermer. Vrai quand elle a abouti. */
@Composable
private fun rememberDone(state: State): Boolean {
    val before = remember { state.sparks.done }
    return state.sparks.done > before
}

@Composable
private fun CodeSheet(state: State, title: String, sub: String, about: String, close: () -> Unit, send: (String) -> Unit) {
    var code by rememberSaveable { mutableStateOf("") }
    val done = rememberDone(state)
    if (done && state.sparks.said?.bad != true) return Sheet(close) {
        SheetTitle(tr("C'est fait"), state.sparks.said?.text ?: tr("Ton code est enregistré."))
        Button(tr("Fermer"), close, Modifier.fillMaxWidth(), main = true)
    }
    Sheet(close) {
        SheetTitle(title, sub)
        Field(code, { code = it }, hint = title, limit = 40)
        SaidLine(state, about)
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Valider"), { send(code) }, main = true, enabled = code.isNotBlank() && !state.sparks.busy)
        }
    }
}

@Composable
private fun LimitSheet(state: State, title: String, sub: String, now: Int?, most: Int, none: Boolean, about: String, close: () -> Unit, send: (Int?) -> Unit) {
    var text by rememberSaveable { mutableStateOf(now?.toString() ?: "") }
    val done = rememberDone(state)
    LaunchedEffect(done) { if (done) close() }
    val wanted = text.toIntOrNull()
    val fine = if (text.isEmpty()) none else wanted != null && wanted <= most
    Sheet(close) {
        SheetTitle(title, sub)
        NumberField(text, { text = it }, hint = if (none) tr("Aucune") else "")
        SaidLine(state, about)
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Modifier"), { send(wanted) }, main = true, enabled = fine && wanted != now && !state.sparks.busy)
        }
    }
}

/** Donner mes Sparks, en deux gestes : un don ne se reprend pas. */
@Composable
private fun SendSheet(state: State, close: () -> Unit) {
    val store = LocalStore.current
    val people = store.purse.people()
    var to by rememberSaveable { mutableStateOf("") }
    var text by rememberSaveable { mutableStateOf("") }
    var sure by rememberSaveable { mutableStateOf(false) }
    val n = text.toIntOrNull() ?: 0
    val balance = state.balance ?: 0
    val left = state.sparks.wallet?.sending?.left ?: 0
    val who = people.find { it.first == to }?.second
    val said = state.sparks.said
    if (rememberDone(state) && said?.bad == false) return Sheet(close) {
        SheetTitle(said.text)
        Button(tr("Fermer"), close, Modifier.fillMaxWidth(), main = true)
    }
    if (sure && who != null) return Sheet(close) {
        SheetTitle(tr("Envoyer {} Sparks à {} ?", amount(n.toLong()), who), tr("Tu ne pourras pas les reprendre."))
        Box(Modifier.fillMaxWidth().padding(8.dp), Alignment.Center) { NamedFlame(state.server, to, who, 96.dp) }
        SaidLine(state, "send")
        Actions {
            Button(tr("Annuler"), { store.purse.hush(); sure = false })
            Button(tr("Confirmer"), { store.purse.send(to, n) }, main = true, enabled = !state.sparks.busy)
        }
    }
    Sheet(close) {
        SheetTitle(tr("Envoyer des Sparks"), tr("Tes amis et les personnes de ton serveur"))
        if (people.isEmpty()) {
            Item(tr("Personne à qui en envoyer"), sub = tr("Ajoute un ami, ou rejoins un serveur."), icon = Icon.People)
            return@Sheet
        }
        PeoplePick(state, people, to) { to = it }
        NumberField(text, { text = it }, Modifier.padding(top = 10.dp), tr("Combien"))
        Dim(
            when {
                state.veiled -> veil()
                n > balance -> tr("Il t'en manque {}.", amount((n - balance).toLong()))
                else -> tr("Encore {} aujourd'hui au plus", amount(left.toLong()))
            }, Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
        )
        Actions {
            Button(tr("Annuler"), close)
            Button(tr("Envoyer"), { store.purse.hush(); sure = true }, icon = Icon.Send, main = true, enabled = who != null && n in 1..minOf(balance, left))
        }
    }
}

// --- Feedback ------------------------------------------------------------------------------------------

@Composable
fun ColumnScope.FeedbackPage(state: State) {
    val store = LocalStore.current
    LaunchedEffect(Unit) {
        store.purse.hush()
        while (true) {
            store.purse.refresh()
            delay(5000)
        }
    }
    if (state.account.sparksOff) return Section("") {
        Item(tr("Les Sparks sont désactivés"), sub = tr("Tes feedbacks sont liés à ton compte Sparks, pour que tu puisses les suivre et être récompensé."), icon = Icon.Info)
        Button(tr("Activer"), { store.purse.refuse(false) }, Modifier.padding(10.dp), main = true)
    }
    val w = state.sparks.wallet ?: return Dim(tr("Je contacte le registre des Sparks…"), Modifier.padding(12.dp))
    val mine = w.feedbacks ?: return Dim(tr("Les feedbacks arrivent bientôt."), Modifier.padding(12.dp))
    var topic by rememberSaveable { mutableStateOf("idea") }
    var text by rememberSaveable { mutableStateOf("") }
    var sent by remember { mutableStateOf(state.sparks.done) }
    val shot = rememberShot()
    LaunchedEffect(state.sparks.said) {
        val s = state.sparks.said
        if (s?.about == "feedback" && !s.bad && state.sparks.done > sent) { text = ""; shot.drop(); sent = state.sparks.done }
    }
    Choice(listOf("idea" to tr("Une idée"), "bug" to tr("Un problème"), "other" to tr("Autre chose")), topic) { topic = it }
    val long = clean(text).length
    Field(
        text, { if (state.sparks.said != null) store.purse.hush(); text = it }, Modifier.padding(top = 10.dp).heightIn(min = 120.dp), lines = 8, limit = Rules.FEEDBACK_MAX, back = pal.panel,
        hint = when (topic) {
            "idea" -> tr("Qu'est-ce qui rendrait Zogmate meilleur ?")
            "bug" -> tr("Que faisais-tu, et que s'est-il passé ?")
            else -> tr("Dis ce que tu penses de Zogmate.")
        },
    )
    if (w.pictures) ShotPick(shot, !state.sparks.busy)
    Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Dim("$long / ${Rules.FEEDBACK_MAX}", Modifier.weight(1f))
        Button(tr("Envoyer"), { store.purse.feedback(topic, text, shot.jpeg.takeIf { w.pictures }) }, icon = Icon.Send, main = true, enabled = long >= Rules.FEEDBACK_MIN && !state.sparks.busy && !shot.busy)
    }
    SaidLine(state, "feedback")
    Dim(tr("Le créateur de Zogmate reçoit ton texte, ta capture si tu en joins une, la version de l'application et le tag de ton compte. N'y mets rien de secret."), Modifier.padding(bottom = 10.dp))
    Section(tr("Ce que tu gagnes")) {
        Paid(tr("Ton feedback est retenu"), tr("L'idée est bonne, ou le problème est confirmé"), Rules.FEEDBACK_ACCEPTED, false)
        Paid(tr("Ton feedback est traité"), tr("C'est développé ou corrigé : ces Sparks s'ajoutent aux premiers"), Rules.FEEDBACK_DONE, false)
    }
    if (mine.isNotEmpty()) Section(tr("Tes derniers feedbacks")) {
        for (f in mine) {
            val paid = f.gains.sumOf { it[1] }
            Item(f.excerpt.replace('\n', ' '), sub = if (paid > 0) tr("+{} Sparks", paid) else "", after = {
                val (word, ink) = when (f.status) {
                    "ignored" -> tr("Pas retenu") to pal.dim
                    "accepted" -> tr("Retenu") to pal.greenText
                    "done" -> tr("Traité") to pal.greenText
                    else -> tr("Reçu") to pal.text
                }
                Txt(word, style = Type.tinyBold, color = ink)
            })
        }
    }
}

// --- Ancienneté ------------------------------------------------------------------------------------------

private fun hex(c: String) = Color(0xff000000 or c.removePrefix("#").toLong(16))

/** Un badge : des carrés tournés, un anneau et une petite flamme. Gris : pas encore gagné. */
@Composable
fun MedalView(m: Medal?, size: Dp, modifier: Modifier = Modifier) {
    val gray = pal.raised
    val off = pal.off
    Box(modifier.size(size), Alignment.Center) {
        val dark = m?.let { hex(it.dark) } ?: gray
        val light = m?.let { hex(it.light) } ?: off
        Canvas(Modifier.size(size)) {
            val c = Offset(this.size.width / 2, this.size.height / 2)
            val r = this.size.width / 2
            val side = r * 1.42f
            val n = (m?.squares ?: 2).coerceAtLeast(1)
            for (i in 0 until n) rotate(90f / n * i, c) {
                drawRoundRect(light, Offset(c.x - side / 2, c.y - side / 2), Size(side, side), CornerRadius(r * 0.12f))
                drawRoundRect(dark, Offset(c.x - side / 2 + r * 0.06f, c.y - side / 2 + r * 0.06f), Size(side - r * 0.12f, side - r * 0.12f), CornerRadius(r * 0.1f))
            }
            drawCircle(light, r * 0.68f, c)
            drawCircle(dark, r * 0.58f, c)
        }
        Glyph(Icon.Fire, size = size * 0.46f, tint = light)
    }
}

/** Le badge le plus ancien de quelqu'un, et depuis quand il est là. */
@Composable
fun SeniorityLine(day: Long, modifier: Modifier = Modifier) {
    val m = Medals.all.getOrNull(Medals.earned(day) - 1)
    Row(modifier.semantics(true) {}, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        MedalView(m, 40.dp)
        Column {
            Txt(Medals.member(day), style = Type.label, color = pal.strong)
            Dim(listOfNotNull(m?.let { td(it.name) }, Medals.written(day)).joinToString(" · "))
        }
    }
}

/** Mon ancienneté : mes badges, et le prochain. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Seniority(state: State) {
    val day = state.sparks.owned?.since ?: return
    val got = Medals.earned(day)
    Section(tr("Ancienneté")) {
        SeniorityLine(day, Modifier.padding(10.dp))
        FlowRow(Modifier.padding(horizontal = 8.dp), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
            Medals.all.forEachIndexed { i, m ->
                val said = "${td(m.name)} · ${m.wait()}"
                val has = if (i < got) tr("Gagné") else tr("Pas encore gagné")
                MedalView(m.takeIf { i < got }, 40.dp, Modifier.semantics(true) { contentDescription = said; stateDescription = has })
            }
        }
        val next = Medals.all.getOrNull(got)
        Dim(if (next == null) tr("Tu as tous les badges.") else tr("Prochain badge : {}, le {}", td(next.name), Medals.written(Medals.reached(next, day))), Modifier.padding(10.dp))
    }
}
