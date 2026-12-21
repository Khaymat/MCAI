package com.mcai.nextopp

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import com.mcai.nextopp.core.RoundEvent
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Riwayat match di SQLite dan ekspor JSON kompatibel dengan prototype/schedule_model.py. */
class Logger(ctx: Context) : SQLiteOpenHelper(ctx, "riwayat.db", null, 1) {
    private var matchId = -1L
    private var matchSource = "live"
    private val roundEvents = ArrayList<RoundEvent>()
    private var exported = false

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE match(id INTEGER PRIMARY KEY, source TEXT, created REAL)")
        db.execSQL("CREATE TABLE prediction(match_id INT, round_idx INT, t_sec INT, alive INT, candidates TEXT, top1 TEXT, actual TEXT, rank INT, hit1 INT, hit3 INT, p_actual REAL)")
        db.execSQL("CREATE TABLE pairing(match_id INT, round_idx INT, t_sec INT, a TEXT, b TEXT)")
        db.execSQL("CREATE TABLE pve(match_id INT, t_start INT, t_end INT)")
    }

    override fun onUpgrade(db: SQLiteDatabase, o: Int, n: Int) {}

    fun startMatch(source: String) {
        matchSource = source
        roundEvents.clear()
        exported = false
        val v = ContentValues().apply { put("source", source); put("created", System.currentTimeMillis() / 1000.0) }
        matchId = writableDatabase.insert("match", null, v)
    }

    fun logRound(e: RoundEvent) {
        if (matchId < 0) return
        roundEvents.add(e)
        val db = writableDatabase
        val top1 = e.candidates.keys.firstOrNull()
        val pAct = e.candidates[e.actual] ?: 0.0
        val cj = JSONObject()
        e.candidates.forEach { (k, v) -> cj.put(k, Math.round(v * 1000) / 1000.0) }
        db.insert("prediction", null, ContentValues().apply {
            put("match_id", matchId); put("round_idx", e.index); put("t_sec", e.t0); put("alive", e.alive.size)
            put("candidates", cj.toString()); put("top1", top1); put("actual", e.actual); put("rank", e.rank)
            put("hit1", if (e.rank == 1) 1 else 0); put("hit3", if (e.rank in 1..3) 1 else 0); put("p_actual", pAct)
        })
        for ((a, b) in e.pairs) db.insert("pairing", null, ContentValues().apply {
            put("match_id", matchId); put("round_idx", e.index); put("t_sec", e.t0); put("a", a); put("b", b)
        })
    }

    fun logMonster(tStart: Int, tEnd: Int) {
        if (matchId < 0) return
        writableDatabase.insert("pve", null, ContentValues().apply {
            put("match_id", matchId); put("t_start", tStart); put("t_end", tEnd)
        })
    }

    /** Ekspor ronde match aktif ke JSON agar bisa langsung dipakai melatih ulang model. */
    fun exportMatchJson(ctx: Context, me: String): File? {
        if (exported || matchId < 0 || roundEvents.isEmpty()) return null
        return try {
            val dir = ctx.getExternalFilesDir("matches") ?: return null
            if (!dir.exists()) dir.mkdirs()
            val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
            val out = File(dir, "match_${matchId}_$stamp.json")
            val rounds = JSONObject()
            val t0s = JSONObject()
            val aliveObj = JSONObject()
            roundEvents.forEachIndexed { idx, e ->
                val lab = "R%02d".format(idx + 1)
                val prs = JSONArray()
                for ((a, b) in e.pairs) prs.put(JSONArray().put(a).put(b))
                rounds.put(lab, prs)
                t0s.put(lab, e.t0)
                val al = JSONArray()
                e.alive.sorted().forEach { al.put(it) }
                aliveObj.put(lab, al)
            }
            val root = JSONObject().apply {
                put("source", matchSource)
                put("me", me)
                put("rounds", rounds)
                put("t0", t0s)
                put("alive", aliveObj)
                put("breaks", JSONArray())
            }
            out.writeText(root.toString(2))
            exported = true
            out
        } catch (_: Exception) {
            null
        }
    }
}
