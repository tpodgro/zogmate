package com.zogmate.app

import android.os.SystemClock
import com.zogmate.model.Shop
import com.zogmate.model.count
import com.zogmate.model.isAdmin
import com.zogmate.model.text
import com.zogmate.model.tr
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Où en est ma demande d'un serveur hébergé par Zogmate. */
enum class Standing { Waiting, Refused, Ready }

/** `left` : combien il reste de places, si le registre a répondu. */
data class Offer(
    val left: Int? = null, val name: String = "", val standing: Standing? = null, val address: String = "", val key: String? = null,
    val busy: Boolean = false, val error: String = "",
    /** « Plus tard », jusqu'au prochain lancement. */
    val later: Boolean = false,
) {
    /** Mon serveur m'attend, et sa clé n'a pas encore servi. */
    val awaits get() = standing == Standing.Ready && key != null
}

const val OFFER_NAME = 40
const val OFFER_PEOPLE = 50
const val OFFER_ABOUT = 300
private const val OFFER_LEAST = 10

/** Une réponse se lit dans les dix minutes ; plus tôt quand on regarde la page. */
private const val WAIT = 600_000L
private const val LOOK = 30_000L

/** Le texte tient sur une ligne, sans guillemets droits ni barre inverse. */
private fun plain(text: String) = text.replace('"', '\'').replace('\\', '/').split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")

/** La demande, si tout est rempli. */
fun wish(name: String, people: String, about: String, nickname: String): JsonObject? {
    val n = people.trim().toIntOrNull() ?: return null
    val (title, group) = plain(name) to plain(about)
    fun String.size() = codePointCount(0, length)
    if (title.isEmpty() || title.size() > OFFER_NAME || n !in 1..OFFER_PEOPLE || group.size() !in OFFER_LEAST..OFFER_ABOUT) return null
    return buildJsonObject { put("name", title); put("people", n); put("about", group); put("nickname", plain(nickname)) }
}

/** Un serveur hébergé par Zogmate : la demande, l'attente, puis l'entrée. Mêmes règles que `gui/offers.rs`. */
class Offers(private val store: Store, private val set: ((State) -> State) -> Unit) {
    private val now get() = store.now
    private var asked: Long? = null

    /** La clé est partie vers le serveur ; le registre peut l'oublier. */
    private var tried = false
    private var took = false
    private fun offer(change: (Offer) -> Offer) = set { it.copy(offer = change(it.offer)) }

    private fun ask(action: JsonElement) {
        asked = SystemClock.elapsedRealtime()
        store.tellCore("sparks", action)
    }

    private fun refresh(every: Long) {
        if (asked.let { it == null || SystemClock.elapsedRealtime() - it >= every }) ask(JsonPrimitive("offer"))
    }

    /** La page de l'offre est sous les yeux. */
    fun look() {
        if (Shop.live && (!now.account.sparksOff || now.account.offerAsked)) refresh(LOOK)
    }

    fun start() = store.scope.launch {
        while (true) {
            if (now.account.offerAsked && store.shell.visible) refresh(WAIT)
            take()
            delay(2000)
        }
    }

    fun send(wish: JsonObject) = click(JsonObject(mapOf("ask_server" to wish)))
    fun cancel() = click(JsonPrimitive("cancel_server"))

    private fun click(action: JsonElement) {
        offer { it.copy(busy = true, error = "") }
        ask(action)
    }

    fun later() = offer { it.copy(later = true) }

    fun changedHands() {
        asked = null
        tried = false
        took = false
        offer { Offer() }
    }

    fun hears(e: JsonObject) {
        val clicked = now.offer.busy
        offer { it.copy(busy = false) }
        e["error"].text()?.let { code ->
            // Une vérification perdue se refera toute seule.
            if (clicked) offer { it.copy(error = refused(code)) }
            return
        }
        val seen = e["seen"] as? JsonObject ?: return
        val mine = seen["mine"] as? JsonArray
        val name = mine?.getOrNull(0).text() ?: ""
        val at = mine?.getOrNull(1)
        val ready = (at as? JsonObject)?.get("ready") as? JsonObject
        val standing = if (ready != null) Standing.Ready else when (at.text()) {
            "waiting" -> Standing.Waiting
            "refused" -> Standing.Refused
            else -> null
        }
        val new = Offer(seen["left"].count(), name, standing, ready?.get("address").text() ?: "", ready?.get("key").text(), later = now.offer.later)
        val waits = standing == Standing.Waiting || new.awaits
        if (standing == Standing.Refused && now.account.offerAsked) store.toast(tr("Ta demande pour « {} » n'a pas été retenue.", name), long = true)
        if (waits != now.account.offerAsked) store.patch { put("offer_asked", waits) }
        offer { new }
        take()
    }

    /** Sur le serveur reçu, la clé sert toute seule. Une fois administrateur, le registre l'oublie. */
    private fun take() {
        val o = now.offer
        val key = o.key ?: return
        val s = now.server?.takeIf { now.online && it.described }
        if (s == null) {
            tried = false
            return
        }
        if (took || !o.awaits || !sameServer(now.address, addressIn(o.address))) return
        if (s.isAdmin) {
            took = true
            ask(JsonPrimitive("took_server"))
        } else if (!tried) {
            tried = true
            store.send("UsePrivilegeKey") { put("key", key) }
        }
    }

    private fun refused(code: String) = when (code) {
        "offer_full" -> tr("Il ne reste plus de place.")
        "offer_already" -> tr("Tu as déjà une demande en cours.")
        "too_many" -> tr("Trop de demandes aujourd'hui. Réessaie demain.")
        "bad_request" -> tr("Le registre n'a pas accepté ce texte. Écris-le plus simplement.")
        else -> tr("Le registre ne répond pas. Réessaie dans un moment.")
    }
}

/** Où en est l'offre, en une ligne. Rien sans place ni demande : elle n'existe pas. */
fun State.offerLine(): String? {
    if (!Shop.live || (account.sparksOff && !account.offerAsked)) return null
    val left = offer.left ?: return null
    return when {
        offer.standing == Standing.Waiting -> tr("Ta demande attend une réponse.")
        offer.standing == Standing.Ready -> tr("Le tien est prêt.")
        left == 0 -> null
        left == 1 -> tr("Gratuit pendant l'alpha, allumé jour et nuit. Il reste une place.")
        else -> tr("Gratuit pendant l'alpha, allumé jour et nuit. Il reste {} places.", left)
    }
}
