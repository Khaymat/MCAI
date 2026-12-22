package com.mcai.nextopp.core

import org.json.JSONObject
import java.io.Closeable
import java.nio.ByteBuffer

/** Wrapper tipis menuju core Rust (libnextopp_core.so) dengan pembacaan ByteBuffer zero-copy. */
class NativeCore(
    me: String,
    gmaxHi: Int = 210,
    stableMin: Double = 0.72,
) : Closeable {
    companion object {
        val isAvailable: Boolean = try {
            System.loadLibrary("nextopp_core")
            true
        } catch (_: UnsatisfiedLinkError) {
            false
        }

        @JvmStatic private external fun nativeCreate(me: String, gmaxHi: Int, stableMin: Double): Long
        @JvmStatic private external fun nativeDestroy(handle: Long)
        @JvmStatic private external fun nativeFeedRgba(
            handle: Long,
            buf: ByteBuffer,
            rowStride: Int,
            pixStride: Int,
            srcW: Int,
            srcH: Int,
            tSec: Int,
        ): String
        @JvmStatic private external fun nativeGlyph(handle: Long, name: String): FloatArray?
    }

    private var handle: Long = nativeCreate(me, gmaxHi, stableMin)
    private val glyphCache = HashMap<String, FloatArray>()

    fun feedRgba(
        buf: ByteBuffer,
        rowStride: Int,
        pixStride: Int,
        srcW: Int,
        srcH: Int,
        tSec: Int,
    ): Pair<Status, List<RoundEvent>> {
        val raw = nativeFeedRgba(handle, buf, rowStride, pixStride, srcW, srcH, tSec)
        val obj = JSONObject(raw)
        val phase = Phase.valueOf(obj.getString("phase"))
        val t = obj.getInt("t")
        val round = obj.getInt("round")
        val alive = obj.getInt("alive")
        val diag = obj.optString("diag", "")
        val opp = if (obj.isNull("opp")) null else obj.getString("opp")

        val nextList = ArrayList<Pair<String, Double>>()
        val nextArr = obj.getJSONArray("next")
        for (i in 0 until nextArr.length()) {
            val item = nextArr.getJSONArray(i)
            val name = item.getString(0)
            val prob = item.getDouble(1)
            nextList.add(name to prob)
            ensureGlyph(name)
        }
        if (opp != null) ensureGlyph(opp)

        val events = ArrayList<RoundEvent>()
        val evArr = obj.getJSONArray("events")
        for (i in 0 until evArr.length()) {
            val eo = evArr.getJSONObject(i)
            val prs = ArrayList<Pair<String, String>>()
            val pa = eo.getJSONArray("pairs")
            for (j in 0 until pa.length()) {
                val pair = pa.getJSONArray(j)
                prs.add(pair.getString(0) to pair.getString(1))
            }
            val alSet = HashSet<String>()
            val aa = eo.getJSONArray("alive")
            for (j in 0 until aa.length()) alSet.add(aa.getString(j))
            val cand = LinkedHashMap<String, Double>()
            val co = eo.getJSONObject("cand")
            val keys = co.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                cand[k] = co.getDouble(k)
            }
            val actual = if (eo.isNull("actual")) null else eo.getString("actual")
            events.add(RoundEvent(eo.getInt("i"), eo.getInt("t0"), prs, alSet, cand, actual, eo.getInt("rank")))
        }

        val st = Status(phase, t, round, opp, nextList, alive, glyphCache, diag)
        return st to events
    }

    private fun ensureGlyph(name: String) {
        if (name == BYE || name in glyphCache) return
        val g = nativeGlyph(handle, name)
        if (g != null && g.size == Vision.GH * Vision.GW) {
            glyphCache[name] = g
        }
    }

    override fun close() {
        val h = handle
        if (h != 0L) {
            handle = 0L
            nativeDestroy(h)
        }
    }
}
