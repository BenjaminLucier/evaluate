//! Small pieces of statistics the reports share, with no dependency.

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
        _ => cornish_fisher(crate::report::as_f64(df)),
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
    squares / crate::report::as_f64(values.len() - 1)
}

/// The mean of `values`, which must not be empty.
pub(crate) fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / crate::report::as_f64(values.len())
}
