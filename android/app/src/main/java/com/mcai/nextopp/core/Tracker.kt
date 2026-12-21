package com.mcai.nextopp.core

const val BYE = "BYE"

/**
 * Pelacak riwayat pertemuan antar pemain (bertahan lintas eliminasi dan siklus).
 * Peluang lawan berikutnya dihitung lewat ScheduleModel atas seluruh perfect matching.
 */
class Tracker(val me: String) {
    private val lastMet = HashMap<Pair<String, String>, Int>()
    var nRounds = 0
        private set

    private fun norm(name: String): String = if (name.startsWith("MIRROR")) BYE else name

    fun candidates(aliveNow: Set<String>): LinkedHashMap<String, Double> =
        ScheduleModel.marginals(me, aliveNow, lastMet, nRounds)

    fun peek(aliveNow: Set<String>): LinkedHashMap<String, Double> =
        ScheduleModel.marginals(me, aliveNow, lastMet, nRounds)

    /** pairs: daftar (a,b); nama berawalan "MIRROR" dianggap BYE dan "?" dilewati. */
    fun observe(pairs: List<Pair<String, String>>, aliveNow: Set<String>) {
        for ((a, b) in pairs) {
            if (a == "?" || b == "?") continue
            val na = norm(a)
            val nb = norm(b)
            if (na == nb) continue
            lastMet[ScheduleModel.edge(na, nb)] = nRounds
        }
        nRounds++
    }
}
