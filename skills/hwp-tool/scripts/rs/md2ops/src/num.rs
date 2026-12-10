pub fn pysum(xs: &[f64]) -> f64 {
    let Some((&first, rest)) = xs.split_first() else { return 0.0 };
    let mut f = 0.0 + first;
    let mut c = 0.0;
    for &x in rest {
        let t = f + x;
        if f.abs() >= x.abs() {
            c += (f - t) + x;
        } else {
            c += (x - t) + f;
        }
        f = t;
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    f
}

pub fn round_to(x: f64, nd: usize) -> f64 {
    format!("{:.*}", nd, x).parse().unwrap()
}

pub fn round1(x: f64) -> f64 {
    round_to(x, 1)
}

pub fn pymax(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

pub fn pymin(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

pub fn floordiv(v: f64, w: f64) -> f64 {
    let mut m = v % w;
    let mut div = (v - m) / w;
    if m != 0.0 {
        if (w < 0.0) != (m < 0.0) {
            m += w;
            div -= 1.0;
        }
    } else {
        m = 0.0f64.copysign(w);
    }
    let _ = m;
    if div != 0.0 {
        let mut fd = div.floor();
        if div - fd > 0.5 {
            fd += 1.0;
        }
        fd
    } else {
        0.0f64.copysign(v / w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sum_is_compensated_like_python() {
        assert_eq!(pysum(&[0.1, 0.2, 0.3]), 0.6);
        assert_eq!(pysum(&[1e16, 1.0, -1e16]), 1.0);
        assert_eq!(pysum(&[]), 0.0);
    }

    #[test]
    fn round_half_even_on_exact_ties() {
        assert_eq!(round1(0.25), 0.2);
        assert_eq!(round1(0.35), 0.3);
        assert_eq!(round1(2.675), 2.7);
        assert_eq!(round_to(2.5, 0), 2.0);
        assert_eq!(round1(-0.05), -0.1);
    }

    #[test]
    fn floor_division_matches_python() {
        assert_eq!(-floordiv(-10.0, 3.0), 4.0);
        assert_eq!(-floordiv(-9.0, 3.0), 3.0);
        assert_eq!(floordiv(7.5, 2.5), 3.0);
    }
}
