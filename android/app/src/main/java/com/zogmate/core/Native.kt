package com.zogmate.core

import java.nio.ByteBuffer

/** Ce que le cœur Rust appelle, depuis ses propres fils. */
interface Listener {
    fun onEvent(json: String)

    /** Ouvre le micro ou la sortie et rend sa fréquence, ou -1. */
    fun openAudio(input: Boolean, ticket: Long): Int
    fun closeAudio(input: Boolean, ticket: Long)
}

/** La porte vers `crates/zogmate-mobile`. Tout le reste passe par [Core]. */
object Native {
    external fun start(home: String, listener: Listener, context: android.content.Context): String
    external fun call(name: String, args: String): String
    external fun capture(ticket: Long, samples: ShortArray, count: Int)
    external fun play(ticket: Long, out: ShortArray, count: Int)
    external fun broke(ticket: Long)
    external fun picture(sharer: Long, camera: Boolean, seen: Long, out: ByteBuffer, size: IntArray): Long
    external fun screen(data: ByteBuffer, width: Int, height: Int, stride: Int)
    external fun camera(luma: ByteBuffer, blue: ByteBuffer, red: ByteBuffer, strides: IntArray, width: Int, height: Int, turn: Int)
    external fun blank()

    /** Le lieu à mettre derrière ma caméra, en RGBA, lignes serrées. */
    external fun backdrop(data: ByteBuffer, width: Int, height: Int)
}
