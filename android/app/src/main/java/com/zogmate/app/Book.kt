package com.zogmate.app

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Log
import com.zogmate.core.json
import com.zogmate.model.Dm
import com.zogmate.model.FileInfo
import com.zogmate.model.Kept
import com.zogmate.model.Line
import com.zogmate.model.Mark
import com.zogmate.model.Message
import com.zogmate.model.Person
import com.zogmate.model.Server
import com.zogmate.model.Target
import com.zogmate.model.absentKey
import kotlinx.serialization.Serializable
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.Executors
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/** Durées proposées, en jours (0 : rien n'est gardé). */
val KEEP_CHOICES = listOf(0, 1, 7, 30, 365)
private const val MAX_SAVED = 2000
private const val MAX_FORGET = 200
private const val MAX_DAYS = 365
private const val DAY = 86_400L

/** Au-delà, une image gardée est réduite. */
private const val WHOLE_DAYS = 30
private const val LIGHT = 64 * 1024

@Serializable
data class Saved(
    val id: Long, val time: Long, val mine: Boolean, val name: String, val text: String,
    val file: FileInfo? = null, val sensitive: Boolean = false, val edited: Boolean = false,
)

/** Une conversation gardée, telle qu'elle est écrite dans le coffre. */
@Serializable
data class Record(
    val tag: String, val identity: String, val name: String = "",
    /** Ce que j'ai choisi, et ce que l'autre a annoncé en dernier, en jours. */
    val mine: Int = 0, val theirs: Int = 0,
    /** Quand j'ai choisi ma durée, en secondes. Zéro : jamais, ou avant la 0.48. */
    val chosen: Long = 0,
    val closed: Boolean = false,
    /** Mes messages supprimés et leur date : l'autre les retire aussi, même absent à ce moment-là. */
    val forget: List<Pair<Long, Long>> = emptyList(),
    val lines: List<Saved> = emptyList(),
) {
    val days get() = agreed(mine, theirs)
    /** Mon choix et sa date, si j'en ai fait un ici. Sans date, il passe pour plus ancien que tous les autres. */
    val choice get() = if (chosen > 0 || mine > 0) listOf(maxOf(chosen, 1), mine.toLong()) else null
    fun expired(now: Long) = copy(lines = lines.filter { !late(it.time, days, now) }, forget = forget.filter { !late(it.second, MAX_DAYS, now) })
    val images get() = lines.filter { it.file?.isImage == true }
}

/** Le même choix de durée sur tous mes appareils : la date du choix, puis les jours. */
typealias Choices = Map<String, List<Long>>
private const val MAX_CHOICES = 200

/** Ne nomme ni le serveur ni la personne. */
fun choiceKey(tag: String, identity: String) =
    MessageDigest.getInstance("SHA-256").digest("$tag\n$identity".toByteArray()).joinToString("") { "%02x".format(it) }.take(20)

private val LATEST = compareBy<List<Long>?>({ it?.getOrNull(0) ?: 0L }, { it?.getOrNull(1) ?: 0L })

/** Les choix de deux appareils : le plus récent l'emporte. À égalité, le plus long, qui n'efface rien. */
fun Choices.merged(others: Choices): Choices {
    val all = (keys + others.keys).associateWith { maxOf(this[it], others[it], LATEST)!! }
    return if (all.size <= MAX_CHOICES) all else all.entries.sortedWith { a, b -> LATEST.compare(b.value, a.value) }.take(MAX_CHOICES).associate { it.key to it.value }
}

private fun agreed(mine: Int, theirs: Int) = minOf(mine, theirs, MAX_DAYS)
private fun late(time: Long, days: Int, now: Long) = time + days * DAY <= now

/** La clé du coffre, elle-même sous clé. */
interface Lock {
    fun seal(key: ByteArray): ByteArray

    /** Rien si cette clé ne s'ouvrira plus jamais. */
    fun open(sealed: ByteArray): ByteArray?
}

/** Le coffre matériel d'Android : la clé qui ferme la nôtre n'en sort pas. */
object PhoneLock : Lock {
    private const val NAME = "zogmate-prives"

    private fun key(make: Boolean): SecretKey? {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(NAME, null) as? SecretKey)?.let { return it }
        if (!make) return null
        val spec = KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    // Un seul à la fois : deux clés créées ensemble, et la seconde invalide la première.
    @Synchronized
    override fun seal(key: ByteArray): ByteArray {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        try {
            c.init(Cipher.ENCRYPT_MODE, key(true))
        } catch (_: KeyPermanentlyInvalidatedException) {
            // Le téléphone a condamné la clé : une neuve la remplace.
            KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(NAME)
            c.init(Cipher.ENCRYPT_MODE, key(true))
        }
        return c.iv + c.doFinal(key)
    }

    @Synchronized
    override fun open(sealed: ByteArray): ByteArray? {
        val key = key(false) ?: return null
        return try {
            Cipher.getInstance("AES/GCM/NoPadding").run {
                init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, 12))
                doFinal(sealed, 12, sealed.size - 12)
            }
        } catch (_: javax.crypto.AEADBadTagException) {
            null
        } catch (_: KeyPermanentlyInvalidatedException) {
            null
        }
    }
}

/** Un dossier où rien n'est écrit en clair. */
class Vault(private val dir: File, lock: Lock) {
    private val images = File(dir, "images").apply { mkdirs() }
    private val key: SecretKeySpec
    private val random = SecureRandom()

    init {
        val file = File(dir, "cle")
        var bytes = if (file.exists()) lock.open(file.readBytes()) else null
        if (bytes == null) {
            // Un nouveau téléphone n'a pas la clé de l'ancien : ce qui est là ne se lira plus.
            dir.listFiles { f -> f.extension == "zog" }?.forEach { it.delete() }
            images.listFiles()?.forEach { it.delete() }
            bytes = ByteArray(32).also(random::nextBytes)
            place(file, lock.seal(bytes))
        }
        key = SecretKeySpec(bytes, "AES")
    }

    private fun place(file: File, bytes: ByteArray) {
        val draft = File(file.path + ".tmp")
        draft.writeBytes(bytes)
        if (!draft.renameTo(file)) throw IOException("${file.name} : écriture impossible")
    }

    private fun write(file: File, bytes: ByteArray) {
        val iv = ByteArray(12).also(random::nextBytes)
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(128, iv)) }
        place(file, iv + c.doFinal(bytes))
    }

    private fun read(file: File): ByteArray {
        val all = file.readBytes()
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, all, 0, 12)) }
        return c.doFinal(all, 12, all.size - 12)
    }

    private fun path(r: Record): File {
        val name = MessageDigest.getInstance("SHA-256").digest("${r.tag}\n${r.identity}".toByteArray())
        return File(dir, name.joinToString("") { "%02x".format(it) } + ".zog")
    }

    fun write(r: Record) = write(path(r), json.encodeToString(Record.serializer(), r).toByteArray())

    /** Les conversations gardées, et si toutes ont pu être lues. */
    fun all(): Pair<List<Record>, Boolean> {
        val files = dir.listFiles { f -> f.extension == "zog" }.orEmpty()
        val read = files.mapNotNull { f -> runCatching { json.decodeFromString(Record.serializer(), read(f).decodeToString()) }.getOrNull() }
        return read to (read.size == files.size)
    }

    private fun whole(id: String) = File(images, "$id.img")
    private fun small(id: String) = File(images, "$id.mini")
    fun hasImage(id: String) = valid(id) && (whole(id).exists() || small(id).exists())
    fun putImage(id: String, bytes: ByteArray) { if (valid(id)) write(whole(id), bytes) }
    fun image(id: String): ByteArray = read(whole(id).takeIf { it.exists() } ?: small(id))
    fun dropImage(id: String) { if (valid(id)) { whole(id).delete(); small(id).delete() } }

    fun reduce(id: String) {
        val file = whole(id)
        if (!valid(id) || file.length() <= LIGHT) return
        val bytes = read(file)
        val light = shrink(bytes)?.takeIf { it.size < bytes.size } ?: bytes
        write(small(id), light)
        file.delete()
    }

    /** Efface les images dont plus aucun message ne parle. */
    fun sweep(known: Set<String>) = images.listFiles()?.filter { it.nameWithoutExtension !in known }?.forEach { it.delete() }

    private fun valid(id: String) = id.length == 32 && id.all { it in '0'..'9' || it in 'a'..'f' }

    private fun shrink(bytes: ByteArray): ByteArray? {
        val box = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, box)
        val side = maxOf(box.outWidth, box.outHeight)
        if (side <= 0) return null
        val opts = BitmapFactory.Options().apply { inSampleSize = Integer.highestOneBit(maxOf(1, side / 480)) }
        val near = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts) ?: return null
        val k = 480f / maxOf(near.width, near.height)
        val fit = if (k >= 1) near else Bitmap.createScaledBitmap(near, maxOf(1, (near.width * k).toInt()), maxOf(1, (near.height * k).toInt()), true)
        val out = ByteArrayOutputStream()
        fit.compress(if (fit.hasAlpha()) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 80, out)
        return out.toByteArray()
    }
}

/**
 * Les messages privés gardés sur ce téléphone, le temps convenu à deux.
 *
 * Rien n'est gardé tant que les deux ne l'ont pas choisi, et la durée la plus
 * courte l'emporte. Le serveur transmet ce choix et n'en retient rien.
 */
class Book(private val clock: () -> Long = { System.currentTimeMillis() / 1000 }) {
    private var vault: Vault? = null
    private var records = mapOf<Pair<String, String>, Record>()
    private var tag = ""

    /** Ce que chacun a annoncé depuis que je suis là : sans annonce, rien de nouveau n'est gardé. */
    private val live = mutableMapOf<Long, Int>()
    private val hand = Executors.newSingleThreadExecutor { Thread(it, "coffre").apply { isDaemon = true } }

    val on get() = tag.isNotEmpty() && vault != null
    val place get() = tag

    /** Au lancement, loin du fil de l'écran. `clear` : où une image a pu être reçue en clair. */
    fun load(dir: File, lock: Lock, clear: (FileInfo) -> File) {
        val v = try {
            Vault(dir, lock)
        } catch (e: Exception) {
            // Sans coffre, rien n'est gardé : jamais en clair.
            Log.e("Zogmate", "messages privés gardés inaccessibles", e)
            return
        }
        val (all, whole) = v.all()
        val now = clock()
        val fresh = all.map { r -> r.expired(now).also { if (it != r) v.write(it) } }
        for (l in all.flatMap { it.images }) clear(l.file!!).delete()
        // Une fiche illisible parle peut-être de ces images : on n'y touche pas.
        if (whole) v.sweep(fresh.flatMap { r -> r.images.map { it.file!!.id } }.toSet())
        records = fresh.associateBy { it.tag to it.identity }
        vault = v
        tend()
    }

    /** Attend que tout soit écrit (essais). */
    fun settle() = hand.submit {}.get()

    private fun later(work: (Vault) -> Unit) {
        val v = vault ?: return
        hand.execute { runCatching { work(v) }.onFailure { Log.e("Zogmate", "coffre", it) } }
    }

    /** Réduit les images de plus d'un mois. */
    private fun tend() {
        val old = records.values.flatMap { it.images }.filter { late(it.time, WHOLE_DAYS, clock()) }.map { it.file!!.id }
        if (old.isNotEmpty()) later { v -> old.forEach(v::reduce) }
    }

    private fun of(identity: String) = records[tag to identity]

    private fun put(r: Record): Set<Long> {
        val key = r.tag to r.identity
        val old = records[key]
        records = records + (key to r)
        val left = r.lines.mapTo(HashSet()) { it.id }
        val gone = old?.lines.orEmpty().filter { it.id !in left }
        later { v ->
            v.write(r)
            gone.forEach { l -> l.file?.let { v.dropImage(it.id) } }
        }
        return gone.mapTo(HashSet()) { it.id }
    }

    fun enter(tag: String) {
        this.tag = tag
        live.clear()
    }

    fun kept(): Map<String, Kept> = if (!on) emptyMap() else records.values.filter { it.tag == tag }.associate { it.identity to Kept(it.mine, it.theirs) }

    private fun holds(file: String) = records.values.any { r -> r.images.any { it.file!!.id == file } }

    /** Cette image vient d'arriver : si son message est gardé, elle entre au coffre. */
    fun shelve(id: String, file: File) {
        if (holds(id)) later { v -> if (!v.hasImage(id)) v.putImage(id, file.readBytes()) }
    }

    fun image(id: String): ByteArray? = vault?.takeIf { holds(id) && it.hasImage(id) }?.let { v -> runCatching { v.image(id) }.getOrNull() }

    /** Images de messages gardés que le serveur doit encore avoir. */
    fun missing(): List<FileInfo> {
        val v = vault ?: return emptyList()
        return records.values.filter { it.tag == tag }.flatMap { it.images }
            .filter { !late(it.time, WHOLE_DAYS, clock()) && !v.hasImage(it.file!!.id) }.map { it.file!! }
    }

    /** Garde un message qui vient d'arriver, si on en est convenus. Un éphémère ne l'est jamais. */
    fun save(other: Long, identity: String, mine: Boolean, m: Message, mark: Mark?): Boolean {
        val r = of(identity) ?: return false
        if (!on || (mark?.until ?: 0) > 0 || agreed(r.mine, live[other] ?: 0) == 0 || r.lines.any { it.id == m.id }) return false
        put(r.copy(lines = (r.lines + Saved(m.id, m.time, mine, m.fromName, m.text, m.file, mark?.sensitive == true)).takeLast(MAX_SAVED)))
        return true
    }

    fun remove(id: Long) = records.values.filter { r -> r.lines.any { it.id == id } }.forEach { r -> put(r.copy(lines = r.lines.filter { it.id != id })) }

    fun edit(id: Long, text: String) = records.values.filter { r -> r.lines.any { it.id == id } }.forEach { r ->
        put(r.copy(lines = r.lines.map { if (it.id == id) it.copy(text = text, edited = true) else it }))
    }

    fun close(identity: String, closed: Boolean) {
        val r = of(identity) ?: return
        if (r.closed != closed) put(r.copy(closed = closed))
    }

    fun left(id: Long) = live.remove(id)

    /**
     * Ce que je dis à cette personne, si j'ai choisi une durée : elle, et ce qu'elle doit oublier. Sans choix, je me
     * tais : annoncer « 0 jour » effacerait chez elle ce qu'elle garde d'accord avec un autre de mes appareils.
     */
    fun announce(identity: String): Pair<Int, List<Long>>? = of(identity)?.takeIf { on && it.choice != null }?.let { r -> r.mine to r.forget.takeLast(MAX_FORGET).map { it.first } }

    /** Une annonce est arrivée. Rend la durée d'avant, et les messages à retirer. */
    fun heard(p: Person, days: Int, forget: Set<Long>): Pair<Int, Set<Long>> {
        live[p.id] = days
        val r = of(p.identity) ?: Record(tag, p.identity)
        // On ne retire que les siens : personne n'efface mes messages.
        val next = r.copy(name = p.nickname, theirs = days, lines = r.lines.filter { it.mine || it.id !in forget }).expired(clock())
        return r.theirs to put(next)
    }

    fun choose(identity: String, name: String, days: Int): Set<Long> =
        put((of(identity) ?: Record(tag, identity)).copy(name = name, mine = days, chosen = clock()).expired(clock()))

    /** Reprend ici un choix plus récent, fait sur un autre de mes appareils. Rend les messages à retirer, ou rien si rien ne change. */
    fun follow(identity: String, name: String, choices: Choices): Set<Long>? {
        if (!on || identity.isEmpty()) return null
        val choice = choices[choiceKey(tag, identity)]?.takeIf { it.size == 2 } ?: return null
        val known = of(identity)
        if (LATEST.compare(known?.choice, choice) >= 0) return null
        val days = choice[1].coerceIn(0, MAX_DAYS.toLong()).toInt()
        return put((known ?: Record(tag, identity)).copy(name = name, mine = days, chosen = choice[0]).expired(clock()))
    }

    /** Les choix faits ici, pour mes autres appareils. */
    fun choices(): Choices = records.values.mapNotNull { r -> r.choice?.let { choiceKey(r.tag, r.identity) to it } }.toMap()

    /** Ceux dont je garde quelque chose ici, et leur nom. */
    fun people(): Map<String, String> = if (!on) emptyMap() else records.values.filter { it.tag == tag }.associate { it.identity to it.name }

    /** Combien de messages partiraient si je choisissais cette durée. */
    fun wouldErase(identity: String, days: Int): Int = of(identity)?.let { r -> r.lines.count { late(it.time, agreed(days, r.theirs), clock()) } } ?: 0

    /** Supprime un de mes messages gardés. Rend l'autre personne, ou rien s'il n'est pas gardé. */
    fun delete(id: Long): String? {
        val r = records.values.find { it.tag == tag && it.lines.any { l -> l.id == id && l.mine } } ?: return null
        val line = r.lines.first { it.id == id }
        put(r.copy(lines = r.lines - line, forget = r.forget + (id to line.time)))
        return r.identity
    }

    /** Une fois par minute : ce qui a fait son temps s'efface. */
    fun tick(): Set<Long> {
        val now = clock()
        return records.values.filter { it.expired(now) != it }.flatMapTo(HashSet()) { put(it.expired(now)) }
    }

    /** Conversations à rouvrir en arrivant. */
    fun opened(): List<String> = if (!on) emptyList() else records.values.filter { it.tag == tag && !it.closed && it.lines.isNotEmpty() }.sortedBy { it.name }.map { it.identity }

    /** Remet dans sa conversation ce qui en est gardé ; ce qui est déjà affiché reste à sa place. */
    fun restore(s: Server, identity: String): Server {
        val r = of(identity)?.takeIf { on && it.lines.isNotEmpty() } ?: return s
        val there = s.people.values.find { it.identity == identity && it.id != s.me }
        val old = s.dms.find { it.identity == identity }
        val dm = old ?: Dm(there?.let { "d${it.id}" } ?: absentKey(identity), there?.nickname ?: r.name, identity)
        val other = dm.key.drop(1).toLong()
        val shown = s.chats[dm.key].orEmpty()
        val known = shown.mapNotNullTo(HashSet()) { it.message?.id }
        val back = r.lines.filter { it.id !in known }
        val lines = back.map { l ->
            val m = Message(
                l.id, l.time, if (l.mine) s.me else other, l.name, if (l.mine) s.identity else identity,
                Target.Client(if (l.mine) other else s.me), l.text, l.file,
            )
            Line(l.id, m)
        }
        return s.copy(
            dms = if (old == null) s.dms + dm else s.dms, chats = s.chats + (dm.key to lines + shown),
            marks = s.marks + back.filter { it.sensitive }.associate { it.id to Mark(0, true) },
            edited = s.edited + back.filter { it.edited }.map { it.id },
        )
    }
}
