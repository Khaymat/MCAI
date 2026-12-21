//! Model probabilitas jadwal lawan (exponential family atas perfect matching).

use std::collections::{BTreeSet, HashMap};

pub const BYE: &str = "BYE";

// Bobot hasil fit pada 9 match / 149 ronde (prototype/schedule_params.json, lambda=0.1)
// Urutan bucket gap: 1, 2, 3, 4, 5, 6, 7, 8+, never
pub const WEIGHTS: [f64; 9] = [
    -0.8354597594993826,
    -1.2726750490413798,
    -1.0095359053313868,
    -1.5498603450382753,
    0.22659338366150478,
    0.6837993143780704,
    1.1715034981719101,
    1.5662602200227858,
    1.0193746426761743,
];

#[inline]
pub fn edge(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

#[inline]
pub fn bucket_index(gap: Option<i32>) -> usize {
    match gap {
        None => 8,
        Some(g) if g <= 7 => (g - 1).max(0) as usize,
        Some(_) => 7,
    }
}

pub fn marginals(
    me: &str,
    alive_now: &BTreeSet<String>,
    last_met: &HashMap<(String, String), i32>,
    round_index: i32,
    weights: &[f64; 9],
) -> Vec<(String, f64)> {
    if alive_now.len() < 2 || !alive_now.contains(me) {
        return Vec::new();
    }
    let mut ps: Vec<String> = alive_now.iter().cloned().collect();
    if ps.len() % 2 == 1 {
        ps.push(BYE.to_string());
    }
    ps.sort();
    let n = ps.len();
    let me_idx = match ps.iter().position(|x| x == me) {
        Some(i) => i,
        None => return Vec::new(),
    };

    let mut pair_w = vec![vec![0.0f64; n]; n];
    for i in 0..n {
        for j in (i + 1)..n {
            let e = edge(&ps[i], &ps[j]);
            let gap = last_met.get(&e).map(|prev| round_index - *prev);
            let w = weights[bucket_index(gap)];
            pair_w[i][j] = w;
            pair_w[j][i] = w;
        }
    }

    let mut logits = Vec::with_capacity(105);
    let mut me_opps = Vec::with_capacity(105);

    fn enumerate(
        mask: u32,
        score: f64,
        me_opp: usize,
        me_idx: usize,
        pair_w: &[Vec<f64>],
        logits: &mut Vec<f64>,
        me_opps: &mut Vec<usize>,
    ) {
        if mask == 0 {
            logits.push(score);
            me_opps.push(me_opp);
            return;
        }
        let a = mask.trailing_zeros() as usize;
        let without_a = mask & !(1u32 << a);
        let mut rest = without_a;
        while rest != 0 {
            let b = rest.trailing_zeros() as usize;
            let bit_b = 1u32 << b;
            rest &= !bit_b;
            let next_opp = if a == me_idx {
                b
            } else if b == me_idx {
                a
            } else {
                me_opp
            };
            enumerate(
                without_a & !bit_b,
                score + pair_w[a][b],
                next_opp,
                me_idx,
                pair_w,
                logits,
                me_opps,
            );
        }
    }

    let full = (1u32 << n) - 1;
    enumerate(full, 0.0, 0, me_idx, &pair_w, &mut logits, &mut me_opps);
    if logits.is_empty() {
        return Vec::new();
    }
    let max_logit = logits.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mut opp_mass = vec![0.0f64; n];
    let mut total = 0.0f64;
    for (k, &lg) in logits.iter().enumerate() {
        let p = (lg - max_logit).exp();
        total += p;
        opp_mass[me_opps[k]] += p;
    }
    let mut items: Vec<(String, f64)> = (0..n)
        .filter(|&i| i != me_idx)
        .map(|i| (ps[i].clone(), opp_mass[i] / total))
        .collect();
    items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    items
}

pub struct Tracker {
    pub me: String,
    last_met: HashMap<(String, String), i32>,
    pub n_rounds: i32,
}

impl Tracker {
    pub fn new(me: String) -> Self {
        Self {
            me,
            last_met: HashMap::new(),
            n_rounds: 0,
        }
    }

    fn norm(name: &str) -> &str {
        if name.starts_with("MIRROR") {
            BYE
        } else {
            name
        }
    }

    pub fn candidates(&self, alive_now: &BTreeSet<String>) -> Vec<(String, f64)> {
        marginals(&self.me, alive_now, &self.last_met, self.n_rounds, &WEIGHTS)
    }

    pub fn observe(&mut self, pairs: &[(String, String)]) {
        for (a, b) in pairs {
            if a == "?" || b == "?" {
                continue;
            }
            let na = Self::norm(a);
            let nb = Self::norm(b);
            if na == nb {
                continue;
            }
            self.last_met.insert(edge(na, nb), self.n_rounds);
        }
        self.n_rounds += 1;
    }
}
