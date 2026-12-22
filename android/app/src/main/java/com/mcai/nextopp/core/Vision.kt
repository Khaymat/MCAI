package com.mcai.nextopp.core

import com.mcai.nextopp.core.Color8.hOf
import com.mcai.nextopp.core.Color8.sOf
import com.mcai.nextopp.core.Color8.vOf
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.sqrt

/** Pembaca layar Magic Chess Go Go (landscape 2400x1080). Port dari prototype/vision.py. */
object Vision {
    val ROW_C = IntArray(8) { 128 + 90 * it }
    const val BAR_W = 160
    const val GW = 160
    const val GH = 34
    val LAYOUTS = intArrayOf(2114, 2162, 2204)
    private const val BRACKET_X0 = 2270
    private const val BRACKET_X1 = 2296

    fun barRight(f: Frame, i: Int): Int? {
        val c = ROW_C[i]
        val colCount = IntArray(2240 - 1900)
        for (y in c - 3 until c + 7) for (x in 1900 until 2240) {
            val p = Color8.hsv(f.px[y * Frame.W + x])
            if (hOf(p) in 45..78 && sOf(p) > 110 && vOf(p) > 140) colCount[x - 1900]++
        }
        var n = 0
        var mx = -1
        for (k in colCount.indices) if (colCount[k] >= 4) { n++; mx = k }
        return if (n >= 6) mx + 1900 + 1 else null
    }

    /** Ujung kanan tiap 8 baris, dipaksa ke tata letak yang dikenal; kedua: apakah terbaca. */
    fun layoutRights(f: Frame): Pair<IntArray, BooleanArray> {
        val snapped = arrayOfNulls<Int>(8)
        for (i in 0 until 8) {
            val x = barRight(f, i)
            if (x != null) {
                val near = LAYOUTS.minByOrNull { Math.abs(it - x) }!!
                snapped[i] = if (Math.abs(near - x) <= 6) near else null
            }
        }
        val ok = (2 until 8).mapNotNull { snapped[it] }
        val mode = if (ok.isEmpty()) LAYOUTS[2] else ok.groupingBy { it }.eachCount().maxByOrNull { it.value }!!.key
        return IntArray(8) { snapped[it] ?: mode } to BooleanArray(8) { snapped[it] != null }
    }

    fun barAlive(f: Frame, i: Int, xr: Int): Boolean {
        val c = ROW_C[i]
        var m = 0
        var white = 0
        for (y in c - 3 until c + 7) for (x in xr - BAR_W + 4 until xr - 2) {
            val p = Color8.hsv(f.px[y * Frame.W + x])
            val h = hOf(p)
            val s = sOf(p)
            val v = vOf(p)
            if (s > 110 && v > 140 && (h <= 78 || h >= 170)) m++
            if (s < 70 && v > 215) white++
        }
        return m >= 15 || white >= 20
    }

    class NameRead(val glyph: FloatArray?, val gmax: Int, val khay: Boolean, val yellowScore: Int = 0)

    fun readName(f: Frame, i: Int, xr: Int): NameRead {
        val c = ROW_C[i]
        val y0 = c - 40
        val x0 = xr - BAR_W
        val gray = IntArray(GH * GW)
        val hsv = IntArray(GH * GW)
        for (y in 0 until GH) for (x in 0 until GW) {
            val rgb = f.px[(y0 + y) * Frame.W + x0 + x]
            gray[y * GW + x] = Color8.gray(rgb)
            hsv[y * GW + x] = Color8.hsv(rgb)
        }
        val gmax = percentile(gray, 99.5).toInt()
        val thr = max(110, (gmax * 0.80).toInt())
        val yel = BooleanArray(GH * GW)
        var yellowTxt = 0
        var yellowAll = 0
        val txtThr = minOf(thr, 140)
        for (k in gray.indices) {
            val p = hsv[k]
            val isY = hOf(p) in 16..34 && sOf(p) > 110 && vOf(p) > 155
            yel[k] = isY
            if (isY) {
                yellowAll++
                if (gray[k] >= txtThr) yellowTxt++
            }
        }
        val yellowScore = if (yellowTxt >= 25) yellowTxt else yellowAll / 2
        val isKhay = yellowScore >= 45
        val mask = FloatArray(GH * GW)
        var cnt = 0
        for (k in gray.indices) {
            if (gray[k] >= thr || (isKhay && yel[k])) { mask[k] = 1f; cnt++ }
        }
        if (cnt < 30) return NameRead(null, gmax, isKhay, yellowScore)
        return NameRead(blur3(mask, GH, GW), gmax, isKhay, yellowScore)
    }

    fun percentile(a: IntArray, q: Double): Double {
        val s = a.sortedArray()
        val pos = (s.size - 1) * q / 100.0
        val lo = floor(pos).toInt()
        val hi = minOf(lo + 1, s.size - 1)
        return s[lo] + (s[hi] - s[lo]) * (pos - lo)
    }

    /** GaussianBlur 3x3 OpenCV (kernel 1-2-1, tepi REFLECT_101). */
    fun blur3(a: FloatArray, h: Int, w: Int): FloatArray {
        fun ri(i: Int, n: Int) = if (i < 0) -i else if (i >= n) 2 * n - 2 - i else i
        val tmp = FloatArray(h * w)
        val out = FloatArray(h * w)
        for (y in 0 until h) for (x in 0 until w)
            tmp[y * w + x] = 0.25f * a[y * w + ri(x - 1, w)] + 0.5f * a[y * w + x] + 0.25f * a[y * w + ri(x + 1, w)]
        for (y in 0 until h) for (x in 0 until w)
            out[y * w + x] = 0.25f * tmp[ri(y - 1, h) * w + x] + 0.5f * tmp[y * w + x] + 0.25f * tmp[ri(y + 1, h) * w + x]
        return out
    }

    /** Template nama: hanya nilai tak nol yang disimpan (glyph berupa topeng buram, sebagian besar nol). */
    class Tmpl(val g: FloatArray) {
        val idx: IntArray
        val vals: FloatArray
        val mean: Double
        val norm: Double
        val ok: Boolean

        init {
            var s = 0.0
            var ss0 = 0.0
            var nz = 0
            for (v in g) { s += v; ss0 += v.toDouble() * v; if (v != 0f) nz++ }
            mean = s / g.size
            val ii = IntArray(nz)
            val vv = FloatArray(nz)
            var k = 0
            for (i in g.indices) if (g[i] != 0f) { ii[k] = i; vv[k] = g[i]; k++ }
            idx = ii; vals = vv
            norm = sqrt(maxOf(ss0 - g.size * mean * mean, 0.0))
            ok = norm > 1e-3
        }
    }

    /** Sampel yang sudah disiapkan (bantalan nol + integral image) agar bisa dicocokkan ke banyak template. */
    class Sample(a: FloatArray, val shift: Int = 3) {
        val pw = GW + 2 * shift
        val ph = GH + 2 * shift
        val ap = FloatArray(pw * ph)
        private val i1 = DoubleArray((pw + 1) * (ph + 1))
        private val i2 = DoubleArray((pw + 1) * (ph + 1))
        val flat: Boolean

        init {
            var sa = 0.0
            for (v in a) sa += v
            val ma = sa / a.size
            var va = 0.0
            for (v in a) va += (v - ma) * (v - ma)
            flat = va / a.size < 1e-12
            for (y in 0 until GH) System.arraycopy(a, y * GW, ap, (y + shift) * pw + shift, GW)
            val w1 = pw + 1
            for (y in 0 until ph) {
                var r1 = 0.0
                var r2 = 0.0
                for (x in 0 until pw) {
                    val v = ap[y * pw + x].toDouble()
                    r1 += v; r2 += v * v
                    i1[(y + 1) * w1 + x + 1] = i1[y * w1 + x + 1] + r1
                    i2[(y + 1) * w1 + x + 1] = i2[y * w1 + x + 1] + r2
                }
            }
        }

        fun box(t: DoubleArray, dy: Int, dx: Int): Double {
            val w1 = pw + 1
            return t[(dy + GH) * w1 + dx + GW] - t[dy * w1 + dx + GW] - t[(dy + GH) * w1 + dx] + t[dy * w1 + dx]
        }

        fun sum(dy: Int, dx: Int) = box(i1, dy, dx)
        fun sumSq(dy: Int, dx: Int) = box(i2, dy, dx)
    }

    /** NCC maksimum atas pergeseran +-shift. Sama dengan similarity() Python (matchTemplate TM_CCOEFF_NORMED). */
    fun similarity(s: Sample, t: Tmpl): Double {
        if (!t.ok || s.flat) return 0.0
        var best = Double.NEGATIVE_INFINITY
        val n = (GH * GW).toDouble()
        for (dy in 0..2 * s.shift) for (dx in 0..2 * s.shift) {
            var dot = 0.0
            val base = dy * s.pw + dx
            for (k in t.idx.indices) {
                val i = t.idx[k]
                dot += t.vals[k] * s.ap[base + (i / GW) * s.pw + (i % GW)]
            }
            val s1 = s.sum(dy, dx)
            val varI = s.sumSq(dy, dx) - s1 * s1 / n
            val r = if (varI <= 1e-9) 0.0 else (dot - t.mean * s1) / (t.norm * sqrt(varI))
            if (r > best) best = r
        }
        return best
    }

    fun similarity(a: FloatArray, t: Tmpl): Double = similarity(Sample(a), t)

    private fun count(f: Frame, y0: Int, y1: Int, x0: Int, x1: Int, lo: Int, hi: Int, smin: Int, vmin: Int): Int {
        var n = 0
        for (y in y0 until y1) for (x in x0 until x1) {
            val p = Color8.hsv(f.px[y * Frame.W + x])
            if (hOf(p) in lo..hi && sOf(p) > smin && vOf(p) > vmin) n++
        }
        return n
    }

    /** Per pasangan p: (emas_tengah, hijau_tengah, hijau_di_baris). */
    fun bracketFeatures(f: Frame): Array<IntArray> = Array(4) { p ->
        val a = ROW_C[2 * p]
        val b = ROW_C[2 * p + 1]
        val mid = (a + b) / 2
        // Ambang hijau diperluas agar ikon pedang pucat akibat kompresi 480p tetap terbaca
        intArrayOf(
            count(f, mid - 14, mid + 14, BRACKET_X0, BRACKET_X1, 14, 30, 100, 150),
            count(f, mid - 14, mid + 14, BRACKET_X0, BRACKET_X1, 40, 92, 50, 110),
            count(f, a - 14, a + 14, BRACKET_X0, BRACKET_X1, 40, 92, 50, 110) +
                count(f, b - 14, b + 14, BRACKET_X0, BRACKET_X1, 40, 92, 50, 110),
        )
    }

    fun mirrorPurple(f: Frame, i: Int, xr: Int): Int {
        val c = ROW_C[i]
        return count(f, c + 10, c + 32, xr - BAR_W + 20, xr - 5, 125, 160, 70, 100)
    }
}
