package com.mcai.nextopp.core

import kotlin.math.floor
import kotlin.math.max
import kotlin.math.sqrt

/**
 * Baca label ronde di panel atas (mis. "II-3"): ronde monster = angka 3 pada babak II ke atas.
 * Port dari prototype/toppanel.py. Strip atas (x 800..1300, y 0..90) diperkecil 2x lalu label diambil.
 */
object TopPanel {
    private const val NCC_MIN = 0.75
    private const val STAGE1_XMIN = 37
    private const val LW = 52   // lebar label (kolom 18..69 pada strip 250x45)
    private const val LH = 24   // tinggi label (baris 6..29)

    /** Mask label: strip diperkecil dengan rata-rata 2x2 (INTER_AREA) lalu digrayscale dan diambang. */
    private fun label(f: Frame): Array<BooleanArray> {
        val g = DoubleArray(LW * LH)
        for (y in 0 until LH) for (x in 0 until LW) {
            val sx = 800 + 2 * (18 + x)
            val sy = 2 * (6 + y)
            var r = 0
            var gg = 0
            var b = 0
            for (dy in 0..1) for (dx in 0..1) {
                val p = f.px[(sy + dy) * Frame.W + sx + dx]
                r += (p shr 16) and 255; gg += (p shr 8) and 255; b += p and 255
            }
            val rr = (r + 2) shr 2
            val g2 = (gg + 2) shr 2
            val bb = (b + 2) shr 2
            g[y * LW + x] = ((rr * 4899 + g2 * 9617 + bb * 1868 + 8192) shr 14).toDouble()
        }
        val sorted = g.sortedArray()
        val pos = (sorted.size - 1) * 0.98
        val lo = floor(pos).toInt()
        val hi = minOf(lo + 1, sorted.size - 1)
        val p98 = sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo)
        val thr = max(150.0, p98 * 0.85)
        return Array(LH) { y -> BooleanArray(LW) { x -> g[y * LW + x] >= thr } }
    }

    private fun colSums(m: Array<BooleanArray>, x0: Int, x1: Int): IntArray =
        IntArray(x1 - x0) { k -> m.count { it[x0 + k] } }

    fun lastDigit(f: Frame): FloatArray? = lastDigit(label(f))

    private fun lastDigit(lab: Array<BooleanArray>): FloatArray? {
        val cs = colSums(lab, 6, 48)
        val cols = cs.indices.filter { cs[it] >= 2 }
        if (cols.size < 4) return null
        val x1 = cols.max()
        var x0 = x1
        val set = cols.toSet()
        while ((x0 - 1) in set) x0--
        val ys = lab.indices.filter { y -> (x0..x1).any { lab[y][6 + it] } }
        if (ys.size < 6 || x1 - x0 < 3) return null
        val y0 = ys.min()
        val y1 = ys.max()
        val h = y1 - y0 + 1
        val w = x1 - x0 + 1
        val src = FloatArray(h * w) { k -> if (lab[y0 + k / w][6 + x0 + k % w]) 1f else 0f }
        return Vision.blur3(resizeArea(src, h, w, 18, 12), 18, 12)
    }

    /** Mirip cv2.resize INTER_AREA (turun-skala) / bilinear (naik-skala). */
    fun resizeArea(src: FloatArray, sh: Int, sw: Int, dh: Int, dw: Int): FloatArray {
        val out = FloatArray(dh * dw)
        if (dh <= sh && dw <= sw) {
            val sy = sh.toDouble() / dh
            val sx = sw.toDouble() / dw
            for (y in 0 until dh) for (x in 0 until dw) {
                val ya = y * sy; val yb = (y + 1) * sy
                val xa = x * sx; val xb = (x + 1) * sx
                var acc = 0.0
                var wsum = 0.0
                var yy = floor(ya).toInt()
                while (yy < yb && yy < sh) {
                    val wy = minOf(yb, yy + 1.0) - maxOf(ya, yy.toDouble())
                    var xx = floor(xa).toInt()
                    while (xx < xb && xx < sw) {
                        val wx = minOf(xb, xx + 1.0) - maxOf(xa, xx.toDouble())
                        acc += src[yy * sw + xx] * wy * wx
                        wsum += wy * wx
                        xx++
                    }
                    yy++
                }
                out[y * dw + x] = (acc / wsum).toFloat()
            }
        } else {
            val sy = sh.toDouble() / dh
            val sx = sw.toDouble() / dw
            for (y in 0 until dh) for (x in 0 until dw) {
                val fy = ((y + 0.5) * sy - 0.5).coerceIn(0.0, sh - 1.0)
                val fx = ((x + 0.5) * sx - 0.5).coerceIn(0.0, sw - 1.0)
                val y0 = floor(fy).toInt(); val x0 = floor(fx).toInt()
                val y1 = minOf(y0 + 1, sh - 1); val x1 = minOf(x0 + 1, sw - 1)
                val ay = fy - y0; val ax = fx - x0
                out[y * dw + x] = ((1 - ay) * ((1 - ax) * src[y0 * sw + x0] + ax * src[y0 * sw + x1]) +
                    ay * ((1 - ax) * src[y1 * sw + x0] + ax * src[y1 * sw + x1])).toFloat()
            }
        }
        return out
    }

    private fun ncc(a: FloatArray, b: FloatArray): Double {
        val ma = a.average()
        val mb = b.average()
        var num = 0.0
        var da = 0.0
        var db = 0.0
        for (i in a.indices) {
            val x = a[i] - ma
            val y = b[i] - mb
            num += x * y; da += x * x; db += y * y
        }
        val d = sqrt(da) * sqrt(db)
        return if (d > 1e-6) num / d else 0.0
    }

    private fun labelXmin(lab: Array<BooleanArray>): Int? {
        val cs = colSums(lab, 0, LW)
        val c = cs.indices.filter { cs[it] >= 2 }
        return if (c.size > 3) c.min() + 18 else null
    }

    /** True bila label = "<babak II..V>-3". */
    fun isMonsterRound(f: Frame): Boolean {
        val lab = label(f)
        val d = lastDigit(lab) ?: return false
        val xm = labelXmin(lab) ?: return false
        return xm < STAGE1_XMIN && ncc(d, Digit3.DATA) > NCC_MIN
    }
}
