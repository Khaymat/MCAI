package com.mcai.nextopp.core

import kotlin.math.abs

/** Fitur satu detik. */
class Feat(
    val t: Int,
    val br: Array<IntArray>,
    val glyph: Array<FloatArray?>,
    val gmax: IntArray,
    val khay: BooleanArray,
    val yellowScore: IntArray,
    val mirror: IntArray,
    val barx: IntArray,       // negatif bila baris tanpa bar HP (mati / salinan Mirror)
    val monster: Boolean,
)

/** Ronde PvP yang sudah selesai terbaca. */
class RoundEvent(
    val index: Int,
    val t0: Int,
    val pairs: List<Pair<String, String>>,
    val alive: Set<String>,
    val candidates: Map<String, Double>,   // prediksi SEBELUM ronde ini (dari ronde-ronde sebelumnya)
    val actual: String?,                   // lawan Khay (BYE = Mirror), null bila Khay tak ada di daftar
    val rank: Int,                         // 0 bila tak ada di kandidat
)

enum class Phase { WAIT_LOBBY, ACTIVE, MONSTER, DUEL, OVER }

class Status(
    val phase: Phase,
    val t: Int,
    val round: Int,                              // jumlah ronde PvP yang sudah terbaca
    val opponentNow: String?,                    // saat duel: lawan sekarang (BYE = Mirror)
    val next: List<Pair<String, Double>>,        // prediksi lawan berikutnya
    val alive: Int,
    val glyphs: Map<String, FloatArray>,         // gambar nama tiap pemain (34x160) untuk ditampilkan
    val diag: String = "",
)

class Engine(
    val me: String = "Khay",
    private val gmaxHi: Int = 210,
    private val stableMin: Double = 0.72,
) {
    companion object {
        const val GREEN_MID_MIN = 40
        const val GREEN_ROW_MAX = 40
        const val MIN_RUN = 5
        const val MAX_GAP = 3
        const val NAME_MATCH_MIN = 0.45
        const val MIRROR_PURPLE_MIN = 150
        const val ALIVE_SCORE_MIN = 0.3
        private const val HIST = 4
    }

    private val hist = ArrayDeque<Feat>()
    private var tm: List<Vision.Tmpl>? = null
    private var kslot = -1
    private var names: List<String> = emptyList()
    private var tracker = Tracker(me)
    private var alive: Set<String> = emptySet()
    private val aliveByT = ArrayDeque<Pair<Int, Set<String>>>()
    val events = ArrayList<RoundEvent>()
    private var missedMeRuns = 0
    private var diag = "Cari bar HP..."
    var over = false
        private set
    var monsterNow = false
        private set
    private var monStreak = 0
    private var monGap = 0

    // run PvP sementara
    private class Rec(val t: Int, val nPairs: Int, val key: List<List<String>>)
    private var runStart = -1
    private var runLastTrue = -1
    private val runRecs = ArrayList<Rec>()
    private var lastStatusOpp: String? = null

    // ---------- ekstraksi fitur satu frame ----------
    fun extract(f: Frame, t: Int): Feat {
        val br = Vision.bracketFeatures(f)
        val (xr, _) = Vision.layoutRights(f)
        val glyph = arrayOfNulls<FloatArray>(8)
        val gmax = IntArray(8)
        val khay = BooleanArray(8)
        val yellowScore = IntArray(8)
        val mirror = IntArray(8)
        val barx = IntArray(8)
        for (i in 0 until 8) {
            val nr = Vision.readName(f, i, xr[i])
            glyph[i] = nr.glyph; gmax[i] = nr.gmax; khay[i] = nr.khay; yellowScore[i] = nr.yellowScore
            mirror[i] = Vision.mirrorPurple(f, i, xr[i])
            barx[i] = if (Vision.barAlive(f, i, xr[i])) xr[i] else -xr[i]
        }
        return Feat(t, br, glyph, gmax, khay, yellowScore, mirror, barx, TopPanel.isMonsterRound(f))
    }

    // ---------- pendaftaran 8 nama di lobi ----------
    private fun sum(a: FloatArray?): Double = a?.sumOf { abs(it.toDouble()) } ?: 0.0

    private fun dominantKhaySlot(ft: Feat): Int? {
        val order = (0 until 8).sortedByDescending { ft.yellowScore[it] }
        val bestI = order[0]
        val bestY = ft.yellowScore[bestI]
        val secondY = ft.yellowScore[order[1]]
        if (bestY >= 40 && bestY * 100 >= secondY * 135) return bestI
        val flagged = (0 until 8).filter { ft.khay[it] }
        return if (flagged.size == 1) flagged[0] else null
    }

    private fun tryRegister(): Boolean {
        if (hist.size < HIST) return false
        val s = hist[0]
        val ks = dominantKhaySlot(s) ?: run { diag = "Cek nama lobi..."; return false }
        if (!(s.gmax.all { it >= 175 } && s.gmax.count { it >= minOf(gmaxHi, 210) } >= 6 &&
                (0 until 8).all { sum(s.glyph[it]) > 5 })) {
            diag = "Tahan daftar lobi..."
            return false
        }
        val g = Array(8) { s.glyph[it]!! }
        val tmpls = g.map { Vision.Tmpl(it) }
        for (d in intArrayOf(2, 3)) {
            val o = hist[d]
            for (i in 0 until 8) {
                val og = o.glyph[i] ?: return false
                if (Vision.similarity(og, tmpls[i]) <= stableMin) return false
            }
        }
        var maxS = 0.0
        for (i in 0 until 8) for (j in 0 until 8) if (i != j) maxS = maxOf(maxS, Vision.similarity(g[i], tmpls[j]))
        if (maxS >= 0.75) { diag = "Nama terlalu mirip"; return false }
        tm = tmpls
        kslot = ks
        names = List(8) { if (it == kslot) me else "P$it" }
        alive = names.toSet()
        diag = ""
        return true
    }

    // ---------- pencocokan baris -> template ----------
    class Ident(val ids: IntArray, val sc: DoubleArray)

    private fun identify(ft: Feat, mir: BooleanArray?): Ident {
        val tmpls = tm!!
        val n = tmpls.size
        val smp = Array(8) { i -> ft.glyph[i]?.let { Vision.Sample(it) } }
        val S = Array(8) { i -> DoubleArray(n) { j -> smp[i]?.let { Vision.similarity(it, tmpls[j]) } ?: 0.0 } }
        val ids = IntArray(8) { -1 }
        val sc = DoubleArray(8)
        val fixed = HashSet<Int>()
        val bestK = dominantKhaySlot(ft)
        if (bestK != null) {
            ids[bestK] = kslot; sc[bestK] = 1.0; fixed.add(bestK)
        }
        if (mir != null) for (i in 0 until 8) if (mir[i] && i !in fixed) {
            val j = S[i].indices.maxByOrNull { S[i][it] }!!
            ids[i] = j; sc[i] = S[i][j]; fixed.add(i)
        }
        val rows = (0 until 8).filter { it !in fixed }
        val cols = (0 until n).filter { it != kslot }
        if (rows.isNotEmpty()) {
            val a = Hungarian.maximize(Array(rows.size) { r -> DoubleArray(cols.size) { c -> S[rows[r]][cols[c]] } })
            for (r in rows.indices) {
                val c = a[r]
                if (c >= 0) { ids[rows[r]] = cols[c]; sc[rows[r]] = S[rows[r]][cols[c]] }
            }
        }
        return Ident(ids, sc)
    }

    private fun aliveOf(ft: Feat): Set<String> {
        val id = identify(ft, null)
        return (0 until 8).filter { ft.barx[it] > 0 && id.ids[it] >= 0 && id.sc[it] >= ALIVE_SCORE_MIN }
            .map { names[id.ids[it]] }.toSet()
    }

    private fun bestAlive(fromT: Int, toT: Int, prev: Set<String>): Set<String> {
        var best: Set<String>? = null
        for ((t, s) in aliveByT) if (t in fromT..toT) if (best == null || s.size >= best.size) best = s
        return if (best != null && best.size >= 2 && me in best && best.size + 2 >= prev.size) best else prev
    }

    // ---------- sinyal pasangan ----------
    private fun pvpPairs(ft: Feat): Int =
        (1..3).count { ft.br[it][1] >= GREEN_MID_MIN && ft.br[it][2] <= GREEN_ROW_MAX }

    private fun vote(ft: Feat, nPairs: Int): Rec {
        val mir = BooleanArray(8) { ft.mirror[it] >= MIRROR_PURPLE_MIN }
        for (i in 0 until 8) if (ft.khay[i]) mir[i] = false
        for (i in 0 until 2 * nPairs) if (ft.barx[i] < 0) mir[i] = true
        val id = identify(ft, mir)
        val rows = (0 until 2 * nPairs).map { i ->
            if (id.sc[i] >= NAME_MATCH_MIN || mir[i]) (if (mir[i]) "MIRROR:" else "") + names[id.ids[i]] else "?"
        }
        val key = (0 until nPairs).map { p -> listOf(rows[2 * p], rows[2 * p + 1]).sorted() }
        return Rec(ft.t, nPairs, key)
    }

    // ---------- satu detik ----------
    fun feed(f: Frame, t: Int): Status {
        val ft = extract(f, t)
        hist.addLast(ft)
        while (hist.size > HIST) hist.removeFirst()

        // panel atas: ronde monster (debounce 3 detik)
        if (ft.monster) { monStreak++; monGap = 0 } else { monGap++; if (monGap >= 3) monStreak = 0 }
        monsterNow = monStreak >= 3

        if (tm == null) {
            tryRegister()
            return status(t)
        }
        if (over) return status(t)

        val nPv = pvpPairs(ft)
        val state = nPv > 0
        if (!state) {
            val al = aliveOf(ft)
            if (al.size >= 2 && me in al) aliveByT.addLast(t to al)
            while (aliveByT.isNotEmpty() && aliveByT.first().first < t - 150) aliveByT.removeFirst()
        }
        if (state) {
            if (runStart < 0) { runStart = t; runRecs.clear() }
            runLastTrue = t
        }
        if (runStart >= 0) {
            runRecs.add(vote(ft, 1 + nPv))
            if (!state && t - runLastTrue > MAX_GAP) finishRun()
        }
        return status(t)
    }

    private fun finishRun() {
        val a = runStart
        val b = runLastTrue
        val recs = runRecs.filter { it.t <= b }
        runStart = -1; runLastTrue = -1
        val len = b - a + 1
        runRecs.clear()
        if (len < MIN_RUN || recs.isEmpty()) return
        if (events.isNotEmpty() && a - events.last().t0 < 20) return
        val votes = HashMap<List<List<String>>, Int>()
        for (r in recs) votes[r.key] = (votes[r.key] ?: 0) + 1
        val mx = votes.keys.maxOf { it.size }
        val best = votes.entries.filter { it.key.size == mx }.maxByOrNull { it.value }!!.key
        val pairs = best.map { it[0] to it[1] }

        val aliveNow = bestAlive(a - 8, a - 1, alive).toMutableSet()
        for ((x, y) in pairs) {
            if (x != "?" && !x.startsWith("MIRROR")) aliveNow.add(x)
            if (y != "?" && !y.startsWith("MIRROR")) aliveNow.add(y)
        }
        alive = aliveNow
        val cand = if (me in aliveNow) tracker.candidates(aliveNow) else LinkedHashMap()
        var actual: String? = null
        for ((x, y) in pairs) if (me == x || me == y) {
            val o = if (x == me) y else x
            actual = if (o.startsWith("MIRROR")) BYE else o
        }
        if (actual == null) {
            missedMeRuns++
            if (missedMeRuns >= 2) over = true
            return
        }
        missedMeRuns = 0
        val order = cand.keys.toList()
        val rank = order.indexOf(actual) + 1
        events.add(RoundEvent(events.size, a, pairs, aliveNow, cand, actual, rank))
        lastStatusOpp = actual
        tracker.observe(pairs, aliveNow)
    }

    // ---------- status untuk tampilan ----------
    private fun status(t: Int): Status {
        if (tm == null) return Status(Phase.WAIT_LOBBY, t, 0, null, emptyList(), 0, emptyMap(), diag)
        val glyphs = names.indices.associate { names[it] to tm!![it].g }
        if (over) return Status(Phase.OVER, t, events.size, null, emptyList(), 0, glyphs)
        val inDuel = runStart >= 0 && runLastTrue >= 0 && t - runLastTrue <= MAX_GAP
        val aliveNow = bestAlive(t - 8, t, alive)
        val next = if (inDuel || me !in aliveNow || aliveNow.size < 2) emptyList()
        else tracker.peek(aliveNow).entries.map { it.key to it.value }
        val phase = when {
            inDuel -> Phase.DUEL
            monsterNow -> Phase.MONSTER
            else -> Phase.ACTIVE
        }
        return Status(phase, t, events.size, if (inDuel) lastDuelOpponent() else null, next, aliveNow.size, glyphs)
    }

    /** Lawan Khay pada duel yang sedang berlangsung, dari suara sementara. */
    private fun lastDuelOpponent(): String? {
        if (runRecs.isEmpty()) return null
        val votes = HashMap<List<List<String>>, Int>()
        for (r in runRecs) votes[r.key] = (votes[r.key] ?: 0) + 1
        val best = votes.entries.maxByOrNull { it.value }?.key ?: return null
        for (pr in best) if (me in pr) {
            val o = if (pr[0] == me) pr[1] else pr[0]
            return if (o.startsWith("MIRROR")) BYE else if (o == "?") null else o
        }
        return null
    }
}

/** Penugasan optimal (maksimum) untuk matriks persegi panjang; kembalikan kolom per baris (-1 bila tak ada). */
object Hungarian {
    fun maximize(score: Array<DoubleArray>): IntArray {
        val rows = score.size
        val cols = if (rows == 0) 0 else score[0].size
        val n = maxOf(rows, cols)
        val cost = Array(n + 1) { DoubleArray(n + 1) }
        for (i in 0 until rows) for (j in 0 until cols) cost[i + 1][j + 1] = -score[i][j]
        val u = DoubleArray(n + 1)
        val v = DoubleArray(n + 1)
        val p = IntArray(n + 1)
        val way = IntArray(n + 1)
        for (i in 1..n) {
            p[0] = i
            var j0 = 0
            val minv = DoubleArray(n + 1) { Double.POSITIVE_INFINITY }
            val used = BooleanArray(n + 1)
            do {
                used[j0] = true
                val i0 = p[j0]
                var delta = Double.POSITIVE_INFINITY
                var j1 = 0
                for (j in 1..n) if (!used[j]) {
                    val cur = cost[i0][j] - u[i0] - v[j]
                    if (cur < minv[j]) { minv[j] = cur; way[j] = j0 }
                    if (minv[j] < delta) { delta = minv[j]; j1 = j }
                }
                for (j in 0..n) {
                    if (used[j]) { u[p[j]] += delta; v[j] -= delta } else minv[j] -= delta
                }
                j0 = j1
            } while (p[j0] != 0)
            do {
                val j1 = way[j0]
                p[j0] = p[j1]
                j0 = j1
            } while (j0 != 0)
        }
        val res = IntArray(rows) { -1 }
        for (j in 1..n) if (p[j] in 1..rows && j <= cols) res[p[j] - 1] = j - 1
        return res
    }
}
