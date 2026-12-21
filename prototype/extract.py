"""Ekstrak fitur per detik dari satu rekaman ke .npz.

Pakai: python extract.py <video> <out.npz> [calib.json]
"""
import json
import subprocess
import sys
import time
from pathlib import Path
import cv2
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import vision as V
import frames as F


def extract_features(f):
    br = np.array(V.bracket_features(f), np.int16)
    g = np.zeros((8, 34, 160), np.float16)
    gm = np.zeros(8, np.int16)
    kh = np.zeros(8, bool)
    mp = np.zeros(8, np.int16)
    bx = np.full(8, -1, np.int16)
    xr, _ = V.layout_rights(f)
    for i in range(8):
        gl, gmax, k = V.read_name(f, i, xr[i])
        if gl is not None:
            g[i] = gl
        gm[i] = gmax
        kh[i] = k
        mp[i] = V.mirror_purple(f, i, xr[i])
        bx[i] = xr[i] if V.bar_alive(f, i, xr[i]) else -xr[i]
    top = cv2.resize(f[:90, 800:1300], (250, 45), interpolation=cv2.INTER_AREA)
    return br, g, gm, kh, mp, bx, top


def iter_frames_local(video):
    ch = 240
    dur = float(subprocess.check_output([
        "D:/ffmpeg/bin/ffprobe.exe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", video
    ]))
    st = 0.0
    while st < dur:
        for _ in range(6):
            got = []
            try:
                for t, f in F.frames(video, 1.0, st, ch):
                    got.append((t, f.copy()))
                break
            except MemoryError:
                time.sleep(10)
        else:
            raise SystemExit(f"gagal memori di {st}")
        yield from got
        st += ch


def main():
    if len(sys.argv) < 3:
        raise SystemExit("pakai: extract.py <video> <out.npz> [calib.json]")
    video, out = sys.argv[1], sys.argv[2]
    calib = json.loads(Path(sys.argv[3]).read_text(encoding="utf-8")) if len(sys.argv) >= 4 else None
    src = F.frames_calib(video, calib, 1.0) if calib is not None else iter_frames_local(video)

    T, BR, GL, GLP, GM, KH, MP, TOP, BX = [], [], [], [], [], [], [], [], []
    gp = np.zeros((2, 34, 160), np.float16)
    for t, f in src:
        br, g, gm, kh, mp, bx, top = extract_features(f)
        T.append(t)
        BR.append(br)
        GL.append(g)
        GLP.append(gp)
        GM.append(gm)
        KH.append(kh)
        MP.append(mp)
        BX.append(bx)
        TOP.append(top)

    out_path = Path(out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(
        str(out_path),
        t=np.array(T), br=np.array(BR), gl=np.array(GL), glp=np.array(GLP),
        gmax=np.array(GM), khay=np.array(KH), mirror=np.array(MP), barx=np.array(BX), top=np.array(TOP),
    )
    print("selesai", video, len(T), "frame")


if __name__ == "__main__":
    main()
