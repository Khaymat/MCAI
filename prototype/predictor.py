"""Pelacak 'siapa sudah melawan siapa' + kandidat lawan berikutnya.

Aturan yang diamati di dua match (bukan dokumentasi resmi):
  * Pemain hidup dijadwalkan round-robin: tiap pasangan bertemu sekali per siklus.
  * Jumlah ganjil -> satu pemain melawan 'Mirror' (disini simpul BYE).
  * Siklus baru (susunan baru) mulai saat semua pasangan habis ATAU himpunan pemain hidup berubah.
Kandidat dihitung eksak: setiap kemungkinan penyelesaian jadwal diberi bobot sama.
"""
import functools
import itertools
from collections import Counter

BYE = "BYE"


def _matchings(edges, players):
    players = sorted(players)
    if not players:
        yield []
        return
    a = players[0]
    for b in players[1:]:
        e = frozenset((a, b))
        if e in edges:
            rest = tuple(p for p in players if p not in (a, b))
            for m in _matchings(edges, rest):
                yield [e] + m


@functools.lru_cache(maxsize=None)
def _completions(edges, players):
    """Jumlah cara menyusun sisa jadwal (urutan ronde dihitung) dari graf sisa."""
    if not edges:
        return 1
    return sum(_completions(edges - frozenset(m), players) for m in _matchings(edges, players))


class Tracker:
    def __init__(self, me):
        self.me = me
        self.alive = None
        self.edges = None
        self.players = None
        self.last_round = frozenset()
        self.n_rounds = 0

    def _new_epoch(self, alive):
        ps = sorted(alive)
        if len(ps) % 2:
            ps.append(BYE)
        self.players = tuple(ps)
        self.edges = frozenset(frozenset(c) for c in itertools.combinations(ps, 2))
        # pasangan ronde terakhir tidak diulang langsung di awal siklus baru (teramati di 2 match)
        if self.last_round and set(alive) >= {x for e in self.last_round for x in e if x != BYE}:
            self.edges = self.edges - self.last_round if len(self.edges - self.last_round) > 0 else self.edges
        self.alive = frozenset(alive)

    def candidates(self, alive):
        """Distribusi lawan `me` untuk ronde PvP berikutnya: {nama: peluang} (BYE = Mirror)."""
        alive = frozenset(alive)
        if len(alive) < 2 or self.me not in alive:
            return {}
        if self.alive != alive or not self.edges:
            self._new_epoch(alive)
        usable = self.edges
        opp = Counter(); tot = 0
        for m in _matchings(usable, self.players):
            w = _completions(usable - frozenset(m), self.players)
            if not w:
                continue
            tot += w
            for e in m:
                if self.me in e:
                    other = next(x for x in e if x != self.me)
                    opp[other] += w
        if tot:
            return {k: v / tot for k, v in sorted(opp.items(), key=lambda kv: -kv[1])}
        # jadwal tak konsisten dengan pengamatan (salah baca / aturan baru): sisa lawan yang belum dihadapi
        left = {next(x for x in e if x != self.me) for e in usable if self.me in e}
        if not left:
            left = {p for p in self.players if p != self.me}
        return {k: 1 / len(left) for k in sorted(left)}

    def observe(self, pairs, alive):
        """pairs: daftar (a,b); b boleh 'MIRROR:x' -> diperlakukan sebagai BYE untuk a."""
        alive = frozenset(alive)
        if self.alive != alive or not self.edges:
            self._new_epoch(alive)
        used = []
        for a, b in pairs:
            a = BYE if a.startswith("MIRROR") else a
            b = BYE if b.startswith("MIRROR") else b
            used.append(frozenset((a, b)))
        self.edges = self.edges - frozenset(used)
        self.last_round = frozenset(used)
        self.n_rounds += 1
        if not self.edges:
            self.alive = None   # siklus habis -> susunan baru di ronde berikutnya
