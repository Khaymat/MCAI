pub mod color;
pub mod engine;
pub mod hungarian;
pub mod jni;
pub mod schedule;
pub mod toppanel;
pub mod vision;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use crate::color;
    use crate::hungarian;
    use crate::schedule::{Tracker, BYE};
    use crate::vision::{self, Tmpl, GH, GW};

    #[test]
    fn color8_hsv_sanity() {
        let green = color::hsv(0x00FF00);
        assert_eq!(color::h_of(green), 60);
        assert_eq!(color::s_of(green), 255);
        assert_eq!(color::v_of(green), 255);
        assert_eq!(color::gray(0xFFFFFF), 255);
        assert_eq!(color::gray(0x000000), 0);
    }

    #[test]
    fn hungarian_sanity() {
        let s = vec![
            vec![10.0, 2.0, 3.0],
            vec![4.0, 15.0, 1.0],
            vec![5.0, 6.0, 20.0],
        ];
        assert_eq!(hungarian::maximize(&s), vec![0, 1, 2]);
    }

    #[test]
    fn tracker_sanity() {
        let ps: BTreeSet<String> = (0..8).map(|i| format!("P{i}")).collect();
        let mut tr = Tracker::new("P0".to_string());
        let c = tr.candidates(&ps);
        assert_eq!(c.len(), 7);
        let sum: f64 = c.iter().map(|(_, v)| v).sum();
        assert!((sum - 1.0).abs() < 1e-9);
        // Cek format melalui lookup
        tr.observe(&[
            ("P0".into(), "P1".into()),
            ("P2".into(), "P3".into()),
            ("P4".into(), "P5".into()),
            ("P6".into(), "P7".into()),
        ]);
        let c2 = tr.candidates(&ps);
        let p_rematch = c2.iter().find(|(k, _)| k == "P1").unwrap().1;
        assert!(p_rematch < 0.05, "p_rematch={p_rematch}");
        let sum2: f64 = c2.iter().map(|(_, v)| v).sum();
        assert!((sum2 - 1.0).abs() < 1e-9);
        let odd: BTreeSet<String> = (0..7).map(|i| format!("P{i}")).collect();
        let c3 = Tracker::new("P0".to_string()).candidates(&odd);
        assert_eq!(c3.len(), 7);
        assert!(c3.iter().any(|(k, _)| k == BYE));
    }

    #[test]
    fn similarity_matches_naive() {
        let mut seed: u64 = 5;
        let mut next_u = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as u32
        };
        let mut mk = || {
            let mut m = vec![0.0f32; GH * GW];
            for _ in 0..3 {
                let x0 = (next_u() % 120) as usize;
                let y0 = (next_u() % 24) as usize;
                for y in y0..(y0 + 9) {
                    for x in x0..(x0 + 30) {
                        if next_u() % 3 > 0 {
                            m[y * GW + x] = 1.0;
                        }
                    }
                }
            }
            vision::blur3(&m, GH, GW)
        };
        let naive = |a: &[f32], b: &[f32]| -> f64 {
            let shift = 3usize;
            let pw = GW + 2 * shift;
            let mut ap = vec![0.0f64; pw * (GH + 2 * shift)];
            for y in 0..GH {
                for x in 0..GW {
                    ap[(y + shift) * pw + x + shift] = a[y * GW + x] as f64;
                }
            }
            let n = (GH * GW) as f64;
            let mb: f64 = b.iter().map(|&v| v as f64).sum::<f64>() / n;
            let nb = b.iter().map(|&v| (v as f64 - mb).powi(2)).sum::<f64>().sqrt();
            let mut best = f64::NEG_INFINITY;
            for dy in 0..=(2 * shift) {
                for dx in 0..=(2 * shift) {
                    let (mut s1, mut s2, mut dot) = (0.0, 0.0, 0.0);
                    for y in 0..GH {
                        for x in 0..GW {
                            let v = ap[(y + dy) * pw + x + dx];
                            s1 += v;
                            s2 += v * v;
                            dot += (b[y * GW + x] as f64 - mb) * v;
                        }
                    }
                    let vi = s2 - s1 * s1 / n;
                    let r = if vi <= 1e-9 { 0.0 } else { dot / (nb * vi.sqrt()) };
                    if r > best {
                        best = r;
                    }
                }
            }
            best
        };
        for _ in 0..6 {
            let a = mk();
            let b = mk();
            let fast = vision::similarity(&a, &Tmpl::new(b.clone()));
            let slow = naive(&a, &b);
            assert!((fast - slow).abs() < 1e-4, "fast={fast} slow={slow}");
        }
        let a = mk();
        assert!(vision::similarity(&a, &Tmpl::new(a.clone())) > 0.999);
    }

    #[test]
    fn schedule_parity() {
        let txt = include_str!("../../android/app/src/test/resources/schedule_parity.json");
        let root = parse_json(txt);
        let obj = root.as_obj();
        let me = obj["me"].as_str().to_string();
        let steps = obj["steps"].as_arr();
        let mut tr = Tracker::new(me);
        let mut max_diff = 0.0f64;
        for st in steps {
            let so = st.as_obj();
            let lab = so["label"].as_str();
            let alive: BTreeSet<String> = so["alive"].as_arr().iter().map(|v| v.as_str().to_string()).collect();
            let exp = so["expected"].as_obj();
            let got = tr.candidates(&alive);
            assert_eq!(got.len(), exp.len(), "{lab} ukuran beda");
            for (k, ev) in exp {
                let gv = got.iter().find(|(gk, _)| gk == k).unwrap().1;
                let d = (gv - ev.as_num()).abs();
                if d > max_diff {
                    max_diff = d;
                }
                assert!(d < 1e-9, "{lab} {k}: got={gv} exp={} diff={d}", ev.as_num());
            }
            let pairs: Vec<(String, String)> = so["pairs"]
                .as_arr()
                .iter()
                .map(|p| {
                    let pa = p.as_arr();
                    (pa[0].as_str().to_string(), pa[1].as_str().to_string())
                })
                .collect();
            tr.observe(&pairs);
        }
        assert!(max_diff < 1e-9, "max_diff={max_diff}");
    }

    // Parser JSON minimal khusus uji paritas tanpa dependensi crate eksternal.
    use std::collections::HashMap;
    enum JVal {
        Obj(HashMap<String, JVal>),
        Arr(Vec<JVal>),
        Str(String),
        Num(f64),
        Bool,
        Null,
    }
    impl JVal {
        fn as_obj(&self) -> &HashMap<String, JVal> {
            match self { JVal::Obj(m) => m, _ => panic!("bukan objek") }
        }
        fn as_arr(&self) -> &[JVal] {
            match self { JVal::Arr(v) => v, _ => panic!("bukan array") }
        }
        fn as_str(&self) -> &str {
            match self { JVal::Str(s) => s, _ => panic!("bukan string") }
        }
        fn as_num(&self) -> f64 {
            match self { JVal::Num(x) => *x, _ => panic!("bukan angka") }
        }
    }
    fn parse_json(s: &str) -> JVal {
        let bs = s.as_bytes();
        let mut i = 0usize;
        fn skip(bs: &[u8], i: &mut usize) {
            while *i < bs.len() && bs[*i].is_ascii_whitespace() { *i += 1; }
        }
        fn pstr(bs: &[u8], i: &mut usize) -> String {
            *i += 1;
            let a = *i;
            while *i < bs.len() && bs[*i] != b'"' { *i += 1; }
            let out = String::from_utf8_lossy(&bs[a..*i]).into_owned();
            *i += 1;
            out
        }
        fn pval(bs: &[u8], i: &mut usize) -> JVal {
            skip(bs, i);
            match bs[*i] {
                b'{' => {
                    *i += 1; skip(bs, i);
                    let mut m = HashMap::new();
                    if bs[*i] == b'}' { *i += 1; return JVal::Obj(m); }
                    loop {
                        skip(bs, i); let k = pstr(bs, i); skip(bs, i); *i += 1;
                        let v = pval(bs, i); m.insert(k, v); skip(bs, i);
                        if bs[*i] == b'}' { *i += 1; break; }
                        *i += 1;
                    }
                    JVal::Obj(m)
                }
                b'[' => {
                    *i += 1; skip(bs, i);
                    let mut v = Vec::new();
                    if bs[*i] == b']' { *i += 1; return JVal::Arr(v); }
                    loop {
                        v.push(pval(bs, i)); skip(bs, i);
                        if bs[*i] == b']' { *i += 1; break; }
                        *i += 1;
                    }
                    JVal::Arr(v)
                }
                b'"' => JVal::Str(pstr(bs, i)),
                b't' => { *i += 4; JVal::Bool }
                b'f' => { *i += 5; JVal::Bool }
                b'n' => { *i += 4; JVal::Null }
                _ => {
                    let a = *i;
                    while *i < bs.len() && (bs[*i].is_ascii_digit() || b"-+.eE".contains(&bs[*i])) { *i += 1; }
                    let n = std::str::from_utf8(&bs[a..*i]).unwrap().parse::<f64>().unwrap();
                    JVal::Num(n)
                }
            }
        }
        pval(bs, &mut i)
    }
}
