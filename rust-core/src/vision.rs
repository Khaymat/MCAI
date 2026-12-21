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

    /// Salin langsung dari direct ByteBuffer RGBA_8888 ImageReader tanpa alokasi heap Java.
    pub fn copy_rgba(&mut self, buf: &[u8], row_stride: usize, pix_stride: usize, sw: usize, sh: usize) {
        let s = 1080.0 / sh as f64;
        let scaled_w = sw as f64 * s;
        let off = scaled_w - W as f64;
        let len = buf.len();

        let sample = |dx: usize, dy: usize| -> u32 {
            let sx_f = (dx as f64 + off) / s;
            let sy_f = dy as f64 / s;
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
        for y in 0..TOP_H {
            let row = y * TOP_W;
            for tx in 0..TOP_W {
                self.top[row + tx] = sample(TOP_X0 + tx, y);
            }
        }
    }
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

pub fn layout_rights(f: &Frame) -> [i32; 8] {
    let mut snapped = [None; 8];
    for i in 0..8 {
        if let Some(x) = bar_right(f, i) {
            let near = *LAYOUTS.iter().min_by_key(|&&l| (l - x).abs()).unwrap();
            if (near - x).abs() <= 6 {
                snapped[i] = Some(near);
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
    out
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
    let mut yellow = 0;
    for k in 0..(GH * GW) {
        let p = hv[k];
        let h = h_of(p);
        let is_y = (16..=34).contains(&h) && s_of(p) > 120 && v_of(p) > 170;
        yel[k] = is_y;
        if is_y {
            yellow += 1;
        }
    }
    let is_khay = yellow > 60;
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
        };
    }
    NameRead {
        glyph: Some(blur3(&mask, GH, GW)),
        gmax,
        khay: is_khay,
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
