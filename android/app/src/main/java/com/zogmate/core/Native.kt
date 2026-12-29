package com.zogmate.core

/** Ce que le cœur Rust appelle, depuis ses propres fils. */
interface Listener {
    fun onEvent(json: String)

    /** Ouvre le micro ou la sortie et rend sa fréquence, ou -1. */
    fun openAudio(input: Boolean, ticket: Long): Int
    fun closeAudio(input: Boolean, ticket: Long)
}

/** La porte vers `crates/zogmate-mobile`. Tout le reste passe par [Core]. */
object Native {
    external fun start(home: String, listener: Listener): String
    external fun call(name: String, args: String): String
    external fun capture(ticket: Long, samples: ShortArray, count: Int)
    external fun play(ticket: Long, out: ShortArray, count: Int)
    external fun broke(ticket: Long)
}
