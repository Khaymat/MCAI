"""Baca label ronde di panel atas (mis. 'II-3'): ronde monster = angka '3' pada babak II ke atas.

Label berada di pil kiri strip atas (crop 250x45 dari x800..1300,y0..90). Tidak pakai OCR: digit terakhir
dicocokkan ke template '3' (pve_digit3.npy, dilatih dari 12 frame ronde II-3/III-3 rekaman 1);
babak I dibedakan dari lebar label (babak I paling sempit: teks mulai x>=38).
"""
import os
import cv2
import numpy as np

TEMPLATE = os.path.join(os.path.dirname(__file__), "pve_digit3.npy")
NCC_MIN = 0.75
STAGE1_XMIN = 37


def _label(img):
    r = img[6:30, 18:70]
    g = cv2.cvtColor(r, cv2.COLOR_BGR2GRAY).astype(np.float32)
    return g >= max(150, np.percentile(g, 98) * 0.85)


def last_digit(img):
    m = _label(img)[:, 6:48]                 # x 24..66
    cols = np.where(m.sum(0) >= 2)[0]
    if len(cols) < 4:
        return None
    x1 = cols.max(); x0 = x1
    cs = set(cols)
    while x0 - 1 in cs:
        x0 -= 1
    ys = np.where(m[:, x0:x1 + 1].any(1))[0]
    if len(ys) < 6 or x1 - x0 < 3:
        return None
    gl = m[ys.min():ys.max() + 1, x0:x1 + 1].astype(np.float32)
    return cv2.GaussianBlur(cv2.resize(gl, (12, 18), interpolation=cv2.INTER_AREA), (3, 3), 0)


def _ncc(a, b):
    a = a - a.mean(); b = b - b.mean()
    d = np.linalg.norm(a) * np.linalg.norm(b)
    return float((a * b).sum() / d) if d > 1e-6 else 0.0


def label_xmin(img):
    c = np.where(_label(img).sum(0) >= 2)[0]
    return int(c.min()) + 18 if len(c) > 3 else None


def build_template(tops, frames):
    ds = [d for d in (last_digit(tops[t]) for t in frames) if d is not None]
    tm = np.mean(ds, axis=0)
    np.save(TEMPLATE, tm)
    return tm


def is_monster_round(img, tm=None):
    """True bila label = '<babak>=II..V>-3'."""
    if tm is None:
        tm = np.load(TEMPLATE)
    d = last_digit(img)
    xm = label_xmin(img)
    return bool(d is not None and xm is not None and xm < STAGE1_XMIN and _ncc(d, tm) > NCC_MIN)


def monster_runs(tops, min_run=5, max_gap=3):
    tm = np.load(TEMPLATE)
    sig = np.array([is_monster_round(x, tm) for x in tops])
    out = []; s = p = None
    for t in np.where(sig)[0]:
        if s is None:
            s = p = t
        elif t - p > max_gap + 1:
            if p - s + 1 >= min_run: out.append((int(s), int(p)))
            s = p = t
        else:
            p = t
    if s is not None and p - s + 1 >= min_run:
        out.append((int(s), int(p)))
    return out
