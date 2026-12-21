"""Proses rekaman -> kejadian ronde -> prediksi lawan Khay -> SQLite + laporan akurasi.

Pakai:  python run.py fitur.npz [--db riwayat.db] [--me Khay]
Fitur dibuat dulu dengan:  python extract.py rekaman.mp4 fitur.npz
Prediksi untuk ronde N dibuat HANYA dari ronde < N (tanpa melihat ronde N).
"""
import argparse, json, sqlite3, sys, time
sys.path.insert(0, '.')
import numpy as np
import pipeline as P
import toppanel as TP
from predictor import Tracker, BYE


def schema(db):
    db.executescript("""
    CREATE TABLE IF NOT EXISTS match(id INTEGER PRIMARY KEY, source TEXT, created REAL);
    CREATE TABLE IF NOT EXISTS prediction(
        match_id INT, round_idx INT, t_sec INT, alive INT,
        candidates TEXT, top1 TEXT, actual TEXT, rank INT, hit1 INT, hit3 INT, p_actual REAL);
    CREATE TABLE IF NOT EXISTS pve(match_id INT, t_start INT, t_end INT);
    CREATE TABLE IF NOT EXISTS pairing(match_id INT, round_idx INT, t_sec INT, a TEXT, b TEXT);
    """)


def prep_alive(F, tm, kslot, names, t0, prev):
    """Pemain hidup dibaca dari daftar pemain beberapa detik sebelum duel (baris redup = mati)."""
    best = None
    for t in range(max(0, t0 - 6), max(1, t0 - 1)):
        ids, sc = P.identify_rows(F, t, tm, False, kslot, None)
        al = P.alive_rows(F, t)
        got = {names[ids[i]] for i in range(8) if al[i] and sc[i] >= 0.3}
        if best is None or len(got) >= len(best):
            best = got
    return best if best else prev


def process(feat, me="Khay", db=None, source=""):
    F = P.load(feat)
    tm, kslot, _ = P.register(F)
    names = [f"P{i}" for i in range(8)]; names[kslot] = me
    ev = [e for e in P.detect_events(F, tm, names, kslot) if e["type"] == "PvP"]
    tr = Tracker(me)
    pve = TP.monster_runs(np.load(feat)["top"])        # ronde monster dari label panel atas
    global LAST_PVE
    LAST_PVE = pve
    alive = set(names)
    mid = None
    if db is not None:
        schema(db)
        mid = db.execute("INSERT INTO match(source,created) VALUES(?,?)", (source, time.time())).lastrowid
    rows = []
    for k, e in enumerate(ev):
        alive = prep_alive(F, tm, kslot, names, e["t0"], alive)
        cand = tr.candidates(alive) if me in alive else {}
        actual = None
        for a, b in e["pairs"]:
            if me in (a, b):
                o = b if a == me else a
                actual = BYE if o.startswith("MIRROR") else o
        if actual is None:
            break                                    # Khay tidak ada lagi -> berhenti (tersingkir)
        order = list(cand)
        rank = order.index(actual) + 1 if actual in order else 0
        rows.append(dict(i=k, t=e["t0"], n=len(alive), cand=cand, top1=order[0] if order else None,
                         actual=actual, rank=rank, p=cand.get(actual, 0.0)))
        if db is not None:
            db.execute("INSERT INTO prediction VALUES(?,?,?,?,?,?,?,?,?,?,?)",
                       (mid, k, int(e["t0"]), len(alive), json.dumps({a: round(v, 3) for a, v in cand.items()}),
                        rows[-1]["top1"], actual, int(rank), int(rank == 1), int(0 < rank <= 3), rows[-1]["p"]))
            for a, b in e["pairs"]:
                db.execute("INSERT INTO pairing VALUES(?,?,?,?,?)", (mid, k, int(e["t0"]), a, b))
        tr.observe([tuple(p) for p in e["pairs"]], alive)
    if db is not None:
        for a, b in pve:
            db.execute("INSERT INTO pve VALUES(?,?,?)", (mid, a, b))
        db.commit()
    return rows


LAST_PVE = []


def report(rows):
    n = len(rows)
    sc = [r for r in rows if r["n"] >= 2]
    h1 = sum(r["rank"] == 1 for r in sc); h3 = sum(0 < r["rank"] <= 3 for r in sc)
    exp = sum(r["p"] for r in sc)
    print(f"{'ronde':>5} {'detik':>6} {'hidup':>5} {'tebakan':>8} {'asli':>8} {'rank':>4} {'P(asli)':>7}  top-3")
    for r in rows:
        top = ", ".join(f"{k}:{v:.2f}" for k, v in list(r["cand"].items())[:3])
        print(f"{r['i']+1:>5} {r['t']:>6} {r['n']:>5} {str(r['top1']):>8} {r['actual']:>8} {r['rank']:>4} {r['p']:>7.2f}  {top}")
    print(f"\nronde dinilai={n}  top1 benar={h1} ({100*h1/max(n,1):.0f}%)  top3 benar={h3} ({100*h3/max(n,1):.0f}%)"
          f"  | batas teoretis (tebakan acak optimal) ~{100*exp/max(n,1):.0f}%")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("feat"); ap.add_argument("--db"); ap.add_argument("--me", default="Khay")
    a = ap.parse_args()
    db = sqlite3.connect(a.db) if a.db else None
    report(process(a.feat, a.me, db, a.feat))
