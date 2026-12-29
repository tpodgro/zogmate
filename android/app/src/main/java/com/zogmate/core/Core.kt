package com.zogmate.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.contentOrNull

val json = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    explicitNulls = false
    coerceInputValues = true
}

class CoreException(message: String) : Exception(message)

/** Le cœur, vu de l'application. Remplaçable dans les essais. */
interface Engine {
    fun call(name: String, args: JsonElement = JsonObject(emptyMap())): JsonElement
}

object Core : Engine {
    fun start(home: String, listener: Listener) {
        System.loadLibrary("zogmate_mobile")
        open(Native.start(home, listener))
    }

    override fun call(name: String, args: JsonElement): JsonElement =
        open(Native.call(name, args.toString()))

    private fun open(answer: String): JsonElement {
        val all = json.parseToJsonElement(answer).jsonObject
        all["error"]?.let { throw CoreException(it.jsonPrimitive.contentOrNull ?: "erreur") }
        return all["ok"] ?: JsonNull
    }
}

inline fun Engine.call(name: String, args: JsonObjectBuilder.() -> Unit): JsonElement =
    call(name, buildJsonObject(args))

/** Pour ce qui attend le réseau ou le disque. */
suspend fun Engine.wait(name: String, args: JsonElement = JsonObject(emptyMap())): JsonElement =
    withContext(Dispatchers.IO) { call(name, args) }
