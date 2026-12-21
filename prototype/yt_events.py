"""Konversi fitur .npz menjadi JSON pairing kompatibel dengan data/match*_pairings.json."""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pipeline as P
import run as R


def extract_events(feat_path, source="", me="Khay", gap_thr=None):
    F = P.load(feat_path)
    # Kompresi YouTube menurunkan puncak putih 255 ke ~240 dan sedikit meredam kemiripan antarframe
    tm, kslot, reg_t = P.register(F, gmax_hi=235, stable_min=0.80)
    names = [f"P{i}" for i in range(8)]
    names[kslot] = me
    ev = [e for e in P.detect_events(F, tm, names, kslot) if e["type"] == "PvP"]

    rounds = {}
    t0s = {}
    alives = {}
    breaks = []
    alive = set(names)
    prev_t = None
    idx = 0
    for e in ev:
        alive = R.prep_alive(F, tm, kslot, names, e["t0"], alive)
        actual = None
        for a, b in e["pairs"]:
            if me in (a, b):
                actual = b if a == me else a
                break
        if actual is None:
            # Berhenti bila pemain utama hilang (tersingkir atau akhir video)
            break
        idx += 1
        lab = f"R{idx:02d}"
        if prev_t is not None and gap_thr is not None and (e["t0"] - prev_t) > gap_thr:
            breaks.append(lab)
        rounds[lab] = [list(p) for p in e["pairs"]]
        t0s[lab] = int(e["t0"])
        alives[lab] = sorted(alive)
        prev_t = int(e["t0"])

    gaps = [b - a for a, b in zip(list(t0s.values()), list(t0s.values())[1:])]
    return {
        "source": source,
        "me": me,
        "reg_t": int(reg_t),
        "rounds": rounds,
        "t0": t0s,
        "alive": alives,
        "breaks": breaks,
        "gaps": gaps,
        "max_gap": max(gaps) if gaps else 0,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("npz")
    ap.add_argument("out")
    ap.add_argument("--source", default="")
    ap.add_argument("--me", default="Khay")
    ap.add_argument("--gap-thr", type=float, default=None)
    a = ap.parse_args()
    data = extract_events(a.npz, a.source, a.me, a.gap_thr)
    out = Path(a.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(data, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"ok rounds={len(data['rounds'])} reg_t={data['reg_t']} max_gap={data['max_gap']} breaks={data['breaks']}")


if __name__ == "__main__":
    main()
