//! Pembaca label ronde panel atas (mis. "II-3"): ronde monster = angka 3 pada babak II+.

use crate::vision::{blur3, Frame};

const NCC_MIN: f64 = 0.75;
const STAGE1_XMIN: i32 = 37;
const LW: usize = 52;
const LH: usize = 24;

// Template digit '3' (18x12) dari Digit3.kt / pve_digit3.npy
const DIGIT3: [f32; 18 * 12] = [
    0.05000, 0.17386, 0.42159, 0.65682, 0.87955, 0.99091, 0.99091, 0.86932, 0.62614, 0.38068, 0.13295, 0.00909,
    0.17727, 0.29602, 0.53352, 0.73125, 0.88920, 0.96989, 0.97330, 0.89091, 0.72273, 0.51364, 0.26364, 0.13864,
    0.39545, 0.50909, 0.73636, 0.87159, 0.91477, 0.94318, 0.95682, 0.94432, 0.90568, 0.75909, 0.50455, 0.37727,
    0.58409, 0.65795, 0.80568, 0.84034, 0.76193, 0.73125, 0.74830, 0.81761, 0.93920, 0.88466, 0.65398, 0.53864,
    0.80909, 0.80000, 0.78182, 0.65227, 0.41136, 0.29432, 0.30114, 0.47841, 0.82614, 0.91818, 0.75455, 0.67273,
    0.73182, 0.68920, 0.60398, 0.43125, 0.17102, 0.06932, 0.12614, 0.36591, 0.78864, 0.92727, 0.78182, 0.70909,
    0.30909, 0.29091, 0.25455, 0.18409, 0.07955, 0.11250, 0.28295, 0.52614, 0.84205, 0.89659, 0.68977, 0.58636,
    0.07045, 0.06875, 0.06534, 0.11420, 0.21534, 0.35114, 0.52159, 0.70000, 0.88636, 0.85625, 0.60966, 0.48636,
    0.02727, 0.02727, 0.02727, 0.19659, 0.53523, 0.73295, 0.78977, 0.84773, 0.90682, 0.81705, 0.57841, 0.45909,
    0.00227, 0.00227, 0.00227, 0.22386, 0.66705, 0.89432, 0.90568, 0.91136, 0.91136, 0.79716, 0.56875, 0.45455,
    0.00000, 0.00000, 0.00000, 0.21023, 0.63068, 0.85795, 0.89205, 0.90909, 0.90909, 0.79545, 0.56818, 0.45455,
    0.11364, 0.08523, 0.02841, 0.15341, 0.46023, 0.63068, 0.66477, 0.71023, 0.76705, 0.73864, 0.62500, 0.56818,
    0.34091, 0.25568, 0.08523, 0.05114, 0.15341, 0.21023, 0.22159, 0.31250, 0.48295, 0.62500, 0.73864, 0.79545,
    0.56818, 0.48295, 0.31250, 0.17045, 0.05682, 0.01136, 0.03409, 0.17614, 0.43750, 0.65341, 0.82386, 0.90909,
    0.79545, 0.76705, 0.71023, 0.51136, 0.17045, 0.03409, 0.10227, 0.30114, 0.63068, 0.82386, 0.88068, 0.90909,
    0.81364, 0.83750, 0.88523, 0.73864, 0.39773, 0.26136, 0.32955, 0.50000, 0.77273, 0.88068, 0.82386, 0.79545,
    0.60682, 0.68750, 0.84886, 0.86761, 0.74375, 0.69318, 0.71591, 0.77273, 0.86364, 0.82386, 0.65341, 0.56818,
    0.49545, 0.60909, 0.83636, 0.93977, 0.91932, 0.90909, 0.90909, 0.90909, 0.90909, 0.79545, 0.56818, 0.45455,
];

fn label(f: &Frame) -> Vec<bool> {
    let mut g = [0.0f64; LW * LH];
    for y in 0..LH {
        for x in 0..LW {
            let sx = 800 + 2 * (18 + x);
            let sy = 2 * (6 + y);
            let mut r = 0u32;
            let mut gg = 0u32;
            let mut b = 0u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let p = f.px(sx + dx, sy + dy);
                    r += (p >> 16) & 255;
                    gg += (p >> 8) & 255;
                    b += p & 255;
                }
            }
            let rr = (r + 2) >> 2;
            let g2 = (gg + 2) >> 2;
            let bb = (b + 2) >> 2;
            g[y * LW + x] = ((rr * 4899 + g2 * 9617 + bb * 1868 + 8192) >> 14) as f64;
        }
    }
    let mut sorted = g;
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pos = (sorted.len() - 1) as f64 * 0.98;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    let p98 = sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64);
    let thr = 150.0f64.max(p98 * 0.85);
    g.iter().map(|&v| v >= thr).collect()
}

fn col_sums(m: &[bool], x0: usize, x1: usize) -> Vec<usize> {
    let mut out = vec![0usize; x1 - x0];
    for k in 0..(x1 - x0) {
        let mut c = 0;
        for y in 0..LH {
            if m[y * LW + x0 + k] {
                c += 1;
            }
        }
        out[k] = c;
    }
    out
}

fn resize_area(src: &[f32], sh: usize, sw: usize, dh: usize, dw: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; dh * dw];
    let sy = sh as f64 / dh as f64;
    let sx = sw as f64 / dw as f64;
    if dh <= sh && dw <= sw {
        for y in 0..dh {
            for x in 0..dw {
                let ya = y as f64 * sy;
                let yb = (y + 1) as f64 * sy;
                let xa = x as f64 * sx;
                let xb = (x + 1) as f64 * sx;
                let mut acc = 0.0;
                let mut wsum = 0.0;
                let mut yy = ya.floor() as usize;
                while (yy as f64) < yb && yy < sh {
                    let wy = yb.min((yy + 1) as f64) - ya.max(yy as f64);
                    let mut xx = xa.floor() as usize;
                    while (xx as f64) < xb && xx < sw {
                        let wx = xb.min((xx + 1) as f64) - xa.max(xx as f64);
                        acc += src[yy * sw + xx] as f64 * wy * wx;
                        wsum += wy * wx;
                        xx += 1;
                    }
                    yy += 1;
                }
                out[y * dw + x] = (acc / wsum) as f32;
            }
        }
    } else {
        for y in 0..dh {
            for x in 0..dw {
                let fy = ((y as f64 + 0.5) * sy - 0.5).clamp(0.0, (sh - 1) as f64);
                let fx = ((x as f64 + 0.5) * sx - 0.5).clamp(0.0, (sw - 1) as f64);
                let y0 = fy.floor() as usize;
                let x0 = fx.floor() as usize;
                let y1 = (y0 + 1).min(sh - 1);
                let x1 = (x0 + 1).min(sw - 1);
                let ay = fy - y0 as f64;
                let ax = fx - x0 as f64;
                let v = (1.0 - ay)
                    * ((1.0 - ax) * src[y0 * sw + x0] as f64 + ax * src[y0 * sw + x1] as f64)
                    + ay * ((1.0 - ax) * src[y1 * sw + x0] as f64
                        + ax * src[y1 * sw + x1] as f64);
                out[y * dw + x] = v as f32;
            }
        }
    }
    out
}

fn last_digit(lab: &[bool]) -> Option<Vec<f32>> {
    let cs = col_sums(lab, 6, 48);
    let cols: Vec<usize> = cs.iter().enumerate().filter(|&(_, &c)| c >= 2).map(|(i, _)| i).collect();
    if cols.len() < 4 {
        return None;
    }
    let x1 = *cols.last().unwrap();
    let mut x0 = x1;
    while x0 > 0 && cs[x0 - 1] >= 2 {
        x0 -= 1;
    }
    let ys: Vec<usize> = (0..LH)
        .filter(|&y| (x0..=x1).any(|x| lab[y * LW + 6 + x]))
        .collect();
    if ys.len() < 6 || x1 - x0 < 3 {
        return None;
    }
    let y0 = ys[0];
    let y1 = *ys.last().unwrap();
    let h = y1 - y0 + 1;
    let w = x1 - x0 + 1;
    let mut src = vec![0.0f32; h * w];
    for y in 0..h {
        for x in 0..w {
            if lab[(y0 + y) * LW + 6 + x0 + x] {
                src[y * w + x] = 1.0;
            }
        }
    }
    let rs = resize_area(&src, h, w, 18, 12);
    Some(blur3(&rs, 18, 12))
}

fn label_xmin(lab: &[bool]) -> Option<i32> {
    let cs = col_sums(lab, 0, LW);
    let cols: Vec<usize> = cs.iter().enumerate().filter(|&(_, &c)| c >= 2).map(|(i, _)| i).collect();
    if cols.len() > 3 {
        Some(cols[0] as i32 + 18)
    } else {
        None
    }
}

fn ncc(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len() as f64;
    let ma: f64 = a.iter().map(|&v| v as f64).sum::<f64>() / n;
    let mb: f64 = b.iter().map(|&v| v as f64).sum::<f64>() / n;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..a.len() {
        let x = a[i] as f64 - ma;
        let y = b[i] as f64 - mb;
        num += x * y;
        da += x * x;
        db += y * y;
    }
    let d = da.sqrt() * db.sqrt();
    if d > 1e-6 { num / d } else { 0.0 }
}

pub fn is_monster_round(f: &Frame) -> bool {
    let lab = label(f);
    let d = match last_digit(&lab) {
        Some(v) => v,
        None => return false,
    };
    let xm = match label_xmin(&lab) {
        Some(v) => v,
        None => return false,
    };
    xm < STAGE1_XMIN && ncc(&d, &DIGIT3) > NCC_MIN
}
