"""Bandingkan kejadian hasil deteksi dengan data manual (ground truth) lewat pemetaan nama terbaik."""
import itertools, json, sys
sys.path.insert(0, '.')
import numpy as np, pipeline as P


def canon(pairs):
    return frozenset(frozenset(("MIRROR" if x.startswith("MIRROR") else x) for x in p) for p in pairs)


def gt_rounds(path):
    d = json.load(open(path, encoding='utf-8'))["rounds"]
    return [(k, d[k]) for k in d]


def run(feat, gt_path, me="Khay"):
    F = P.load(feat)
    tm, kslot, t0 = P.register(F)
    names = [f"p{i}" for i in range(8)]; names[kslot] = me
    ev = [e for e in P.detect_events(F, tm, names, kslot) if e["type"] == "PvP"]
    gt = gt_rounds(gt_path)
    # nama GT selain me
    gnames = sorted({x for _, r in gt for p in r for x in p if not x.startswith("MIRROR")} - {me})
    dnames = [n for n in names if n != me]
    n = min(len(ev), len(gt))
    best = (-1, None)
    for perm in itertools.permutations(gnames):
        mp = dict(zip(dnames, perm)); mp[me] = me
        sc = 0
        for e, (k, r) in zip(ev, gt):
            det = [[("MIRROR:" + mp.get(x[7:], x[7:])) if x.startswith("MIRROR:") else mp.get(x, x) for x in p] for p in e["pairs"]]
            sc += canon(det) == canon(r)
        if sc > best[0]:
            best = (sc, mp)
    return F, ev, gt, best


if __name__ == "__main__":
    feat, gt_path = sys.argv[1], sys.argv[2]
    F, ev, gt, (sc, mp) = run(feat, gt_path)
    print(f"event PvP terdeteksi={len(ev)}  GT={len(gt)}  pairing persis cocok={sc}")
    for e, (k, r) in zip(ev, gt):
        det = [[("MIRROR:" + mp.get(x[7:], x[7:])) if x.startswith("MIRROR:") else mp.get(x, x) for x in p] for p in e["pairs"]]
        ok = canon(det) == canon(r)
        print(f"  {k:5s} t={e['t0']:5d}s votes={e['votes']}/{e['frames']} {'OK ' if ok else 'BEDA'}",
              "" if ok else f"\n      deteksi={det}\n      manual ={r}")
