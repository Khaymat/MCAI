package com.mcai.nextopp.core

import kotlin.math.exp

/** Model probabilitas jadwal lawan berbasis exponential family atas perfect matching. */
object ScheduleModel {
    // Bobot hasil fit pada 9 match / 149 ronde (prototype/schedule_params.json, lambda=0.1)
    // Urutan bucket gap: 1, 2, 3, 4, 5, 6, 7, 8+, never
    val WEIGHTS = doubleArrayOf(
        -0.8354597594993826,
        -1.2726750490413798,
        -1.0095359053313868,
        -1.5498603450382753,
        0.22659338366150478,
        0.6837993143780704,
        1.1715034981719101,
        1.5662602200227858,
        1.0193746426761743,
    )

    fun edge(a: String, b: String): Pair<String, String> = if (a <= b) a to b else b to a

    fun bucketIndex(gap: Int?): Int = when {
        gap == null -> 8
        gap <= 7 -> gap - 1
        else -> 7
    }

    /** Peluang marginal lawan `me` untuk himpunan `aliveNow` berdasarkan riwayat `lastMet`. */
    fun marginals(
        me: String,
        aliveNow: Set<String>,
        lastMet: Map<Pair<String, String>, Int>,
        roundIndex: Int,
        weights: DoubleArray = WEIGHTS,
    ): LinkedHashMap<String, Double> {
        if (aliveNow.size < 2 || me !in aliveNow) return LinkedHashMap()
        val ps = aliveNow.toMutableList()
        if (ps.size % 2 == 1) ps.add(BYE)
        ps.sort()
        val n = ps.size
        val meIdx = ps.indexOf(me)

        // Precompute bobot tiap pasangan indeks (i, j)
        val pairW = Array(n) { DoubleArray(n) }
        for (i in 0 until n) for (j in i + 1 until n) {
            val e = edge(ps[i], ps[j])
            val prev = lastMet[e]
            val gap = if (prev == null) null else roundIndex - prev
            val w = weights[bucketIndex(gap)]
            pairW[i][j] = w
            pairW[j][i] = w
        }

        val logits = ArrayList<Double>()
        val meOpps = ArrayList<Int>()
        val full = (1 shl n) - 1

        fun enumerate(mask: Int, score: Double, meOpp: Int) {
            if (mask == 0) {
                logits.add(score)
                meOpps.add(meOpp)
                return
            }
            val a = Integer.numberOfTrailingZeros(mask)
            val withoutA = mask and (1 shl a).inv()
            var rest = withoutA
            while (rest != 0) {
                val b = Integer.numberOfTrailingZeros(rest)
                val bitB = 1 shl b
                rest = rest and bitB.inv()
                val nextOpp = when {
                    a == meIdx -> b
                    b == meIdx -> a
                    else -> meOpp
                }
                enumerate(withoutA and bitB.inv(), score + pairW[a][b], nextOpp)
            }
        }

        enumerate(full, 0.0, -1)
        val maxLogit = logits.maxOrNull() ?: return LinkedHashMap()
        val oppMass = DoubleArray(n)
        var total = 0.0
        for (k in logits.indices) {
            val p = exp(logits[k] - maxLogit)
            total += p
            oppMass[meOpps[k]] += p
        }
        val items = ArrayList<Pair<String, Double>>()
        for (i in 0 until n) {
            if (i != meIdx) items.add(ps[i] to (oppMass[i] / total))
        }
        items.sortByDescending { it.second }
        val res = LinkedHashMap<String, Double>()
        for ((name, prob) in items) res[name] = prob
        return res
    }
}
