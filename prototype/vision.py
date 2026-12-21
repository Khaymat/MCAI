"""Pembaca layar Magic Chess Go Go (landscape 2400x1080) untuk daftar pemain di kanan.

Semua koordinat dalam piksel frame asli 2400x1080. Nama pemain tidak di-OCR:
dicocokkan sebagai gambar (template) terhadap 8 nama yang didaftarkan di awal match.
"""
import cv2
import numpy as np

W, H = 2400, 1080
ROW_C = [128 + 90 * i for i in range(8)]        # pusat y tiap baris daftar
NAME_X0 = 1950
NAME_DY = (-40, -6)                              # pita nama relatif ke pusat baris
BRACKET_X = (2270, 2296)                         # kolom kurung emas + ikon pedang


LAYOUTS = (2114, 2162, 2204)   # ujung kanan nama/bar: tampilan pasangan(baris 0-1) / tempur / persiapan


def bar_right(frame, i):
    """Ujung kanan bar HP hijau baris i (HP terisi dari kanan). None bila tak ada (mati/Mirror)."""
    c = ROW_C[i]
    hsv = cv2.cvtColor(frame[c - 3: c + 7, 1900:2240], cv2.COLOR_BGR2HSV)
    m = (hsv[..., 0] >= 45) & (hsv[..., 0] <= 78) & (hsv[..., 1] > 110) & (hsv[..., 2] > 140)
    cols = np.where(m.sum(axis=0) >= 4)[0]
    return int(cols.max()) + 1900 + 1 if len(cols) >= 6 else None


def layout_rights(frame):
    """Ujung kanan tiap 8 baris, dipaksa ke salah satu tata letak yang dikenal."""
    raw = [bar_right(frame, i) for i in range(8)]
    snapped = []
    for x in raw:
        near = min(LAYOUTS, key=lambda L: abs(L - x)) if x is not None else None
        snapped.append(near if near is not None and abs(near - x) <= 6 else None)
    ok = [x for x in snapped[2:] if x is not None]
    mode = max(set(ok), key=ok.count) if ok else LAYOUTS[2]
    xr = [x if x is not None else mode for x in snapped]
    return xr, [x is not None for x in snapped]


def bar_alive(frame, i, xr):
    """Ada bar HP berwarna (hijau/kuning/merah) atau perisai putih di sepanjang trek? Bar mati/Mirror kosong."""
    c = ROW_C[i]
    hsv = cv2.cvtColor(frame[c - 3: c + 7, xr - BAR_W + 4: xr - 2], cv2.COLOR_BGR2HSV)
    m = (hsv[..., 1] > 110) & (hsv[..., 2] > 140) & ((hsv[..., 0] <= 78) | (hsv[..., 0] >= 170))
    white = (hsv[..., 1] < 70) & (hsv[..., 2] > 215)
    return int(m.sum()) >= 15 or int(white.sum()) >= 20


def read_name(frame, i, xr):
    """Kembalikan (glyph 34x160 float32 atau None, kecerahan_maks, apakah_kuning)."""
    c = ROW_C[i]
    band = frame[c + NAME_DY[0]: c + NAME_DY[1], xr - BAR_W: xr]
    gray = cv2.cvtColor(band, cv2.COLOR_BGR2GRAY)
    hsv = cv2.cvtColor(band, cv2.COLOR_BGR2HSV)
    gmax = int(np.percentile(gray, 99.5))
    mask = gray >= max(110, int(gmax * 0.80))
    yellow = (hsv[..., 0] > 15) & (hsv[..., 0] < 35) & (hsv[..., 1] > 120) & (hsv[..., 2] > 170)
    is_khay = yellow.sum() > 60
    if is_khay:
        mask = mask | yellow
    if mask.sum() < 30:
        return None, gmax, is_khay
    return cv2.GaussianBlur(mask.astype(np.float32), (3, 3), 0), gmax, is_khay


def similarity(a, b, shift=3):
    """NCC maksimum atas pergeseran kecil (a: sampel, b: template)."""
    a = a.astype(np.float32); b = b.astype(np.float32)
    ap = cv2.copyMakeBorder(a, shift, shift, shift, shift, cv2.BORDER_CONSTANT, value=0)
    if b.std() < 1e-6 or a.std() < 1e-6:
        return 0.0
    r = cv2.matchTemplate(ap, b, cv2.TM_CCOEFF_NORMED)
    return float(np.nan_to_num(r).max())


def bracket_pairs(frame):
    """Untuk tiap pasangan p (baris 2p,2p+1): True bila ada kurung emas + ikon pedang hijau."""
    out = []
    x0, x1 = BRACKET_X
    for p in range(4):
        y0, y1 = ROW_C[2 * p] - 2, ROW_C[2 * p + 1] + 2
        reg = frame[y0:y1, x0:x1]
        hsv = cv2.cvtColor(reg, cv2.COLOR_BGR2HSV)
        h, s, v = hsv[..., 0], hsv[..., 1], hsv[..., 2]
        gold = ((h >= 14) & (h <= 30) & (s > 100) & (v > 150)).sum()
        green = ((h >= 45) & (h <= 85) & (s > 90) & (v > 120)).sum()
        out.append((int(gold), int(green)))
    return out


def has_pair_state(frame, min_pairs=1, gold_thr=45, green_thr=15):
    bp = bracket_pairs(frame)
    ok = [g >= gold_thr and gr >= green_thr for g, gr in bp]
    return ok, bp


def _count(hsv, lo, hi, smin, vmin):
    h, sat, v = hsv[..., 0], hsv[..., 1], hsv[..., 2]
    return int(((h >= lo) & (h <= hi) & (sat > smin) & (v > vmin)).sum())


def bracket_features(frame):
    """Per pasangan p: (emas_tengah, hijau_tengah, hijau_di_baris).

    PvP: ikon pedang bersilang berada di TENGAH antara dua baris (hijau_tengah tinggi).
    Ronde monster: tanda hijau kecil ada di tiap BARIS (hijau_di_baris tinggi), tengah kosong.
    """
    out = []
    x0, x1 = BRACKET_X
    for p in range(4):
        a, b = ROW_C[2 * p], ROW_C[2 * p + 1]
        mid = (a + b) // 2
        m = cv2.cvtColor(frame[mid - 14: mid + 14, x0:x1], cv2.COLOR_BGR2HSV)
        r1 = cv2.cvtColor(frame[a - 14: a + 14, x0:x1], cv2.COLOR_BGR2HSV)
        r2 = cv2.cvtColor(frame[b - 14: b + 14, x0:x1], cv2.COLOR_BGR2HSV)
        # Ambang hijau diperluas agar ikon pedang pucat akibat kompresi 480p tetap terbaca
        out.append((_count(m, 14, 30, 100, 150), _count(m, 40, 92, 50, 110),
                    _count(r1, 40, 92, 50, 110) + _count(r2, 40, 92, 50, 110)))
    return out


BAR_W = 160   # lebar trek HP; nama rata-kanan pada ujung kanannya


def mirror_purple(frame, i, xr):
    """Jumlah piksel ungu di bawah nama (label 'Mirror')."""
    c = ROW_C[i]
    hsv = cv2.cvtColor(frame[c + 10: c + 32, xr - BAR_W + 20: xr - 5], cv2.COLOR_BGR2HSV)
    return _count(hsv, 125, 160, 70, 100)
