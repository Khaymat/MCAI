import subprocess, numpy as np
FF = "D:/ffmpeg/bin/ffmpeg.exe"
LIST_X, TOP_X0, TOP_W, TOP_H = 1840, 800, 500, 90
SW = 2400 - LIST_X            # 560
OUT_H = 1080 + TOP_H


def frames(video, fps=1.0, start=0.0, dur=None):
    """Generator (t_detik, canvas BGR 1080x2400x3).

    Hanya daftar pemain (x>=1840) dan strip atas (x 800..1300, y<90) yang diisi; sisanya hitam.
    Koordinat tetap sama dengan frame asli sehingga vision.py tidak perlu diubah.
    ffmpeg memotong dulu agar memori kecil.
    """
    fc = (f"[0:v]fps={fps},split=2[a][b];"
          f"[a]crop={SW}:1080:{LIST_X}:0[r];"
          f"[b]crop={TOP_W}:{TOP_H}:{TOP_X0}:0,pad={SW}:{TOP_H}:0:0[t];"
          f"[r][t]vstack=inputs=2")
    p = subprocess.Popen([FF, '-v', 'error', '-threads', '1', '-ss', str(start)] + (['-t', str(dur)] if dur else []) + ['-i', video, '-filter_complex', fc,
                          '-f', 'rawvideo', '-pix_fmt', 'bgr24', '-'], stdout=subprocess.PIPE, bufsize=10**7)
    n = SW * OUT_H * 3; i = 0
    canvas = np.zeros((1080, 2400, 3), np.uint8)
    while True:
        buf = p.stdout.read(n)
        if len(buf) < n:
            break
        a = np.frombuffer(buf, np.uint8).reshape(OUT_H, SW, 3)
        canvas[:, LIST_X:] = a[:1080]
        canvas[:TOP_H, TOP_X0:TOP_X0 + TOP_W] = a[1080:, :TOP_W]
        yield start + i / fps, canvas
        i += 1
    p.wait()


def frames_calib(video, calib, fps=1.0):
    """Generator (t_detik, canvas BGR 1080x2400x3) memakai hasil calibrate.py."""
    cw, ch, cx, cy = calib["crop"]
    wp, hp = int(calib["wp"]), int(calib["hp"])
    dx, dy = int(calib["dx"]), int(calib["dy"])
    vf = f"fps={fps},crop={cw}:{ch}:{cx}:{cy},scale={wp}:{hp}:flags=area"
    p = subprocess.Popen(
        [FF, "-v", "error", "-threads", "1", "-i", str(video), "-vf", vf,
         "-f", "rawvideo", "-pix_fmt", "bgr24", "-"],
        stdout=subprocess.PIPE, bufsize=10**7,
    )
    n = wp * hp * 3
    ox = (2400 - wp) + dx
    oy = dy
    xd0 = max(LIST_X, ox)
    xd1 = min(2400, ox + wp)
    yd0 = max(0, oy)
    yd1 = min(1080, oy + hp)
    # Strip atas diambil relatif ke pusat konten agar label ronde tetap di tengah
    tx_src0 = wp // 2 - 400
    tx_d0 = max(TOP_X0, TOP_X0 - min(0, tx_src0))
    tx_s0 = max(0, tx_src0)
    tw = min(TOP_W, wp - tx_s0, TOP_X0 + TOP_W - tx_d0)
    th = min(TOP_H, hp)
    canvas = np.zeros((1080, 2400, 3), np.uint8)
    i = 0
    try:
        while True:
            buf = p.stdout.read(n)
            if len(buf) < n:
                break
            src = np.frombuffer(buf, np.uint8).reshape(hp, wp, 3)
            canvas.fill(0)
            if xd1 > xd0 and yd1 > yd0:
                canvas[yd0:yd1, xd0:xd1] = src[yd0 - oy:yd1 - oy, xd0 - ox:xd1 - ox]
            if tw > 0 and th > 0:
                canvas[:th, tx_d0:tx_d0 + tw] = src[:th, tx_s0:tx_s0 + tw]
            yield i / fps, canvas
            i += 1
    finally:
        p.stdout.close()
        p.wait()

