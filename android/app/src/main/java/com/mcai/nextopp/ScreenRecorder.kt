package com.mcai.nextopp

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Rect
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.view.Surface
import java.io.File
import java.nio.ByteBuffer
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Perekam layar 1 fps mandiri (H.264 MP4) yang memakan buffer dari ImageReader yang sama,
 * sehingga tidak membuat VirtualDisplay kedua (patuh batasan Android 14+).
 */
class ScreenRecorder(
    private val ctx: Context,
    srcW: Int,
    srcH: Int,
) {
    private val outW: Int
    private val outH: Int
    private var codec: MediaCodec? = null
    private var inputSurface: Surface? = null
    private var muxer: MediaMuxer? = null
    private var trackIdx = -1
    private var muxerStarted = false
    private var bitmap: Bitmap? = null
    private var rowBuf: ByteArray? = null
    private var frameCount = 0
    private var lastPtsUs = -1L
    private var mediaUri: Uri? = null
    private var pfd: ParcelFileDescriptor? = null
    private var fallbackFile: File? = null
    var savedLabel: String? = null
        private set
    private val bufInfo = MediaCodec.BufferInfo()

    init {
        val maxW = 1280
        val scale = if (srcW > maxW) maxW.toDouble() / srcW else 1.0
        // Dimensi H.264 wajib genap
        outW = ((srcW * scale).toInt() and 1.inv()).coerceAtLeast(2)
        outH = ((srcH * scale).toInt() and 1.inv()).coerceAtLeast(2)
    }

    fun start(): Boolean {
        return try {
            val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
            val fileName = "mcgg_$stamp.mp4"
            val mx = createMuxer(fileName) ?: return false
            val fmt = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, outW, outH).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
                setInteger(MediaFormat.KEY_BIT_RATE, 1_500_000)
                setInteger(MediaFormat.KEY_FRAME_RATE, 1)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
            }
            val enc = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            enc.configure(fmt, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            val surf = enc.createInputSurface()
            enc.start()
            muxer = mx
            codec = enc
            inputSurface = surf
            true
        } catch (_: Exception) {
            release()
            false
        }
    }

    private fun createMuxer(fileName: String): MediaMuxer? {
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                val cv = ContentValues().apply {
                    put(MediaStore.Video.Media.DISPLAY_NAME, fileName)
                    put(MediaStore.Video.Media.MIME_TYPE, "video/mp4")
                    put(MediaStore.Video.Media.RELATIVE_PATH, Environment.DIRECTORY_MOVIES + "/NextOpp")
                    put(MediaStore.Video.Media.IS_PENDING, 1)
                }
                val uri = ctx.contentResolver.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, cv)
                if (uri != null) {
                    val fd = ctx.contentResolver.openFileDescriptor(uri, "w")
                    if (fd != null) {
                        mediaUri = uri
                        pfd = fd
                        savedLabel = "Movies/NextOpp/$fileName"
                        return MediaMuxer(fd.fileDescriptor, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
                    }
                }
            } catch (_: Exception) {
                cleanupMediaUri()
            }
        }
        val dir = ctx.getExternalFilesDir(Environment.DIRECTORY_MOVIES) ?: return null
        if (!dir.exists()) dir.mkdirs()
        val f = File(dir, fileName)
        fallbackFile = f
        savedLabel = f.absolutePath
        return MediaMuxer(f.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
    }

    fun writeFrame(buf: ByteBuffer, rowStride: Int, pixelStride: Int, srcW: Int, srcH: Int) {
        val surf = inputSurface ?: return
        if (codec == null || muxer == null) return
        try {
            val bmp = ensureBitmap(srcW, srcH)
            val dup = buf.duplicate()
            dup.rewind()
            val expectedStride = srcW * pixelStride
            if (rowStride == expectedStride && pixelStride == 4) {
                bmp.copyPixelsFromBuffer(dup)
            } else {
                val needed = srcW * srcH * 4
                val tmp = rowBuf?.takeIf { it.size == needed } ?: ByteArray(needed).also { rowBuf = it }
                for (y in 0 until srcH) {
                    dup.position(y * rowStride)
                    dup.get(tmp, y * srcW * 4, srcW * 4)
                }
                bmp.copyPixelsFromBuffer(ByteBuffer.wrap(tmp))
            }
            val canvas = surf.lockCanvas(null)
            try {
                canvas.drawBitmap(bmp, null, Rect(0, 0, outW, outH), null)
            } finally {
                surf.unlockCanvasAndPost(canvas)
            }
            frameCount++
            drain(false)
        } catch (_: Exception) {
            // Jangan ganggu overlay prediksi bila encoder gagal sementara
        }
    }

    private fun ensureBitmap(w: Int, h: Int): Bitmap {
        val cur = bitmap
        if (cur != null && cur.width == w && cur.height == h) return cur
        cur?.recycle()
        return Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { bitmap = it }
    }

    private fun drain(eos: Boolean) {
        val enc = codec ?: return
        val mx = muxer ?: return
        if (eos) {
            try { enc.signalEndOfInputStream() } catch (_: Exception) {}
        }
        val timeoutUs = if (eos) 10_000L else 0L
        var loops = 0
        while (loops < 200) {
            val idx = enc.dequeueOutputBuffer(bufInfo, timeoutUs)
            if (idx == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (!eos) break
                loops++
                if (loops > 25) break
            } else if (idx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                if (!muxerStarted) {
                    trackIdx = mx.addTrack(enc.outputFormat)
                    mx.start()
                    muxerStarted = true
                }
            } else if (idx >= 0) {
                val outBuf = enc.getOutputBuffer(idx)
                if (outBuf != null && bufInfo.size > 0 && muxerStarted &&
                    (bufInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0
                ) {
                    outBuf.position(bufInfo.offset)
                    outBuf.limit(bufInfo.offset + bufInfo.size)
                    // Paksa timestamp monoton 1 fps agar durasi rekaman sesuai jumlah frame
                    val pts = maxOf(lastPtsUs + 1_000L, frameCount.toLong() * 1_000_000L - 1_000_000L)
                    bufInfo.presentationTimeUs = pts.coerceAtLeast(0L)
                    lastPtsUs = bufInfo.presentationTimeUs
                    mx.writeSampleData(trackIdx, outBuf, bufInfo)
                }
                enc.releaseOutputBuffer(idx, false)
                if ((bufInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break
            }
        }
    }

    fun stop(): String? {
        if (codec != null) {
            drain(true)
        }
        val label = if (muxerStarted && frameCount > 0) savedLabel else null
        release(finalizeOk = label != null)
        return label
    }

    private fun cleanupMediaUri() {
        try { pfd?.close() } catch (_: Exception) {}
        pfd = null
        mediaUri?.let { uri ->
            try { ctx.contentResolver.delete(uri, null, null) } catch (_: Exception) {}
        }
        mediaUri = null
    }

    private fun release(finalizeOk: Boolean = false) {
        try { codec?.stop() } catch (_: Exception) {}
        try { codec?.release() } catch (_: Exception) {}
        codec = null
        try { inputSurface?.release() } catch (_: Exception) {}
        inputSurface = null
        if (muxerStarted) {
            try { muxer?.stop() } catch (_: Exception) {}
        }
        try { muxer?.release() } catch (_: Exception) {}
        muxer = null
        muxerStarted = false
        bitmap?.recycle()
        bitmap = null
        rowBuf = null
        if (Build.VERSION.SDK_INT >= 29 && mediaUri != null) {
            try { pfd?.close() } catch (_: Exception) {}
            pfd = null
            if (finalizeOk) {
                try {
                    val cv = ContentValues().apply { put(MediaStore.Video.Media.IS_PENDING, 0) }
                    ctx.contentResolver.update(mediaUri!!, cv, null, null)
                } catch (_: Exception) {}
            } else {
                try { ctx.contentResolver.delete(mediaUri!!, null, null) } catch (_: Exception) {}
            }
            mediaUri = null
        } else {
            try { pfd?.close() } catch (_: Exception) {}
            pfd = null
            if (!finalizeOk) {
                try { fallbackFile?.delete() } catch (_: Exception) {}
            }
        }
    }
}
