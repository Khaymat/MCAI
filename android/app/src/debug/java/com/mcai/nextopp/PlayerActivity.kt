package com.mcai.nextopp

import android.app.Activity
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.widget.VideoView

/** Hanya build debug: memutar rekaman layar landscape agar alur tangkap-layar bisa diuji di emulator. */
class PlayerActivity : Activity() {
    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val v = VideoView(this)
        setContentView(v)
        v.systemUiVisibility = View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        v.setVideoURI(Uri.fromFile(java.io.File(intent.getStringExtra("path") ?: return)))
        v.start()
    }
}
