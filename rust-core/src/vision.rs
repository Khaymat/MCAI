//! Pembaca layar Magic Chess Go Go (hanya menyimpan strip daftar kanan + strip atas, ~2.6 MB).

use crate::color::{gray, h_of, hsv, s_of, v_of};

pub const W: usize = 2400;
pub const H: usize = 1080;
pub const LIST_X: usize = 1840;
pub const LIST_W: usize = W - LIST_X; // 560
pub const TOP_X0: usize = 800;
pub const TOP_W: usize = 500;
pub const TOP_H: usize = 90;

pub const ROW_C: [usize; 8] = [128, 218, 308, 398, 488, 578, 668, 758];
pub const BAR_W: usize = 160;
pub const GW: usize = 160;
pub const GH: usize = 34;
pub const LAYOUTS: [i32; 3] = [2114, 2162, 2204];
const BRACKET_X0: usize = 2270;
const BRACKET_X1: usize = 2296;
const TARGET_XR: f64 = 2204.0;
const TARGET_Y0: f64 = 130.0; // ROW_C[0] + 2

#[derive(Clone, Copy, Debug)]
pub struct Calib {
    pub scale_fix: f64,
    pub dx: i32,
    pub dy: i32,
    pub locked: bool,
    pub hits: u8,
}

impl Default for Calib {
    fn default() -> Self {
        Self {
            scale_fix: 1.0,
            dx: 0,
            dy: 0,
            locked: false,
            hits: 0,
        }
    }
}

pub struct Frame {
    pub list: Vec<u32>, // 560 x 1080 (0xRRGGBB)
    pub top: Vec<u32>,  // 500 x 90
}

impl Frame {
    pub fn new() -> Self {
        Self {
            list: vec![0u32; LIST_W * H],
            top: vec![0u32; TOP_W * TOP_H],
        }
    }

    #[inline]
    pub fn px(&self, x: usize, y: usize) -> u32 {
        if x >= LIST_X && x < W && y < H {
            self.list[y * LIST_W + (x - LIST_X)]
        } else if x >= TOP_X0 && x < TOP_X0 + TOP_W && y < TOP_H {
            self.top[y * TOP_W + (x - TOP_X0)]
        } else {
            0
        }
    }

    pub fn copy_rgba(&mut self, buf: &[u8], row_stride: usize, pix_stride: usize, sw: usize, sh: usize) {
        self.copy_rgba_cal(buf, row_stride, pix_stride, sw, sh, 1.0, 0, 0);
    }

    /// Salin strip daftar pemain & strip atas dengan kalibrasi (scale_fix, dx, dy).
    pub fn copy_rgba_cal(
        &mut self,
        buf: &[u8],
        row_stride: usize,
        pix_stride: usize,
        sw: usize,
        sh: usize,
        scale_fix: f64,
        dx: i32,
        dy: i32,
    ) {
        let s = (1080.0 / sh as f64) * scale_fix;
        let wp = sw as f64 * s;
        let ox = (W as f64 - wp) + dx as f64;
        let oy = dy as f64;
        let len = buf.len();

        let sample = |cx: usize, cy: usize| -> u32 {
            let sx_f = (cx as f64 - ox) / s;
            let sy_f = (cy as f64 - oy) / s;
            if sx_f < 0.0 || sy_f < 0.0 {
                return 0;
            }
            let sx = sx_f as usize;
            let sy = sy_f as usize;
            if sx >= sw || sy >= sh {
                return 0;
            }
            let o = sy * row_stride + sx * pix_stride;
            if o + 2 >= len {
                return 0;
            }
            ((buf[o] as u32) << 16) | ((buf[o + 1] as u32) << 8) | (buf[o + 2] as u32)
        };

        for y in 0..H {
            let row = y * LIST_W;
            for lx in 0..LIST_W {
                self.list[row + lx] = sample(LIST_X + lx, y);
            }
        }
        // Strip atas dihitung relatif ke pusat konten agar label ronde tetap di tengah
        let tx_src0 = (wp * 0.5 - 400.0) as i32;
        for y in 0..TOP_H {
            let row = y * TOP_W;
            let sy_f = y as f64 / s;
            if sy_f < 0.0 {
                self.top[row..row + TOP_W].fill(0);
                continue;
            }
            let sy = sy_f as usize;
            if sy >= sh {
                self.top[row..row + TOP_W].fill(0);
                continue;
            }
            for tx in 0..TOP_W {
                let sx_i = ((tx_src0 + tx as i32) as f64 / s) as i32;
                if sx_i < 0 || sx_i as usize >= sw {
                    self.top[row + tx] = 0;
                    continue;
                }
                let o = sy * row_stride + sx_i as usize * pix_stride;
                if o + 2 >= len {
                    self.top[row + tx] = 0;
                    continue;
                }
                self.top[row + tx] = ((buf[o] as u32) << 16) | ((buf[o + 1] as u32) << 8) | (buf[o + 2] as u32);
            }
        }
    }
}

/// Deteksi (scale_fix, dx, dy, bar_count, uniform_xr) langsung dari buffer RGBA layar.
pub fn auto_calibrate_rgba(
    buf: &[u8],
    row_stride: usize,
    pix_stride: usize,
    sw: usize,
    sh: usize,
) -> (Option<(f64, i32, i32)>, usize, bool) {
    let s = 1080.0 / sh as f64;
    let wp = (sw as f64 * s).round() as usize;
    let x_start = wp.saturating_sub(800);
    let rw = wp.saturating_sub(x_start);
    if rw < 60 {
        return (None, 0, false);
    }
    let len = buf.len();
    let mut mask = vec![false; H * rw];
    let mut row_cnt = [0usize; H];
    for y in 0..H {
        let sy = (y as f64 / s) as usize;
        if sy >= sh {
            continue;
        }
        let mrow = y * rw;
        let mut cnt = 0;
        for rx in 0..rw {
            let sx = ((x_start + rx) as f64 / s) as usize;
            if sx >= sw {
                continue;
            }
            let o = sy * row_stride + sx * pix_stride;
            if o + 2 >= len {
                continue;
            }
            let rgb = ((buf[o] as u32) << 16) | ((buf[o + 1] as u32) << 8) | (buf[o + 2] as u32);
            let p = hsv(rgb);
            let h = h_of(p);
            if (45..=78).contains(&h) && s_of(p) > 110 && v_of(p) > 140 {
                mask[mrow + rx] = true;
                cnt += 1;
            }
        }
        row_cnt[y] = cnt;
    }

    let mut ys = Vec::new();
    for y in 0..H {
        if row_cnt[y] >= 35 {
            ys.push(y);
        }
    }
    if ys.len() < 4 {
        return (None, 0, false);
    }
    let mut bars = Vec::new();
    let mut bs = ys[0];
    let mut bp = ys[0];
    for &y in &ys[1..] {
        if y - bp > 6 {
            bars.push((bs, bp));
            bs = y;
        }
        bp = y;
    }
    bars.push((bs, bp));

    let mut good: Vec<(f64, f64)> = Vec::new();
    for (a, b) in bars {
        let thick = b - a + 1;
        if !(2..=24).contains(&thick) {
            continue;
        }
        let min_col = 2usize.max((thick as f64 * 0.4) as usize);
        let mut n_cols = 0usize;
        let mut max_col = 0usize;
        for rx in 0..rw {
            let mut c = 0usize;
            for y in a..=b {
                if mask[y * rw + rx] {
                    c += 1;
                }
            }
            if c >= min_col {
                n_cols += 1;
                max_col = rx;
            }
        }
        if n_cols >= 35 {
            good.push((0.5 * (a + b) as f64, (x_start + max_col + 1) as f64));
        }
    }
    if good.len() < 6 {
        return (None, good.len(), false);
    }
    good.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    // Cari rantai bar terpanjang dengan spasi hampir seragam (65..125 px pada tinggi 1080)
    let mut best_chain: Vec<(f64, f64)> = Vec::new();
    for i in 0..good.len() {
        for j in (i + 1)..good.len() {
            let sp = good[j].0 - good[i].0;
            if !(65.0..=125.0).contains(&sp) {
                continue;
            }
            let mut chain = vec![good[i], good[j]];
            let mut last = good[j].0;
            for k in (j + 1)..good.len() {
                let d = good[k].0 - last;
                if (d - sp).abs() <= 8.0 {
                    chain.push(good[k]);
                    last = good[k].0;
                } else if (d - 2.0 * sp).abs() <= 12.0 {
                    chain.push(good[k]);
                    last = good[k].0;
                }
            }
            if chain.len() > best_chain.len() {
                best_chain = chain;
            }
        }
    }
    if best_chain.len() < 6 {
        return (None, good.len(), false);
    }

    let mut raw_diffs: Vec<f64> = best_chain
        .windows(2)
        .map(|w| w[1].0 - w[0].0)
        .filter(|&d| d < 130.0)
        .collect();
    if raw_diffs.is_empty() {
        return (None, best_chain.len(), false);
    }
    raw_diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med_raw = raw_diffs[raw_diffs.len() / 2];
    let mut diffs: Vec<f64> = Vec::new();
    for w in best_chain.windows(2) {
        let d = w[1].0 - w[0].0;
        let step = (d / med_raw).round();
        if step == 1.0 || step == 2.0 {
            diffs.push(d / step);
        }
    }
    if diffs.is_empty() {
        return (None, best_chain.len(), false);
    }
    diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let sp = diffs[diffs.len() / 2];
    if diffs.iter().any(|&d| (d - sp).abs() > 6.5) {
        return (None, best_chain.len(), false);
    }

    // Tolak frame PvP untuk penentuan dx (baris 0-1 di 2114 sedangkan 2-7 di 2162)
    let mut xrs: Vec<f64> = best_chain.iter().map(|t| t.1).collect();
    xrs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let min_xr = xrs[0];
    let max_xr = *xrs.last().unwrap();
    let uniform_xr = (max_xr - min_xr) <= 12.0;

    let scale_fix = if (90.0 / sp - 1.0).abs() > 0.012 {
        90.0 / sp
    } else {
        1.0
    };
    let sp_eff = sp * scale_fix;
    let y_first = best_chain[0].0 * scale_fix;
    let k0 = if y_first > TARGET_Y0 + sp_eff * 0.6 {
        ((y_first - TARGET_Y0) / sp_eff).round().max(0.0)
    } else {
        0.0
    };
    let y0 = y_first - k0 * sp_eff;
    let dy = (TARGET_Y0 - y0).round() as i32;
    let xr_med = xrs[xrs.len() / 2] * scale_fix;
    let wp_eff = wp as f64 * scale_fix;
    let dx = (TARGET_XR - (xr_med + (W as f64 - wp_eff))).round() as i32;
    (Some((scale_fix, dx, dy)), best_chain.len(), uniform_xr)
}

pub fn bar_right(f: &Frame, i: usize) -> Option<i32> {
    let c = ROW_C[i];
    let mut col_count = [0i32; 2240 - 1900];
    for y in (c - 3)..(c + 7) {
        for x in 1900..2240 {
            let p = hsv(f.px(x, y));
            let h = h_of(p);
            if (45..=78).contains(&h) && s_of(p) > 110 && v_of(p) > 140 {
                col_count[x - 1900] += 1;
            }
        }
    }
    let mut n = 0;
    let mut mx = -1i32;
    for (k, &cnt) in col_count.iter().enumerate() {
        if cnt >= 4 {
            n += 1;
            mx = k as i32;
        }
    }
    if n >= 6 {
        Some(mx + 1900 + 1)
    } else {
        None
    }
}

pub fn layout_rights(f: &Frame) -> ([i32; 8], usize) {
    let mut snapped = [None; 8];
    let mut detected = 0usize;
    for i in 0..8 {
        if let Some(x) = bar_right(f, i) {
            let near = *LAYOUTS.iter().min_by_key(|&&l| (l - x).abs()).unwrap();
            if (near - x).abs() <= 6 {
                snapped[i] = Some(near);
                detected += 1;
            }
        }
    }
    let mut counts = [0usize; 3];
    for s in snapped[2..].iter().flatten() {
        for (idx, &l) in LAYOUTS.iter().enumerate() {
            if *s == l {
                counts[idx] += 1;
            }
        }
    }
    let mode = if counts.iter().all(|&c| c == 0) {
        LAYOUTS[2]
    } else {
        let mut best_i = 0;
        for idx in 1..3 {
            if counts[idx] > counts[best_i] {
                best_i = idx;
            }
        }
        LAYOUTS[best_i]
    };
    let mut out = [mode; 8];
    for i in 0..8 {
        if let Some(x) = snapped[i] {
            out[i] = x;
        }
    }
    (out, detected)
}

pub fn bar_alive(f: &Frame, i: usize, xr: i32) -> bool {
    let c = ROW_C[i];
    let x0 = (xr as usize).saturating_sub(BAR_W) + 4;
    let x1 = (xr as usize).saturating_sub(2);
    let mut m = 0;
    let mut white = 0;
    for y in (c - 3)..(c + 7) {
        for x in x0..x1 {
            let p = hsv(f.px(x, y));
            let h = h_of(p);
            let s = s_of(p);
            let v = v_of(p);
            if s > 110 && v > 140 && (h <= 78 || h >= 170) {
                m += 1;
            }
            if s < 70 && v > 215 {
                white += 1;
            }
        }
    }
    m >= 15 || white >= 20
}

pub struct NameRead {
    pub glyph: Option<Vec<f32>>,
    pub gmax: i32,
    pub khay: bool,
    pub yellow_score: i32,
}

pub fn percentile(a: &[i32], q: f64) -> f64 {
    let mut s = a.to_vec();
    s.sort_unstable();
    let pos = (s.len() - 1) as f64 * q / 100.0;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(s.len() - 1);
    s[lo] as f64 + (s[hi] - s[lo]) as f64 * (pos - lo as f64)
}

pub fn blur3(a: &[f32], h: usize, w: usize) -> Vec<f32> {
    let ri = |i: isize, n: usize| -> usize {
        if i < 0 {
            (-i) as usize
        } else if i as usize >= n {
            2 * n - 2 - i as usize
        } else {
            i as usize
        }
    };
    let mut tmp = vec![0.0f32; h * w];
    let mut out = vec![0.0f32; h * w];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let xl = ri(x as isize - 1, w);
            let xr = ri(x as isize + 1, w);
            tmp[row + x] = 0.25 * a[row + xl] + 0.5 * a[row + x] + 0.25 * a[row + xr];
        }
    }
    for y in 0..h {
        let yu = ri(y as isize - 1, h) * w;
        let ym = y * w;
        let yd = ri(y as isize + 1, h) * w;
        for x in 0..w {
            out[ym + x] = 0.25 * tmp[yu + x] + 0.5 * tmp[ym + x] + 0.25 * tmp[yd + x];
        }
    }
    out
}

pub fn read_name(f: &Frame, i: usize, xr: i32) -> NameRead {
    let c = ROW_C[i];
    let y0 = c - 40;
    let x0 = xr as usize - BAR_W;
    let mut gr = [0i32; GH * GW];
    let mut hv = [0i32; GH * GW];
    for y in 0..GH {
        for x in 0..GW {
            let rgb = f.px(x0 + x, y0 + y);
            let idx = y * GW + x;
            gr[idx] = gray(rgb);
            hv[idx] = hsv(rgb);
        }
    }
    let gmax = percentile(&gr, 99.5) as i32;
    let thr = 110.max((gmax as f64 * 0.80) as i32);
    let mut yel = [false; GH * GW];
    let mut yellow_txt = 0;
    let mut yellow_all = 0;
    for k in 0..(GH * GW) {
        let p = hv[k];
        let h = h_of(p);
        let is_y = (16..=34).contains(&h) && s_of(p) > 110 && v_of(p) > 155;
        yel[k] = is_y;
        if is_y {
            yellow_all += 1;
            if gr[k] >= thr.min(140) {
                yellow_txt += 1;
            }
        }
    }
    // Prioritaskan kuning di area teks terang agar efek latar emas tidak memicu dua baris Khay
    let yellow_score = if yellow_txt >= 25 { yellow_txt } else { yellow_all / 2 };
    let is_khay = yellow_score >= 45;
    let mut mask = vec![0.0f32; GH * GW];
    let mut cnt = 0;
    for k in 0..(GH * GW) {
        if gr[k] >= thr || (is_khay && yel[k]) {
            mask[k] = 1.0;
            cnt += 1;
        }
    }
    if cnt < 30 {
        return NameRead {
            glyph: None,
            gmax,
            khay: is_khay,
            yellow_score,
        };
    }
    NameRead {
        glyph: Some(blur3(&mask, GH, GW)),
        gmax,
        khay: is_khay,
        yellow_score,
    }
}

#[derive(Clone)]
pub struct Tmpl {
    pub g: Vec<f32>,
    idx: Vec<usize>,
    vals: Vec<f32>,
    mean: f64,
    norm: f64,
    ok: bool,
}

impl Tmpl {
    pub fn new(g: Vec<f32>) -> Self {
        let mut s = 0.0;
        let mut ss0 = 0.0;
        let mut idx = Vec::new();
        let mut vals = Vec::new();
        for (i, &v) in g.iter().enumerate() {
            s += v as f64;
            ss0 += (v as f64) * (v as f64);
            if v != 0.0 {
                idx.push(i);
                vals.push(v);
            }
        }
        let n = g.len() as f64;
        let mean = s / n;
        let norm = (ss0 - n * mean * mean).max(0.0).sqrt();
        Self {
            g,
            idx,
            vals,
            mean,
            norm,
            ok: norm > 1e-3,
        }
    }
}

pub struct Sample {
    shift: usize,
    pw: usize,
    ap: Vec<f32>,
    i1: Vec<f64>,
    i2: Vec<f64>,
    flat: bool,
}

impl Sample {
    pub fn new(a: &[f32], shift: usize) -> Self {
        let pw = GW + 2 * shift;
        let ph = GH + 2 * shift;
        let ma: f64 = a.iter().map(|&v| v as f64).sum::<f64>() / a.len() as f64;
        let va: f64 = a
            .iter()
            .map(|&v| {
                let d = v as f64 - ma;
                d * d
            })
            .sum::<f64>()
            / a.len() as f64;
        let flat = va < 1e-12;
        let mut ap = vec![0.0f32; pw * ph];
        for y in 0..GH {
            let src = &a[y * GW..(y + 1) * GW];
            let dst = &mut ap[(y + shift) * pw + shift..(y + shift) * pw + shift + GW];
            dst.copy_from_slice(src);
        }
        let w1 = pw + 1;
        let mut i1 = vec![0.0f64; w1 * (ph + 1)];
        let mut i2 = vec![0.0f64; w1 * (ph + 1)];
        for y in 0..ph {
            let mut r1 = 0.0;
            let mut r2 = 0.0;
            for x in 0..pw {
                let v = ap[y * pw + x] as f64;
                r1 += v;
                r2 += v * v;
                let dst = (y + 1) * w1 + x + 1;
                i1[dst] = i1[y * w1 + x + 1] + r1;
                i2[dst] = i2[y * w1 + x + 1] + r2;
            }
        }
        Self {
            shift,
            pw,
            ap,
            i1,
            i2,
            flat,
        }
    }

    #[inline]
    fn box_sum(&self, t: &[f64], dy: usize, dx: usize) -> f64 {
        let w1 = self.pw + 1;
        t[(dy + GH) * w1 + dx + GW] - t[dy * w1 + dx + GW] - t[(dy + GH) * w1 + dx]
            + t[dy * w1 + dx]
    }
}

pub fn similarity_sample(s: &Sample, t: &Tmpl) -> f64 {
    if !t.ok || s.flat {
        return 0.0;
    }
    let mut best = f64::NEG_INFINITY;
    let n = (GH * GW) as f64;
    for dy in 0..=(2 * s.shift) {
        for dx in 0..=(2 * s.shift) {
            let base = dy * s.pw + dx;
            let mut dot = 0.0;
            for k in 0..t.idx.len() {
                let i = t.idx[k];
                dot += t.vals[k] as f64 * s.ap[base + (i / GW) * s.pw + (i % GW)] as f64;
            }
            let s1 = s.box_sum(&s.i1, dy, dx);
            let var_i = s.box_sum(&s.i2, dy, dx) - s1 * s1 / n;
            let r = if var_i <= 1e-9 {
                0.0
            } else {
                (dot - t.mean * s1) / (t.norm * var_i.sqrt())
            };
            if r > best {
                best = r;
            }
        }
    }
    best
}

pub fn similarity(a: &[f32], t: &Tmpl) -> f64 {
    similarity_sample(&Sample::new(a, 3), t)
}

fn count_hsv(
    f: &Frame,
    y0: usize,
    y1: usize,
    x0: usize,
    x1: usize,
    lo: i32,
    hi: i32,
    smin: i32,
    vmin: i32,
) -> i32 {
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = hsv(f.px(x, y));
            let h = h_of(p);
            if h >= lo && h <= hi && s_of(p) > smin && v_of(p) > vmin {
                n += 1;
            }
        }
    }
    n
}

/// Per pasangan p: [emas_tengah, hijau_tengah, hijau_di_baris].
pub fn bracket_features(f: &Frame) -> [[i32; 3]; 4] {
    let mut out = [[0i32; 3]; 4];
    for p in 0..4 {
        let a = ROW_C[2 * p];
        let b = ROW_C[2 * p + 1];
        let mid = (a + b) / 2;
        out[p] = [
            count_hsv(f, mid - 14, mid + 14, BRACKET_X0, BRACKET_X1, 14, 30, 100, 150),
            count_hsv(f, mid - 14, mid + 14, BRACKET_X0, BRACKET_X1, 40, 92, 50, 110),
            count_hsv(f, a - 14, a + 14, BRACKET_X0, BRACKET_X1, 40, 92, 50, 110)
                + count_hsv(f, b - 14, b + 14, BRACKET_X0, BRACKET_X1, 40, 92, 50, 110),
        ];
    }
    out
}

pub fn mirror_purple(f: &Frame, i: usize, xr: i32) -> i32 {
    let c = ROW_C[i];
    let x0 = (xr as usize).saturating_sub(BAR_W) + 20;
    let x1 = (xr as usize).saturating_sub(5);
    count_hsv(f, c + 10, c + 32, x0, x1, 125, 160, 70, 100)
}
