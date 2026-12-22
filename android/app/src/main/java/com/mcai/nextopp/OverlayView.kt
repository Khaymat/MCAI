package com.mcai.nextopp

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import com.mcai.nextopp.core.BYE
import com.mcai.nextopp.core.Phase
import com.mcai.nextopp.core.Status
import kotlin.math.abs

/** Panel ringkas MCAI: bisa digeser bebas dan diketuk untuk diciutkan jadi 1 baris. */
class OverlayView(ctx: Context) : View(ctx) {
    @Volatile var status: Status? = null
    @Volatile var recording: Boolean = false
    var collapsed: Boolean = false
    var onMove: ((dx: Int, dy: Int) -> Unit)? = null
    var onDragEnd: (() -> Unit)? = null
    var onToggle: (() -> Unit)? = null

    private val d = ctx.resources.displayMetrics.density
    private val bg = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(196, 13, 17, 23) }
    private val border = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(210, 47, 58, 74)
        style = Paint.Style.STROKE
        strokeWidth = 1f * d
    }
    private val divider = Paint().apply { color = Color.argb(180, 38, 48, 64) }
    private val brand = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(245, 183, 49)
        textSize = 10.5f * d
        isFakeBoldText = true
    }
    private val txt = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(240, 244, 248); textSize = 10.5f * d }
    private val dim = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(165, 176, 192); textSize = 9.5f * d }
    private val rankTop = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(245, 183, 49)
        textSize = 10.5f * d
        isFakeBoldText = true
    }
    private val rankDim = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(160, 170, 186); textSize = 9.5f * d }
    private val rowTopBg = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(40, 245, 183, 49) }
    private val barTop = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(245, 183, 49) }
    private val bar = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(63, 185, 80) }
    private val recDot = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(229, 83, 75) }
    private val cache = HashMap<String, Bitmap>()

    private var downX = 0f
    private var downY = 0f
    private var lastX = 0f
    private var lastY = 0f
    private var dragging = false
    private val touchSlop = 6f * d

    private fun glyph(name: String, g: FloatArray): Bitmap = cache.getOrPut(name) {
        val px = IntArray(g.size) { val a = (g[it].coerceIn(0f, 1f) * 255).toInt(); Color.argb(255, a, a, a) }
        Bitmap.createBitmap(px, 160, 34, Bitmap.Config.ARGB_8888)
    }

    fun update(s: Status, isRecording: Boolean = recording) {
        status = s
        recording = isRecording
        postInvalidate()
    }

    override fun onTouchEvent(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = ev.rawX
                downY = ev.rawY
                lastX = ev.rawX
                lastY = ev.rawY
                dragging = false
                return true
            }
            MotionEvent.ACTION_MOVE -> {
                if (!dragging && (abs(ev.rawX - downX) > touchSlop || abs(ev.rawY - downY) > touchSlop)) {
                    dragging = true
                }
                if (dragging) {
                    val dx = (ev.rawX - lastX).toInt()
                    val dy = (ev.rawY - lastY).toInt()
                    lastX = ev.rawX
                    lastY = ev.rawY
                    if (dx != 0 || dy != 0) onMove?.invoke(dx, dy)
                }
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                if (dragging) {
                    onDragEnd?.invoke()
                } else {
                    collapsed = !collapsed
                    requestLayout()
                    invalidate()
                    onToggle?.invoke()
                }
                dragging = false
                return true
            }
        }
        return super.onTouchEvent(ev)
    }

    override fun onMeasure(w: Int, h: Int) {
        if (collapsed) {
            setMeasuredDimension((162 * d).toInt(), (28 * d).toInt())
        } else {
            setMeasuredDimension((204 * d).toInt(), (116 * d).toInt())
        }
    }

    override fun onDraw(c: Canvas) {
        val rect = RectF(0.5f * d, 0.5f * d, width - 0.5f * d, height - 0.5f * d)
        val rad = if (collapsed) 8 * d else 9 * d
        c.drawRoundRect(rect, rad, rad, bg)
        c.drawRoundRect(rect, rad, rad, border)

        val x = 8 * d
        val s = status

        if (collapsed) {
            drawCollapsed(c, s, x)
            return
        }

        // Header ringkas: merek, info ronde, REC, dan tombol visual ciutkan
        c.drawText("MCAI", x, 15 * d, brand)
        if (s != null && s.phase != Phase.WAIT_LOBBY && s.phase != Phase.OVER) {
            c.drawText("R${s.round + 1} • ${s.alive}", x + 33 * d, 14.5f * d, dim)
        }
        if (recording) {
            c.drawCircle(width - 28 * d, 11.5f * d, 2.8f * d, recDot)
        }
        c.drawText("−", width - 16 * d, 15.5f * d, dim)
        c.drawRect(x, 21 * d, width - x, 22 * d, divider)

        var y = 36 * d
        if (s == null || s.phase == Phase.WAIT_LOBBY) {
            c.drawText("Lobi 8 pemain...", x, y, txt)
            val sub = if (s != null && s.diag.isNotEmpty()) s.diag else "Tahan ~5 detik di babak I-1"
            c.drawText(sub, x, y + 14 * d, dim)
            return
        }
        if (s.phase == Phase.OVER) {
            c.drawText("Match selesai", x, y, txt)
            c.drawText("Data tersimpan", x, y + 14 * d, dim)
            return
        }

        when (s.phase) {
            Phase.MONSTER -> {
                c.drawText("Ronde monster", x, y, txt)
                c.drawText("Tanpa lawan PvP", x, y + 14 * d, dim)
            }
            Phase.DUEL -> {
                c.drawText("Lawan sekarang", x, y - 1 * d, dim)
                row(c, s, s.opponentNow, null, null, x, y + 5 * d)
            }
            else -> {
                if (s.next.isEmpty()) {
                    c.drawText("Menghitung lawan...", x, y, dim)
                } else {
                    var yy = 27 * d
                    for ((idx, pair) in s.next.take(3).withIndex()) {
                        yy = row(c, s, pair.first, pair.second, idx + 1, x, yy)
                    }
                }
            }
        }
    }

    private fun drawCollapsed(c: Canvas, s: Status?, x: Float) {
        c.drawText("MCAI", x, 17.5f * d, brand)
        val rightEdge = if (recording) {
            c.drawCircle(width - 12 * d, 14 * d, 2.8f * d, recDot)
            width - 20 * d
        } else {
            width - 10 * d
        }
        val infoX = x + 32 * d
        when {
            s == null || s.phase == Phase.WAIT_LOBBY -> {
                val lbl = if (s != null && s.diag.isNotEmpty()) s.diag else "Lobi..."
                c.drawText(lbl, infoX, 17.5f * d, dim)
            }
            s.phase == Phase.OVER -> c.drawText("Selesai", infoX, 17.5f * d, dim)
            s.phase == Phase.MONSTER -> c.drawText("Monster", infoX, 17.5f * d, txt)
            s.phase == Phase.DUEL -> drawMiniTarget(c, s, s.opponentNow, null, infoX, rightEdge)
            else -> {
                val top = s.next.firstOrNull()
                if (top != null) {
                    c.drawText("#1", infoX, 17.5f * d, rankTop)
                    drawMiniTarget(c, s, top.first, top.second, infoX + 16 * d, rightEdge)
                } else {
                    c.drawText("R${s.round + 1}", infoX, 17.5f * d, dim)
                }
            }
        }
    }

    private fun drawMiniTarget(c: Canvas, s: Status, name: String?, p: Double?, x: Float, rightEdge: Float) {
        val pctW = if (p != null) 28 * d else 0f
        val maxGlyphW = (rightEdge - x - pctW).coerceAtLeast(36 * d)
        when {
            name == null -> c.drawText("...", x, 17.5f * d, dim)
            name == BYE -> c.drawText("Mirror", x, 17.5f * d, txt)
            else -> s.glyphs[name]?.let { g ->
                c.drawBitmap(glyph(name, g), null, RectF(x, 5 * d, x + maxGlyphW, 22 * d), null)
            }
        }
        if (p != null) {
            c.drawText("${Math.round(p * 100)}%", rightEdge - 24 * d, 17.5f * d, rankTop)
        }
    }

    private fun row(c: Canvas, s: Status, name: String?, p: Double?, rank: Int?, x: Float, y: Float): Float {
        val h = 25 * d
        val isTop = rank == 1
        if (isTop) {
            c.drawRoundRect(RectF(x - 2 * d, y + 1 * d, width - x + 2 * d, y + h - 2 * d), 4 * d, 4 * d, rowTopBg)
        }
        var nx = x
        if (rank != null) {
            c.drawText("#$rank", x + 1 * d, y + 16 * d, if (isTop) rankTop else rankDim)
            nx = x + 19 * d
        }
        if (name == null) {
            c.drawText("...", nx, y + 16 * d, dim)
            return y + h
        }
        val glyphW = if (p != null) 80 * d else (width - nx - x - 4 * d)
        if (name == BYE) {
            c.drawText("Mirror", nx, y + 16 * d, txt)
        } else {
            s.glyphs[name]?.let { g ->
                c.drawBitmap(glyph(name, g), null, RectF(nx, y + 2 * d, nx + glyphW, y + 21 * d), null)
            }
        }
        if (p != null) {
            val barX = nx + 84 * d
            val bw = (p * 48 * d).toFloat().coerceAtLeast(3 * d)
            c.drawRoundRect(RectF(barX, y + 8 * d, barX + bw, y + 16 * d), 2.5f * d, 2.5f * d, if (isTop) barTop else bar)
            c.drawText("${Math.round(p * 100)}%", barX + 52 * d, y + 16 * d, if (isTop) rankTop else txt)
        }
        return y + h
    }
}
