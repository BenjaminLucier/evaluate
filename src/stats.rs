//! Small pieces of statistics the reports share, with no dependency.

use crate::report::as_f64;

/// How far the mean of normally distributed values lies from the true one in 95% of samples, in
/// standard errors.
pub(crate) const Z_975: f64 = 1.959_963_984_540_054;

/// The 97.5% point of Student's t distribution with `df` degrees of freedom: the multiplier for a
/// two-sided 95% interval from `df + 1` values. `df` of 0 is treated as 1.
pub(crate) fn t_975(df: usize) -> f64 {
    // Exact to six places, from scipy.stats.t.ppf(0.975, df).
    const SMALL: [f64; 10] = [
        12.706_205, 4.302_653, 3.182_446, 2.776_445, 2.570_582, 2.446_912, 2.364_624, 2.306_004,
        2.262_157, 2.228_139,
    ];
    match df {
        0 => SMALL[0],
        1..=10 => SMALL[df - 1],
        _ => cornish_fisher(as_f64(df)),
    }
}

/// The Cornish-Fisher series for t from the normal point (Abramowitz and Stegun 26.7.5). Above 10
/// degrees of freedom it is within 1e-5 of the exact value.
fn cornish_fisher(df: f64) -> f64 {
    let z = Z_975;
    let g1 = (z.powi(3) + z) / 4.0;
    let g2 = (5.0 * z.powi(5) + 16.0 * z.powi(3) + 3.0 * z) / 96.0;
    let g3 = (3.0 * z.powi(7) + 19.0 * z.powi(5) + 17.0 * z.powi(3) - 15.0 * z) / 384.0;
    let g4 = (79.0 * z.powi(9) + 776.0 * z.powi(7) + 1482.0 * z.powi(5)
        - 1920.0 * z.powi(3)
        - 945.0 * z)
        / 92_160.0;
    z + g1 / df + g2 / df.powi(2) + g3 / df.powi(3) + g4 / df.powi(4)
}

/// The sample variance of `values`, dividing by one less than their number, or 0 for fewer than
/// two.
pub(crate) fn sample_variance(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let mean = mean(values);
    let squares: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
    squares / as_f64(values.len() - 1)
}

/// The mean of `values`, which must not be empty.
pub(crate) fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / as_f64(values.len())
}

/// Which group each of a list of values is in, numbered from 0. A value without a group is in one
/// of its own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Grouping {
    of: Vec<usize>,
    groups: usize,
}

impl Grouping {
    pub(crate) fn new<'a>(keys: impl IntoIterator<Item = Option<&'a str>>) -> Self {
        let mut named = std::collections::HashMap::new();
        let mut grouping = Self::default();
        for key in keys {
            let next = grouping.groups;
            let group = match key {
                Some(key) => *named.entry(key).or_insert(next),
                None => next,
            };
            if group == next {
                grouping.groups += 1;
            }
            grouping.of.push(group);
        }
        grouping
    }

    /// How many groups there are.
    pub(crate) fn groups(&self) -> usize {
        self.groups
    }

    /// Whether any two values share a group.
    pub(crate) fn shared(&self) -> bool {
        self.groups < self.of.len()
    }

    /// Each group's sum of `values`.
    pub(crate) fn sums(&self, values: &[f64]) -> Vec<f64> {
        let mut sums = vec![0.0; self.groups];
        for (value, &group) in values.iter().zip(&self.of) {
            sums[group] += value;
        }
        sums
    }

    /// The variance of the mean of `values`, counting each group as one unit: the cluster-robust
    /// estimate, with the C/(C-1) correction for C groups. Mixed into it is one value's worth of
    /// `widest`, the most that values with this mean could vary, so that a few groups that agree
    /// don't leave no doubt.
    pub(crate) fn variance_of_mean(&self, values: &[f64], widest: f64) -> f64 {
        let n = as_f64(values.len());
        let mean = mean(values);
        let deviations: Vec<_> = values.iter().map(|value| value - mean).collect();
        let squares: f64 = self.sums(&deviations).iter().map(|sum| sum.powi(2)).sum();
        let groups = as_f64(self.groups);
        let correction = if self.groups > 1 {
            groups / (groups - 1.0)
        } else {
            1.0
        };
        correction * squares / n.powi(2) + widest / (groups * n)
    }
}

/// The Wilson score interval for a share of `successes` out of `n`, at 95%, or `None` without any.
pub(crate) fn wilson(successes: usize, n: usize) -> Option<(f64, f64)> {
    if n == 0 {
        return None;
    }
    let (n, p) = (as_f64(n), as_f64(successes) / as_f64(n));
    let z2 = Z_975.powi(2);
    let centre = (p + z2 / (2.0 * n)) / (1.0 + z2 / n);
    let half = Z_975 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / (1.0 + z2 / n);
    Some(((centre - half).max(0.0), (centre + half).min(1.0)))
}
