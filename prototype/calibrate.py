"""Kalibrasi crop, skala, dan offset (dx, dy) daftar pemain untuk video non-2400x1080."""
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path
import cv2
import numpy as np

FF = "D:/ffmpeg/bin/ffmpeg.exe"
FP = "D:/ffmpeg/bin/ffprobe.exe"
ROW_C0 = 128
ROW_STEP = 90
TARGET_XR = 2204
CANVAS_W, CANVAS_H = 2400, 1080


def video_info(video):
    out = subprocess.check_output(
        [FP, "-v", "error", "-select_streams", "v:0",
         "-show_entries", "stream=width,height:stream_side_data=rotation:format=duration",
         "-of", "json", str(video)],
        text=True,
    )
    d = json.loads(out)
    st = d["streams"][0]
    w, h = int(st["width"]), int(st["height"])
    for sd in st.get("side_data_list", []):
        if abs(int(round(float(sd.get("rotation", 0))))) % 180 == 90:
            w, h = h, w
            break
    return w, h, float(d["format"]["duration"])


def detect_crop(video, w, h, dur):
    starts = [max(0.0, dur * f) for f in (0.15, 0.35, 0.55, 0.75)]
    counts = Counter()
    pat = re.compile(r"crop=(\d+):(\d+):(\d+):(\d+)")
    for st in starts:
        r = subprocess.run(
            [FF, "-hide_banner", "-ss", f"{st:.1f}", "-t", "30", "-i", str(video),
             "-vf", "fps=1,cropdetect=24:2:0", "-f", "null", "-"],
            capture_output=True, text=True, errors="replace",
        )
        for m in pat.finditer(r.stderr):
            cw, ch, cx, cy = map(int, m.groups())
            if cw >= w * 0.6 and ch >= h * 0.6:
                counts[(cw, ch, cx, cy)] += 1
    if not counts:
        return (w, h, 0, 0)
    return counts.most_common(1)[0][0]


def sample_frames(video, crop, wp, hp=1080, step=15, dur=None):
    cw, ch, cx, cy = crop
    vf = f"crop={cw}:{ch}:{cx}:{cy},scale={wp}:{hp}:flags=area"
    n = wp * hp * 3
    if dur is None:
        _, _, dur = video_info(video)
    ts = list(range(15, max(16, int(dur) - 10), step))
    if len(ts) > 50:
        idx = np.linspace(0, len(ts) - 1, 50).round().astype(int)
        ts = [ts[i] for i in idx]
    for t in ts:
        r = subprocess.run(
            [FF, "-v", "error", "-ss", str(t), "-i", str(video), "-vf", vf,
             "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgr24", "-"],
            capture_output=True,
        )
        if len(r.stdout) == n:
            yield t, np.frombuffer(r.stdout, np.uint8).reshape(hp, wp, 3).copy()


def find_bars(frame, wp):
    """Deteksi pusat y, spasi antarbaris, dan ujung kanan bar HP hijau di panel kanan."""
    x0 = max(0, wp - 800)
    roi = frame[:, x0:wp]
    hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    m = (hsv[..., 0] >= 45) & (hsv[..., 0] <= 78) & (hsv[..., 1] > 110) & (hsv[..., 2] > 140)
    row_cnt = m.sum(axis=1)
    # Pita y tempat bar horizontal dengan panjang >= 40 px berada
    ys = np.where(row_cnt >= 40)[0]
    if len(ys) < 6:
        return None
    # Kelompokkan y berurutan jadi satu bar
    bars = []
    s = p = int(ys[0])
    for y in ys[1:]:
        y = int(y)
        if y - p > 6:
            bars.append((s, p))
            s = y
        p = y
    bars.append((s, p))
    # Buang pita terlalu tebal (bukan bar HP) dan simpan pusat + ujung kanan tiap bar
    good = []
    for a, b in bars:
        if 2 <= b - a + 1 <= 22:
            sub = m[a:b + 1]
            # Pastikan benar-benar blok horizontal cukup panjang (hindari titik tersebar)
            cols = np.where(sub.sum(axis=0) >= max(2, int((b - a + 1) * 0.4)))[0]
            if len(cols) >= 40:
                good.append((0.5 * (a + b), int(cols.max()) + x0 + 1))
    if len(good) < 6:
        return None
    good.sort(key=lambda t: t[0])
    # Ambil deretan bar terpanjang dengan spasi hampir konstan (65..120 px pada tinggi 1080)
    best_chain = []
    for i in range(len(good)):
        for j in range(i + 1, len(good)):
            sp = good[j][0] - good[i][0]
            if not (65 <= sp <= 125):
                continue
            chain = [good[i], good[j]]
            last = good[j][0]
            for k in range(j + 1, len(good)):
                d = good[k][0] - last
                if abs(d - sp) <= 8:
                    chain.append(good[k])
                    last = good[k][0]
                elif abs(d - 2 * sp) <= 12:
                    chain.append(good[k])
                    last = good[k][0]
            if len(chain) > len(best_chain):
                best_chain = chain
    if len(best_chain) < 6:
        return None
    diffs = []
    for a, b in zip(best_chain, best_chain[1:]):
        d = b[0] - a[0]
        step = round(d / np.median([y[0] - x[0] for x, y in zip(best_chain, best_chain[1:]) if y[0] - x[0] < 130]))
        if step in (1, 2):
            diffs.append(d / step)
    if not diffs:
        return None
    sp = float(np.median(diffs))
    if max(abs(d - sp) for d in diffs) > 6:
        return None
    # Tentukan indeks baris teratas (bila baris 0 terlewat, posisinya dekat ROW_C0 + k*sp)
    y_first = best_chain[0][0]
    k0 = max(0, int(round((y_first - (ROW_C0 + 2)) / sp))) if y_first > ROW_C0 + sp * 0.6 else 0
    y0 = y_first - k0 * sp
    xr_max = max(xr for _, xr in best_chain)
    return sp, y0, xr_max, best_chain


def calibrate(video, debug_png=None):
    w, h, dur = video_info(video)
    crop = detect_crop(video, w, h, dur)
    cw, ch, cx, cy = crop
    s = CANVAS_H / ch
    wp = int(round(cw * s))
    hp = CANVAS_H

    def run_pass(wp_cur, hp_cur):
        acc = []
        total = 0
        sample_f = None
        sample_bars = None
        for _, f in sample_frames(video, crop, wp_cur, hp_cur, step=15, dur=dur):
            total += 1
            res = find_bars(f, wp_cur)
            if res is not None:
                acc.append(res[:3])
                if sample_f is None or len(res[3]) > len(sample_bars):
                    sample_f = f
                    sample_bars = res[3]
        return acc, total, sample_f, sample_bars

    acc, total, sample_f, sample_bars = run_pass(wp, hp)
    if total == 0 or len(acc) / total < 0.20:
        frac = len(acc) / total if total else 0.0
        return {
            "crop": list(crop), "s": s, "wp": wp, "hp": hp, "dx": 0, "dy": 0,
            "accepted": len(acc), "total": total, "frac": round(frac, 3), "ok": False,
        }

    sp = float(np.median([x[0] for x in acc]))
    if abs(ROW_STEP / sp - 1.0) > 0.03:
        s *= ROW_STEP / sp
        wp = int(round(cw * s))
        hp = int(round(ch * s))
        acc, total, sample_f, sample_bars = run_pass(wp, hp)
        if not acc:
            return {
                "crop": list(crop), "s": s, "wp": wp, "hp": hp, "dx": 0, "dy": 0,
                "accepted": 0, "total": total, "frac": 0.0, "ok": False,
            }
        sp = float(np.median([x[0] for x in acc]))

    y0 = float(np.median([x[1] for x in acc]))
    xr = float(np.median([x[2] for x in acc]))
    dy = int(round((ROW_C0 + 2) - y0))
    dx = int(round(TARGET_XR - (xr + (CANVAS_W - wp))))
    frac = len(acc) / total
    cal = {
        "src_size": [w, h],
        "crop": list(crop),
        "s": round(s, 6),
        "wp": wp,
        "hp": hp,
        "sp": round(sp, 2),
        "y0": round(y0, 2),
        "xr": round(xr, 2),
        "dx": dx,
        "dy": dy,
        "accepted": len(acc),
        "total": total,
        "frac": round(frac, 3),
        "ok": frac >= 0.20,
    }

    if debug_png and sample_f is not None:
        canvas = np.zeros((CANVAS_H, CANVAS_W, 3), np.uint8)
        ox = (CANVAS_W - wp) + dx
        oy = dy
        x_dst0 = max(0, ox)
        x_dst1 = min(CANVAS_W, ox + wp)
        y_dst0 = max(0, oy)
        y_dst1 = min(CANVAS_H, oy + hp)
        canvas[y_dst0:y_dst1, x_dst0:x_dst1] = sample_f[y_dst0 - oy:y_dst1 - oy, x_dst0 - ox:x_dst1 - ox]
        for i in range(8):
            c = ROW_C0 + ROW_STEP * i
            cv2.line(canvas, (1840, c), (2399, c), (0, 255, 255), 1)
            cv2.rectangle(canvas, (2204 - 160, c - 40), (2204, c - 6), (255, 0, 255), 1)
        for lx in (2114, 2162, 2204):
            cv2.line(canvas, (lx, 0), (lx, 900), (255, 180, 0), 1)
        cv2.rectangle(canvas, (2270, 0), (2296, 900), (0, 255, 0), 1)
        crop_dbg = canvas[:900, 1840:]
        cv2.imwrite(str(debug_png), crop_dbg)
    return cal


if __name__ == "__main__":
    if len(sys.argv) < 3:
        raise SystemExit("pakai: calibrate.py <video> <out.json> [--debug out.png]")
    dbg = sys.argv[4] if len(sys.argv) >= 5 and sys.argv[3] == "--debug" else None
    cal = calibrate(sys.argv[1], dbg)
    out = Path(sys.argv[2])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(cal, indent=2), encoding="utf-8")
    print(json.dumps(cal))
