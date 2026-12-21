package com.mcai.nextopp.core

import kotlin.math.roundToInt

/** Kanvas piksel 2400x1080 (landscape). Hanya daftar pemain (x>=1840) dan strip atas (x 800..1300, y<90) yang dipakai. */
class Frame {
    val px = IntArray(W * H)          // 0xRRGGBB

    companion object {
        const val W = 2400
        const val H = 1080
    }
}

/** Konversi warna meniru OpenCV 8-bit (H 0..179, S/V 0..255). */
object Color8 {
    private val HDIV = IntArray(256) { if (it == 0) 0 else (180.0 * 4096 / (6.0 * it)).roundToInt() }
    private val SDIV = IntArray(256) { if (it == 0) 0 else ((255 shl 12) / it) }

    /** Hasil dipaketkan: H shl 16 | S shl 8 | V. */
    fun hsv(rgb: Int): Int {
        val r = (rgb shr 16) and 255
        val g = (rgb shr 8) and 255
        val b = rgb and 255
        val v = maxOf(r, g, b)
        val mn = minOf(r, g, b)
        val diff = v - mn
        val s = (diff * SDIV[v] + (1 shl 11)) shr 12
        var h = when {
            diff == 0 -> 0
            v == r -> g - b
            v == g -> b - r + 2 * diff
            else -> r - g + 4 * diff
        }
        h = (h * HDIV[diff] + (1 shl 11)) shr 12
        if (h < 0) h += 180
        return (h shl 16) or (s shl 8) or v
    }

    fun gray(rgb: Int): Int {
        val r = (rgb shr 16) and 255
        val g = (rgb shr 8) and 255
        val b = rgb and 255
        return (r * 4899 + g * 9617 + b * 1868 + 8192) shr 14
    }

    fun hOf(p: Int) = p shr 16
    fun sOf(p: Int) = (p shr 8) and 255
    fun vOf(p: Int) = p and 255
}
