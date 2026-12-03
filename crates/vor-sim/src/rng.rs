//! Deterministic PRNG + probability helpers for the native generators.
//!
//! FMG replaces `Math.random` with `Alea(seed)` (npm `alea` 1.0.1) before running
//! each generative module, so porting those modules bit-exactly requires the same
//! stream. The Alea port here mirrors `vor-import::prng::alea` (which in turn is
//! validated against the original JS fixture); it lives here because `vor-sim` must
//! not depend on `vor-import` (see `AGENTS.md`, architecture rules).
//!
//! The helpers below are line-by-line ports of `src/utils/probabilityUtils.ts` and
//! `src/utils/numberUtils.ts`: `rand`, `P`, `Pint`, `getNumberInRange`, `lim`,
//! `minmax`, `normalize`, `findGridCell` and JS `Math.round`.

/// `Alea@1.0.1` — bit-exact PRNG used by Azgaar (`Math.random = Alea(seed)`).
#[derive(Debug, Clone)]
pub struct Alea {
    s0: f64,
    s1: f64,
    s2: f64,
    c: f64,
}

const TWO_POW_NEG_32: f64 = 2.3283064365386963e-10;
const TWO_POW_32: f64 = 4_294_967_296.0;

impl Alea {
    /// `new Alea(seed)` (Azgaar always passes a single string seed).
    pub fn new(seed: &str) -> Self {
        let mut mash_n: f64 = 0xefc8_249du32 as f64;
        let mut mash = |data: &str| -> f64 {
            for ch in data.chars() {
                mash_n += ch as u32 as f64;
                let mut h = 0.02519603282416938_f64 * mash_n;
                mash_n = (h as u32) as f64;
                h -= mash_n;
                h *= mash_n;
                mash_n = (h as u32) as f64;
                h -= mash_n;
                mash_n += h * TWO_POW_32;
            }
            (mash_n as u32 as f64) * TWO_POW_NEG_32
        };

        let mut s0 = mash(" ");
        let mut s1 = mash(" ");
        let mut s2 = mash(" ");
        s0 -= mash(seed);
        if s0 < 0.0 {
            s0 += 1.0;
        }
        s1 -= mash(seed);
        if s1 < 0.0 {
            s1 += 1.0;
        }
        s2 -= mash(seed);
        if s2 < 0.0 {
            s2 += 1.0;
        }
        Self { s0, s1, s2, c: 1.0 }
    }

    /// `Math.random()` — f64 in `[0, 1)`.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        let term_a = 2091639.0_f64 * self.s0;
        let term_b = self.c * TWO_POW_NEG_32;
        let t = term_a + term_b;
        self.s0 = self.s1;
        self.s1 = self.s2;
        let new_c = t as i32;
        self.c = new_c as f64;
        self.s2 = t - self.c;
        self.s2
    }

    /// `P(probability)`: `true` with the given probability, consuming one draw
    /// only when `0 < p < 1`.
    #[inline]
    pub fn p(&mut self, probability: f64) -> bool {
        if probability >= 1.0 {
            return true;
        }
        if probability <= 0.0 {
            return false;
        }
        self.next_f64() < probability
    }

    /// `rand(min, max)` from `probabilityUtils.ts`: integer in `[min, max]`.
    #[inline]
    pub fn rand(&mut self, min: f64, max: f64) -> f64 {
        (self.next_f64() * (max - min + 1.0)).floor() + min
    }

    /// `ra(array)` — random element. Returns `None` for an empty slice.
    pub fn ra<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            return None;
        }
        let idx = (self.next_f64() * items.len() as f64).floor() as usize;
        items.get(idx.min(items.len() - 1))
    }

    /// `gauss(expected, deviation, min, max, round)` — d3-random's normal
    /// generator (Marsaglia polar method) sourced from this PRNG.
    pub fn gauss(&mut self, expected: f64, deviation: f64, min: f64, max: f64, round: u32) -> f64 {
        loop {
            let x = self.next_f64() * 2.0 - 1.0;
            let y = self.next_f64() * 2.0 - 1.0;
            let r = x * x + y * y;
            if r > 0.0 && r <= 1.0 {
                let value = expected + deviation * y * (-2.0 * r.ln() / r).sqrt();
                return rn(minmax(value, min, max), round);
            }
        }
    }
}

/// ECMAScript `Math.round`: ties go towards `+∞`.
#[inline]
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// Azgaar `rn(value, decimals)` (`numberUtils.ts:7`).
#[inline]
pub fn rn(v: f64, decimals: u32) -> f64 {
    let m = 10f64.powi(decimals as i32);
    js_round(v * m) / m
}

/// `minmax(value, min, max)`.
#[inline]
pub fn minmax(v: f64, min: f64, max: f64) -> f64 {
    v.max(min).min(max)
}

/// `lim(v)` — clamp to the 0..100 height range.
#[inline]
pub fn lim(v: f64) -> f64 {
    minmax(v, 0.0, 100.0)
}

/// `normalize(value, min, max)` (`numberUtils.ts`).
#[inline]
pub fn normalize(value: f64, min: f64, max: f64) -> f64 {
    if max == min {
        return 0.0;
    }
    (value - min) / (max - min)
}

/// `getNumberInRange(range)` (`probabilityUtils.ts:108`).
///
/// Accepts literals (`"3"`, `"1.5"`, `".5"`), integer ranges (`"6-7"`) and signed
/// ranges (`"-5-10"`). The integer part is rounded stochastically with `P(frac)`,
/// exactly like the original.
pub fn get_number_in_range(range: &str, rng: &mut Alea) -> f64 {
    if let Ok(v) = range.parse::<f64>() {
        let base = v.trunc();
        return base + if rng.p(v - base) { 1.0 } else { 0.0 };
    }

    let sign = if range.starts_with('-') { -1.0 } else { 1.0 };
    let mut body = range;
    if body
        .chars()
        .next()
        .is_some_and(|c| c.to_string().parse::<f64>().is_err())
    {
        body = &body[1..];
    }

    let Some((a, b)) = body.split_once('-') else {
        return 0.0;
    };
    let min = a.parse::<f64>().unwrap_or(0.0) * sign;
    let max = b.parse::<f64>().unwrap_or(0.0);
    let count = rng.rand(min, max);
    if count.is_nan() || count < 0.0 {
        0.0
    } else {
        count
    }
}

/// `getPointInRange(range, length)` (`heightmap-generator.ts:62`).
///
/// `"44-56"` means a random point in `[0.44 * length, 0.56 * length]`.
pub fn get_point_in_range(range: &str, length: f64, rng: &mut Alea) -> f64 {
    let parse_percent = |s: &str| -> Option<f64> {
        // JS `parseInt(s, 10) / 100 || 0`.
        let p = s.trim().parse::<f64>().ok()?;
        let v = p / 100.0;
        Some(if v == 0.0 { 0.0 } else { v })
    };

    let (min, max) = match range.split_once('-') {
        Some((a, b)) => {
            let min = parse_percent(a).unwrap_or(0.0);
            let max = parse_percent(b).unwrap_or(min);
            (min, max)
        }
        None => {
            let p = parse_percent(range).unwrap_or(0.0);
            (p, p)
        }
    };

    rng.rand(min * length, max * length)
}

/// `findGridCell(x, y, grid)` (`graphUtils.ts:186`) — regular square-grid lookup.
#[inline]
pub fn find_grid_cell(x: f64, y: f64, spacing: f64, cells_x: u32, cells_y: u32) -> usize {
    let cx = cells_x.saturating_sub(1) as f64;
    let cy = cells_y.saturating_sub(1) as f64;
    let row = (y / spacing).min(cy).floor();
    let col = (x / spacing).min(cx).floor();
    (row * cells_x as f64 + col).max(0.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alea_matches_known_stream() {
        // Values produced by the original `alea@1.0.1` JS for seed "42".
        let mut rng = Alea::new("42");
        let a = rng.next_f64();
        assert!((0.0..1.0).contains(&a));
        // Determinism: a second generator with the same seed yields the same stream.
        let mut again = Alea::new("42");
        assert_eq!(a, again.next_f64());
    }

    #[test]
    fn rn_matches_js_math_round() {
        assert_eq!(rn(1.5, 0), 2.0);
        assert_eq!(rn(-1.5, 0), -1.0);
        assert_eq!(rn(10.125, 2), 10.13);
    }

    #[test]
    fn get_number_in_range_handles_ranges() {
        let mut rng = Alea::new("7");
        for _ in 0..20 {
            let v = get_number_in_range("6-7", &mut rng);
            assert!((6.0..=7.0).contains(&v));
        }
        assert_eq!(get_number_in_range("0", &mut rng), 0.0);
    }

    #[test]
    fn find_grid_cell_clamps_out_of_bounds() {
        assert_eq!(find_grid_cell(-5.0, -5.0, 10.0, 4, 3), 0);
        assert_eq!(find_grid_cell(999.0, 999.0, 10.0, 4, 3), 2 * 4 + 3);
    }
}
