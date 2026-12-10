use crate::font::text_mm;
use crate::md::pystrip;
use crate::num::{pymax, pymin, pysum, round1};

pub const PAD_MM: f64 = 2.0 * 1.5 + 0.4;

pub fn col_widths(rows: &[Vec<String>], size: f64, head_rows: usize, pad: f64) -> (Vec<f64>, Vec<f64>) {
    let n = rows[0].len();
    let (mut low, mut nat) = (Vec::new(), Vec::new());
    for c in 0..n {
        let (mut lo, mut na) = (6.0, 6.0);
        for (k, r) in rows.iter().enumerate() {
            let t = pystrip(&r[c]);
            if t.is_empty() {
                continue;
            }
            let bold = k < head_rows;
            let widest = t.split_whitespace().map(|w| text_mm(w, size, 100.0, bold)).fold(f64::NEG_INFINITY, pymax);
            lo = pymax(lo, widest + pad);
            if !bold {
                na = pymax(na, pymin(text_mm(t, size, 100.0, bold) + pad, 75.0));
            }
        }
        low.push(lo);
        nat.push(pymax(na, lo));
    }
    (low, nat)
}

pub fn fit_widths(low: &[f64], nat: &[f64], total: f64) -> Vec<f64> {
    let mut w = low.to_vec();
    let mut extra = total - pysum(&w);
    if extra <= 0.0 {
        let k = total / pysum(&w);
        return w.iter().map(|x| round1(x * k)).collect();
    }
    let want: Vec<f64> = (0..w.len()).map(|c| nat[c] - low[c]).collect();
    let sw = pysum(&want);
    if sw > 0.0 {
        let give = pymin(extra, sw);
        w = (0..w.len()).map(|c| w[c] + give * want[c] / sw).collect();
        extra -= give;
    }
    if extra > 0.0 {
        let s = pysum(&w);
        w = w.iter().map(|x| x + extra * x / s).collect();
    }
    w.iter().map(|&x| round1(x)).collect()
}

fn first_width(low: &[f64], nat: &[f64], total: f64) -> f64 {
    pymin(pymax(nat[0], low[0]), pymax(total * 0.36, pymin(total * 0.5, total - pysum(&nat[1..]))))
}

pub fn even_widths(low: &[f64], nat: &[f64], total: f64) -> Option<Vec<f64>> {
    let n = low.len();
    if n == 1 {
        return Some(vec![round1(total)]);
    }
    let mut first = first_width(low, nat, total);
    let mut rest = (total - first) / (n - 1) as f64;
    if (1..n).all(|c| low[c] <= rest) {
        if first < rest {
            first = total / n as f64;
            rest = first;
        }
        let mut out = vec![round1(first)];
        out.extend(std::iter::repeat(round1(rest)).take(n - 1));
        return Some(out);
    }
    let mut w = vec![first];
    w.extend_from_slice(&low[1..]);
    let spare = total - pysum(&w);
    if spare < 0.0 {
        return None;
    }
    let mut out = vec![round1(w[0])];
    out.extend((1..n).map(|c| round1(w[c] + spare / (n - 1) as f64)));
    Some(out)
}

pub struct Plan {
    pub size: f64,
    pub margin: f64,
    pub widths: Vec<f64>,
}

pub fn plan_table(rows: &[Vec<String>], total: f64, head_rows: usize) -> Plan {
    for (size, margin) in [(9.5, 1.5), (9.0, 1.0), (8.0, 0.71), (8.0, 0.5)] {
        let (low, nat) = col_widths(rows, size, head_rows, 2.0 * margin + 0.4);
        if pysum(&nat) > total {
            continue;
        }
        let rest = (total - first_width(&low, &nat, total)) / (low.len().saturating_sub(1).max(1)) as f64;
        if (1..low.len()).all(|c| nat[c] <= rest) {
            if let Some(w) = even_widths(&low, &nat, total) {
                return Plan { size, margin, widths: w };
            }
        }
        return Plan { size, margin, widths: fit_widths(&nat, &nat, total) };
    }
    for (size, margin) in [(8.0, 0.71), (8.0, 0.5)] {
        let (low, nat) = col_widths(rows, size, head_rows, 2.0 * margin + 0.4);
        if pysum(&low) <= total {
            return Plan { size, margin, widths: fit_widths(&low, &nat, total) };
        }
    }
    let (low, nat) = col_widths(rows, 8.0, head_rows, PAD_MM);
    Plan { size: 8.0, margin: 0.5, widths: fit_widths(&low, &nat, total) }
}

pub fn header_groups(head: &[String]) -> Vec<(usize, usize, String)> {
    let mut groups = Vec::new();
    let n = head.len();
    let mut c = 0;
    while c < n {
        let mut k = c + 1;
        let first = head[c].split_once(' ').map(|(a, _)| a.to_string()).unwrap_or_else(|| head[c].clone());
        if let Some((a, b)) = head[c].split_once(' ') {
            if !a.is_empty() && !b.is_empty() {
                let pre = format!("{a} ");
                while k < n && head[k].starts_with(&pre) && !pystrip(&head[k][pre.len()..]).is_empty() {
                    k += 1;
                }
            }
        }
        if k - c >= 2 {
            groups.push((c, k - 1, first));
        }
        c = k;
    }
    groups
}

pub fn cell(c: usize, r: usize) -> String {
    format!("{}{}", char::from_u32(65 + c as u32).unwrap(), r + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn groups_need_shared_prefix_and_rest() {
        let g = header_groups(&s(&["구분", "2025 상반기", "2025 하반기", "2026 상반기", "2026", "비고"]));
        assert_eq!(g, vec![(1, 2, "2025".to_string())]);
        assert!(header_groups(&s(&["a b", "a ", "a c"])).is_empty());
    }

    #[test]
    fn fit_shrinks_when_too_wide() {
        assert_eq!(fit_widths(&[100.0, 100.0], &[100.0, 100.0], 170.0), vec![85.0, 85.0]);
        assert_eq!(fit_widths(&[10.0, 20.0], &[30.0, 20.0], 100.0), vec![60.0, 40.0]);
    }

    #[test]
    fn even_split_or_none() {
        assert_eq!(even_widths(&[10.0, 10.0, 10.0], &[20.0, 10.0, 10.0], 170.0), Some(vec![56.7, 56.7, 56.7]));
        assert_eq!(even_widths(&[10.0, 120.0, 120.0], &[10.0, 120.0, 120.0], 170.0), None);
        assert_eq!(even_widths(&[5.0], &[5.0], 170.0), Some(vec![170.0]));
    }
}
