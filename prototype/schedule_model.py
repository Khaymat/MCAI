"""Latih dan evaluasi model probabilitas jadwal lawan (exponential family atas perfect matching)."""
import datetime
import json
import sys
from collections import Counter
from pathlib import Path
import numpy as np
from scipy.optimize import minimize

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
from predictor import Tracker, BYE, _matchings, _completions

BUCKETS = ["1", "2", "3", "4", "5", "6", "7", "8+", "never"]
N_FEAT = len(BUCKETS)
LAM = 0.1
ROMAN = {"I": 1, "II": 2, "III": 3, "IV": 4, "V": 5, "VI": 6, "VII": 7}


def round_sort_key(label):
    if "-" in label:
        a, b = label.split("-", 1)
        return (0, ROMAN.get(a, 99), int(b) if b.isdigit() else 99, label)
    return (1, 0, 0, label)


def norm_edge(a, b):
    aa = BYE if a.startswith("MIRROR") else a
    bb = BYE if b.startswith("MIRROR") else b
    return frozenset((aa, bb))


def bucket_index(gap):
    if gap is None:
        return 8
    if gap <= 7:
        return gap - 1
    return 7


def enum_perfect_matchings(nodes):
    """Daftar seluruh perfect matching sebagai tuple dari tuple(sorted(a, b))."""
    ps = sorted(nodes)
    out = []

    def rec(rem, cur):
        if not rem:
            out.append(tuple(cur))
            return
        a = rem[0]
        for idx in range(1, len(rem)):
            b = rem[idx]
            cur.append((a, b) if a <= b else (b, a))
            rec(rem[1:idx] + rem[idx + 1:], cur)
            cur.pop()

    rec(ps, [])
    return out


class FixedTracker(Tracker):
    """B1: larangan rematch hanya pada ronde pertama epoch baru, bukan seluruh siklus."""

    def _new_epoch(self, alive):
        ps = sorted(alive)
        if len(ps) % 2:
            ps.append(BYE)
        self.players = tuple(ps)
        import itertools
        self.edges = frozenset(frozenset(c) for c in itertools.combinations(ps, 2))
        self.first_of_epoch = True
        self.alive = frozenset(alive)

    def _usable_first(self):
        if getattr(self, "first_of_epoch", False) and self.last_round:
            diff = self.edges - self.last_round
            if diff:
                return diff
        return self.edges

    def candidates(self, alive):
        alive = frozenset(alive)
        if len(alive) < 2 or self.me not in alive:
            return {}
        if self.alive != alive or not self.edges:
            self._new_epoch(alive)
        usable = self._usable_first()
        opp = Counter()
        tot = 0
        for m in _matchings(usable, self.players):
            w = _completions(self.edges - frozenset(m), self.players)
            if not w:
                continue
            tot += w
            for e in m:
                if self.me in e:
                    other = next(x for x in e if x != self.me)
                    opp[other] += w
        if tot:
            return {k: v / tot for k, v in sorted(opp.items(), key=lambda kv: -kv[1])}
        return super().candidates(alive)

    def observe(self, pairs, alive):
        super().observe(pairs, alive)
        self.first_of_epoch = False


def load_matches():
    matches = []
    for fn in ("match1_pairings.json", "match2_pairings.json"):
        p = ROOT / "data" / fn
        if p.exists():
            d = json.loads(p.read_text(encoding="utf-8"))
            matches.append({"name": fn, "source": "manual", "data": d})

    cand_path = ROOT / "data" / "yt" / "candidates.json"
    ok_ids = set()
    if cand_path.exists():
        for c in json.loads(cand_path.read_text(encoding="utf-8")):
            if c.get("status") == "ok":
                ok_ids.add(c["id"])

    yt_dir = ROOT / "data" / "yt"
    if yt_dir.exists():
        for p in sorted(yt_dir.glob("*_events.json")):
            vid = p.name.replace("_events.json", "")
            if ok_ids and vid not in ok_ids:
                continue
            d = json.loads(p.read_text(encoding="utf-8"))
            matches.append({"name": vid, "source": "youtube", "data": d})
    return matches


def build_samples(match):
    """Konversi satu match menjadi daftar contoh ronde per segmen + statistik skipped."""
    d = match["data"]
    me = d.get("me", "Khay")
    rounds = d["rounds"]
    breaks = set(d.get("breaks", []))
    ordered = sorted(rounds.items(), key=lambda kv: round_sort_key(kv[0]))

    samples = []
    skipped_q = 0
    skipped_bad = 0
    last_met = {}
    last_pairs = set()
    seg_round = 0
    tr0 = Tracker(me)
    tr1 = FixedTracker(me)

    for lab, prs in ordered:
        if lab in breaks:
            last_met = {}
            last_pairs = set()
            seg_round = 0
            tr0 = Tracker(me)
            tr1 = FixedTracker(me)

        has_q = any(x == "?" for pr in prs for x in pr)
        nodes = sorted({x for pr in prs for x in pr if x != "?" and not x.startswith("MIRROR")})
        if len(nodes) % 2 == 1:
            nodes.append(BYE)

        obs_edges = []
        for a, b in prs:
            if a == "?" or b == "?":
                continue
            aa = BYE if a.startswith("MIRROR") else a
            bb = BYE if b.startswith("MIRROR") else b
            if aa == bb:
                continue
            obs_edges.append((aa, bb) if aa <= bb else (bb, aa))

        # Cek apakah observasi membentuk perfect matching valid pada himpunan nodes
        is_pm = False
        if not has_q and len(nodes) >= 2 and len(obs_edges) == len(nodes) // 2:
            used = [x for e in obs_edges for x in e]
            if len(used) == len(set(used)) and set(used) == set(nodes):
                is_pm = True

        alive_non_bye = {x for x in nodes if x != BYE}
        if has_q:
            skipped_q += 1
        elif not is_pm:
            skipped_bad += 1
        elif me in alive_non_bye:
            # Hitung baseline B0 dan B1 sebelum update state
            c0 = tr0.candidates(alive_non_bye)
            c1 = tr1.candidates(alive_non_bye)
            all_ms = enum_perfect_matchings(nodes)
            obs_set = frozenset(obs_edges)
            obs_idx = None
            feat_mat = np.zeros((len(all_ms), N_FEAT), dtype=np.float64)
            valid_b2 = np.zeros(len(all_ms), dtype=bool)
            for mi, m in enumerate(all_ms):
                mset = frozenset(m)
                if mset == obs_set:
                    obs_idx = mi
                avoids = True
                for e in m:
                    fe = frozenset(e)
                    if fe in last_pairs:
                        avoids = False
                    g = (seg_round - last_met[fe]) if fe in last_met else None
                    feat_mat[mi, bucket_index(g)] += 1.0
                valid_b2[mi] = avoids
            if not valid_b2.any():
                valid_b2[:] = True

            actual_me = None
            for a, b in obs_edges:
                if a == me:
                    actual_me = b
                elif b == me:
                    actual_me = a

            if obs_idx is not None and actual_me is not None:
                samples.append({
                    "match": match["name"],
                    "label": lab,
                    "seg_round": seg_round,
                    "me": me,
                    "nodes": nodes,
                    "matchings": all_ms,
                    "feat": feat_mat,
                    "obs_idx": obs_idx,
                    "obs_edges": obs_edges,
                    "actual_me": actual_me,
                    "valid_b2": valid_b2,
                    "b0": c0,
                    "b1": c1,
                })

        # Update riwayat pasangan diketahui (termasuk pada ronde yang mengandung '?')
        cur_pairs = set()
        for e in obs_edges:
            fe = frozenset(e)
            last_met[fe] = seg_round
            cur_pairs.add(fe)
        if is_pm:
            last_pairs = cur_pairs
            tr0.observe([tuple(p) for p in prs], alive_non_bye)
            tr1.observe([tuple(p) for p in prs], alive_non_bye)
        else:
            last_pairs = cur_pairs
        seg_round += 1

    return samples, skipped_q, skipped_bad


def softmax(logits):
    z = logits - np.max(logits)
    ez = np.exp(z)
    return ez / np.sum(ez)


def fit_weights(train_samples, lam=LAM):
    if not train_samples:
        return np.zeros(N_FEAT, dtype=np.float64)

    def obj(w):
        loss = lam * float(np.dot(w, w))
        grad = 2.0 * lam * w.copy()
        for s in train_samples:
            X = s["feat"]
            p = softmax(X @ w)
            oi = s["obs_idx"]
            loss -= float(np.log(max(p[oi], 1e-15)))
            exp_x = p @ X
            grad += exp_x - X[oi]
        return loss, grad

    res = minimize(obj, np.zeros(N_FEAT, dtype=np.float64), jac=True, method="L-BFGS-B")
    return res.x


def marginals_from_probs(sample, probs, player):
    opp = {}
    for m, pr in zip(sample["matchings"], probs):
        for a, b in m:
            if a == player:
                opp[b] = opp.get(b, 0.0) + float(pr)
            elif b == player:
                opp[a] = opp.get(a, 0.0) + float(pr)
    return dict(sorted(opp.items(), key=lambda kv: -kv[1]))


def eval_samples(samples, w):
    def agg(sub):
        if not sub:
            return {}
        n = len(sub)
        out = {
            "n": n,
            "m_nll": 0.0, "b2_nll": 0.0,
            "allp_m_top1": 0, "allp_b2_top1": 0, "allp_n": 0,
        }
        for name in ("b0", "b1", "b2", "m"):
            out[f"{name}_t1"] = 0
            out[f"{name}_t2"] = 0
            out[f"{name}_p"] = 0.0
        for s in sub:
            pm = softmax(s["feat"] @ w)
            pb2 = s["valid_b2"].astype(np.float64)
            pb2 /= pb2.sum()
            out["m_nll"] -= float(np.log(max(pm[s["obs_idx"]], 1e-15)))
            out["b2_nll"] -= float(np.log(max(pb2[s["obs_idx"]], 1e-15)))

            cm = marginals_from_probs(s, pm, s["me"])
            cb2 = marginals_from_probs(s, pb2, s["me"])
            dists = {"b0": s["b0"], "b1": s["b1"], "b2": cb2, "m": cm}
            act = s["actual_me"]
            for name, dist in dists.items():
                order = list(dist.keys())
                rk = order.index(act) + 1 if act in order else 0
                out[f"{name}_t1"] += int(rk == 1)
                out[f"{name}_t2"] += int(1 <= rk <= 2)
                out[f"{name}_p"] += float(dist.get(act, 0.0))

            # Akurasi top-1 untuk seluruh pemain dalam ronde
            actual_map = {}
            for a, b in s["obs_edges"]:
                actual_map[a] = b
                actual_map[b] = a
            for pl in s["nodes"]:
                if pl == BYE:
                    continue
                ao = actual_map[pl]
                mp = marginals_from_probs(s, pm, pl)
                bp = marginals_from_probs(s, pb2, pl)
                if next(iter(mp)) == ao:
                    out["allp_m_top1"] += 1
                if next(iter(bp)) == ao:
                    out["allp_b2_top1"] += 1
                out["allp_n"] += 1

        res = {"n": n, "m_nll": out["m_nll"] / n, "b2_nll": out["b2_nll"] / n}
        for name in ("b0", "b1", "b2", "m"):
            res[f"{name}_t1"] = out[f"{name}_t1"] / n
            res[f"{name}_t2"] = out[f"{name}_t2"] / n
            res[f"{name}_p"] = out[f"{name}_p"] / n
        res["allp_m_top1"] = out["allp_m_top1"] / max(out["allp_n"], 1)
        res["allp_b2_top1"] = out["allp_b2_top1"] / max(out["allp_n"], 1)
        res["allp_n"] = out["allp_n"]
        return res

    return {"all": agg(samples), "post": agg([s for s in samples if s["seg_round"] >= 7])}


def eval_loo(all_by_match):
    names = list(all_by_match.keys())
    m_all = []
    agg_raw = {k: [] for k in ("all", "post")}
    # Simpan prediksi per sampel LOO agar metrik agregat tepat
    per_sample = []
    for hold in names:
        train = [s for nm, ss in all_by_match.items() if nm != hold for s in ss]
        test = all_by_match[hold]
        if not test:
            continue
        w = fit_weights(train)
        for s in test:
            pm = softmax(s["feat"] @ w)
            pb2 = s["valid_b2"].astype(np.float64)
            pb2 /= pb2.sum()
            per_sample.append((s, pm, pb2))
        m_all.append((hold, len(test), eval_samples(test, w)))

    def summarize(items):
        if not items:
            return {}
        n = len(items)
        tot = {"n": n, "m_nll": 0.0, "b2_nll": 0.0, "allp_m": 0, "allp_b2": 0, "allp_n": 0}
        for name in ("b0", "b1", "b2", "m"):
            tot[f"{name}_t1"] = 0
            tot[f"{name}_t2"] = 0
            tot[f"{name}_p"] = 0.0
        for s, pm, pb2 in items:
            tot["m_nll"] -= float(np.log(max(pm[s["obs_idx"]], 1e-15)))
            tot["b2_nll"] -= float(np.log(max(pb2[s["obs_idx"]], 1e-15)))
            cm = marginals_from_probs(s, pm, s["me"])
            cb2 = marginals_from_probs(s, pb2, s["me"])
            for name, dist in (("b0", s["b0"]), ("b1", s["b1"]), ("b2", cb2), ("m", cm)):
                order = list(dist.keys())
                rk = order.index(s["actual_me"]) + 1 if s["actual_me"] in order else 0
                tot[f"{name}_t1"] += int(rk == 1)
                tot[f"{name}_t2"] += int(1 <= rk <= 2)
                tot[f"{name}_p"] += float(dist.get(s["actual_me"], 0.0))
            amap = {}
            for a, b in s["obs_edges"]:
                amap[a] = b
                amap[b] = a
            for pl in s["nodes"]:
                if pl == BYE:
                    continue
                ao = amap[pl]
                if next(iter(marginals_from_probs(s, pm, pl))) == ao:
                    tot["allp_m"] += 1
                if next(iter(marginals_from_probs(s, pb2, pl))) == ao:
                    tot["allp_b2"] += 1
                tot["allp_n"] += 1
        res = {"n": n, "m_nll": tot["m_nll"] / n, "b2_nll": tot["b2_nll"] / n}
        for name in ("b0", "b1", "b2", "m"):
            res[f"{name}_t1"] = tot[f"{name}_t1"] / n
            res[f"{name}_t2"] = tot[f"{name}_t2"] / n
            res[f"{name}_p"] = tot[f"{name}_p"] / n
        res["allp_m_top1"] = tot["allp_m"] / max(tot["allp_n"], 1)
        res["allp_b2_top1"] = tot["allp_b2"] / max(tot["allp_n"], 1)
        res["allp_n"] = tot["allp_n"]
        return res

    return {
        "all": summarize(per_sample),
        "post": summarize([x for x in per_sample if x[0]["seg_round"] >= 7]),
        "per_match": m_all,
    }


def fmt_table(title, r):
    if not r:
        return f"### {title}\n(kosong)\n"
    lines = [
        f"### {title} (n={r['n']} ronde, {r['allp_n']} sampel semua pemain)",
        "| Model | NLL | me Top-1 | me Top-2 | mean P(actual) | All-player Top-1 |",
        "|---|---:|---:|---:|---:|---:|",
        f"| B0 (Tracker lama) | - | {100*r['b0_t1']:.1f}% | {100*r['b0_t2']:.1f}% | {r['b0_p']:.3f} | - |",
        f"| B1 (Tracker fix) | - | {100*r['b1_t1']:.1f}% | {100*r['b1_t2']:.1f}% | {r['b1_p']:.3f} | - |",
        f"| B2 (Uniform anti-rematch) | {r['b2_nll']:.3f} | {100*r['b2_t1']:.1f}% | {100*r['b2_t2']:.1f}% | {r['b2_p']:.3f} | {100*r['allp_b2_top1']:.1f}% |",
        f"| M (Model latih) | {r['m_nll']:.3f} | {100*r['m_t1']:.1f}% | {100*r['m_t2']:.1f}% | {r['m_p']:.3f} | {100*r['allp_m_top1']:.1f}% |",
        "",
    ]
    return "\n".join(lines)


def dump_parity(w, out_path):
    """Simpan marginal M untuk setiap ronde match1_pairings.json sebagai uji paritas Kotlin."""
    d = json.loads((ROOT / "data" / "match1_pairings.json").read_text(encoding="utf-8"))
    me = d["me"]
    ordered = sorted(d["rounds"].items(), key=lambda kv: round_sort_key(kv[0]))
    last_met = {}
    seg_round = 0
    steps = []
    for lab, prs in ordered:
        nodes = sorted({x for pr in prs for x in pr if not x.startswith("MIRROR")})
        alive_non_bye = sorted(nodes)
        if len(nodes) % 2 == 1:
            nodes.append(BYE)
        all_ms = enum_perfect_matchings(nodes)
        logits = np.zeros(len(all_ms), dtype=np.float64)
        for mi, m in enumerate(all_ms):
            for e in m:
                fe = frozenset(e)
                g = (seg_round - last_met[fe]) if fe in last_met else None
                logits[mi] += w[bucket_index(g)]
        probs = softmax(logits)
        marg = marginals_from_probs({"matchings": all_ms}, probs, me)
        steps.append({
            "label": lab,
            "alive": alive_non_bye,
            "pairs": prs,
            "expected": {k: round(float(v), 10) for k, v in marg.items()},
        })
        for a, b in prs:
            last_met[norm_edge(a, b)] = seg_round
        seg_round += 1

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps({"me": me, "buckets": BUCKETS, "w": [float(x) for x in w], "steps": steps}, indent=2), encoding="utf-8")


def main():
    matches = load_matches()
    all_by_match = {}
    skip_log = []
    for m in matches:
        ss, sq, sb = build_samples(m)
        all_by_match[m["name"]] = ss
        skip_log.append((m["name"], m["source"], len(ss), sq, sb))
        print(f"match {m['name']} ({m['source']}): valid={len(ss)} skip_?={sq} skip_non_pm={sb}")

    total_rounds = sum(len(v) for v in all_by_match.values())
    n_matches = sum(1 for v in all_by_match.values() if v)

    # Sanity check silang match1 <-> match2
    sanity_lines = ["## Sanity check (match1 <-> match2)"]
    for tr_n, te_n in (("match2_pairings.json", "match1_pairings.json"), ("match1_pairings.json", "match2_pairings.json")):
        if tr_n in all_by_match and te_n in all_by_match:
            ws = fit_weights(all_by_match[tr_n])
            ev = eval_samples(all_by_match[te_n], ws)
            rp = ev["post"]
            sanity_lines.append(
                f"- train={tr_n} test={te_n}: post-cycle-1 M top1={100*rp['m_t1']:.1f}% vs B0={100*rp['b0_t1']:.1f}% "
                f"(mean P M={rp['m_p']:.3f} vs B0={rp['b0_p']:.3f})"
            )

    loo = eval_loo(all_by_match)
    all_samples = [s for ss in all_by_match.values() for s in ss]
    w_full = fit_weights(all_samples)

    params = {
        "buckets": BUCKETS,
        "w": [round(float(x), 6) for x in w_full],
        "lambda": LAM,
        "n_matches": n_matches,
        "n_rounds": total_rounds,
        "date": datetime.date.today().isoformat(),
    }
    params_path = ROOT / "prototype" / "schedule_params.json"
    params_path.write_text(json.dumps(params, indent=2), encoding="utf-8")

    parity_path = ROOT / "android" / "app" / "src" / "test" / "resources" / "schedule_parity.json"
    dump_parity(w_full, parity_path)

    report = [
        "# Laporan Model Jadwal Lawan (Leave-One-Match-Out)",
        f"- Tanggal: {params['date']}",
        f"- Match dipakai: {n_matches}, ronde valid: {total_rounds}",
        "",
        fmt_table("Semua ronde (LOO)", loo["all"]),
        fmt_table("Setelah siklus pertama / seg_round >= 7 (LOO)", loo["post"]),
        "## Bobot model (fit seluruh data, lambda=0.1)",
        "| Bucket gap (ronde) | w |",
        "|---|---:|",
    ]
    for b, val in zip(BUCKETS, w_full):
        report.append(f"| {b} | {val:+.4f} |")
    report.append("")
    report.extend(sanity_lines)
    report.append("")
    report.append("## Ringkasan data per match")
    report.append("| Match | Sumber | Ronde valid | Skip '?' | Skip non-PM |")
    report.append("|---|---|---:|---:|---:|")
    for name, src, nv, sq, sb in skip_log:
        report.append(f"| {name} | {src} | {nv} | {sq} | {sb} |")
    report.append("")

    rep_text = "\n".join(report)
    rep_path = ROOT / "data" / "yt" / "report.md"
    rep_path.parent.mkdir(parents=True, exist_ok=True)
    rep_path.write_text(rep_text, encoding="utf-8")
    print("\n" + rep_text)


if __name__ == "__main__":
    main()
