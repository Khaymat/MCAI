package com.mcai.nextopp

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import com.mcai.nextopp.core.NativeCore

class MainActivity : Activity() {
    private val REQ_CAPTURE = 1
    private val REQ_NOTIF = 2

    private val colBg = Color.parseColor("#0D1117")
    private val colSurface = Color.parseColor("#161B22")
    private val colBorder = Color.parseColor("#2B333F")
    private val colText = Color.parseColor("#F0F4F8")
    private val colMuted = Color.parseColor("#9BA6B5")
    private val colAccent = Color.parseColor("#F5B731")
    private val colGreen = Color.parseColor("#3FB950")
    private val colRed = Color.parseColor("#E5534B")

    private var swRecord: Switch? = null
    private var badgeStatus: TextView? = null
    private var tvPermValue: TextView? = null
    private var btnPerm: Button? = null

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun roundBg(fill: Int, stroke: Int = Color.TRANSPARENT, strokeDp: Int = 0, radiusDp: Int = 12): GradientDrawable =
        GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(radiusDp).toFloat()
            setColor(fill)
            if (strokeDp > 0) setStroke(dp(strokeDp), stroke)
        }

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        window.statusBarColor = colBg
        window.navigationBarColor = colBg

        val scroll = ScrollView(this).apply {
            setBackgroundColor(colBg)
            isFillViewport = true
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(28), dp(20), dp(24))
        }

        // Header: identitas MCAI + indikator status nyata
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, dp(20))
        }
        val titleCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        titleCol.addView(TextView(this).apply {
            text = "MCAI"
            textSize = 26f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(colText)
            letterSpacing = 0.04f
        })
        titleCol.addView(TextView(this).apply {
            text = "Prediksi lawan Magic Chess Go Go"
            textSize = 13f
            setTextColor(colMuted)
            setPadding(0, dp(2), 0, 0)
        })
        val badge = TextView(this).apply {
            textSize = 11f
            typeface = Typeface.DEFAULT_BOLD
            setPadding(dp(10), dp(5), dp(10), dp(5))
        }
        badgeStatus = badge
        header.addView(titleCol)
        header.addView(badge)
        root.addView(header)

        // Kartu status sistem (izin overlay & engine aktif)
        val statusCard = card()
        val permRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, dp(10))
        }
        val permTextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        permTextCol.addView(label("Izin overlay"))
        val pv = TextView(this).apply {
            textSize = 14f
            typeface = Typeface.DEFAULT_BOLD
        }
        tvPermValue = pv
        permTextCol.addView(pv)
        val permBtn = Button(this).apply {
            text = "Atur"
            isAllCaps = false
            textSize = 13f
            setTextColor(colText)
            background = roundBg(colBg, colBorder, 1, 8)
            minHeight = dp(40)
            minimumHeight = dp(40)
            setPadding(dp(16), 0, dp(16), 0)
            setOnClickListener { openOverlaySettings() }
        }
        btnPerm = permBtn
        permRow.addView(permTextCol)
        permRow.addView(permBtn)
        statusCard.addView(permRow)

        statusCard.addView(hairline())

        val engRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(10), 0, 0)
        }
        engRow.addView(label("Engine deteksi").apply {
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        })
        engRow.addView(TextView(this).apply {
            text = if (NativeCore.isAvailable) "Rust native" else "Kotlin fallback"
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(if (NativeCore.isAvailable) colAccent else colMuted)
        })
        statusCard.addView(engRow)
        root.addView(statusCard, lpGap(12))

        // Kartu perekaman mandiri
        val recCard = card()
        val sw = Switch(this).apply {
            text = "Rekam layar & data match (.mp4 + .json)"
            textSize = 14f
            setTextColor(colText)
            isChecked = true
            minHeight = dp(48)
        }
        swRecord = sw
        recCard.addView(sw)
        recCard.addView(TextView(this).apply {
            text = "Video: Movies/NextOpp/\nData ronde: Android/data/$packageName/files/matches/"
            textSize = 12f
            setTextColor(colMuted)
            setLineSpacing(dp(2).toFloat(), 1f)
            setPadding(0, dp(4), 0, 0)
        })
        root.addView(recCard, lpGap(16))

        // Tombol utama dan sekunder
        val btnStart = Button(this).apply {
            text = "Mulai MCAI"
            isAllCaps = false
            textSize = 15f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(colBg)
            background = roundBg(colAccent, radiusDp = 10)
            minHeight = dp(50)
            minimumHeight = dp(50)
            setOnClickListener { startCaptureFlow() }
        }
        root.addView(btnStart, lpGap(10))

        val btnStop = Button(this).apply {
            text = "Berhenti"
            isAllCaps = false
            textSize = 14f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(colText)
            background = roundBg(colSurface, colRed, 1, 10)
            minHeight = dp(48)
            minimumHeight = dp(48)
            setOnClickListener {
                startService(Intent(this@MainActivity, CaptureService::class.java).setAction(CaptureService.ACTION_STOP))
                refreshStatus()
            }
        }
        root.addView(btnStop, lpGap(20))

        // Panduan singkat langsung ke tindakan
        root.addView(TextView(this).apply {
            text = "Cara pakai"
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(colText)
            setPadding(dp(2), 0, 0, dp(6))
        })
        root.addView(TextView(this).apply {
            text = "1. Buka MCAI sebelum match dimulai.\n" +
                "2. Diamkan daftar 8 pemain di lobi sekitar 10 detik.\n" +
                "3. Lihat kandidat #1 sampai #3 di panel kiri atas."
            textSize = 13f
            setTextColor(colMuted)
            setLineSpacing(dp(4).toFloat(), 1f)
            setPadding(dp(2), 0, 0, 0)
        })

        scroll.addView(root)
        setContentView(scroll)

        if (Build.VERSION.SDK_INT >= 33) {
            requestPermissions(arrayOf("android.permission.POST_NOTIFICATIONS"), REQ_NOTIF)
        }
        refreshStatus()
    }

    override fun onResume() {
        super.onResume()
        refreshStatus()
    }

    private fun refreshStatus() {
        val hasOverlay = Settings.canDrawOverlays(this)
        val running = CaptureService.isRunning
        tvPermValue?.text = if (hasOverlay) "Aktif" else "Belum aktif"
        tvPermValue?.setTextColor(if (hasOverlay) colGreen else colRed)
        btnPerm?.visibility = if (hasOverlay) View.GONE else View.VISIBLE

        val b = badgeStatus ?: return
        when {
            running -> {
                b.text = "AKTIF"
                b.setTextColor(colBg)
                b.background = roundBg(colAccent, radiusDp = 6)
            }
            hasOverlay -> {
                b.text = "SIAP"
                b.setTextColor(colGreen)
                b.background = roundBg(colSurface, colGreen, 1, 6)
            }
            else -> {
                b.text = "IZIN"
                b.setTextColor(colRed)
                b.background = roundBg(colSurface, colRed, 1, 6)
            }
        }
    }

    private fun card(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = roundBg(colSurface, colBorder, 1, 12)
        setPadding(dp(16), dp(14), dp(16), dp(14))
    }

    private fun label(s: String): TextView = TextView(this).apply {
        text = s
        textSize = 12f
        setTextColor(colMuted)
    }

    private fun hairline(): View = View(this).apply {
        layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1))
        setBackgroundColor(colBorder)
    }

    private fun lpGap(bottomDp: Int): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dp(bottomDp)
        }

    private fun openOverlaySettings() {
        startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:$packageName")))
    }

    private fun startCaptureFlow() {
        if (!Settings.canDrawOverlays(this)) {
            openOverlaySettings()
            return
        }
        val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        startActivityForResult(mpm.createScreenCaptureIntent(), REQ_CAPTURE)
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(req: Int, res: Int, data: Intent?) {
        super.onActivityResult(req, res, data)
        if (req == REQ_CAPTURE && res == RESULT_OK && data != null) {
            val i = Intent(this, CaptureService::class.java)
                .setAction(CaptureService.ACTION_START)
                .putExtra(CaptureService.EXTRA_CODE, res)
                .putExtra(CaptureService.EXTRA_DATA, data)
                .putExtra(CaptureService.EXTRA_RECORD, swRecord?.isChecked ?: true)
            startForegroundService(i)
            moveTaskToBack(true)
        }
    }
}
