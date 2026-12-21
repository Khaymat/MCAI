package com.mcai.nextopp

import com.mcai.nextopp.core.Engine
import com.mcai.nextopp.core.Frame
import com.mcai.nextopp.core.Tracker
import org.junit.Assume
import org.junit.Test
import java.io.File

/**
 * Memutar rekaman lewat ffmpeg (1 frame/detik) ke Engine, seperti yang dilakukan HP secara live.
 * Aktif hanya bila variabel lingkungan REPLAY_VIDEO diisi (jalur video); REPLAY_OUT = berkas keluaran.
 */
class ReplayTest {
    private val LIST_X = 1840
    private val SW = 2400 - LIST_X
    private val TOP_X0 = 800
    private val TOP_W = 500
    private val TOP_H = 90
    private val OUT_H = 1080 + TOP_H

    @Test
    fun replay() {
        val video = System.getenv("REPLAY_VIDEO")
        Assume.assumeTrue(video != null)
        val ff = System.getenv("FFMPEG") ?: "D:/ffmpeg/bin/ffmpeg.exe"
        val out = File(System.getenv("REPLAY_OUT") ?: "replay_out.txt")
        val calibPath = System.getenv("REPLAY_CALIB")
        val calib = calibPath?.let { MiniJson.parse(File(it).readText()) as Map<*, *> }

        val frame = Frame()
        val eng: Engine
        val pb: ProcessBuilder
        val readW: Int
        val readH: Int
        var wp = 2400
        var hp = 1080
        var ox = 0
        var oy = 0
        var txSrc0 = 800
        var txDst0 = 800
        var tw = TOP_W
        var th = TOP_H

        if (calib != null) {
            @Suppress("UNCHECKED_CAST")
            val crop = (calib["crop"] as List<Number>).map { it.toInt() }
            wp = (calib["wp"] as Number).toInt()
            hp = (calib["hp"] as Number).toInt()
            val dx = (calib["dx"] as Number).toInt()
            val dy = (calib["dy"] as Number).toInt()
            ox = (2400 - wp) + dx
            oy = dy
            txSrc0 = wp / 2 - 400
            txDst0 = maxOf(TOP_X0, TOP_X0 - minOf(0, txSrc0))
            val txS0 = maxOf(0, txSrc0)
            tw = minOf(TOP_W, wp - txS0, TOP_X0 + TOP_W - txDst0)
            th = minOf(TOP_H, hp)
            readW = wp
            readH = hp
            val vf = "fps=1,crop=${crop[0]}:${crop[1]}:${crop[2]}:${crop[3]},scale=$wp:$hp:flags=area"
            pb = ProcessBuilder(ff, "-v", "error", "-threads", "1", "-i", video, "-vf", vf,
                "-f", "rawvideo", "-pix_fmt", "bgr24", "-")
            // Video YouTube terkompresi: puncak putih turun dari 255 ke ~240
            eng = Engine("Khay", gmaxHi = 235, stableMin = 0.80)
        } else {
            readW = SW
            readH = OUT_H
            val fc = "[0:v]fps=1,split=2[a][b];[a]crop=$SW:1080:$LIST_X:0[r];" +
                "[b]crop=$TOP_W:$TOP_H:$TOP_X0:0,pad=$SW:$TOP_H:0:0[t];[r][t]vstack=inputs=2"
            pb = ProcessBuilder(ff, "-v", "error", "-threads", "1", "-i", video, "-filter_complex", fc,
                "-f", "rawvideo", "-pix_fmt", "bgr24", "-")
            eng = Engine("Khay")
        }

        pb.redirectError(ProcessBuilder.Redirect.INHERIT)
        val proc = pb.start()
        val ins = proc.inputStream.buffered(1 shl 22)
        val buf = ByteArray(readW * readH * 3)
        val sb = StringBuilder()
        var t = 0
        var lastShown = ""
        var engNs = 0L
        var maxNs = 0L
        val t0 = System.currentTimeMillis()
        while (true) {
            var got = 0
            while (got < buf.size) {
                val n = ins.read(buf, got, minOf(8192, buf.size - got))
                if (n < 0) break
                got += n
            }
            if (got < buf.size) break
            if (calib != null) {
                java.util.Arrays.fill(frame.px, 0)
                val xd0 = maxOf(LIST_X, ox)
                val xd1 = minOf(2400, ox + wp)
                val yd0 = maxOf(0, oy)
                val yd1 = minOf(1080, oy + hp)
                for (y in yd0 until yd1) {
                    val sy = y - oy
                    for (x in xd0 until xd1) {
                        val sx = x - ox
                        val o = (sy * wp + sx) * 3
                        frame.px[y * Frame.W + x] = ((buf[o + 2].toInt() and 255) shl 16) or
                            ((buf[o + 1].toInt() and 255) shl 8) or (buf[o].toInt() and 255)
                    }
                }
                val txS0 = maxOf(0, txSrc0)
                for (y in 0 until th) for (x in 0 until tw) {
                    val o = (y * wp + (txS0 + x)) * 3
                    frame.px[y * Frame.W + (txDst0 + x)] = ((buf[o + 2].toInt() and 255) shl 16) or
                        ((buf[o + 1].toInt() and 255) shl 8) or (buf[o].toInt() and 255)
                }
            } else {
                for (y in 0 until 1080) for (x in 0 until SW) {
                    val o = (y * SW + x) * 3
                    frame.px[y * Frame.W + LIST_X + x] = ((buf[o + 2].toInt() and 255) shl 16) or
                        ((buf[o + 1].toInt() and 255) shl 8) or (buf[o].toInt() and 255)
                }
                for (y in 0 until TOP_H) for (x in 0 until TOP_W) {
                    val o = ((1080 + y) * SW + x) * 3
                    frame.px[y * Frame.W + TOP_X0 + x] = ((buf[o + 2].toInt() and 255) shl 16) or
                        ((buf[o + 1].toInt() and 255) shl 8) or (buf[o].toInt() and 255)
                }
            }
            val before = eng.events.size
            val tf = System.nanoTime()
            val st = eng.feed(frame, t)
            val dt = System.nanoTime() - tf
            engNs += dt; if (dt > maxNs) maxNs = dt
            if (eng.events.size > before) {
                val e = eng.events.last()
                sb.append("EVENT ${e.index + 1} t=${e.t0} alive=${e.alive.size} actual=${e.actual} rank=${e.rank} ")
                    .append("pairs=${e.pairs.joinToString(";") { "${it.first}-${it.second}" }} ")
                    .append("cand=${e.candidates.entries.take(3).joinToString(",") { "${it.key}:${"%.2f".format(it.value)}" }}\n")
            }
            val show = "${st.phase}"
            if (show != lastShown) { sb.append("PHASE t=$t $show\n"); lastShown = show }
            t++
        }
        proc.waitFor()
        sb.append("FRAMES $t  secs=${(System.currentTimeMillis() - t0) / 1000}  engine_avg_ms=${engNs / 1_000_000 / maxOf(t, 1)} engine_max_ms=${maxNs / 1_000_000}\n")
        out.writeText(sb.toString())
        println(sb)
    }

    /** Implementasi naif (jendela penuh) sebagai pembanding bagi versi cepat. */
    private fun naive(a: FloatArray, b: FloatArray, shift: Int = 3): Double {
        val gw = 160; val gh = 34
        val pw = gw + 2 * shift
        val ap = DoubleArray(pw * (gh + 2 * shift))
        for (y in 0 until gh) for (x in 0 until gw) ap[(y + shift) * pw + x + shift] = a[y * gw + x].toDouble()
        val n = gw * gh
        val mb = b.sumOf { it.toDouble() } / n
        val nb = Math.sqrt(b.sumOf { (it - mb) * (it - mb) })
        var best = -1e9
        for (dy in 0..2 * shift) for (dx in 0..2 * shift) {
            var s1 = 0.0; var s2 = 0.0; var dot = 0.0
            for (y in 0 until gh) for (x in 0 until gw) {
                val v = ap[(y + dy) * pw + x + dx]; s1 += v; s2 += v * v; dot += (b[y * gw + x] - mb) * v
            }
            val vi = s2 - s1 * s1 / n
            best = maxOf(best, if (vi <= 1e-9) 0.0 else dot / (nb * Math.sqrt(vi)))
        }
        return best
    }

    @Test
    fun similarityMatchesNaive() {
        val rnd = java.util.Random(5)
        fun glyph(): FloatArray {
            val m = FloatArray(34 * 160)
            repeat(3) { val x0 = rnd.nextInt(120); val y0 = rnd.nextInt(24)
                for (y in y0 until y0 + 9) for (x in x0 until x0 + 30) if (rnd.nextInt(3) > 0) m[y * 160 + x] = 1f }
            return com.mcai.nextopp.core.Vision.blur3(m, 34, 160)
        }
        repeat(6) {
            val a = glyph(); val b = glyph()
            val fast = com.mcai.nextopp.core.Vision.similarity(a, com.mcai.nextopp.core.Vision.Tmpl(b))
            val slow = naive(a, b)
            check(Math.abs(fast - slow) < 1e-4) { "cepat=$fast naif=$slow" }
        }
        val a = glyph()
        check(com.mcai.nextopp.core.Vision.similarity(a, com.mcai.nextopp.core.Vision.Tmpl(a)) > 0.999)
    }

    @Test
    fun trackerSanity() {
        val ps = (0 until 8).map { "P$it" }.toSet()
        val tr = Tracker("P0")
        val c = tr.candidates(ps)
        check(c.size == 7)
        check(Math.abs(c.values.sum() - 1.0) < 1e-9)
        tr.observe(listOf("P0" to "P1", "P2" to "P3", "P4" to "P5", "P6" to "P7"), ps)
        val c2 = tr.candidates(ps)
        val pRematch = c2["P1"] ?: 1.0
        check(pRematch < 0.05) { "peluang rematch langsung harus kecil, dapat=$pRematch" }
        check(Math.abs(c2.values.sum() - 1.0) < 1e-9)
        // jumlah ganjil: Mirror (BYE) ikut sebagai kandidat
        val odd = (0 until 7).map { "P$it" }.toSet()
        val c3 = Tracker("P0").candidates(odd)
        check("BYE" in c3 && c3.size == 7)
    }

    @Test
    fun scheduleParity() {
        val res = javaClass.classLoader!!.getResourceAsStream("schedule_parity.json")
            ?: error("schedule_parity.json tidak ditemukan")
        val root = MiniJson.parse(res.bufferedReader().readText()) as Map<*, *>
        val me = root["me"] as String
        @Suppress("UNCHECKED_CAST")
        val steps = root["steps"] as List<Map<String, Any>>
        val tr = Tracker(me)
        var maxDiff = 0.0
        for (st in steps) {
            val lab = st["label"] as String
            @Suppress("UNCHECKED_CAST")
            val alive = (st["alive"] as List<String>).toSet()
            @Suppress("UNCHECKED_CAST")
            val expected = st["expected"] as Map<String, Number>
            val got = tr.candidates(alive)
            check(got.size == expected.size) { "$lab ukuran beda: got=${got.size} exp=${expected.size}" }
            for ((k, ev) in expected) {
                val gv = got[k] ?: error("$lab kunci hilang: $k")
                val d = Math.abs(gv - ev.toDouble())
                if (d > maxDiff) maxDiff = d
                check(d < 1e-6) { "$lab $k: got=$gv exp=$ev diff=$d" }
            }
            @Suppress("UNCHECKED_CAST")
            val pairs = (st["pairs"] as List<List<String>>).map { it[0] to it[1] }
            tr.observe(pairs, alive)
        }
        println("PARITY OK steps=${steps.size} maxDiff=$maxDiff")
    }
}

/** Parser JSON minimal agar unit test JVM tidak bergantung pada stub org.json Android. */
private object MiniJson {
    fun parse(s: String): Any? {
        var i = 0
        fun skip() { while (i < s.length && s[i].isWhitespace()) i++ }
        fun str(): String {
            i++ // lewati '"'
            val sb = StringBuilder()
            while (i < s.length) {
                val c = s[i++]
                if (c == '"') return sb.toString()
                if (c == '\\') {
                    val e = s[i++]
                    sb.append(when (e) { 'n' -> '\n'; 't' -> '\t'; 'r' -> '\r'; else -> e })
                } else sb.append(c)
            }
            error("string tidak tertutup")
        }
        fun num(): Number {
            val a = i
            while (i < s.length && (s[i].isDigit() || s[i] in "-+.eE")) i++
            return s.substring(a, i).toDouble()
        }
        fun value(): Any? {
            skip()
            return when (s[i]) {
                '{' -> {
                    i++; val m = LinkedHashMap<String, Any?>(); skip()
                    if (s[i] == '}') { i++; return m }
                    while (true) {
                        skip(); val k = str(); skip(); i++ // lewati ':'
                        m[k] = value(); skip()
                        if (s[i] == '}') { i++; return m }
                        i++ // lewati ','
                    }
                }
                '[' -> {
                    i++; val l = ArrayList<Any?>(); skip()
                    if (s[i] == ']') { i++; return l }
                    while (true) {
                        l.add(value()); skip()
                        if (s[i] == ']') { i++; return l }
                        i++ // lewati ','
                    }
                }
                '"' -> str()
                't' -> { i += 4; true }
                'f' -> { i += 5; false }
                'n' -> { i += 4; null }
                else -> num()
            }
        }
        return value()
    }
}
