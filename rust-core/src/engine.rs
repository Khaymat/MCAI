//! State machine Engine: auto-kalibrasi, ekstraksi fitur, registrasi lobi, deteksi ronde PvP, prediksi.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;

use crate::hungarian;
use crate::schedule::{Tracker, BYE};
use crate::toppanel;
use crate::vision::{self, Calib, Frame, Sample, Tmpl};

const GREEN_MID_MIN: i32 = 40;
const GREEN_ROW_MAX: i32 = 40;
const MIN_RUN: i32 = 5;
const MAX_GAP: i32 = 3;
const NAME_MATCH_MIN: f64 = 0.45;
const MIRROR_PURPLE_MIN: i32 = 150;
const ALIVE_SCORE_MIN: f64 = 0.3;
const HIST: usize = 4;

struct Feat {
    t: i32,
    br: [[i32; 3]; 4],
    glyph: [Option<Vec<f32>>; 8],
    gmax: [i32; 8],
    khay: [bool; 8],
    yellow_score: [i32; 8],
    mirror: [i32; 8],
    barx: [i32; 8],
    bar_count: usize,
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
    pub calib: Calib,
    calib_t: i32,
    bad_bar_streak: i32,
    diag: String,
    hist: VecDeque<Feat>,
    tm: Option<Vec<Tmpl>>,
    kslot: usize,
    names: Vec<String>,
    tracker: Tracker,
    alive: BTreeSet<String>,
    alive_by_t: VecDeque<(i32, BTreeSet<String>)>,
    pub events: Vec<RoundEvent>,
    pending_events: usize,
    missed_me_runs: i32,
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
            calib: Calib::default(),
            calib_t: -1,
            bad_bar_streak: 0,
            diag: "Kalibrasi...".to_string(),
            hist: VecDeque::new(),
            tm: None,
            kslot: 0,
            names: Vec::new(),
            alive: BTreeSet::new(),
            alive_by_t: VecDeque::new(),
            events: Vec::new(),
            pending_events: 0,
            missed_me_runs: 0,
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

    /// Jalur utama Android JNI: auto-kalibrasi langsung dari buffer RGBA lalu proses satu detik.
    pub fn feed_rgba(
        &mut self,
        frame: &mut Frame,
        buf: &[u8],
        row_stride: usize,
        pix_stride: usize,
        sw: usize,
        sh: usize,
        t: i32,
    ) -> String {
        if !self.calib.locked {
            let (cal, n_bars, uniform_xr) = vision::auto_calibrate_rgba(buf, row_stride, pix_stride, sw, sh);
            if let Some((sf, dx, dy)) = cal {
                if uniform_xr {
                    let close = self.calib.hits > 0
                        && (self.calib.dx - dx).abs() <= 6
                        && (self.calib.dy - dy).abs() <= 6
                        && (self.calib.scale_fix - sf).abs() <= 0.03;
                    if close {
                        self.calib.dx = ((self.calib.dx + dx) as f64 * 0.5).round() as i32;
                        self.calib.dy = ((self.calib.dy + dy) as f64 * 0.5).round() as i32;
                        self.calib.scale_fix = 0.5 * (self.calib.scale_fix + sf);
                        self.calib.hits += 1;
                        self.calib.locked = true;
                        self.calib_t = t;
                        self.bad_bar_streak = 0;
                        self.hist.clear();
                    } else {
                        self.calib.scale_fix = sf;
                        self.calib.dx = dx;
                        self.calib.dy = dy;
                        self.calib.hits = 1;
                    }
                    self.diag = format!("Kalibrasi {n_bars}/8");
                } else {
                    self.diag = format!("Tunggu prep ({n_bars}/8)");
                }
            } else {
                self.diag = format!("Cari bar HP ({n_bars}/8)");
            }
        }

        frame.copy_rgba_cal(
            buf,
            row_stride,
            pix_stride,
            sw,
            sh,
            self.calib.scale_fix,
            self.calib.dx,
            self.calib.dy,
        );
        let out = self.feed(frame, t);

        // Jika kalibrasi terkunci tetapi bar tidak terbaca beruntun sebelum registrasi, ulang kalibrasi
        if self.calib.locked && self.tm.is_none() {
            let bc = self.hist.back().map_or(0, |f| f.bar_count);
            if bc < 4 {
                self.bad_bar_streak += 1;
                if self.bad_bar_streak >= 8 {
                    self.calib = Calib::default();
                    self.calib_t = -1;
                    self.bad_bar_streak = 0;
                }
            } else {
                self.bad_bar_streak = 0;
            }
        }
        out
    }

    fn extract(f: &Frame, t: i32) -> Feat {
        let br = vision::bracket_features(f);
        let (xr, bar_count) = vision::layout_rights(f);
        let mut glyph: [Option<Vec<f32>>; 8] = Default::default();
        let mut gmax = [0i32; 8];
        let mut khay = [false; 8];
        let mut yellow_score = [0i32; 8];
        let mut mirror = [0i32; 8];
        let mut barx = [0i32; 8];
        for i in 0..8 {
            let nr = vision::read_name(f, i, xr[i]);
            glyph[i] = nr.glyph;
            gmax[i] = nr.gmax;
            khay[i] = nr.khay;
            yellow_score[i] = nr.yellow_score;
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
            yellow_score,
            mirror,
            barx,
            bar_count,
            monster: toppanel::is_monster_round(f),
        }
    }

    fn sum_abs(a: Option<&Vec<f32>>) -> f64 {
        match a {
            Some(v) => v.iter().map(|&x| (x as f64).abs()).sum(),
            None => 0.0,
        }
    }

    fn dominant_khay_slot(ft: &Feat) -> Option<usize> {
        let mut order: Vec<(usize, i32)> = (0..8).map(|i| (i, ft.yellow_score[i])).collect();
        order.sort_by(|a, b| b.1.cmp(&a.1));
        let (best_i, best_y) = order[0];
        let second_y = order[1].1;
        if best_y >= 40 && best_y * 100 >= second_y * 135 {
            return Some(best_i);
        }
        let flagged: Vec<usize> = (0..8).filter(|&i| ft.khay[i]).collect();
        if flagged.len() == 1 {
            return Some(flagged[0]);
        }
        None
    }

    fn try_register(&mut self, t: i32) -> bool {
        if self.hist.len() < HIST {
            return false;
        }
        let s = &self.hist[0];
        let kslot = match Self::dominant_khay_slot(s) {
            Some(k) => k,
            None => {
                if self.calib.locked {
                    self.diag = format!("Lobi {}/8 (cek nama)", s.bar_count);
                }
                return false;
            }
        };

        let full_ok = s.gmax.iter().all(|&x| x >= 175)
            && s.gmax.iter().filter(|&&x| x >= self.gmax_hi.min(210)).count() >= 6
            && (0..8).all(|i| Self::sum_abs(s.glyph[i].as_ref()) > 5.0);

        // Fallback daftar tengah match jika sudah terkalibrasi >= 45 detik
        let mid_ok = !full_ok
            && self.calib.locked
            && self.calib_t >= 0
            && (t - self.calib_t) >= 45
            && s.barx[kslot] > 0
            && (0..8)
                .filter(|&i| s.barx[i] > 0 && s.gmax[i] >= 175 && Self::sum_abs(s.glyph[i].as_ref()) > 5.0)
                .count()
                >= 4;

        if !full_ok && !mid_ok {
            if self.calib.locked {
                self.diag = format!("Tahan daftar ({}/8)", s.bar_count);
            }
            return false;
        }

        let slots: Vec<usize> = if full_ok {
            (0..8).collect()
        } else {
            (0..8)
                .filter(|&i| s.barx[i] > 0 && s.gmax[i] >= 175 && Self::sum_abs(s.glyph[i].as_ref()) > 5.0)
                .collect()
        };
        let k_pos = match slots.iter().position(|&sl| sl == kslot) {
            Some(p) => p,
            None => return false,
        };

        let g: Vec<Vec<f32>> = slots.iter().map(|&i| s.glyph[i].clone().unwrap()).collect();
        let tmpls: Vec<Tmpl> = g.iter().cloned().map(Tmpl::new).collect();
        for &d in &[2usize, 3] {
            let o = &self.hist[d];
            for (idx, &slot) in slots.iter().enumerate() {
                let og = match o.glyph[slot].as_ref() {
                    Some(v) => v,
                    None => return false,
                };
                if vision::similarity(og, &tmpls[idx]) <= self.stable_min {
                    return false;
                }
            }
        }
        let mut max_s = 0.0f64;
        for i in 0..tmpls.len() {
            for j in 0..tmpls.len() {
                if i != j {
                    let sim = vision::similarity(&g[i], &tmpls[j]);
                    if sim > max_s {
                        max_s = sim;
                    }
                }
            }
        }
        if max_s >= 0.75 {
            self.diag = "Nama terlalu mirip".to_string();
            return false;
        }

        let names: Vec<String> = (0..tmpls.len())
            .map(|i| {
                if i == k_pos {
                    self.me.clone()
                } else {
                    format!("P{}", slots[i])
                }
            })
            .collect();
        self.alive = names.iter().cloned().collect();
        self.names = names;
        self.kslot = k_pos;
        self.tm = Some(tmpls);
        self.diag.clear();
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
        if let Some(best_i) = Self::dominant_khay_slot(ft) {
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
            Some(b) if b.len() >= 2 && b.contains(&self.me) && b.len() + 2 >= self.alive.len() => b.clone(),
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
            self.try_register(t);
            return self.status_json(t);
        }
        if self.over {
            return self.status_json(t);
        }

        let n_pv = Self::pvp_pairs(self.hist.back().unwrap());
        let state = n_pv > 0;
        if !state {
            let al = self.alive_of(self.hist.back().unwrap());
            // Abaikan frame yang tertutup toko/overlay agar alive_now tidak jatuh ke 0-1 pemain
            if al.len() >= 2 && al.contains(&self.me) {
                self.alive_by_t.push_back((t, al));
            }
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
            let rec = self.vote(self.hist.back().unwrap(), 1 + n_pv);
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
        // Cegah duplikasi satu ronde duel yang terpecah singkat oleh toko
        if let Some(prev) = self.events.last() {
            if a - prev.t0 < 20 {
                return;
            }
        }
        let best = votes
            .into_iter()
            .filter(|(k, _)| k.len() == max_size)
            .max_by_key(|(_, c)| *c)
            .unwrap()
            .0;
        let pairs: Vec<(String, String)> = best.into_iter().map(|[x, y]| (x, y)).collect();
        let mut alive_now = self.best_alive(a - 8, a - 1);
        for (x, y) in &pairs {
            for nm in [x, y] {
                if nm != "?" && !nm.starts_with("MIRROR") {
                    alive_now.insert(nm.clone());
                }
            }
        }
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
            Some(v) => {
                self.missed_me_runs = 0;
                v
            }
            None => {
                // Butuh 2 ronde PvP berturut-turut tanpa me agar toko yang menutupi 1 ronde tidak mematikan app
                self.missed_me_runs += 1;
                if self.missed_me_runs >= 2 {
                    self.over = true;
                }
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
            out.push_str("{\"phase\":\"WAIT_LOBBY\",\"t\":");
            let _ = write!(out, "{t},\"round\":0,\"alive\":0,\"diag\":");
            Self::esc(&self.diag, &mut out);
            out.push_str(",\"next\":[],\"events\":[]}");
            return out;
        }
        if self.over {
            let _ = write!(
                out,
                "{{\"phase\":\"OVER\",\"t\":{t},\"round\":{},\"alive\":0,\"diag\":\"\",\"next\":[],\"events\":[",
                self.events.len()
            );
            self.write_new_events(&mut out);
            out.push_str("]}");
            return out;
        }
        let in_duel = self.run_start >= 0 && self.run_last_true >= 0 && t - self.run_last_true <= MAX_GAP;
        let alive_now = self.best_alive(t - 8, t);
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
        let _ = write!(
            out,
            "{{\"phase\":\"{phase}\",\"t\":{t},\"round\":{},\"alive\":{},\"diag\":\"\",",
            self.events.len(),
            alive_now.len()
        );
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
