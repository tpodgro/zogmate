package com.zogmate

import com.zogmate.app.Shell
import com.zogmate.app.Store
import com.zogmate.core.Engine
import com.zogmate.core.json
import com.zogmate.model.text
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import java.io.File
import java.util.Collections

/** Un cœur de théâtre : il retient ce qu'on lui demande et répond toujours. */
class FakeEngine(account: String = "{}") : Engine {
    val asked: MutableList<Pair<String, JsonElement>> = Collections.synchronizedList(mutableListOf())
    var doc = json.parseToJsonElement(account).jsonObject
    private var link = 0
    var mic = """{"level":-30.0,"open":true,"part":0.4}"""

    override fun call(name: String, args: JsonElement): JsonElement {
        asked += name to args
        return when (name) {
            "identity" -> buildJsonObject {
                put("tag", "7QK2M"); put("code", "7QK2M9XTB4"); put("identity", ME); put("version", "0.33.0")
            }
            "account", "claim" -> doc
            "patch" -> JsonObject(doc + args.jsonObject).also { doc = it }
            "offer" -> JsonPrimitive("D93Q5-C27G1-Q3MJD-C251T")
            "connect" -> JsonPrimitive(++link)
            "call" -> buildJsonObject { put("join", LOUNGE) }
            "answer" -> JsonPrimitive("appel:aa11@10.0.0.2:9986")
            "expand", "plain" -> args.jsonObject["text"] ?: JsonNull
            "blocks" -> buildJsonArray { addJsonObject { put("kind", "text"); put("text", args.jsonObject["text"].text()) } }
            "mic_read" -> json.parseToJsonElement(mic)
            "clip_open" -> JsonPrimitive(74.5)
            "sparks_catalogue" -> CATALOGUE
            // Tout ce que portent les gens de ces essais est prouvé, sauf pour moi.
            "sparks_check" -> json.parseToJsonElement("""{"identity":"x","all":${args.jsonObject["body"].text() != "moi"},"items":[[3,5]],"since":20300}""")
            else -> JsonNull
        }
    }

    /** Une mire : un dégradé, et une webcam plus petite. */
    override fun picture(sharer: Long, camera: Boolean, seen: Long, out: java.nio.ByteBuffer, size: IntArray): Long {
        if (seen == 1L) return -1
        size[0] = if (camera) 320 else 1280
        size[1] = if (camera) 240 else 720
        if (out.capacity() < size[0] * size[1] * 4) return 0
        for (y in 0 until size[1]) for (x in 0 until size[0]) {
            val i = (y * size[0] + x) * 4
            out.put(i, (x * 255 / size[0]).toByte()).put(i + 1, (y * 200 / size[1]).toByte()).put(i + 2, if (camera) 40 else 120).put(i + 3, -1)
        }
        return 1
    }

    fun sent(kind: String) = synchronized(asked) { asked.filter { it.first == "send" }.mapNotNull { (it.second as? JsonObject)?.get(kind) } }

    companion object {
        private val CATALOGUE = json.parseToJsonElement(FakeEngine::class.java.getResource("/boutique.json")!!.readText())
        const val LOUNGE = "127.0.0.1:9986"
        const val ME = "7a1b2c3d4e5f60718293a4b5c6d7e8f9"
    }
}

fun store(engine: Engine, shell: Shell = object : Shell {}) = Store(engine, shell, File(System.getProperty("java.io.tmpdir"), "zog"))

fun Store.says(message: String) = handle(json.parseToJsonElement("""{"on":"server","msg":$message}""").jsonObject)

fun id(n: Int) = "%032x".format(n * 7919L * 104729L)

val PEOPLE = listOf("Thomas" to 1, "Léa" to 1, "Max" to 1, "Nour" to 1, "Zoé" to 2, "Sacha" to 2, "Inès" to 5)

/** Un serveur animé, pour voir les écrans pleins. */
fun Store.party() {
    connect("Les-Copains#K7QF2M9XTB")
    val clients = PEOPLE.mapIndexed { i, (name, channel) ->
        val identity = if (i == 0) FakeEngine.ME else id(i)
        """{"id":${i + 1},"nickname":"$name","channel":$channel,"muted":${i == 2},"deafened":${i == 3},"role":"${if (i == 0) "Admin" else if (i == 1) "Moderator" else "Member"}","sharing":${i == 4},"identity":"$identity"}"""
    }
    says(
        """{"Welcome":{"protocol":49,"your_id":1,"server_name":"Les Copains","motd":"Soirée jeux vendredi à 21 h !","rules":"","channels":[
        {"id":1,"parent":null,"name":"Salon","topic":"On papote","permanent":true,"has_password":false,"max_clients":null,"position":1},
        {"id":2,"parent":null,"name":"Partie en cours","topic":"","permanent":true,"has_password":false,"max_clients":5,"position":2},
        {"id":3,"parent":null,"name":"idées","topic":"Tout ce qui passe par la tête","permanent":true,"has_password":false,"max_clients":null,"position":3},
        {"id":4,"parent":null,"name":"Bureau","topic":"","permanent":true,"has_password":true,"max_clients":null,"position":4},
        {"id":5,"parent":2,"name":"Équipe bleue","topic":"","permanent":true,"has_password":false,"max_clients":null,"position":1}],
        "clients":[${clients.joinToString()}],"permissions":{"upload":true,"screen_share":true,"create_channels":true,"poke":true,"move_users":true,"kick":true,"ban":true,"delete_messages":true,"max_file_bytes":104857600,"manage_channels":true,"global_chat":true,"kick_power":100,"ban_power":100,"move_power":100,"max_ban_hours":0},
        "roles":[{"name":"Membre","color":10856368,"protection":0},{"name":"Modérateur","color":7189412,"protection":50},{"name":"Administrateur","color":15904843,"protection":100}],"icon":null}}""",
    )
    says("""{"Extras":{"tag":"K7QF2","banner":null,"channels":[{"id":3,"text_only":true,"banner":null}]}}""")
    says("""{"Skins":[["${id(1)}",[0,0,3,0,0,0,0,0,0,0]],["${id(2)}",[0,0,0,4,0,0,0,0,0,0]],["${id(6)}",[0,0,0,0,0,2,0,0,2,0]]]}""")
    val proofs = (1..6).joinToString { """{"identity":"${id(it)}","body":"tout","signature":"s"}""" }
    says("""{"Receipts":[$proofs]}""")
    says("\"Described\"")
    val at = 1767000000L
    var n = 10
    fun say(from: Int, text: String, target: String = """{"Channel":1}""", ago: Long = 0, file: String = "null") {
        val (name, _) = PEOPLE[from - 1]
        says("""{"Chat":{"id":${++n},"time":${at + n * 40 - ago},"from":$from,"from_name":"$name","from_identity":"${if (from == 1) FakeEngine.ME else id(from - 1)}","target":$target,"text":${JsonPrimitive(text)},"file":$file}}""")
    }
    say(2, "Salut tout le monde")
    say(2, "Vous êtes chauds pour ce soir ?")
    say(3, "Toujours ! Je finis de manger et j'arrive.")
    say(1, "Je lance la partie dans dix minutes, le temps que tout le monde s'installe et que Nour retrouve son casque.")
    say(4, "👍")
    say(2, "Voilà la carte", file = """{"id":"abc","name":"carte-du-monde.pdf","size":2400000,"mime":"application/pdf"}""")
    says("""{"Reactions":{"id":13,"reactions":[{"emoji":"🔥","by":["${FakeEngine.ME}","x"],"names":["Thomas","Léa"]},{"emoji":"😂","by":["y"],"names":["Max"]}]}}""")
    say(5, "On joue à quoi ?")
    says("""{"Cards":[[17,{"body":{"Poll":{"question":"Ce soir ?","answers":["Skull","Petits chevaux","Loup-garou"],"multiple":false,"duration":86400}},"ends":0,"votes":[{"by":["a","b"],"names":["Léa","Max"]},{"by":["c"],"names":["Nour"]},{"by":[],"names":[]}]}]]}""")
    say(2, "Coucou, tu as deux minutes ?", target = """{"Client":1}""")
    say(6, "Bonsoir à tous", target = "\"Server\"")
    says("""{"Activity":{"channel":3}}""")
}
