//! Konversi warna meniru OpenCV 8-bit (H 0..179, S/V 0..255).

use std::sync::OnceLock;

struct Luts {
    hdiv: [i32; 256],
    sdiv: [i32; 256],
}

fn luts() -> &'static Luts {
    static LUTS: OnceLock<Luts> = OnceLock::new();
    LUTS.get_or_init(|| {
        let mut hdiv = [0i32; 256];
        let mut sdiv = [0i32; 256];
        for i in 1..256 {
            hdiv[i] = (180.0 * 4096.0 / (6.0 * i as f64)).round() as i32;
            sdiv[i] = (255 << 12) / i as i32;
        }
        Luts { hdiv, sdiv }
    })
}

/// Hasil dipaketkan: H << 16 | S << 8 | V.
#[inline]
pub fn hsv(rgb: u32) -> i32 {
    let lut = luts();
    let r = ((rgb >> 16) & 255) as i32;
    let g = ((rgb >> 8) & 255) as i32;
    let b = (rgb & 255) as i32;
    let v = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let diff = v - mn;
    let s = (diff * lut.sdiv[v as usize] + (1 << 11)) >> 12;
    let mut h = if diff == 0 {
        0
    } else if v == r {
        g - b
    } else if v == g {
        b - r + 2 * diff
    } else {
        r - g + 4 * diff
    };
    h = (h * lut.hdiv[diff as usize] + (1 << 11)) >> 12;
    if h < 0 {
        h += 180;
    }
    (h << 16) | (s << 8) | v
}

#[inline]
pub fn gray(rgb: u32) -> i32 {
    let r = ((rgb >> 16) & 255) as i32;
    let g = ((rgb >> 8) & 255) as i32;
    let b = (rgb & 255) as i32;
    (r * 4899 + g * 9617 + b * 1868 + 8192) >> 14
}

#[inline]
pub fn h_of(p: i32) -> i32 {
    p >> 16
}

#[inline]
pub fn s_of(p: i32) -> i32 {
    (p >> 8) & 255
}

#[inline]
pub fn v_of(p: i32) -> i32 {
    p & 255
}
