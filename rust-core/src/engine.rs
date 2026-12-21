//! State machine Engine: ekstraksi fitur, registrasi lobi, deteksi ronde PvP, prediksi.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;

use crate::hungarian;
use crate::schedule::{Tracker, BYE};
use crate::toppanel;
use crate::vision::{self, Frame, Sample, Tmpl};

const GREEN_MID_MIN: i32 = 40;
const GREEN_ROW_MAX: i32 = 40;
const MIN_RUN: i32 = 5;
const MAX_GAP: i32 = 3;
const NAME_MATCH_MIN: f64 = 0.45;
const MIRROR_PURPLE_MIN: i32 = 150;
const ALIVE_SCORE_MIN: f64 = 0.3;
const HIST: usize = 5;

struct Feat {
    t: i32,
    br: [[i32; 3]; 4],
    glyph: [Option<Vec<f32>>; 8],
    gmax: [i32; 8],
    khay: [bool; 8],
    mirror: [i32; 8],
    barx: [i32; 8],
    monster: bool,
}

struct Rec {
    t: i32,
    key: Vec<[String; 2]>,
}

pub struct RoundEvent {
    pub index: usize,
    pub t0: i32,
    pub pairs: Vec<(String, String)>,
    pub alive: BTreeSet<String>,
    pub candidates: Vec<(String, f64)>,
    pub actual: Option<String>,
    pub rank: usize,
}

pub struct Engine {
    pub me: String,
    gmax_hi: i32,
    stable_min: f64,
    hist: VecDeque<Feat>,
    tm: Option<Vec<Tmpl>>,
    kslot: usize,
    names: Vec<String>,
    tracker: Tracker,
    alive: BTreeSet<String>,
    alive_by_t: VecDeque<(i32, BTreeSet<String>)>,
    pub events: Vec<RoundEvent>,
    pending_events: usize,
    over: bool,
    monster_now: bool,
    mon_streak: i32,
    mon_gap: i32,
    run_start: i32,
    run_last_true: i32,
    run_recs: Vec<Rec>,
}

impl Engine {
    pub fn new(me: String, gmax_hi: i32, stable_min: f64) -> Self {
        Self {
            tracker: Tracker::new(me.clone()),
            me,
            gmax_hi,
            stable_min,
            hist: VecDeque::new(),
            tm: None,
            kslot: 0,
            names: Vec::new(),
            alive: BTreeSet::new(),
            alive_by_t: VecDeque::new(),
            events: Vec::new(),
            pending_events: 0,
            over: false,
            monster_now: false,
            mon_streak: 0,
            mon_gap: 0,
            run_start: -1,
            run_last_true: -1,
            run_recs: Vec::new(),
        }
    }

    pub fn glyph_of(&self, name: &str) -> Option<&[f32]> {
        let tm = self.tm.as_ref()?;
        let idx = self.names.iter().position(|n| n == name)?;
        Some(&tm[idx].g)
    }

    fn extract(f: &Frame, t: i32) -> Feat {
        let br = vision::bracket_features(f);
        let xr = vision::layout_rights(f);
        let mut glyph: [Option<Vec<f32>>; 8] = Default::default();
        let mut gmax = [0i32; 8];
        let mut khay = [false; 8];
        let mut mirror = [0i32; 8];
        let mut barx = [0i32; 8];
        for i in 0..8 {
            let nr = vision::read_name(f, i, xr[i]);
            glyph[i] = nr.glyph;
            gmax[i] = nr.gmax;
            khay[i] = nr.khay;
            mirror[i] = vision::mirror_purple(f, i, xr[i]);
            barx[i] = if vision::bar_alive(f, i, xr[i]) {
                xr[i]
            } else {
                -xr[i]
            };
        }
        Feat {
            t,
            br,
            glyph,
            gmax,
            khay,
            mirror,
            barx,
            monster: toppanel::is_monster_round(f),
        }
    }

    fn sum_abs(a: Option<&Vec<f32>>) -> f64 {
        match a {
            Some(v) => v.iter().map(|&x| (x as f64).abs()).sum(),
            None => 0.0,
        }
    }

    fn try_register(&mut self) -> bool {
        if self.hist.len() < HIST {
            return false;
        }
        let s = &self.hist[0];
        if !(s.gmax.iter().all(|&x| x >= 205)
            && s.gmax.iter().filter(|&&x| x >= self.gmax_hi).count() >= 7
            && s.khay.iter().filter(|&&x| x).count() == 1
            && (0..8).all(|i| Self::sum_abs(s.glyph[i].as_ref()) > 5.0))
        {
            return false;
        }
        let g: Vec<Vec<f32>> = (0..8).map(|i| s.glyph[i].clone().unwrap()).collect();
        let tmpls: Vec<Tmpl> = g.iter().cloned().map(Tmpl::new).collect();
        for &d in &[2usize, 4] {
            let o = &self.hist[d];
            for i in 0..8 {
                let og = match o.glyph[i].as_ref() {
                    Some(v) => v,
                    None => return false,
                };
                if vision::similarity(og, &tmpls[i]) <= self.stable_min {
                    return false;
                }
            }
        }
        let mut max_s = 0.0f64;
        for i in 0..8 {
            for j in 0..8 {
                if i != j {
                    let sim = vision::similarity(&g[i], &tmpls[j]);
                    if sim > max_s {
                        max_s = sim;
                    }
                }
            }
        }
        if max_s >= 0.6 {
            return false;
        }
        let kslot = s.khay.iter().position(|&x| x).unwrap();
        let names: Vec<String> = (0..8)
            .map(|i| {
                if i == kslot {
                    self.me.clone()
                } else {
                    format!("P{i}")
                }
            })
            .collect();
        self.alive = names.iter().cloned().collect();
        self.names = names;
        self.kslot = kslot;
        self.tm = Some(tmpls);
        true
    }

    fn identify(&self, ft: &Feat, mir: Option<&[bool; 8]>) -> ([isize; 8], [f64; 8]) {
        let tmpls = self.tm.as_ref().unwrap();
        let n = tmpls.len();
        let smp: Vec<Option<Sample>> = (0..8)
            .map(|i| ft.glyph[i].as_ref().map(|g| Sample::new(g, 3)))
            .collect();
        let mut sim = vec![vec![0.0f64; n]; 8];
        for i in 0..8 {
            if let Some(ref s) = smp[i] {
                for j in 0..n {
                    sim[i][j] = vision::similarity_sample(s, &tmpls[j]);
                }
            }
        }
        let mut ids = [-1isize; 8];
        let mut sc = [0.0f64; 8];
        let mut fixed = [false; 8];
        let kcand: Vec<usize> = (0..8).filter(|&i| ft.khay[i]).collect();
        if !kcand.is_empty() {
            let best_i = *kcand
                .iter()
                .max_by(|&&a, &&b| sim[a][self.kslot].partial_cmp(&sim[b][self.kslot]).unwrap_or(std::cmp::Ordering::Equal))
                .unwrap();
            ids[best_i] = self.kslot as isize;
            sc[best_i] = 1.0;
            fixed[best_i] = true;
        }
        if let Some(m) = mir {
            for i in 0..8 {
                if m[i] && !fixed[i] {
                    let mut best_j = 0;
                    for j in 1..n {
                        if sim[i][j] > sim[i][best_j] {
                            best_j = j;
                        }
                    }
                    ids[i] = best_j as isize;
                    sc[i] = sim[i][best_j];
                    fixed[i] = true;
                }
            }
        }
        let rows: Vec<usize> = (0..8).filter(|&i| !fixed[i]).collect();
        let cols: Vec<usize> = (0..n).filter(|&j| j != self.kslot).collect();
        if !rows.is_empty() && !cols.is_empty() {
            let mat: Vec<Vec<f64>> = rows
                .iter()
                .map(|&r| cols.iter().map(|&c| sim[r][c]).collect())
                .collect();
            let a = hungarian::maximize(&mat);
            for (r_idx, &c_idx) in a.iter().enumerate() {
                if c_idx >= 0 {
                    let r = rows[r_idx];
                    let c = cols[c_idx as usize];
                    ids[r] = c as isize;
                    sc[r] = sim[r][c];
                }
            }
        }
        (ids, sc)
    }

    fn alive_of(&self, ft: &Feat) -> BTreeSet<String> {
        let (ids, sc) = self.identify(ft, None);
        let mut s = BTreeSet::new();
        for i in 0..8 {
            if ft.barx[i] > 0 && ids[i] >= 0 && sc[i] >= ALIVE_SCORE_MIN {
                s.insert(self.names[ids[i] as usize].clone());
            }
        }
        s
    }

    fn best_alive(&self, from_t: i32, to_t: i32) -> BTreeSet<String> {
        let mut best: Option<&BTreeSet<String>> = None;
        for (t, s) in &self.alive_by_t {
            if *t >= from_t && *t <= to_t {
                if best.map_or(true, |b| s.len() >= b.len()) {
                    best = Some(s);
                }
            }
        }
        match best {
            Some(b) if !b.is_empty() => b.clone(),
            _ => self.alive.clone(),
        }
    }

    fn pvp_pairs(ft: &Feat) -> usize {
        (1..=3)
            .filter(|&i| ft.br[i][1] >= GREEN_MID_MIN && ft.br[i][2] <= GREEN_ROW_MAX)
            .count()
    }

    fn vote(&self, ft: &Feat, n_pairs: usize) -> Rec {
        let mut mir = [false; 8];
        for i in 0..8 {
            mir[i] = ft.mirror[i] >= MIRROR_PURPLE_MIN;
            if ft.khay[i] {
                mir[i] = false;
            }
        }
        for i in 0..(2 * n_pairs).min(8) {
            if ft.barx[i] < 0 {
                mir[i] = true;
            }
        }
        let (ids, sc) = self.identify(ft, Some(&mir));
        let mut rows = Vec::with_capacity(2 * n_pairs);
        for i in 0..(2 * n_pairs).min(8) {
            if ids[i] >= 0 && (sc[i] >= NAME_MATCH_MIN || mir[i]) {
                let nm = &self.names[ids[i] as usize];
                if mir[i] {
                    rows.push(format!("MIRROR:{nm}"));
                } else {
                    rows.push(nm.clone());
                }
            } else {
                rows.push("?".to_string());
            }
        }
        let mut key = Vec::with_capacity(n_pairs);
        for p in 0..n_pairs {
            let mut pair = [rows[2 * p].clone(), rows[2 * p + 1].clone()];
            if pair[0] > pair[1] {
                pair.swap(0, 1);
            }
            key.push(pair);
        }
        Rec { t: ft.t, key }
    }

    pub fn feed(&mut self, f: &Frame, t: i32) -> String {
        let ft = Self::extract(f, t);
        let monster = ft.monster;
        self.hist.push_back(ft);
        while self.hist.len() > HIST {
            self.hist.pop_front();
        }

        if monster {
            self.mon_streak += 1;
            self.mon_gap = 0;
        } else {
            self.mon_gap += 1;
            if self.mon_gap >= 3 {
                self.mon_streak = 0;
            }
        }
        self.monster_now = self.mon_streak >= 3;

        if self.tm.is_none() {
            self.try_register();
            return self.status_json(t);
        }
        if self.over {
            return self.status_json(t);
        }

        let n_pv = {
            let ft_ref = self.hist.back().unwrap();
            Self::pvp_pairs(ft_ref)
        };
        let state = n_pv > 0;
        if !state {
            let al = {
                let ft_ref = self.hist.back().unwrap();
                self.alive_of(ft_ref)
            };
            self.alive_by_t.push_back((t, al));
            while let Some((front_t, _)) = self.alive_by_t.front() {
                if *front_t < t - 150 {
                    self.alive_by_t.pop_front();
                } else {
                    break;
                }
            }
        }
        if state {
            if self.run_start < 0 {
                self.run_start = t;
                self.run_recs.clear();
            }
            self.run_last_true = t;
        }
        if self.run_start >= 0 {
            let rec = {
                let ft_ref = self.hist.back().unwrap();
                self.vote(ft_ref, 1 + n_pv)
            };
            self.run_recs.push(rec);
            if !state && t - self.run_last_true > MAX_GAP {
                self.finish_run();
            }
        }
        self.status_json(t)
    }

    fn finish_run(&mut self) {
        let a = self.run_start;
        let b = self.run_last_true;
        self.run_start = -1;
        self.run_last_true = -1;
        let len = b - a + 1;
        let mut votes: HashMap<Vec<[String; 2]>, usize> = HashMap::new();
        let mut max_size = 0usize;
        for r in self.run_recs.drain(..).filter(|r| r.t <= b) {
            if r.key.len() > max_size {
                max_size = r.key.len();
            }
            *votes.entry(r.key).or_insert(0) += 1;
        }
        if len < MIN_RUN || votes.is_empty() {
            return;
        }
        let best = votes
            .into_iter()
            .filter(|(k, _)| k.len() == max_size)
            .max_by_key(|(_, c)| *c)
            .unwrap()
            .0;
        let pairs: Vec<(String, String)> = best.into_iter().map(|[x, y]| (x, y)).collect();
        let alive_now = self.best_alive(a - 6, a - 2);
        self.alive = alive_now.clone();
        let cand = if alive_now.contains(&self.me) {
            self.tracker.candidates(&alive_now)
        } else {
            Vec::new()
        };
        let mut actual: Option<String> = None;
        for (x, y) in &pairs {
            if *x == self.me || *y == self.me {
                let o = if *x == self.me { y } else { x };
                actual = Some(if o.starts_with("MIRROR") {
                    BYE.to_string()
                } else {
                    o.clone()
                });
            }
        }
        let actual_str = match actual {
            Some(v) => v,
            None => {
                self.over = true;
                return;
            }
        };
        let rank = cand
            .iter()
            .position(|(k, _)| *k == actual_str)
            .map_or(0, |i| i + 1);
        self.events.push(RoundEvent {
            index: self.events.len(),
            t0: a,
            pairs: pairs.clone(),
            alive: alive_now,
            candidates: cand,
            actual: Some(actual_str),
            rank,
        });
        self.pending_events += 1;
        self.tracker.observe(&pairs);
    }

    fn last_duel_opponent(&self) -> Option<String> {
        if self.run_recs.is_empty() {
            return None;
        }
        let mut votes: HashMap<&Vec<[String; 2]>, usize> = HashMap::new();
        for r in &self.run_recs {
            *votes.entry(&r.key).or_insert(0) += 1;
        }
        let best = votes.into_iter().max_by_key(|(_, c)| *c)?.0;
        for pr in best {
            if pr[0] == self.me || pr[1] == self.me {
                let o = if pr[0] == self.me { &pr[1] } else { &pr[0] };
                return if o.starts_with("MIRROR") {
                    Some(BYE.to_string())
                } else if o == "?" {
                    None
                } else {
                    Some(o.clone())
                };
            }
        }
        None
    }

    fn esc(s: &str, out: &mut String) {
        out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c => out.push(c),
            }
        }
        out.push('"');
    }

    fn status_json(&mut self, t: i32) -> String {
        let mut out = String::with_capacity(512);
        if self.tm.is_none() {
            return format!("{{\"phase\":\"WAIT_LOBBY\",\"t\":{t},\"round\":0,\"alive\":0,\"next\":[],\"events\":[]}}");
        }
        if self.over {
            let _ = write!(out, "{{\"phase\":\"OVER\",\"t\":{t},\"round\":{},\"alive\":0,\"next\":[],\"events\":[", self.events.len());
            self.write_new_events(&mut out);
            out.push_str("]}");
            return out;
        }
        let in_duel = self.run_start >= 0 && self.run_last_true >= 0 && t - self.run_last_true <= MAX_GAP;
        let alive_now = self.best_alive(t - 5, t);
        let next = if in_duel || !alive_now.contains(&self.me) || alive_now.len() < 2 {
            Vec::new()
        } else {
            self.tracker.candidates(&alive_now)
        };
        let phase = if in_duel {
            "DUEL"
        } else if self.monster_now {
            "MONSTER"
        } else {
            "ACTIVE"
        };
        let _ = write!(out, "{{\"phase\":\"{phase}\",\"t\":{t},\"round\":{},\"alive\":{},", self.events.len(), alive_now.len());
        out.push_str("\"opp\":");
        match if in_duel { self.last_duel_opponent() } else { None } {
            Some(ref o) => Self::esc(o, &mut out),
            None => out.push_str("null"),
        }
        out.push_str(",\"next\":[");
        for (i, (n, p)) in next.iter().take(3).enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('[');
            Self::esc(n, &mut out);
            let _ = write!(out, ",{p:.6}]");
        }
        out.push_str("],\"events\":[");
        self.write_new_events(&mut out);
        out.push_str("]}");
        out
    }

    fn write_new_events(&mut self, out: &mut String) {
        let start = self.events.len().saturating_sub(self.pending_events);
        self.pending_events = 0;
        for (idx, e) in self.events[start..].iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"i\":{},\"t0\":{},\"rank\":{},\"actual\":", e.index, e.t0, e.rank);
            match &e.actual {
                Some(a) => Self::esc(a, out),
                None => out.push_str("null"),
            }
            out.push_str(",\"pairs\":[");
            for (pi, (a, b)) in e.pairs.iter().enumerate() {
                if pi > 0 {
                    out.push(',');
                }
                out.push('[');
                Self::esc(a, out);
                out.push(',');
                Self::esc(b, out);
                out.push(']');
            }
            out.push_str("],\"alive\":[");
            for (ai, nm) in e.alive.iter().enumerate() {
                if ai > 0 {
                    out.push(',');
                }
                Self::esc(nm, out);
            }
            out.push_str("],\"cand\":{");
            for (ci, (k, v)) in e.candidates.iter().enumerate() {
                if ci > 0 {
                    out.push(',');
                }
                Self::esc(k, out);
                let _ = write!(out, ":{v:.6}");
            }
            out.push_str("}}");
        }
    }
}
