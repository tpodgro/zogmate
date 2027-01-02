package com.zogmate.app

import com.zogmate.model.notice
import com.zogmate.model.BY_VOICE
import com.zogmate.model.BY_SOUND
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.zogmate.core.CoreException
import com.zogmate.core.Engine
import com.zogmate.core.call
import com.zogmate.core.json
import com.zogmate.model.*
import com.zogmate.model.Target
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import java.io.File
import java.security.MessageDigest

/** Ce qui ne s'annonce pas tant qu'on ne l'a pas demandé. */
val QUIET = setOf("join", "leave", "shareend", "message")

/** Attente avant chaque nouvel essai, en secondes. */
private val WAITS = longArrayOf(1, 2, 4, 8, 15, 30)
private const val GIVE_UP = 15 * 60_000L

/** Entre deux rappels de sauvegarde, en secondes. */
private const val BACKUP_EVERY = 7 * 24 * 3600L

/** Un ami tel que le cœur le veut pour les appels. */
@kotlinx.serialization.Serializable
private class Pal(val identity: String, val name: String, val rendezvous: String, val pending: Boolean)

/** Ce que le téléphone fait pour l'app : service, notifications. Rien dans les essais. */
interface Shell {
    fun connected() {}
    fun left() {}
    fun alert(effect: Effect.Alert) {}
    fun read(chat: String) {}

    /** Lit un petit mot à voix haute, avec une des voix d'un poke, après `after` ms. */
    fun speak(text: String, voice: Int, volume: Float, after: Long = 0) {}

    /** Dessine le lieu à mettre derrière ma caméra. */
    fun backdrop(lens: Lens) {}

    /** Ma caméra filme pour moi seul, le temps de régler son image ; `null` : plus besoin. */
    fun studio(front: Boolean?) {}

    /** Ce sujet n'a plus à s'annoncer. */
    fun quiet(about: String) {}

    /** Quelqu'un m'appelle, ou n'appelle plus. */
    fun ringing(caller: Caller?) {}

    /** J'entends que ça sonne chez l'ami que j'appelle. */
    fun waiting(on: Boolean) {}

    /** Un appel se tient comme au téléphone : contre l'oreille. */
    fun near(on: Boolean) {}

    /** Rend l'écran ou la caméra du téléphone. */
    fun hide() {}

    /** La qualité de ce que je montre a changé. */
    fun refit() {}

    /** L'écran de l'app est-il devant moi ? */
    val visible: Boolean get() = true

    /** Efface tout ce que l'app garde, et la ferme. Faux : le téléphone a refusé. */
    fun wipe(): Boolean = false

    /** Fait vibrer le téléphone, comme pour un poke. */
    fun buzz() {}
}

/**
 * Tout l'état de l'app et tout ce qu'on peut y faire. On n'y touche que du fil de
 * l'écran ; le cœur travaille sur le sien, dans l'ordre des demandes.
 */
class Store(private val engine: Engine, val shell: Shell, private val files: File, private val vault: Pair<File, Lock>? = null) {
    private val own = MutableStateFlow(State())
    val state: StateFlow<State> = own.asStateFlow()
    val now get() = own.value

    private val ownVoices = MutableStateFlow(Voices())
    val voices: StateFlow<Voices> = ownVoices.asStateFlow()

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val line = Dispatchers.IO.limitedParallelism(1)
    private val main = Handler(Looper.getMainLooper())

    /** Ce que dit encore une connexion quittée est à jeter. */
    private var dead = 0L
    private var seen = 0L
    private var retrying: Job? = null
    private var syncing: Job? = null
    private var toasts = 0L

    /** Mots de passe de canaux donnés pendant cette visite. */
    private val keys = mutableMapOf<Long, String>()
    private var lastKey: Ask.ChannelKey? = null
    private var password: String? = null
    private var wantedMessage: Long? = null

    /** Le canal où revenir après un appel. */
    private var returning: String? = null
    private var ending: Job? = null

    val book = Book()
    val games = com.zogmate.game.Dealer(this) { change -> set(change) }
    fun tellCore(name: String, args: JsonObjectBuilder.() -> Unit) = tell(name, args)
    fun tellCore(name: String, args: JsonElement) = tell(name, args)
    fun alertGame(alert: Effect) = act(alert)
    fun quietGame() {
        shell.quiet("jeu")
        bell.drop { it.game }
    }

    val bell = Bell(this) { change -> set(change) }
    val purse = Purse(this) { change -> set(change) }
    val offers = Offers(this) { change -> set(change) }

    /** Les flammes de mon canal autour du feu. */
    val lobby = com.zogmate.scene.Lobby()

    private inline fun set(change: (State) -> State) = own.update(change)
    private fun server(change: (Server) -> Server) = set { s -> s.copy(server = s.server?.let(change)) }

    // --- Le cœur ----------------------------------------------------------------------------

    /** Une demande au cœur, sans attendre. Les erreurs vont au journal. */
    private fun tell(name: String, args: JsonElement = JsonObject(emptyMap())) {
        scope.launch(line) {
            runCatching { engine.call(name, args) }.onFailure { Log.w("Zogmate", "$name : ${it.message}") }
        }
    }

    private inline fun tell(name: String, args: JsonObjectBuilder.() -> Unit) = tell(name, buildJsonObject(args))

    /** Une demande dont on attend la réponse ; `null` si elle a échoué, et la raison est affichée. */
    private suspend fun ask(name: String, args: JsonObjectBuilder.() -> Unit = {}): JsonElement? = try {
        val given = buildJsonObject(args)
        withContext(Dispatchers.IO) { engine.call(name, given) }
    } catch (e: CoreException) {
        toast(td(e.message ?: "").replaceFirstChar { it.uppercase() }, error = true)
        null
    }

    private suspend fun quietly(name: String, given: JsonObject) = withContext(Dispatchers.IO) { runCatching { engine.call(name, given) }.getOrNull() }

    suspend fun quietly(name: String, args: JsonObjectBuilder.() -> Unit = {}): JsonElement? {
        val given = buildJsonObject(args)
        return withContext(Dispatchers.IO) { runCatching { engine.call(name, given) }.getOrNull() }
    }

    fun send(kind: String, args: JsonObjectBuilder.() -> Unit) = sendRaw(kind, buildJsonObject(args))
    /** Une demande sans rien d'autre que son nom. */
    private fun sendRaw(kind: String) = tell("send", JsonPrimitive(kind))
    fun sendRaw(kind: String, value: JsonElement) = tell("send", JsonObject(mapOf(kind to value)))

    fun started() {
        vault?.let { (dir, lock) -> book.load(dir, lock, ::received) }
        val me = engine.call("identity").jsonObject
        val account = read(engine.call("account"))
        set {
            it.copy(
                ready = true, account = account,
                me = Me(me["tag"].text() ?: "", me["code"].text() ?: "", me["identity"].text() ?: "", me["version"].text() ?: ""),
            )
        }
        Lang.choose(account.language)
        tuneAll()
        postman()
        purse.start()
        offers.start()
        tellLens()
        scope.launch { state.map(::through).distinctUntilChanged().collect { all -> tell("through") { put("voices", all) } } }
        scope.launch {
            delay(20_000)
            while (true) {
                remindBackup()
                delay(600_000)
            }
        }
        scope.launch {
            state.map { it.phase != Phase.Off }.distinctUntilChanged().collect { openLounge() }
        }
        scope.launch {
            state.map { s -> s.inCall && s.callSince == 0L && s.dials.containsValue(true) }.distinctUntilChanged().collect { shell.waiting(it) }
        }
        scope.launch {
            state.map { it.server?.myChannel ?: 0 }.distinctUntilChanged().collect { id ->
                set { it.copy(vocalSince = if (id == 0L) 0 else System.currentTimeMillis()) }
                if (id != 0L && id == heading) raise(true)
                heading = 0
            }
        }
        scope.launch { state.map { it.inCall }.distinctUntilChanged().collect { shell.near(it) } }
        sync()
        scope.launch { checkUpdate() }
        scope.launch {
            delay(60_000)
            while (true) {
                rescueRefresh()
                delay(600_000)
            }
        }
        scope.launch {
            while (true) {
                delay(60_000)
                drop(book.tick())
            }
        }
    }

    /** Fait ceci dès que le cœur a démarré. */
    suspend fun whenReady(then: () -> Unit) {
        state.first { it.ready }
        then()
    }

    fun failed(why: String) = set { it.copy(failure = why) }

    /** Appelé par le cœur, de n'importe quel fil. */
    fun onEvent(text: String) {
        val e = json.parseToJsonElement(text).jsonObject
        main.post { handle(e) }
    }

    fun handle(e: JsonObject) {
        e["link"].long()?.let {
            if (it <= dead) return
            seen = maxOf(seen, it)
        }
        when (e["on"].text()) {
            "connected" -> server { it.copy(fingerprint = e["fingerprint"].text() ?: "") }
            "server" -> e["msg"]?.let(::received)
            "shorter" -> server { it.copy(shorter = e["name"].text()) }
            "screen_ended" -> e["sharer"].long()?.let(::unlook)
            "share_stopped" -> shareStopped(e["error"].text(), e["lost"].flag())
            "voices" -> ownVoices.value = Voices(
                (e["speaking"] as? JsonArray).orEmpty().mapNotNull { it.long() }.toSet(),
                (e["whisperers"] as? JsonArray).orEmpty().mapNotNull { it.long() }.toSet(),
                e["me"].flag(), e["whispering"].flag(),
            )
            "cut" -> set { it.copy(micCut = e["mic"].flag(), soundCut = e["sound"].flag()) }
            "audio_error" -> toast(tr("Audio indisponible : {}", e["error"].text()), error = true)
            "transfer" -> {
                val t = Transfer(
                    e["id"].text() ?: "", e["name"].text() ?: "", e["done"].long() ?: 0,
                    e["total"].long() ?: 0, e["upload"].flag(),
                )
                set { s ->
                    val known = s.transfers.any { it.id == t.id }
                    s.copy(transfers = if (known) s.transfers.map { if (it.id == t.id) t else it } else s.transfers + t)
                }
            }
            "upload_done" -> endTransfer(e["id"].text())
            "download_done" -> {
                endTransfer(e["id"].text())
                val id = (e["file"] as? JsonObject)?.get("id").text() ?: return
                set { it.copy(downloaded = it.downloaded + (id to (e["path"].text() ?: ""))) }
                saved(id, (e["file"] as JsonObject)["name"].text() ?: "", e["path"].text() ?: return)
            }
            "transfer_failed" -> {
                endTransfer(e["id"].text())
                wanted.remove(e["id"].text())
                toast(tr("Transfert de « {} » impossible : {}", e["name"].text(), e["error"].said()), error = true)
            }
            "deposited" -> deposited(e)
            "disconnected" -> dropped(e["reason"].text() ?: "", e["lost"].flag(), e["changed"].flag())
            "lounge" -> loungeNews(e)
            "call_in" -> {
                val caller = Caller(e["identity"].text() ?: return, e["name"].text() ?: "")
                set { it.copy(caller = caller) }
                shell.ringing(caller)
            }
            "call_over" -> callOver(e["missed"].flag())
            "call_join" -> enterCall(e["address"].text() ?: return)
            "call_news" -> callNews(e)
            "friend_delivered" -> delivered(e["identity"].text() ?: return)
            "friend_found" -> found(e)
            "friend_letter" -> letter(e)
            "sparks" -> purse.hears(e)
            "offer" -> offers.hears(e)
            "sparks_changed" -> purse.changed()
            "glance" -> glanced(e)
        }
    }

    private fun endTransfer(id: String?) = set { s -> s.copy(transfers = s.transfers.filter { it.id != id }) }

    // --- Réglages ---------------------------------------------------------------------------

    private fun read(doc: JsonElement): Account = json.decodeFromJsonElement(doc)

    /** Change le compte, ici tout de suite et dans le fichier ensuite. */
    fun patch(changes: JsonObjectBuilder.() -> Unit) {
        val given = buildJsonObject(changes)
        val merged = json.encodeToJsonElement(now.account).jsonObject + given.mapValues { it.value }
        val account = read(JsonObject(merged))
        set { it.copy(account = account) }
        tell("patch", given)
        if (given.keys.any { it in VOICE }) tuneAll()
        if ("language" in given) Lang.choose(account.language)
        if (given.keys.any { it in POST }) postman()
        syncSoon()
    }

    private inline fun <reified T> JsonObjectBuilder.keep(key: String, value: T) = put(key, json.encodeToJsonElement(value))

    fun saveServers(list: List<Bookmark>) = patch { keep("servers", list) }
    fun saveFolders(list: List<Folder>) = patch { keep("folders", list) }

    fun newFolder(name: String, address: String) {
        val id = (now.account.folders.maxOfOrNull { it.id } ?: 0) + 1
        saveFolders(now.account.folders + Folder(id, name, open = true))
        saveServers(now.account.servers.map { if (it.address == address) it.copy(folder = id) else it })
    }

    fun dropFolder(id: Int) {
        saveServers(now.account.servers.map { if (it.folder == id) it.copy(folder = 0) else it })
        saveFolders(now.account.folders.filter { it.id != id })
    }

    private fun saveFriends(list: List<Friend>) = patch { keep("friends", list) }

    private fun syncSoon() {
        if (!now.account.syncDevices) return
        syncing?.cancel()
        syncing = scope.launch {
            delay(3000)
            sync()
        }
    }

    /** Prend ce qui a changé sur mes autres appareils, ou leur donne ce qui a changé ici. */
    fun sync() {
        if (!now.account.syncDevices) return
        scope.launch {
            val doc = quietly("sync")
            if (doc != null) inStep = true
            if (doc is JsonObject) adopt(doc)
        }
    }

    /** Mes réglages sont à jour. Sinon, en dater un de maintenant ferait passer les vieux pour plus récents que ceux de mes autres appareils. */
    private var inStep = false

    private fun adopt(doc: JsonElement) {
        val account = read(doc)
        set { it.copy(account = account) }
        Lang.choose(account.language)
        tuneAll()
        postman()
        presentMyself()
        tellLens()
        keptElsewhere()
    }

    /** Reprend le compte d'un autre appareil. Vrai si c'est fait. */
    suspend fun claim(code: String): Boolean {
        val doc = ask("claim") { put("code", code.trim()) } ?: return false
        // Retrouvé avec son code de secours, le compte se sait sauvegardé.
        return installed(doc, saved = code.count(Char::isLetterOrDigit) == 24)
    }

    /** Ouvre ici le compte d'un autre appareil. */
    fun link(code: String) = scope.launch {
        toast(tr("On cherche ton compte. Garde le QR code affiché."))
        if (claim(code)) toast(tr("C'est fait : tes amis et tes serveurs sont là."))
    }

    /** Envoie mon compte au PC dont j'ai scanné le QR code. Seul l'écran qui demande mon accord appelle ceci. */
    fun give(link: String) {
        if (now.giving) return
        set { it.copy(giving = true) }
        scope.launch {
            toast(tr("On envoie ton compte au PC. Garde le QR code affiché."))
            val ok = ask("give") { put("link", link) } != null
            set { it.copy(giving = false) }
            if (!ok) return@launch
            if (!now.account.syncDevices) patch { put("sync_devices", true) }
            toast(tr("Ton compte est arrivé sur le PC. Confirme là-bas."))
        }
    }

    suspend fun import(path: String, password: String): Boolean {
        val doc = ask("import") { put("path", path); put("password", password) } ?: return false
        return installed(doc, saved = true)
    }

    // --- Le code de secours ---------------------------------------------------------------------

    /** Un code tout neuf : celui d'avant ne vaut plus rien. Vrai si Zogmate en garde la copie. */
    suspend fun rescueNew(): Boolean {
        val doc = ask("rescue_new") ?: return false
        set { it.copy(account = it.account.copy(rescue = read(doc).rescue)) }
        // Noté nulle part : le compte n'est pas encore à l'abri.
        syncSoon()
        return true
    }

    suspend fun rescueDrop(): Boolean {
        ask("rescue_drop") ?: return false
        set { it.copy(account = it.account.copy(rescue = "")) }
        syncSoon()
        return true
    }

    /** Efface ce que Zogmate garde de moi. Le téléphone se vide ensuite (`Shell.wipe`). */
    suspend fun clearAccount(): Clearing {
        if (!purse.eraseNow()) return Clearing.Offline
        if (now.account.rescue.isNotEmpty() && !rescueDrop()) return Clearing.Offline
        if (now.account.syncDevices) patch { put("sync_devices", false) }
        leave()
        return Clearing.Done
    }

    /** La copie de secours suit mes amis, mes serveurs et mes préférences. */
    private suspend fun rescueRefresh() {
        val code = now.account.rescue
        if (code.isEmpty() || code == now.spoiled) return
        // Mes réglages peuvent être vieux : la synchronisation passe d'abord, si elle peut.
        if (now.account.syncDevices && !inStep) quietly("sync")?.let { inStep = true; if (it is JsonObject) adopt(it) }
        if (quietly("rescue_refresh").flag()) set { it.copy(spoiled = code) }
    }

    private suspend fun installed(doc: JsonElement, saved: Boolean = false): Boolean {
        val me = quietly("identity")?.jsonObject ?: return false
        set {
            it.copy(me = it.me.copy(tag = me["tag"].text() ?: "", code = me["code"].text() ?: "", identity = me["identity"].text() ?: ""))
        }
        adopt(doc)
        // Relu depuis un fichier, le compte se sait sauvegardé.
        patch { put("sync_devices", true); if (saved) put("backed_up", true) }
        purse.changedHands()
        return true
    }

    suspend fun offer(): String? {
        val code = ask("offer").text() ?: return null
        if (!now.account.syncDevices) patch { put("sync_devices", true) }
        return code
    }

    fun withdraw(code: String) = tell("withdraw") { put("code", code) }
    suspend fun export(path: String, password: String): Boolean =
        (ask("export") { put("path", path); put("password", password) } != null).also { if (it) patch { put("backed_up", true) } }

    /** Donne au moteur tous les réglages de la voix. */
    /** Une voix à débloquer ne parle que si elle est à moi. */
    private fun hasVoice(id: String) = Shop.speakers.find { it.id == id }?.number?.let { purse.owns(Shop.voiceFamily, it) } != false

    fun tuneAll() {
        val a = now.account
        tell("tune") {
            put("mode", a.mode); put("vad_db", a.vadDb); put("gate", a.gate); put("mic_gain", a.micGain)
            put("denoise", if (a.denoise) a.denoiseLevel else 0)
            put("ease", a.eased); put("bass", a.bass); put("treble", a.treble); put("duck_db", if (a.duck) a.duckDb else 0)
             put("low_cut", a.lowCut); put("clarity", a.clarity); put("typing", a.typing)
            // L'écho est retiré par le téléphone, qui connaît son haut-parleur ; le nôtre complète.
            put("echo", a.echo)
            put("volume", a.volume); put("voice_volume", a.voiceVolume); put("even_voices", a.evenVoices)
            put("sound_volume", if (a.sounds) a.soundVolume else 0f)
            put("notices", json.encodeToJsonElement(a.allNotices()))
            put("sound_set", a.soundSet); put("sound_choices", json.encodeToJsonElement(a.soundChoices)); put("thrift", Local.prefs.value.thrift)
            put("spoken", buildJsonObject {
                put("on", BY_VOICE in a.allNotices().values); put("voice", a.soundSpeaker.takeIf(::hasVoice) ?: ""); put("english", Lang.english)
            })
            put("quiet_deaf", a.quietDeaf)
        }
    }

    // --- Connexion --------------------------------------------------------------------------

    fun connect(address: String, key: String? = null, message: Long? = null) {
        val clean = address.trim()
        if (clean.isEmpty()) return
        val current = now
        wantedMessage = message
        returning = null
        landing?.let { if (!sameServer(it.address, clean)) landing = null }
        if (current.online && sameServer(current.address, clean)) {
            land()
            message?.let(::find)
            return
        }
        bell.leave()
        retrying?.cancel()
        keys.clear()
        val known = current.account.servers.find { sameServer(it.address, clean) }
        password = key ?: known?.password
        set {
            it.copy(
                phase = Phase.Connecting, address = known?.address ?: clean, retry = null, ended = "", chat = null,
                server = Server(address = known?.address ?: clean), ask = null, transfers = emptyList(), whisperTo = null,
                callSince = 0, back = null, dials = if (it.isCall(clean)) it.dials else emptyMap(), lowered = false, raised = false,
                peek = null, desk = false,
            )
        }
        shell.connected()
        open()
    }

    // --- Regarder un serveur sans quitter le sien ------------------------------------------------

    /** Ce que je veux faire en arrivant. */
    private var landing: Landing? = null

    fun peek(b: com.zogmate.model.Bookmark) = set { it.copy(peek = Peek(b.address, shownName(b))) }

    /** Regarde tant que la page est sous les yeux. */
    fun peekOn(on: Boolean) {
        val p = now.peek
        if (!on || p == null) return tell("glance_stop")
        if (p.problem.isNotEmpty()) set { it.copy(peek = p.copy(problem = "")) }
        tell("glance") { put("server", p.address); now.account.servers.find { sameServer(it.address, p.address) }?.password?.let { put("password", it) } }
    }

    fun peekOver() = set { it.copy(peek = null) }

    private fun glanced(e: JsonObject) = set {
        val p = it.peek
        when {
            p == null || p.address != e["server"].text() -> it
            e["seen"] != null -> json.decodeFromJsonElement<com.zogmate.model.Glance>(e["seen"]!!).let { g -> it.copy(peek = p.copy(name = g.name.ifEmpty { p.name }, seen = g, problem = "")) }
            // Un serveur d'avant ne sait pas se montrer.
            else -> it.copy(peek = p.copy(problem = if (e["old"].flag()) tr("Ce serveur est trop ancien pour montrer ses canaux sans y entrer.") else e["error"].said().ifEmpty { tr("Connexion impossible.") }))
        }
    }

    /** À dire avant de rejoindre ce serveur. */
    fun plan(to: Landing) { landing = to }

    /** Ouvre les réglages du serveur où je suis. */
    fun openDesk(on: Boolean) = set { it.copy(desk = on) }

    /** Retient si j'administre ce serveur : on propose ensuite ses réglages sans y être. */
    private fun noteAdmin(s: Server) {
        if (!s.described || now.isCall(s.address)) return
        val known = now.account.adminOf
        val admin = s.adminable
        if (admin != (s.address in known)) patch { keep("admin_of", if (admin) known + s.address else known - s.address) }
    }

    private fun open() {
        val s = now
        val given = buildJsonObject {
            put("server", s.address); put("nickname", s.account.nickname.trim())
            password?.let { put("password", it) }
            put("bitrate", s.account.bitrate)
        }
        dead = seen
        scope.launch(line) {
            val link = runCatching { engine.call("connect", given).long() ?: 0 }
            withContext(Dispatchers.Main) {
                link.onSuccess { seen = maxOf(seen, it) }
                link.onFailure { dropped(it.message ?: "", lost = false, changed = false) }
            }
        }
    }

    fun leave(reason: String = "", sound: String = "disconnect") {
        hide()
        retrying?.cancel()
        dead = seen
        val was = now.phase != Phase.Off
        bell.leave()
        val back = now.back
        set {
            it.copy(
                phase = Phase.Off, server = null, retry = null, chat = null, ended = reason, transfers = emptyList(),
                whisperTo = null, noMic = false, ask = null, watching = null, beside = emptyList(), back = null, dials = emptyMap(), callSince = 0,
                peek = null, desk = false,
            )
        }
        landing = null
        ownVoices.value = Voices()
        games.drop()
        tell("disconnect") { put("sound", sound) }
        if (back != null) {
            // L'appel est fini : retour au serveur quitté pour lui.
            connect(back.address)
            returning = back.channel
            toast(reason)
        } else if (was) shell.left()
    }

    private fun dropped(reason: String, lost: Boolean, changed: Boolean) {
        val s = now
        if (s.phase == Phase.Off) return
        if (changed) {
            leave("")
            set { it.copy(ask = Ask.Changed(s.address)) }
            return
        }
        val resuming = s.retry != null
        if (!resuming && !(lost && s.phase == Phase.Online)) {
            val said = td(reason).replaceFirstChar { it.uppercase() }
            if (reason.contains("mot de passe", ignoreCase = true)) {
                val plan = landing
                leave("")
                landing = plan
                set { it.copy(ask = Ask.ServerKey(s.address, wrong = password != null)) }
            } else {
                // Un mot sans point ni code : un alias que le registre ne connaît pas.
                val unknown = (reason.startsWith("résolution de") || reason.startsWith("aucune adresse")) && s.address.none { it in ".#:" }
                leave(if (unknown) tr("Aucun serveur n'a cet alias. Vérifie-le, ou demande le nom entier, comme MonServeur#K7QF2M9XTB.") else said.ifEmpty { tr("Connexion impossible.") })
            }
            return
        }
        val since = s.retry?.since ?: System.currentTimeMillis()
        if (System.currentTimeMillis() - since > GIVE_UP) {
            leave(tr("Le serveur ne répond plus."), "lost")
            return
        }
        games.drop()
        bell.leave()
        // Les numéros changent en revenant : les partages repartent d'un geste.
        hide()
        val attempt = (s.retry?.attempt ?: -1) + 1
        val wait = WAITS[attempt.coerceAtMost(WAITS.lastIndex)] * 1000
        val channel = s.retry?.channel ?: s.server?.let { it.channels[it.myChannel]?.name }
        if (!resuming) tell("play") { put("sound", "lost") }
        set {
            it.copy(phase = Phase.Waiting, watching = null, beside = emptyList(), retry = Retry(attempt, since, System.currentTimeMillis() + wait, channel))
        }
        ownVoices.value = Voices()
        retrying?.cancel()
        retrying = scope.launch {
            delay(wait)
            again()
        }
    }

    private fun again() {
        if (now.phase != Phase.Waiting) return
        set { it.copy(phase = Phase.Connecting) }
        open()
    }

    /** Le réseau est revenu, ou on touche « Réessayer ». */
    fun retryNow() {
        if (now.phase != Phase.Waiting) return
        retrying?.cancel()
        again()
    }

    private fun received(msg: JsonElement) {
        val before = now.server ?: return
        val first = msg is JsonObject && "Welcome" in msg
        if (msg is JsonObject && "Rejected" in msg) {
            val reason = (msg["Rejected"] as? JsonObject)?.get("reason").text() ?: ""
            // Mon ancienne place n'est pas encore libre : on repassera.
            val busy = now.retry != null && Regex("serveur plein|trop de connexions").containsMatchIn(reason)
            dead = seen
            dropped(reason, lost = busy, changed = false)
            return
        }
        if (msg is JsonObject && "Settings" in msg) {
            set { it.copy(setup = msg["Settings"] as? JsonObject) }
            return
        }
        val a = now.account
        val watching = Watching(
            chat = now.chat.takeIf { shell.visible }, friends = a.friends.mapTo(HashSet()) { it.identity },
            pokes = a.acceptPokes, unwanted = a.blocked.filterValues { it.pokes }.keys, shut = a.shutOut,
        )
        if (unwelcome(msg, before)) return
        if (games.hears(msg)) return
        if (msg is JsonObject && "KeepPrivate" in msg) return heardKept(msg["KeepPrivate"]!!.jsonObject)
        stage(msg, before)
        val (server, effects) = Reducer(before, watching).run(msg)
        set { it.copy(server = server) }
        if (first) welcomed(before.me != 0L)
        else after(before, server)
        keep(msg, before)
        // Ce serveur sait le refuser : il commence par dire oui pour moi.
        if (before.shareNoWhispers == null && server.shareNoWhispers != null && !a.shareWhispers) shareWhispers(false)
        if (now.inCall) company()
        effects.forEach(::act)
    }

    /** Ce qui se voit dans la scène : un poke secoue sa flamme, un message passe au-dessus d'elle. */
    private fun stage(msg: JsonElement, s: Server) {
        val o = msg as? JsonObject ?: return
        (o["Poked"] as? JsonObject)?.let { p ->
            val who = p["client"].long() ?: return
            val by = s.people[p["from"].long()]?.identity
            val style = s.pokeStyle(p["from"].long() ?: 0, p["style"].long()?.toInt() ?: 0)
            if (who != s.me || (now.account.acceptPokes && now.account.blocked[by]?.pokes != true)) {
                lobby.poke(who, style)
                // Je l'entends avec le bruit de son animation.
                if (who == s.me) tell("play") { put("style", style) }
            }
        }
        (o["Poke"] as? JsonObject)?.let { p -> readPoke(p, s) }
        (o["Chat"] as? JsonObject)?.let { c ->
            val from = c["from"].long() ?: return
            val where = (c["target"] as? JsonObject)?.get("Channel").long()
            if (s.people[from]?.identity in now.account.shutOut) return
            val text = c["text"].text()
            if (where == s.myChannel && !text.isNullOrBlank()) scope.launch {
                val plain = withContext(line) { plainText(text) }
                lobby.say(from, plain)
            }
        }
    }

    /** Qui poke peut demander qu'on lise son mot : après le son, jamais en silence. */
    private fun readPoke(p: JsonObject, s: Server) {
        val a = now.account
        val who = s.people[p["from"].long()] ?: return
        if (!a.acceptPokes || !a.pokeSpeech || !a.sounds || (a.quietDeaf && now.soundCut) || a.blocked[who.identity]?.pokes == true) return
        val wait = when (a.notice("poke")) { BY_VOICE, BY_SOUND -> 1600L; else -> 0L }
        shell.speak(p["message"].text().orEmpty(), p["voice"].long()?.toInt() ?: 0, a.soundVolume, wait)
    }

    fun setPlace(place: Int, all: Boolean) {
        val s = now.server ?: return
        if (all) send("SetPlace") { put("channel", s.myChannel); put("place", place) }
        else patch { put("lobby_place", place) }
    }

    fun lockPlace(locked: Boolean) = send("LockPlace") { put("channel", now.server?.myChannel ?: 0); put("locked", locked) }

    private fun welcomed(back: Boolean) {
        val s = now.server ?: return
        val rulesDue = !back && s.rules.isNotBlank() && now.account.acceptedRules[s.fingerprint] != sha(s.rules)
        val resumed = now.retry
        stopsDue = 0
        set { it.copy(phase = Phase.Online, retry = null, server = s.copy(held = rulesDue || (back && s.held))) }
        tell("tune") { put("held", now.server?.held == true); put("silenced", false) }
        // Mon micro et mon son restent comme je les avais laissés.
        tell("cut")
        if (!now.account.acceptPokes) send("SetPrefs") { put("accept_pokes", false) }
        s.people.values.forEach(::tunePerson)
        remember(s)
        if (resumed != null) {
            s.opened.forEach { id -> read(id, true) }
            val place = s.channels.values.find { it.name == resumed.channel }
            if (place != null && place.id != s.myChannel) enter(place.id, keys[place.id])
            tell("play") { put("sound", "back") }
            toast(tr("Connexion rétablie."))
        } else {
            s.channels.values.find { it.name == returning }?.let { if (it.id != s.myChannel) enter(it.id, null) }
            tell("play") { put("sound", "connect") }
        }
        returning = null
        land()
        wantedMessage?.let(::find)
        wantedMessage = null
    }

    /** J'y suis : fait ce que je voulais y faire. */
    private fun land() {
        val to = landing ?: return
        landing = null
        to.channel?.let { id -> if (to.textOnly) openChat("c$id") else join(id) }
        if (to.setup) openDesk(true)
    }

    /** Garde ce serveur dans ma liste, avec son nom et son image du moment. */
    private fun remember(s: Server) {
        if (now.isCall(s.address)) return
        val list = now.account.servers
        val old = list.find { sameServer(it.address, s.address) }
        val new = (old ?: Bookmark(s.address)).copy(name = s.name, password = password ?: old?.password, icon = s.icon?.id)
        s.icon?.let(::keepIcon)
        val next = if (old == null) list + new else list.map { if (it == old) new else it }
        patch {
            if (next != list) keep("servers", next)
            if (now.account.lastServer != s.address) put("last_server", s.address)
        }
    }

    private fun iconFile(id: String) = File(files, "icones/${id.filter { it.isLetterOrDigit() }.take(40)}")

    /** L'image d'un serveur, gardée pour ma liste quand je n'y suis pas. */
    fun icon(id: String?): File? = id?.let(::iconFile)?.takeIf { it.length() > 0 }

    private fun keepIcon(file: FileInfo) {
        if (icon(file.id) == null) fetchFile(file) { got ->
            scope.launch(Dispatchers.IO) {
                runCatching {
                    val into = iconFile(file.id).apply { parentFile?.mkdirs() }
                    // Jamais une image à moitié écrite.
                    val part = File(into.path + ".part")
                    got.copyTo(part, overwrite = true)
                    part.renameTo(into)
                }
            }
        }
    }

    /** Ce que le moteur du son doit savoir de ce qui vient de changer. */
    private fun after(old: Server, new: Server) {
        noteAdmin(new)
        if (old.icon?.id != new.icon?.id || old.name != new.name) {
            if (now.account.servers.any { sameServer(it.address, new.address) }) remember(new)
        }
        if (old.people !== new.people) {
            new.people.values.filter { old.people[it.id]?.identity != it.identity }.forEach(::tunePerson)
        }
        val quiet = { s: Server -> s.silences[s.myChannel]?.voice == true && !s.mayIn(s.myChannel, Right.NO_SILENCE) }
        if (quiet(old) != quiet(new)) tell("tune") { put("silenced", quiet(new)) }
        if (old.myChannel != new.myChannel && now.chat == old.here) openChat(new.here)
        now.whisperTo?.let { if (it !in new.people) whisper(null) }
        for (id in now.beside + listOfNotNull(now.watching)) if (new.sharer(id) == null) unlook(id)
        if (old.voicedShares !== new.voicedShares) for (p in new.carriers) if (old.carriers.none { it.id == p.id }) {
            toast(tr("Les spectateurs de {} t'entendent aussi.", p.nickname))
        }
        if (now.showing != null && old.showsAll(old.me) && new.showsHere(new.me) && new.isClosed(new.myChannel)) {
            toast(tr("Ce canal est fermé : ton partage ne se voit plus que d'ici."))
        }
    }

    fun sha(text: String): String =
        MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }

    fun acceptRules() {
        val s = now.server ?: return
        patch { keep("accepted_rules", now.account.acceptedRules + (s.fingerprint to sha(s.rules))) }
        server { it.copy(held = false) }
        tell("tune") { put("held", false) }
        tell("cut")
    }

    fun refuseRules() = leave(tr("Tu as refusé le règlement."))

    fun forgetServer(address: String) {
        scope.launch {
            ask("forget_server") { put("server", address) }
            set { it.copy(ask = null) }
            connect(address)
        }
    }

    // --- Ce que les évènements demandent ------------------------------------------------------

    private fun act(e: Effect) {
        when (e) {
            is Effect.Play -> tell("play") { put("sound", e.sound) }
            is Effect.Toast -> toast(e.text, e.error)
            is Effect.Alert -> {
                val wanted = now.account.alertChoices[e.kind] ?: (e.kind !in QUIET)
                bell.alert(e, wanted)
                if (wanted) shell.alert(e)
            }
            is Effect.Gone -> bell.gone(e.messages)
            Effect.WrongPassword -> lastKey?.let { k ->
                keys.remove(k.channel)
                set { it.copy(ask = k.copy(wrong = true)) }
            }
            is Effect.Seen -> seen(e.person)
            is Effect.Befriend -> answerFriend(e.person.id, true)
            is Effect.Friendship -> befriend(e.person)
            is Effect.Found -> foundMessage(e.message)
            is Effect.Rejected -> Unit
            Effect.Described -> {
                openKept()
                presentMyself()
                purse.prove()
            }
            is Effect.Proofs -> scope.launch {
                for (p in e.all) {
                    val said = quietly("sparks_check", json.encodeToJsonElement(p).jsonObject)
                    val owned = (said as? JsonObject)?.let { json.decodeFromJsonElement<Owned>(it) }
                    server { it.prove(p.identity, owned?.let { o -> Proven(p.body, o) }) }
                }
            }
        }
    }

    /** Donne au serveur mon texte, ma couleur, ma silhouette et ma tenue, s'il ne les a pas. */
    private fun presentMyself() {
        val s = now.server?.takeIf { it.described } ?: return
        val a = now.account
        val me = s.identity
        if (a.profileSet) {
            val known = s.profiles[me]
            if ((known?.about ?: "") != a.about) send("SetProfile") {
                put("avatar", known?.avatar?.id); put("about", a.about)
            }
        }
        if (a.lookSet) {
            val color = a.look.badge ?: a.look.name
            val known = s.looks[me]
            if (known?.badge != color || known?.name != color || (known?.mark ?: "") != a.look.mark) {
                send("SetLook") { put("name", color); put("badge", color); put("mark", a.look.mark) }
            }
        }
        if (s.protocol >= 18 && a.shareVoices) sendRaw("ShareVoices", JsonPrimitive(true))
        if (s.protocol >= 19 && a.twitch != null && (s.twitch[me] ?: "") != a.twitch) sendRaw("SetTwitch", JsonPrimitive(a.twitch))
        if (s.pokeLimit != null && a.pokeLimit != null) sendRaw("LimitPokes", JsonPrimitive(a.pokeLimit))
        if (s.protocol >= 21 && a.shape != 0 && s.shapes[me] != a.shape) sendRaw("SetShape", JsonPrimitive(a.shape))
        val skin = if (s.protocol >= 48) a.skin else com.zogmate.flame.olderSkin(a.skin)
        if (s.protocol >= 25 && a.skinSet && s.skins[me].orEmpty() != skin) sendRaw("SetSkin", json.encodeToJsonElement(skin))
    }

    fun toast(text: String, error: Boolean = false, action: Pair<String, () -> Unit>? = null, long: Boolean = false) {
        if (error && text.isNotBlank()) bell.error(text)
        bubble(text, error, action, long)
    }

    private fun bubble(text: String, error: Boolean, action: Pair<String, () -> Unit>?, long: Boolean) {
        if (text.isBlank()) return
        val t = Toast(++toasts, text, error, action)
        set { s -> s.copy(toasts = (s.toasts.filter { it.text != text } + t).takeLast(3)) }
        scope.launch {
            delay(if (long) 8000 else if (error || action != null) 6000 else 3500)
            dismiss(t.id)
        }
    }

    /** Annonce des gains. Ceux qui arrivent ensemble tiennent dans une seule bulle. */
    fun gains(new: List<Pair<Int, String>>) {
        if (new.isEmpty()) return
        bell.gains(new)
        val before = now.toasts.find { it.gains.isNotEmpty() }?.gains.orEmpty()
        // Une demi-heure après l'autre : une seule ligne.
        val all = (before + new).groupBy { it.second }.map { (why, of) -> of.sumOf { it.first } to why }
        val t = Toast(++toasts, "", false, gains = all)
        set { s -> s.copy(toasts = (s.toasts.filter { it.gains.isEmpty() } + t).takeLast(3)) }
        scope.launch {
            delay(6500)
            dismiss(t.id)
        }
    }

    fun dismiss(id: Long) = set { s -> s.copy(toasts = s.toasts.filter { it.id != id }) }
    fun ask(question: Ask?) = set { it.copy(ask = question) }

    // --- Réglages du serveur -------------------------------------------------------------------

    fun openSetup() {
        set { it.copy(setup = null) }
        sendRaw("GetSettings")
    }

    /** Tout ce qu'un réglage enregistré demande, dans l'ordre. */
    fun sendAll(all: List<Pair<String, JsonElement>>) = all.forEach { (kind, v) -> sendRaw(kind, v) }

    /** Demande une liste au serveur. */
    fun demand(kind: String) = sendRaw(kind)

    fun forgetToken() = server { it.copy(botToken = null) }

    // --- Partages -----------------------------------------------------------------------------

    fun picture(sharer: Long, camera: Boolean, seen: Long, out: java.nio.ByteBuffer, size: IntArray) =
        engine.picture(sharer, camera, seen, out, size)

    /** Regarde le partage de cette personne, ou plus rien. */
    fun look(sharer: Long?) {
        val old = now.watching
        if (old == sharer) return
        val kept = if (sharer == null) emptyList() else now.beside
        for (id in now.beside + listOfNotNull(old)) if (id !in kept && id != sharer) tell("unwatch") { put("client", id) }
        // Celui qu'on met devant laisse sa place à l'autre.
        val around = if (sharer != null && sharer in kept && old != null) kept.map { if (it == sharer) old else it } else kept
        if (sharer != null && sharer !in kept) watch(sharer)
        set { it.copy(watching = sharer, beside = around) }
    }

    private fun watch(sharer: Long) {
        val p = now.server?.sharer(sharer) ?: return
        tellShare(p)
        tell("watch") { put("client", sharer) }
    }

    /** Pose un partage à côté de celui qu'on regarde. */
    fun beside(sharer: Long) {
        if (now.watching == null) return look(sharer)
        if (sharer == now.watching || sharer in now.beside || now.beside.size >= 3) return
        watch(sharer)
        set { it.copy(beside = it.beside + sharer) }
    }

    /** N'en regarde plus un seul : le suivant passe devant. */
    fun unlook(sharer: Long) {
        val s = now
        if (sharer != s.watching && sharer !in s.beside) return
        tell("unwatch") { put("client", sharer) }
        set { if (sharer == it.watching) it.copy(watching = it.beside.firstOrNull(), beside = it.beside.drop(1)) else it.copy(beside = it.beside - sharer) }
    }

    // Depuis un canal fermé, on part toujours de « Mon canal », et ouvrir à tous ne vaut que pour ce canal-là.
    private var aimed: Pair<Long, Boolean>? = null

    /** Mon partage se montre-t-il à tout le serveur ? */
    fun reachAll(): Boolean {
        val s = now.server ?: return false
        if (now.showing != null && (s.showsAll(s.me) || s.showsHere(s.me))) return s.showsAll(s.me)
        return aimed?.takeIf { it.first == s.myChannel }?.second ?: (!s.isClosed(s.myChannel) && !now.account.shareToChannel)
    }

    fun setReach(all: Boolean) {
        val s = now.server ?: return
        aimed = s.myChannel to all
        if (!s.isClosed(s.myChannel)) patch { put("share_to_channel", !all) }
        if (now.showing != null) send("SetShareReach") { put("reach", if (all) "Server" else "Channel"); put("channel", s.myChannel) }
    }

    fun shareVoices(on: Boolean) {
        patch { put("share_voices", on) }
        sendRaw("ShareVoices", JsonPrimitive(on))
    }

    /** Mes spectateurs m'entendent-ils encore quand mon micro est coupé dans le canal ? */
    fun streamVoice(on: Boolean) {
        patch { put("stream_voice", on) }
        onAir()
    }

    private fun onAir() = tell("tune") { put("on_air", now.showing != null && now.account.streamVoice && (now.server?.protocol ?: 0) >= 22) }

    /** Combien de pokes par minute j'accepte d'une même personne. Rien : ce que dit le serveur. */
    fun limitPokes(limit: Int?) {
        patch { put("poke_limit", limit) }
        if (now.server?.pokeLimit != null) sendRaw("LimitPokes", limit?.let(::JsonPrimitive) ?: JsonNull)
    }

    fun setTwitch(channel: String) {
        patch { put("twitch", channel) }
        sendRaw("SetTwitch", JsonPrimitive(channel))
    }

    /** Le son de ce que cette personne montre. */
    fun shareGain(p: Person) = now.account.shareVolumes[p.identity] ?: 1f

    fun shareVolume(p: Person, volume: Float) {
        val a = now.account
        if (p.identity.isNotEmpty()) patch {
            keep("share_volumes", a.shareVolumes - p.identity + if (volume == 1f) emptyMap() else mapOf(p.identity to volume))
            if (volume > 0 && p.identity in a.mutedShares) keep("muted_shares", a.mutedShares - p.identity)
        }
        tellShare(p)
    }

    /** Coupe ce partage, puis lui rend le volume d'avant. */
    fun muteShare(p: Person) {
        val (now, before) = shareGain(p) to this.now.account.mutedShares
        if (now == 0f) return shareVolume(p, before[p.identity] ?: 1f)
        shareVolume(p, 0f)
        patch { keep("muted_shares", before + (p.identity to now)) }
    }

    private fun tellShare(p: Person) = tell("share_volume") { put("client", p.id); put("volume", shareGain(p)) }

    /**
     * Qui parle là où a lieu un partage que je regarde, et par quel partage : le son coupé, j'entends encore leurs voix.
     * Entendue par deux partages, une voix vient de celui qui est devant. Comme `ServerView::heard_through`.
     */
    private fun through(st: State): JsonObject {
        val s = st.server?.takeIf { st.watching != null } ?: return JsonObject(emptyMap())
        val places = setOfNotNull(s.myChannel, s.listening[s.me])
        return buildJsonObject {
            fun hear(who: Long, sharer: Long, near: Boolean) = put("$who", JsonArray(listOf(JsonPrimitive(sharer), JsonPrimitive(near))))
            // Le dernier l'emporte.
            for (id in st.beside + listOfNotNull(st.watching)) {
                val p = s.people[id]
                // De quelqu'un que je ne vois pas, je n'entends que son partage.
                if (p == null) hear(id, id, false)
                // D'ailleurs, un partage n'a de voix que si son auteur l'a voulu.
                else if (p.channel in places || id in s.voicedShares) for (o in s.inside(p.channel)) hear(o.id, id, p.channel in places)
            }
        }
    }

    /** Ce que je change à l'image de ma caméra, dès la prochaine image. */
    fun lens(change: (Lens) -> Lens) {
        val new = change(now.account.cameraLook)
        if (new == now.account.cameraLook) return
        set { it.copy(account = it.account.copy(cameraLook = new)) }
        tellLens()
    }

    /** L'image est réglée : elle se garde. */
    fun keepLens() = patch { keep("camera_look", now.account.cameraLook) }

    private fun tellLens() {
        val lens = now.account.cameraLook
        scope.launch {
            // Le lieu d'abord : sans lui, derrière moi, tout resterait caché.
            if (lens.behind == "scene") withContext(Dispatchers.Default) { shell.backdrop(lens) }
            if (lens == now.account.cameraLook) tell("camera_look") { keep("look", lens) }
        }
    }

    /** Le téléphone donne ses images : le partage commence. */
    fun show(what: Show) {
        val s = now.server ?: return
        // Un partage déjà lancé continue avec la nouvelle image : ceux qui regardent restent là.
        val change = now.showing != null
        set { it.copy(showing = what) }
        tell("share") {
            put("change", change)
            // L'image est déjà à la bonne taille.
            put("max_height", 0)
            put("fps", Local.prefs.value.pace)
            if (s.protocol >= 40) put("reach", JsonArray(listOf(JsonPrimitive(if (reachAll()) "Server" else "Channel"), JsonPrimitive(s.myChannel))))
        }
        onAir()
    }

    /** Peut-on me chuchoter pendant que je montre mon écran ? */
    fun shareWhispers(on: Boolean) {
        patch { put("share_whispers", on) }
        if (now.online && now.server?.shareNoWhispers != null) sendRaw("ShareWhispers", kotlinx.serialization.json.JsonPrimitive(on))
    }

    /** La finesse et la fluidité de ce que je montre, tout de suite si je montre déjà. */
    fun quality(sharp: Int = Local.prefs.value.sharp, pace: Int = Local.prefs.value.pace) {
        val p = Local.prefs.value
        if (sharp == p.sharp && pace == p.pace) return
        Local.set { it.copy(height = sharp, rate = pace) }
        now.showing?.let {
            shell.refit()
            if (pace != p.pace) show(it)
        }
    }

    /** Les partages que j'ai arrêtés et dont la fin n'est pas encore revenue. */
    private var stopsDue = 0

    fun hide() {
        if (now.showing == null) return
        set { it.copy(showing = null) }
        stopsDue++
        tell("stop_share")
        onAir()
        shell.hide()
    }

    private fun shareStopped(error: String?, lost: Boolean) {
        // Arrêté par moi : tout est déjà rangé, et un autre a pu commencer depuis.
        if (stopsDue > 0) {
            stopsDue--
            return
        }
        if (now.showing == null) return
        set { it.copy(showing = null) }
        shell.hide()
        if (error != null && !lost) toast(tr("Partage arrêté : {}", td(error)), error = true)
    }

    fun small(on: Boolean) = set { it.copy(small = on) }

    // --- Vocal ------------------------------------------------------------------------------

    fun cutMic(on: Boolean = !now.micCut) = tell("cut") { put("mic", on) }
    fun cutSound(on: Boolean = !now.soundCut) = tell("cut") { put("sound", on) }
    fun talk(down: Boolean) = tell("tune") { put("ptt", down) }
    fun noMic(on: Boolean) = set { it.copy(noMic = on) }
    fun levels(): Map<Long, Float> = runCatching {
        ((engine.call("levels") as JsonObject)["people"] as JsonArray).associate {
            val (id, level) = it as JsonArray
            (id.long() ?: 0) to ((level as JsonPrimitive).content.toFloatOrNull() ?: 0f)
        }
    }.getOrDefault(emptyMap())

    fun unblock(identity: String) {
        patch { keep("blocked", now.account.blocked - identity); keep("shut_out", now.account.shutOut - identity) }
        now.server?.people?.values?.filter { it.identity == identity }?.forEach(::tunePerson)
    }

    fun micLevel(): Int = runCatching { (engine.call("levels") as JsonObject)["mic"].text()?.toInt() }.getOrNull() ?: -90

    fun whisper(to: Long?) {
        set { it.copy(whisperTo = to) }
        tell("whisper") { put("client", to) }
    }

    /** 1 : normal, 0 : muet, jusqu'à 2. */
    fun volume(p: Person, value: Float) {
        val all = now.account.userVolumes
        patch { keep("user_volumes", if (value == 1f) all - p.identity else all + (p.identity to value)) }
        tunePerson(p)
    }

    fun block(p: Person, blocked: Blocked) {
        val all = now.account.blocked
        val none = !blocked.pokes && !blocked.whispers && !blocked.tosses
        patch { keep("blocked", if (none) all - p.identity else all + (p.identity to blocked.copy(name = p.nickname))) }
        tunePerson(p)
    }

    /** Ne plus rien recevoir de quelqu'un : ni messages, ni voix, ni demandes, ni appels. */
    fun shutOut(identity: String, name: String) {
        if (identity.isEmpty() || identity == now.me.identity) return
        if (now.account.friends.any { it.identity == identity }) unfriend(identity)
        patch {
            keep("blocked", now.account.blocked + (identity to Blocked(name, pokes = true, whispers = true, tosses = true)))
            keep("shut_out", now.account.shutOut + (identity to name))
        }
        server { s ->
            val who = s.people.values.filter { it.identity == identity }.map { it.id }.toSet()
            val gone = s.dms.filter { it.identity == identity }.map { it.key }.toSet()
            s.copy(requests = s.requests - who, unread = s.unread - gone, mentioned = s.mentioned - gone)
        }
        now.server?.people?.values?.filter { it.identity == identity }?.forEach(::tunePerson)
    }

    /** Ce qui vient en privé de quelqu'un que j'ai bloqué n'arrive pas jusqu'à moi. */
    private fun unwelcome(msg: JsonElement, s: Server): Boolean {
        val shut = now.account.shutOut
        if (shut.isEmpty() || msg !is JsonObject) return false
        fun of(o: JsonObject) = s.people[o["from"].long()]?.identity
        (msg["Chat"] as? JsonObject)?.let { c -> return s.keyOf(json.decodeFromJsonElement<Message>(c)).startsWith("d") && (of(c) ?: c["from_identity"].text()) in shut }
        (msg["FriendRequest"] as? JsonObject)?.let { return of(it) in shut }
        return false
    }

    private fun tunePerson(p: Person) {
        val a = now.account
        val b = a.blocked[p.identity]
        tell("person") {
            put("client", p.id); put("volume", if (p.identity in a.shutOut) 0f else a.userVolumes[p.identity] ?: 1f)
            put("pokes_blocked", b?.pokes == true); put("whispers_blocked", b?.whispers == true); put("tosses_blocked", b?.tosses == true)
        }
    }

    // --- Canaux -----------------------------------------------------------------------------

    /** Entre dans un canal vocal, ou demande son mot de passe. */
    fun join(id: Long) {
        val s = now.server ?: return
        val c = s.channels[id] ?: return
        when {
            id == s.myChannel -> raise(true)
            s.lockedOut(id) -> toast(tr("Ce canal est privé : tu n'as pas le droit d'y entrer."), error = true)
            s.needsPassword(c) && keys[id] == null -> set { it.copy(ask = Ask.ChannelKey(id, read = false, wrong = false)) }
            else -> enter(id, keys[id])
        }
    }

    /** Le canal que j'ai demandé : son écran s'ouvre quand j'y suis. */
    private var heading = 0L

    /** Montre ou réduit l'écran du vocal. */
    fun raise(on: Boolean) = set { it.copy(raised = on) }

    /** L'app est fermée pour de bon : je pars, sans retourner au serveur quitté pour un appel. */
    fun quit() {
        set { it.copy(back = null) }
        if (now.phase != Phase.Off) leave()
    }

    private fun enter(id: Long, key: String?) {
        heading = id
        lastKey = Ask.ChannelKey(id, read = false, wrong = false)
        send("JoinChannel") { put("channel", id); put("password", key) }
    }

    fun giveKey(q: Ask.ChannelKey, key: String) {
        keys[q.channel] = key
        set { it.copy(ask = null) }
        if (q.read) read(q.channel, true) else enter(q.channel, key)
    }

    private fun read(id: Long, open: Boolean) {
        lastKey = Ask.ChannelKey(id, read = true, wrong = false)
        send("ReadChannel") { put("channel", id); put("open", open); put("password", keys[id]) }
    }

    /** Affiche une discussion : `s`, `c<canal>` ou `d<personne>`. */
    fun openChat(key: String?) {
        val s = now.server
        if (key == null || s == null) {
            set { it.copy(chat = null) }
            return
        }
        games.show(false)
        if (key.startsWith("c")) {
            val id = key.drop(1).toLong()
            val c = s.channels[id] ?: return
            if (!s.reads(id)) {
                if (s.lockedOut(id)) return toast(tr("Ce canal est privé : tu n'as pas le droit d'y entrer."), error = true)
                if (s.needsPassword(c) && keys[id] == null) {
                    set { it.copy(ask = Ask.ChannelKey(id, read = true, wrong = false)) }
                    return
                }
                read(id, true)
            }
        }
        set {
            it.copy(
                chat = key,
                server = s.copy(
                    unread = s.unread - key, mentioned = s.mentioned - key,
                    activity = if (key.startsWith("c")) s.activity - key.drop(1).toLong() else s.activity,
                    search = SearchState(),
                ),
            )
        }
        if (key == "s" && s.chats["s"].isNullOrEmpty() && s.older["s"] == null) older("s")
        lookedAt(key)
    }

    fun closeReading(id: Long) {
        read(id, false)
        server {
            it.copy(opened = it.opened - id, chats = it.chats - "c$id", older = it.older - "c$id", unread = it.unread - "c$id")
        }
        if (now.chat == "c$id") set { it.copy(chat = null) }
    }

    fun closeDm(key: String) {
        now.server?.dms?.find { it.key == key }?.let { book.close(it.identity, true) }
        server { s -> s.copy(dms = s.dms.filter { it.key != key }, unread = s.unread - key) }
        if (now.chat == key) set { it.copy(chat = null) }
    }

    fun openDm(p: Person) {
        val key = "d${p.id}"
        server { s ->
            if (s.dms.any { it.key == key }) s
            else s.copy(dms = s.dms.filter { it.identity != p.identity } + Dm(key, p.nickname, p.identity))
        }
        book.close(p.identity, false)
        server { book.restore(it, p.identity) }
        openChat(key)
    }

    /** Écrire à un ami, même absent : une discussion ouverte ou gardée reprendra à son retour. */
    fun writeTo(f: Friend) {
        val s = now.server.takeIf { !now.inCall }
        s?.people?.values?.find { it.identity == f.identity }?.let { return openDm(it) }
        if (s != null) {
            if (s.dms.none { it.identity == f.identity }) {
                book.close(f.identity, false)
                server { book.restore(it, f.identity) }
            }
            now.server?.dms?.find { it.identity == f.identity }?.let { return openChat(it.key) }
        }
        toast(tr("Pour écrire à {}, retrouvez-vous sur un même serveur.", f.name.ifEmpty { tr("Ami") }), long = true)
    }

    /** Cette discussion est sous mes yeux : elle ne s'annonce plus. */
    private fun lookedAt(key: String) {
        shell.read(key)
        bell.see { it.go == Go.Chat(key) && it.place?.first == now.address }
    }

    /** Suit une nouvelle là où elle mène. */
    fun go(to: Go) {
        bell.show(false)
        raise(false)
        when (to) {
            is Go.Chat -> openChat(to.key)
            Go.Game -> games.show(true)
            else -> {
                games.show(false)
                openChat(null)
                set { it.copy(leading = to) }
            }
        }
    }

    fun arrived() = set { it.copy(leading = null) }

    /** De temps en temps, l'app sous les yeux : rappelle de sauvegarder un compte qui disparaîtrait avec ce téléphone. */
    private fun remindBackup() {
        val a = now.account
        val something = a.friends.isNotEmpty() || a.servers.isNotEmpty()
        val busy = !shell.visible || now.caller != null || now.ask != null || a.nickname.isBlank() || !Local.prefs.value.toured
        if (a.backedUp || busy || !something || seconds() - a.backupTold < BACKUP_EVERY) return
        patch { put("backup_told", seconds()) }
        val text = tr("Ton compte n'est pas sauvegardé : si ton téléphone a un problème ou si tu désinstalles Zogmate, tu risques de tout perdre. Un code de secours suffit.")
        bubble(text, error = true, action = tr("Sauvegarder") to { go(Go.Backup) }, long = true)
        bell.error(text, Go.Backup)
    }

    /** Je reviens devant l'app : ce qui est affiché est lu. */
    fun looked() {
        val key = now.chat ?: return
        if ((now.server?.unread?.get(key) ?: 0) > 0) openChat(key)
        lookedAt(key)
    }

    // --- Messages ---------------------------------------------------------------------------

    fun say(key: String, text: String, marks: Marks = Marks()) {
        val s = now.server ?: return
        if (text.isBlank()) return
        scope.launch(line) {
            val expanded = runCatching { engine.call("expand") { put("text", text.trim()) }.text() }.getOrNull() ?: text.trim()
            val msg = buildJsonObject {
                put("target", json.encodeToJsonElement<Target>(s.target(key))); put("text", expanded); put("file", JsonNull)
                if (marks != Marks()) put("marks", buildJsonObject { put("lifetime", marks.lifetime); put("sensitive", marks.sensitive) })
            }
            val kind = if (marks == Marks()) "Chat" else "ChatMarked"
            runCatching { engine.call("send", JsonObject(mapOf(kind to msg))) }
                .onFailure { e -> main.post { toast(td(e.message ?: ""), error = true) } }
        }
    }

    fun sendFile(key: String, path: String, text: String, marks: Marks = Marks()) {
        val s = now.server ?: return
        tell("send_file") {
            put("target", json.encodeToJsonElement<Target>(s.target(key))); put("path", path); put("text", text.trim())
            put("lifetime", marks.lifetime); put("sensitive", marks.sensitive)
        }
    }

    fun edit(id: Long, text: String) = send("EditMessage") { put("id", id); put("text", text.trim()) }

    /** Supprime un message. Un privé gardé l'est chez moi et chez l'autre. */
    fun delete(id: Long) {
        val other = book.delete(id) ?: return send("DeleteMessage") { put("id", id) }
        drop(setOf(id))
        val there = now.server?.people?.values?.filter { it.identity == other }.orEmpty()
        there.forEach(::announceKept)
        // Absent, il l'apprendra en revenant ; le serveur efface tout de suite ce qu'il en a encore.
        if (there.isEmpty()) send("KeepPrivate") { put("client", 0); put("days", 0); put("forget", json.encodeToJsonElement(listOf(id))) }
    }

    fun pin(id: Long, on: Boolean) = send("PinMessage") { put("id", id); put("pinned", on) }
    fun vote(id: Long, choices: List<Int>) = send("Vote") { put("id", id); put("choices", json.encodeToJsonElement(choices)) }

    /** Fait sursauter quelqu'un, avec l'animation choisie si le serveur sait la transmettre. */
    fun poke(p: Person, text: String, style: Int, voice: Int = now.account.pokeVoice) {
        val s = now.server ?: return
        if (s.protocol >= 32) send("PokeWith") { put("client", p.id); put("message", text); put("voice", voice); put("style", style) }
        else send("Poke") { put("client", p.id); put("message", text); put("voice", voice) }
        if (style != now.account.pokeStyle || voice != now.account.pokeVoice) patch { put("poke_style", style); put("poke_voice", voice) }
        purse.did("poke")
    }

    fun react(id: Long, emoji: String) {
        purse.did("react")
        send("React") { put("id", id); put("emoji", emoji) }
        used(emoji)
    }

    fun used(emoji: String) {
        val recent = now.account.recentEmojis
        if (recent.firstOrNull() == emoji) return
        patch { keep("recent_emojis", (listOf(emoji) + recent.filter { it != emoji }).take(24)) }
    }

    fun poll(key: String, poll: Poll) {
        val s = now.server ?: return
        send("ChatCard") {
            put("target", json.encodeToJsonElement<Target>(s.target(key)))
            put("body", buildJsonObject { put("Poll", json.encodeToJsonElement(poll)) })
            put("marks", buildJsonObject { put("lifetime", 0); put("sensitive", false) })
        }
    }

    /** Retire les messages éphémères arrivés à leur heure. */
    fun expire(now: Long) {
        val s = this.now.server ?: return
        val gone = s.marks.filter { it.value.until in 1..now - 1000 }.keys
        if (gone.isNotEmpty()) drop(gone)
    }

    private val loading = mutableSetOf<String>()

    fun older(key: String) {
        val s = now.server ?: return
        if (key.startsWith("d") || s.protocol < 20 || s.older[key] == false) return
        val first = s.chats[key].orEmpty().firstOrNull { it.message != null }?.message?.id ?: Long.MAX_VALUE
        if (!loading.add("$key $first")) return
        send("LoadOlder") {
            if (key == "s") put("channel", JsonNull) else put("channel", key.drop(1).toLong())
            put("before", first)
        }
    }

    fun search(text: String, channel: Long?, more: Boolean = false) {
        val s = now.server ?: return
        val old = s.search
        server {
            it.copy(search = if (more) old.copy(waiting = true) else SearchState(text.trim(), waiting = text.isNotBlank()))
        }
        if (text.isBlank()) return
        send("Search") {
            put("text", text.trim()); put("channel", channel); put("before", if (more) old.results.minOfOrNull { it.id } else null)
        }
    }

    fun find(id: Long) {
        wanting = id
        send("FindMessage") { put("id", id) }
    }

    /** Retrouve un message cité, sans y aller. */
    fun fetch(id: Long) {
        if (now.server?.quoted?.containsKey(id) != false || !loading.add("q$id")) return
        send("FindMessage") { put("id", id) }
    }

    private var wanting: Long? = null

    /** Le message à montrer dès qu'il est là. */
    val goto = MutableStateFlow<Long?>(null)

    private fun foundMessage(m: Message?) {
        val want = wanting ?: return
        if (m == null) {
            wanting = null
            toast(tr("Ce message n'existe plus, ou tu n'y as pas accès."), error = true)
        } else if (m.id == want) {
            wanting = null
            now.server?.keyOf(m)?.let(::openChat)
            goto.value = m.id
        }
    }

    // --- Clips --------------------------------------------------------------------------------

    /** Écrit dans une vidéo tout ce qu'on peut reprendre de ce partage. Rend sa durée, en secondes. */
    suspend fun clipOpen(sharer: Long, path: String): Double? =
        (ask("clip_open") { put("client", sharer); put("path", path) } as? JsonPrimitive)?.content?.toDoubleOrNull()

    suspend fun clipSave(from: Double, to: Double, path: String): Boolean {
        ask("clip_save") { put("from", from); put("to", to); put("path", path) } ?: return false
        patch { put("clip_seconds", (to - from).toInt().coerceAtLeast(1)) }
        purse.did("clip")
        return true
    }

    fun clipClose() = tell("clip_close")

    // --- Messages privés gardés ---------------------------------------------------------------

    private fun drop(ids: Set<Long>) {
        if (ids.isEmpty()) return
        server { Reducer(it, Watching()).drop(ids) }
        bell.gone(ids)
    }

    private fun showKept() = server { it.copy(kept = if (book.on) book.kept() else null) }

    /** Le serveur a fini de se décrire : je retrouve mes conversations, et je dis à chacun ce que je veux garder. */
    private fun openKept() {
        val s = now.server ?: return
        // Un appel direct ouvre un salon jetable : rien n'y est gardé.
        book.enter(if (s.protocol >= 24 && !now.inCall) s.tag else "")
        // Les choix d'avant la 0.48 n'étaient que sur ce téléphone.
        if (inStep || !now.account.syncDevices) shareChoices()
        followChoices()
        server { book.opened().fold(it) { all, who -> book.restore(all, who) } }
        showKept()
        s.people.values.forEach(::announceKept)
        book.missing().forEach { f -> fetchFile(f) {} }
    }

    private fun shareChoices() {
        val all = now.account.kept.merged(book.choices())
        if (all != now.account.kept) patch { keep("kept", all) }
    }

    /** Reprend les choix faits sur mes autres appareils, pour tous ceux que je connais ici. Rend les personnes concernées. */
    private fun followChoices(): Set<String> {
        val s = now.server ?: return emptySet()
        val people = book.people() + s.dms.associate { it.identity to it.name } + s.people.values.associate { it.identity to it.nickname }
        val changed = HashSet<String>()
        for ((who, name) in people - s.identity) book.follow(who, name, now.account.kept)?.let { changed += who; drop(it) }
        return changed
    }

    private fun keptElsewhere() {
        if (!book.on) return
        val changed = followChoices()
        if (changed.isEmpty()) return
        showKept()
        now.server?.people?.values?.filter { it.identity in changed }?.forEach(::announceKept)
    }

    private fun announceKept(p: Person) {
        if (p.id == now.server?.me) return
        book.follow(p.identity, p.nickname, now.account.kept)?.let { drop(it); showKept() }
        val (days, forget) = book.announce(p.identity) ?: return
        send("KeepPrivate") { put("client", p.id); put("days", days); put("forget", json.encodeToJsonElement(forget)) }
    }

    private fun heardKept(o: JsonObject) {
        val s = now.server ?: return
        val p = s.people[o["from"].long()] ?: return
        val days = o["days"].long()?.toInt() ?: 0
        if (s.protocol >= 24 && !now.inCall && s.tag.isNotEmpty() && book.place != s.tag) openKept()
        if (!book.on || p.identity.isEmpty() || p.identity == s.identity) return
        val (before, gone) = book.heard(p, days, (o["forget"] as? JsonArray).orEmpty().mapNotNullTo(HashSet()) { it.long() })
        showKept()
        val kept = now.server?.kept?.get(p.identity)
        val mine = kept?.mine ?: 0
        val text = when {
            before == days || (days == 0 && mine == 0) -> null
            days == 0 -> tr("{} ne veut plus garder vos messages : ils sont effacés des deux côtés", p.nickname)
            mine == 0 -> tr("{} propose de sauvegarder vos messages privés {}. Rien n'est gardé sans ton accord.", p.nickname, days(days))
            // Plus long que mon choix : c'est une proposition, pas un accord.
            days > mine -> tr("{} propose de sauvegarder vos messages privés {}. Sans ton accord, ça reste {}.", p.nickname, days(days), days(mine))
            else -> tr("Vos messages privés avec {} sont sauvegardés {}", p.nickname, days(days))
        }
        if (text != null) {
            val key = "d${p.id}"
            val open = now.chat == key && shell.visible
            val known = s.dms.any { it.key == key }
            if (known) server { it.note(key, text).let { n -> if (open) n else n.copy(unread = n.unread + (key to (n.unread[key] ?: 0) + 1)) } }
            // Comme pour un message privé : on l'annonce s'il n'est pas à l'écran.
            if (!open) {
                tell("play") { put("sound", "private") }
                if (known) act(Effect.Alert("private", key, p.nickname, text, key)) else toast(text, long = true)
            }
        }
        drop(gone)
    }

    /** Combien de temps je veux garder mes messages avec cette personne. */
    fun chooseKept(dm: Dm, days: Int) {
        if (!book.on || dm.identity.isEmpty()) return
        val gone = book.choose(dm.identity, dm.name, days)
        shareChoices()
        showKept()
        drop(gone)
        now.server?.people?.values?.find { it.identity == dm.identity }?.let(::announceKept)
    }

    /** Ce que cet évènement change à ce qui est gardé. */
    private fun keep(msg: JsonElement, before: Server) {
        val s = now.server ?: return
        val o = msg as? JsonObject ?: return
        o["Extras"]?.let { if (book.on && book.place != s.tag) openKept() }
        o["ClientJoined"]?.let { p -> s.people[(p as? JsonObject)?.get("id").long()]?.let(::announceKept) }
        o["ClientLeft"]?.let { p -> (p as? JsonObject)?.get("id").long()?.let(book::left) }
        o["MessageDeleted"]?.let { p -> (p as? JsonObject)?.get("id").long()?.let(book::remove) }
        o["MessageEdited"]?.let { p -> (p as? JsonObject)?.let { e -> book.edit(e["id"].long() ?: return, e["text"].text() ?: "") } }
        o["Chat"]?.let { c ->
            val m = json.decodeFromJsonElement<Message>(c)
            val key = s.keyOf(m)
            val dm = s.dms.find { it.key == key } ?: return
            val other = key.drop(1).toLong()
            if (book.save(other, dm.identity, m.from == s.me, m, s.marks[m.id])) m.file?.takeIf { it.isImage }?.let { fetchFile(it) {} }
            if (before.dms.none { it.identity == dm.identity }) {
                book.close(dm.identity, false)
                server { book.restore(it, dm.identity) }
            }
        }
    }

    // --- Fichiers ---------------------------------------------------------------------------

    private val wanted = mutableMapOf<String, MutableList<(File) -> Unit>>()

    /** Télécharge un fichier du serveur, puis en fait quelque chose. */
    fun fetchFile(file: FileInfo, then: (File) -> Unit) {
        val dest = received(file)
        if (dest.length() == file.size && file.size > 0) return then(dest)
        val waiting = wanted.getOrPut(file.id) { mutableListOf() }
        waiting += then
        if (waiting.size > 1) return
        scope.launch {
            // Une image gardée sort du coffre ; sa copie s'efface au prochain lancement.
            val mine = withContext(Dispatchers.IO) {
                dest.parentFile?.mkdirs()
                book.image(file.id)?.let { dest.writeBytes(it) } != null
            }
            if (mine) saved(file.id, file.name, dest.path)
            else tell("download") { put("file", json.encodeToJsonElement(file)); put("dest", dest.path) }
        }
    }

    private fun received(file: FileInfo) = File(files, "recus/${file.id.filter { it.isLetterOrDigit() }.take(40)}/${safeName(file.name)}")

    private fun saved(id: String, name: String, path: String) {
        book.shelve(id, File(path))
        wanted.remove(id)?.forEach { it(File(path)) } ?: toast(tr("« {} » enregistré.", name))
    }

    private var deposits = mutableMapOf<String, (FileInfo) -> Unit>()

    fun upload(kind: String, path: String, then: (FileInfo) -> Unit) {
        deposits[kind] = then
        tell("upload") { put("kind", kind); put("path", path) }
    }

    private fun deposited(e: JsonObject) {
        val file: FileInfo = json.decodeFromJsonElement(e["file"] ?: return)
        deposits.remove(e["kind"].text())?.invoke(file)
    }

    // --- Mon apparence --------------------------------------------------------------------------

    fun about(text: String) {
        patch { put("about", text); put("profile_set", true) }
        presentMyself()
    }

    fun look(look: Look) {
        patch { keep("look", look); put("look_set", true) }
        purse.did("dress")
        presentMyself()
    }

    fun shape(shape: Int) {
        patch { put("shape", shape) }
        purse.did("dress")
        if (shape == 0 && now.server?.described == true) sendRaw("SetShape", JsonPrimitive(0)) else presentMyself()
    }

    fun skin(skin: List<Int>) {
        if (skin != now.account.skin) purse.did("dress")
        patch { keep("skin", skin); put("skin_set", true) }
        presentMyself()
    }

    /** Silhouette et tenue ensemble : un seul changement, un seul envoi. */
    fun wear(shape: Int, skin: List<Int>) {
        val a = now.account
        if (shape == a.shape && skin == a.skin) return
        purse.did("dress")
        patch { put("shape", shape); keep("skin", skin); put("skin_set", true) }
        if (shape == 0 && now.server?.described == true) sendRaw("SetShape", JsonPrimitive(0))
        presentMyself()
    }

    // --- Mises à jour ---------------------------------------------------------------------------

    /** Demande à GitHub s'il y a plus récent. `told` : on répond même quand il n'y a rien. */
    suspend fun checkUpdate(told: Boolean = false) {
        // Le Play Store met à jour sa propre édition.
        if (com.zogmate.BuildConfig.PLAY || (!told && !now.account.checkUpdates)) return
        val found = withContext(Dispatchers.IO) {
            runCatching {
                val c = java.net.URL("https://api.github.com/repos/tpodgro/zogmate/releases/latest").openConnection() as java.net.HttpURLConnection
                c.setRequestProperty("User-Agent", "Zogmate-Android")
                c.connectTimeout = 10_000
                c.readTimeout = 10_000
                val o = json.parseToJsonElement(c.inputStream.bufferedReader().use { it.readText() }).jsonObject
                val apk = (o["assets"] as JsonArray).map { it.jsonObject }.firstOrNull { it["name"].text()?.endsWith(".apk") == true }
                (o["tag_name"].text() ?: "").removePrefix("v") to apk?.get("browser_download_url").text()
            }
        }
        val (version, url) = found.getOrElse {
            if (told) toast(tr("Impossible de vérifier : pas de réseau."), error = true)
            return
        }
        if (url != null && newer(version, now.me.version)) set { it.copy(ask = Ask.Release(version, url)) }
        else if (told) toast(tr("Tu as la dernière version."))
    }

    // --- Amis -------------------------------------------------------------------------------

    /** Donne ses consignes au facteur, qui relève mes demandes d'ami même sans serveur. */
    private fun postman(hurry: Boolean = false) {
        val a = now.account
        if (a.nickname.isBlank()) return
        tell("friends") {
            put("on", a.directCalls); put("name", a.nickname.trim()); put("rendezvous", a.rendezvous)
            put("wanted", json.encodeToJsonElement(a.invites.map { it.code }))
            put("pending", json.encodeToJsonElement(a.friends.filter { it.pending }.map { it.identity }))
            put("hurry", hurry)
        }
        openLounge()
    }

    private fun sameCode(identity: String, code: String) = codeOf(identity) == code

    /** Ajoute un ami par son code (`Pseudo#CODE`). Vrai si le code se lit. */
    fun addFriend(text: String): Boolean {
        val code = codeIn("#" + text.trim().substringAfterLast('#')) ?: return false
        val name = text.trim().substringBeforeLast('#', "").trim()
        val a = now.account
        if (code == now.me.code.replace("-", "")) {
            toast(tr("C'est ton propre code ami."), error = true)
            return true
        }
        val asked = a.asks.find { sameCode(it.identity, code) }
        val friend = a.friends.find { sameCode(it.identity, code) }
        when {
            asked != null -> answerAsk(asked, true)
            friend != null -> toast(tr("{} est déjà dans tes amis.", friend.name))
            else -> {
                patch {
                    keep("invites", a.invites.filter { it.code != code } + Invite(code, name))
                    keep("refused", a.refused.filter { !sameCode(it, code) })
                }
                toast(tr("On cherche {}. Ta demande part dès que son application est ouverte.", name.ifEmpty { "#$code" }))
            }
        }
        postman(hurry = true)
        return true
    }

    private fun found(e: JsonObject) {
        val a = now.account
        val code = e["code"].text() ?: return
        val identity = e["identity"].text() ?: return
        if (a.invites.none { it.code == code }) return
        val asked = a.asks.find { it.identity == identity }
        patch {
            keep("invites", a.invites.filter { it.code != code })
            if (asked == null && a.friends.none { it.identity == identity }) {
                keep("friends", a.friends + Friend(identity, e["name"].text() ?: "", pending = true, waiting = true))
            }
        }
        if (asked != null) answerAsk(asked, true)
    }

    private fun letter(e: JsonObject) {
        val a = now.account
        val identity = e["identity"].text() ?: return
        val name = e["name"].text() ?: ""
        val rendezvous = e["rendezvous"].text() ?: ""
        val friend = a.friends.find { it.identity == identity }
        when {
            friend != null -> {
                val accepted = friend.awaited
                saveFriends(a.friends.map {
                    if (it == friend) it.copy(name = name.ifEmpty { it.name }, rendezvous = rendezvous, pending = false, waiting = false)
                    else it
                })
                if (!e["answer"].flag()) tell("friend_reply") { put("identity", identity) }
                if (accepted) alertFriend("accepted", identity, name, tr("{} a accepté ta demande d'ami.", name))
            }
            e["answer"].flag() || identity in a.refused || a.asks.any { it.identity == identity } -> Unit
            else -> {
                patch { keep("asks", a.asks + FriendAsk(identity, name, rendezvous)) }
                alertFriend("request", identity, name, tr("{} veut t'ajouter en ami", name))
            }
        }
    }

    private fun alertFriend(kind: String, identity: String, name: String, text: String) {
        act(Effect.Alert(kind, identity, name, text))
        act(Effect.Play(kind))
        if (shell.visible) toast(text)
    }

    fun answerAsk(ask: FriendAsk, accept: Boolean) {
        bell.drop { it.kind == "request" && it.who == ask.identity }
        val a = now.account
        patch {
            keep("asks", a.asks.filter { it.identity != ask.identity })
            if (accept) keep("friends", a.friends + Friend(ask.identity, ask.name, rendezvous = ask.rendezvous, pending = true))
            else keep("refused", (a.refused + ask.identity).takeLast(200))
        }
        if (accept) toast(tr("{} fait maintenant partie de tes amis.", ask.name))
    }

    fun forgetInvite(invite: Invite) = patch { keep("invites", now.account.invites - invite) }

    fun askFriend(p: Person) {
        server { it.copy(sentRequests = it.sentRequests + p.id) }
        send("FriendRequest") { put("client", p.id); put("rendezvous", now.account.rendezvous) }
        toast(tr("Demande d'ami envoyée à {}.", p.nickname))
    }

    fun answerFriend(id: Long, accept: Boolean) {
        val p = now.server?.people?.get(id)
        server { it.copy(requests = it.requests - id) }
        bell.drop { it.kind == "request" && it.who == "$id" }
        send("FriendAnswer") {
            put("client", id); put("accept", accept); put("rendezvous", if (accept) now.account.rendezvous else "")
        }
        if (accept && p != null) befriend(p)
    }

    private fun befriend(p: Person) {
        val a = now.account
        val s = now.server ?: return
        val old = a.friends.find { it.identity == p.identity }
        val new = (old ?: Friend(p.identity)).copy(
            name = p.nickname, rendezvous = s.friendKeys[p.id]?.ifEmpty { null } ?: old?.rendezvous ?: "",
            lastServer = s.address, lastServerName = s.name, lastSeen = System.currentTimeMillis() / 1000,
            pending = false, waiting = false,
        )
        saveFriends(if (old == null) a.friends + new else a.friends.map { if (it == old) new else it })
        if (old == null) toast(tr("{} fait maintenant partie de tes amis.", p.nickname))
    }

    private fun seen(p: Person) {
        val s = now.server ?: return
        if (now.isCall(s.address)) return
        saveFriends(now.account.friends.map {
            if (it.identity != p.identity) it
            else it.copy(name = p.nickname, lastServer = s.address, lastServerName = s.name, lastSeen = System.currentTimeMillis() / 1000)
        })
    }

    fun unfriend(identity: String) = saveFriends(now.account.friends.filter { it.identity != identity })

    // --- Appels entre amis ------------------------------------------------------------------

    private var desk: JsonObject? = null
    private var closing: Job? = null

    /** Ouvre mon salon d'appel, ou le ferme : sans lui, personne ne peut m'appeler. */
    private fun openLounge(again: Boolean = false) {
        val a = now.account
        if (!now.ready || now.me.identity.isEmpty() || a.nickname.isBlank()) return
        val on = a.directCalls && (shell.visible || now.phase != Phase.Off || Local.prefs.value.reachable)
        val new = buildJsonObject {
            put("on", on); put("identity", now.me.identity); put("name", a.nickname.trim()); put("rendezvous", a.rendezvous)
            keep("friends", a.friends.map { Pal(it.identity, it.name, it.rendezvous, it.pending) })
        }
        if (new == desk && !again) return
        desk = new
        if (!on) set { it.copy(lounge = "") }
        tell("lounge", new)
    }

    /** L'app passe devant ou derrière, ou le choix de rester joignable change. */
    fun looking() {
        closing?.cancel()
        if (shell.visible) return openLounge()
        // Une bascule d'écran ou un aller-retour ne doit pas fermer le salon.
        closing = scope.launch {
            delay(45_000)
            openLounge()
        }
    }

    private fun loungeNews(e: JsonObject) {
        if (e["ready"].flag()) return set { it.copy(lounge = e["address"].text() ?: "") }
        set { it.copy(lounge = "") }
        scope.launch {
            delay(35_000)
            openLounge(again = true)
        }
    }

    /** Appelle un ami, ou l'invite dans l'appel où je suis. */
    fun call(identity: String) {
        val friend = now.account.friends.find { it.identity == identity } ?: return
        if (!now.account.directCalls) {
            return toast(tr("Les appels entre amis sont désactivés."), action = tr("Activer") to { patch { put("direct_calls", true) } })
        }
        scope.launch {
            openLounge()
            // À l'ouverture de l'app, le salon met un instant à s'ouvrir.
            if (now.lounge.isEmpty()) withTimeoutOrNull(8000) { state.first { it.lounge.isNotEmpty() } }
            val done = ask("call") { put("identity", identity) } as? JsonObject ?: return@launch
            if (done["allow"].flag()) send("Allow") { put("identity", identity) }
            val dialed = done.isNotEmpty() && (done["join"].text() == null || done["join"].text() == now.lounge)
            if (dialed) set { it.copy(dials = it.dials + (identity to false)) }
            done["join"].text()?.let(::enterCall)
            if (dialed && now.callSince != 0L) toast(tr("Invitation envoyée à {}…", friend.name))
        }
    }

    private fun enterCall(address: String) {
        val s = now
        ending?.cancel()
        val back = if (s.phase == Phase.Off || s.inCall) s.back
        else Back(s.address, s.server?.name ?: "", s.server?.let { it.channels[it.myChannel]?.name })
        connect(address)
        set { it.copy(back = back, caller = null) }
        shell.ringing(null)
    }

    /** Décroche. */
    fun answer() {
        if (now.caller == null) return
        scope.launch {
            val place = ask("answer").text()
            set { it.copy(caller = null) }
            shell.ringing(null)
            if (place != null) enterCall(place)
        }
    }

    fun refuse() {
        if (now.caller == null) return
        set { it.copy(caller = null) }
        shell.ringing(null)
        tell("refuse")
    }

    private fun callOver(missed: Boolean) {
        val c = now.caller ?: return
        set { it.copy(caller = null) }
        shell.ringing(null)
        if (!missed) return
        act(Effect.Play("missed"))
        val text = tr("Appel manqué de {}.", c.name)
        act(Effect.Alert("missed", "appel:${c.identity}", c.name, text))
        if (shell.visible) toast(text, action = tr("Rappeler") to { call(c.identity) })
    }

    private fun callNews(e: JsonObject) {
        val who = e["identity"].text() ?: return
        val name = e["name"].text() ?: ""
        when (e["what"].text()) {
            "rings" -> set { it.copy(dials = it.dials + (who to true)) }
            "slow" -> toast(tr("Une box bloque l'appel avec {}. Zogmate ouvre un passage, cela peut prendre 45 secondes…", name))
            else -> {
                set { it.copy(dials = it.dials - who) }
                val why = when (e["what"].text()) {
                    "refused" -> tr("{} ne peut pas répondre.", name)
                    "silent" -> tr("{} ne répond pas.", name)
                    else -> tr("Appel de {} impossible : {}", name, td(e["error"].text() ?: ""))
                }
                val waiting = now.inCall && now.dials.isEmpty() && (now.server?.people?.size ?: 0) < 2
                if (waiting) leave(why)
                toast(why, error = e["what"].text() == "failed", action = tr("Rappeler") to { call(who) })
            }
        }
    }

    /** Suit qui est là : l'appel commence quand on décroche, et finit quand tout le monde est parti. */
    private fun company() {
        val s = now.server ?: return
        val here = s.people.values.mapTo(HashSet()) { it.identity }
        set { it.copy(dials = it.dials.filterKeys { k -> k !in here }) }
        if (s.people.size > 1) {
            ending?.cancel()
            ending = null
            if (now.callSince == 0L) set { it.copy(callSince = System.currentTimeMillis()) }
        } else if (now.callSince != 0L && ending?.isActive != true && now.dials.isEmpty()) ending = scope.launch {
            // Une coupure de réseau se répare d'ordinaire en quelques secondes.
            delay(6000)
            if (now.inCall && now.dials.isEmpty()) leave(tr("Appel terminé."))
        }
    }

    fun lower(on: Boolean) = set { it.copy(lowered = on) }

    private fun delivered(identity: String) {
        val f = now.account.friends.find { it.identity == identity && it.pending } ?: return
        saveFriends(now.account.friends.map { if (it == f) it.copy(pending = false) else it })
        if (f.waiting) toast(tr("Ta demande d'ami est arrivée chez {}.", f.name))
    }

    // --- Formes du texte ----------------------------------------------------------------------

    /** Un message découpé pour l'affichage. Appelé hors du fil de l'écran. */
    fun blocks(text: String, names: List<String>): JsonElement =
        engine.call("blocks") { put("text", text); put("names", json.encodeToJsonElement(names)) }

    fun plainText(text: String): String = runCatching { engine.call("plain") { put("text", text) }.text() }.getOrNull() ?: text

    companion object {
        private val VOICE = setOf(
            "mode", "vad_db", "gate", "mic_gain", "denoise", "denoise_level", "denoise_auto", "bass", "treble", "duck", "duck_db", "low_cut", "clarity", "typing", "echo",
            "volume", "voice_volume", "even_voices", "sounds", "sound_volume", "notices", "sound_presence", "sound_messages", "sound_voice", "sound_speaker", "sound_set", "sound_choices",
            "quiet_deaf", "language",
        )
        private val POST = setOf("nickname", "direct_calls", "invites", "friends", "rendezvous")
    }
}

fun safeName(name: String) = name.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").trim('.', ' ').ifEmpty { "fichier" }.takeLast(120)

fun newer(a: String, b: String): Boolean {
    fun parts(v: String) = v.split('.').map { it.toIntOrNull() ?: 0 }
    val (x, y) = parts(a) to parts(b)
    for (i in 0 until maxOf(x.size, y.size)) (x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }).let { if (it != 0) return it > 0 }
    return false
}

private const val ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"

private fun coded(identity: String, digits: Int, length: Int): String {
    val hex = identity.filter { it.digitToIntOrNull(16) != null }.take(digits)
    val bits = hex.fold(0L) { n, c -> (n shl 4) or c.digitToInt(16).toLong() } shr (digits * 4 - length * 5)
    return (length - 1 downTo 0).joinToString("") { ALPHABET[((bits shr (it * 5)) and 31).toInt()].toString() }
}

/** Le code de quelqu'un ou d'un serveur (`names::code_of`). */
fun codeOf(identity: String) = coded(identity, 13, 10)
fun tagOf(identity: String) = coded(identity, 8, 5)

/** Un code tapé à la main : majuscules, et les lettres qu'on confond. */
fun codeIn(address: String): String? {
    val code = address.trim().substringAfterLast('#', "").trim().uppercase().filter { it != '-' && it != ' ' }
        .replace('O', '0').replace('I', '1').replace('L', '1').replace('U', 'V')
    return code.takeIf { it.length == 10 && it.all(ALPHABET::contains) }
}
