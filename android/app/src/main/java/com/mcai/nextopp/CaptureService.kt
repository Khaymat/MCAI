package com.mcai.nextopp

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.SystemClock
import android.util.Log
import android.view.Gravity
import android.view.WindowManager
import com.mcai.nextopp.core.Engine
import com.mcai.nextopp.core.Frame
import com.mcai.nextopp.core.NativeCore
import com.mcai.nextopp.core.Phase
import com.mcai.nextopp.core.RoundEvent
import com.mcai.nextopp.core.Status

/**
 * Menangkap layar (MediaProjection) sekali per detik, memprosesnya lewat core Rust (fallback Kotlin),
 * dan merekam MP4 + JSON match secara mandiri dari VirtualDisplay tunggal (patuh Android 14+).
 */
class CaptureService : Service() {
    companion object {
        const val ACTION_START = "start"
        const val ACTION_STOP = "stop"
        const val EXTRA_CODE = "code"
        const val EXTRA_DATA = "data"
        const val EXTRA_RECORD = "record"
        private const val CH = "capture"
        private const val NOTIF_ID = 7
        private const val LIST_X = 1840
        private const val TOP_X0 = 800
        private const val TOP_X1 = 1300
        private const val TOP_H = 90
        @Volatile var isRunning: Boolean = false
            private set
    }

    private var projection: MediaProjection? = null
    private var vd: VirtualDisplay? = null
    private var reader: ImageReader? = null
    private var thread: HandlerThread? = null
    private var overlay: OverlayView? = null
    private var wm: WindowManager? = null
    private var logger: Logger? = null
    private var recorder: ScreenRecorder? = null
    private var recordEnabled = true
    private var exportedOnOver = false
    private var nativeCore: NativeCore? = null
    private var kotlinEngine: Engine? = null
    private var kotlinFrame: Frame? = null
    private var lastMs = 0L
    private var sec = 0
    @Volatile private var busy = false
    private var matchStarted = false
    private var loggedEvents = 0
    private var monsterFrom = -1
    private var lastPhase: Phase? = null

    override fun onBind(i: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) { stopSelf(); return START_NOT_STICKY }
        if (projection != null) return START_NOT_STICKY
        recordEnabled = intent?.getBooleanExtra(EXTRA_RECORD, true) ?: true
        if (NativeCore.isAvailable) {
            try {
                nativeCore = NativeCore("Saya")
                Log.i("MCAI", "engine=rust")
            } catch (e: Throwable) {
                Log.e("MCAI", "NativeCore init failed, fallback Kotlin", e)
                kotlinEngine = Engine("Saya")
                kotlinFrame = Frame()
            }
        } else {
            Log.i("MCAI", "engine=kotlin")
            kotlinEngine = Engine("Saya")
            kotlinFrame = Frame()
        }
        startForegroundCompat()
        val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val data = intent?.getParcelableExtra<Intent>(EXTRA_DATA)
        val code = intent?.getIntExtra(EXTRA_CODE, 0) ?: 0
        if (data == null) { stopSelf(); return START_NOT_STICKY }
        projection = mpm.getMediaProjection(code, data)
        projection?.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() { stopSelf() }
        }, Handler(mainLooper))
        logger = Logger(this)
        startOverlay()
        startCapture()
        return START_NOT_STICKY
    }

    private fun startForegroundCompat() {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(NotificationChannel(CH, "Penangkap layar", NotificationManager.IMPORTANCE_LOW))
        val text = if (recordEnabled) "Membaca & merekam match" else "Membaca daftar pemain"
        val n = Notification.Builder(this, CH)
            .setContentTitle("MCAI aktif")
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_launcher_mcai)
            .build()
        if (Build.VERSION.SDK_INT >= 29)
            startForeground(NOTIF_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        else startForeground(NOTIF_ID, n)
    }

    private fun startOverlay() {
        wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        val prefs = getSharedPreferences("mcai_prefs", Context.MODE_PRIVATE)
        val dens = resources.displayMetrics.density
        val defaultX = (170 * dens).toInt()
        val defaultY = (6 * dens).toInt()
        val v = OverlayView(this)
        val lp = WindowManager.LayoutParams(
            WindowManager.LayoutParams.WRAP_CONTENT, WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT,
        )
        lp.gravity = Gravity.TOP or Gravity.START
        lp.x = prefs.getInt("overlay_x", defaultX).coerceAtLeast(0)
        lp.y = prefs.getInt("overlay_y", defaultY).coerceAtLeast(0)
        // Geser bebas dan simpan posisi terakhir agar tidak menutupi papan atau sinergi
        v.onMove = { dx, dy ->
            lp.x = (lp.x + dx).coerceAtLeast(0)
            lp.y = (lp.y + dy).coerceAtLeast(0)
            try { wm?.updateViewLayout(v, lp) } catch (_: Exception) {}
        }
        v.onDragEnd = {
            prefs.edit().putInt("overlay_x", lp.x).putInt("overlay_y", lp.y).apply()
        }
        v.onToggle = {
            try { wm?.updateViewLayout(v, lp) } catch (_: Exception) {}
        }
        wm?.addView(v, lp)
        overlay = v
    }

    private fun realDisplaySize(): Pair<Int, Int> {
        val wwm = wm ?: (getSystemService(Context.WINDOW_SERVICE) as WindowManager)
        return if (Build.VERSION.SDK_INT >= 30) {
            val b = wwm.maximumWindowMetrics.bounds
            maxOf(b.width(), b.height()) to minOf(b.width(), b.height())
        } else {
            val real = android.util.DisplayMetrics()
            @Suppress("DEPRECATION")
            wwm.defaultDisplay.getRealMetrics(real)
            maxOf(real.widthPixels, real.heightPixels) to minOf(real.widthPixels, real.heightPixels)
        }
    }

    private fun startCapture() {
        val (w, h) = realDisplaySize()
        val densityDpi = resources.displayMetrics.densityDpi
        if (recordEnabled) {
            val sr = ScreenRecorder(this, w, h)
            if (sr.start()) recorder = sr
        }
        isRunning = true
        val t = HandlerThread("capture").also { it.start() }
        thread = t
        val handler = Handler(t.looper)
        val r = ImageReader.newInstance(w, h, PixelFormat.RGBA_8888, 2)
        reader = r
        vd = projection?.createVirtualDisplay(
            "nextopp", w, h, densityDpi, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            r.surface, object : VirtualDisplay.Callback() {}, handler,
        )
        r.setOnImageAvailableListener({ rd ->
            val img = rd.acquireLatestImage() ?: return@setOnImageAvailableListener
            try {
                val now = SystemClock.elapsedRealtime()
                if (busy || now - lastMs < 1000) return@setOnImageAvailableListener
                lastMs = now
                busy = true
                val plane = img.planes[0]
                recorder?.writeFrame(plane.buffer, plane.rowStride, plane.pixelStride, img.width, img.height)
                val nc = nativeCore
                if (nc != null) {
                    val (st, newEvents) = nc.feedRgba(plane.buffer, plane.rowStride, plane.pixelStride, img.width, img.height, sec)
                    handleStep(st, newEvents)
                } else {
                    val fr = kotlinFrame!!
                    copyToFrame(fr, plane.buffer, plane.rowStride, plane.pixelStride, img.width, img.height)
                    val eng = kotlinEngine!!
                    val st = eng.feed(fr, sec)
                    val newEvents = eng.events.subList(loggedEvents, eng.events.size).toList()
                    loggedEvents = eng.events.size
                    handleStep(st, newEvents)
                }
            } catch (e: Throwable) {
                Log.e("MCAI", "frame error t=$sec", e)
            } finally {
                busy = false
                img.close()
            }
        }, handler)
    }

    private fun copyToFrame(frame: Frame, buf: java.nio.ByteBuffer, rowStride: Int, pixStride: Int, sw: Int, sh: Int) {
        val s = 1080.0 / sh
        val scaledW = sw * s
        val off = scaledW - Frame.W
        fun put(dx: Int, dy: Int) {
            val sx = ((dx + off) / s).toInt()
            val sy = (dy / s).toInt()
            if (sx < 0 || sx >= sw || sy >= sh) { frame.px[dy * Frame.W + dx] = 0; return }
            val o = sy * rowStride + sx * pixStride
            frame.px[dy * Frame.W + dx] = ((buf.get(o).toInt() and 255) shl 16) or
                ((buf.get(o + 1).toInt() and 255) shl 8) or (buf.get(o + 2).toInt() and 255)
        }
        for (y in 0 until Frame.H) for (x in LIST_X until Frame.W) put(x, y)
        for (y in 0 until TOP_H) for (x in TOP_X0 until TOP_X1) put(x, y)
    }

    private fun handleStep(st: Status, newEvents: List<RoundEvent>) {
        if (st.phase != lastPhase) {
            Log.i("MCAI", "t=${st.t} phase=${st.phase} r=${st.round} alive=${st.alive} diag=${st.diag}")
            lastPhase = st.phase
        }
        val lg = logger
        if (!matchStarted && st.phase != Phase.WAIT_LOBBY) { lg?.startMatch("live"); matchStarted = true }
        for (ev in newEvents) {
            Log.i("MCAI", "event #${ev.index + 1} actual=${ev.actual} rank=${ev.rank}")
            lg?.logRound(ev)
        }
        if (st.phase == Phase.MONSTER) { if (monsterFrom < 0) monsterFrom = sec }
        else if (monsterFrom >= 0) { lg?.logMonster(monsterFrom, sec - 1); monsterFrom = -1 }
        if (st.phase == Phase.OVER && !exportedOnOver) {
            exportedOnOver = true
            lg?.exportMatchJson(this, "Saya")
        }
        overlay?.update(st, recorder != null)
        sec++
    }

    override fun onDestroy() {
        isRunning = false
        try { vd?.release() } catch (_: Exception) {}
        try { reader?.close() } catch (_: Exception) {}
        try { projection?.stop() } catch (_: Exception) {}
        try { overlay?.let { wm?.removeView(it) } } catch (_: Exception) {}
        thread?.quitSafely()
        recorder?.stop()
        recorder = null
        nativeCore?.close()
        nativeCore = null
        logger?.exportMatchJson(this, "Saya")
        logger?.close()
        super.onDestroy()
    }
}
