"""Dari fitur per-detik -> kejadian ronde (PvP/PvE) -> pelacak -> prediksi -> SQLite."""
import json
import sqlite3
import numpy as np
from scipy.optimize import linear_sum_assignment

import vision as V
from predictor import Tracker, BYE

# --- ambang (dikalibrasi dari 2 rekaman) ---
GREEN_MID_MIN = 40       # piksel hijau di tengah antar baris => ikon pedang PvP
GREEN_ROW_MAX = 40       # piksel hijau di baris => tanda ronde monster (bukan PvP)
MIN_RUN = 5              # detik minimum agar satu jendela dianggap ronde
MAX_GAP = 3              # celah detik yang dijembatani
NAME_MATCH_MIN = 0.45    # korelasi minimum nama
MIRROR_PURPLE_MIN = 150  # piksel ungu minimum untuk label Mirror
DIM_RATIO = 0.82         # baris dianggap mati bila kecerahan teks < rasio * kecerahan Khay


def load(path, keys=("t", "br", "gl", "glp", "gmax", "khay", "mirror", "barx")):
    """Muat hanya kunci yang dibutuhkan (strip atas 'top' berat; muat terpisah bila perlu)."""
    z = np.load(path)
    return {k: z[k] for k in keys}


def pair_signal(F):
    """Per detik: jumlah pasangan terdeteksi di p=1..3 (ikon pedang di tengah) dan sinyal monster."""
    br = F["br"].astype(int)                 # (T,4,3): emas_tengah, hijau_tengah, hijau_baris
    pvp = (br[:, 1:, 1] >= GREEN_MID_MIN) & (br[:, 1:, 2] <= GREEN_ROW_MAX)
    pve = (br[:, :, 2] >= 30).sum(axis=1) >= 3
    return pvp, pve


def runs_from(mask, min_run=MIN_RUN, max_gap=MAX_GAP):
    idx = np.where(mask)[0]
    if len(idx) == 0:
        return []
    out = []; s = p = idx[0]
    for i in idx[1:]:
        if i - p > max_gap + 1:
            out.append((s, p)); s = i
        p = i
    out.append((s, p))
    return [(a, b) for a, b in out if b - a + 1 >= min_run]


def khay_index(F, t):
    k = F["khay"][t]
    return int(np.argmax(k)) if k.any() else None


def register(F, search=None, gmax_hi=250, stable_min=0.85):
    """Daftarkan 8 nama dari frame awal yang paling stabil. Kembalikan (templates[8], khay_slot, t)."""
    if search is None:
        search = range(0, max(0, len(F["gl"]) - 11))
    for t in search:
        g = F["gl"][t].astype(np.float32)
        if not ((F["gmax"][t] >= 205).all() and (F["gmax"][t] >= gmax_hi).sum() >= 7 and F["khay"][t].sum() == 1
                and (np.abs(g).sum(axis=(1, 2)) > 5).all()):
            continue
        if t + 10 >= len(F["gl"]):
            continue
        stable = all(V.similarity(g[i], F["gl"][t + d][i].astype(np.float32)) > stable_min
                     for i in range(8) for d in (3, 6, 10))
        if not stable:
            continue
        S = np.array([[V.similarity(g[i], g[j]) for j in range(8)] for i in range(8)])
        np.fill_diagonal(S, 0)
        if S.max() < 0.6:                      # 8 nama harus saling berbeda
            return g, int(np.argmax(F["khay"][t])), t
    raise RuntimeError("tidak menemukan frame lobby 8 pemain")


def identify_rows(F, t, templates, paired, khay_slot=None, mir=None):
    """Cocokkan 8 baris di detik t ke 8 template. Kembalikan (id_per_baris, skor)."""
    g = F["gl"][t].astype(np.float32).copy()
    S = np.zeros((8, len(templates)))
    for i in range(8):
        for j in range(len(templates)):
            S[i, j] = V.similarity(g[i], templates[j])
    ids = [-1] * 8; sc = [0.0] * 8
    fixed = set()
    if khay_slot is not None:
        cand = list(np.where(F["khay"][t])[0])
        if cand:
            i = max(cand, key=lambda r: S[r, khay_slot])
            ids[i] = khay_slot; sc[i] = 1.0; fixed.add(int(i))
    if mir is not None:
        for i in range(8):
            if mir[i] and i not in fixed:
                j = int(np.argmax(S[i])); ids[i] = j; sc[i] = float(S[i, j]); fixed.add(i)
    rows = [i for i in range(8) if i not in fixed]
    cols = [j for j in range(len(templates)) if j != khay_slot]
    if rows:
        r, c = linear_sum_assignment(-S[np.ix_(rows, cols)])
        for x, y in zip(r, c):
            ids[rows[x]] = cols[y]; sc[rows[x]] = float(S[rows[x], cols[y]])
    return ids, sc


def alive_rows(F, t):
    """Baris pemain hidup = punya bar HP hijau (mati/Mirror tidak punya bar)."""
    return F["barx"][t] > 0


def detect_events(F, templates, names, khay_slot=None):
    """Daftar kejadian: {'type':'PvP','t0','t1','pairs':[(a,b)], 'alive':[...]} / {'type':'PvE',...}."""
    pvp, pve = pair_signal(F)
    state = pvp.any(axis=1)
    ev = []
    for a, b in runs_from(state):
        votes = {}
        n_pairs_list = []
        for t in range(a, b + 1):
            n_pairs = 1 + int(pvp[t].sum())
            n_pairs_list.append(n_pairs)
            mir = F["mirror"][t] >= MIRROR_PURPLE_MIN
            mir[F["khay"][t]] = False
            mir[: 2 * n_pairs] |= F["barx"][t][: 2 * n_pairs] < 0   # baris berpasangan tanpa bar HP = salinan Mirror
            ids, sc = identify_rows(F, t, templates, True, khay_slot, mir)
            rows = []
            for i in range(2 * n_pairs):
                rows.append(("MIRROR:" if mir[i] else "") + names[ids[i]] if sc[i] >= NAME_MATCH_MIN or mir[i] else "?")
            pairs = tuple(tuple(rows[2 * p:2 * p + 2]) for p in range(n_pairs))
            key = tuple(tuple(sorted(x)) for x in pairs)
            votes[key] = votes.get(key, 0) + 1
        # ronde berjalan: pasangan hilang saat duel selesai -> pakai jumlah pasangan terbanyak
        mx = max(len(k) for k in votes)
        best = max((k for k in votes if len(k) == mx), key=votes.get)
        ev.append({"type": "PvP", "t0": a, "t1": b, "pairs": [list(p) for p in best],
                   "votes": votes[best], "frames": b - a + 1})
    for a, b in runs_from(pve & ~state, min_run=8, max_gap=6):
        ev.append({"type": "PvE", "t0": a, "t1": b})
    ev.sort(key=lambda e: e["t0"])
    # buang PvE yang menempel pada PvP (artefak transisi)
    return ev


def alive_from_event(ev, me):
    """Hidup = semua nama non-Mirror di pasangan, dan tambahkan Mirror sebagai BYE (bukan pemain)."""
    s = set()
    for a, b in ev["pairs"]:
        for x in (a, b):
            if x not in ("?",) and not x.startswith("MIRROR"):
                s.add(x)
    return s
