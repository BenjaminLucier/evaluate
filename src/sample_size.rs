/// How far the mean of normally distributed values lies from the true one in 95% of samples, in
/// standard errors.
const CONFIDENCE: f64 = 1.96;

/// How far beyond `CONFIDENCE` a change has to lie, in standard errors, to be found 80% of the
/// time.
const POWER: f64 = 0.841_621;

/// How many cases an eval needs for the 95% [interval](crate::ScorerReport::interval) of a mean to
/// reach no further than `margin` either side of it. `None` unless `margin` is above 0 and at most
/// 1.
///
/// This holds whatever the scores turn out to be, so it is on the high side: 381 cases for a
/// margin of 0.05, and 93 for 0.1. After a first run,
/// [`ScorerReport::cases_for_margin`](crate::ScorerReport::cases_for_margin) works it out from
/// that run's scores, and usually needs fewer.
///
/// ```
/// assert_eq!(evaluate::cases_for_margin(0.1), Some(93));
/// ```
pub fn cases_for_margin(margin: f64) -> Option<usize> {
    // No values from 0 to 1 spread out more than half zeros and half ones.
    for_margin(0.25, margin, 4)
}

/// How many cases a comparison with a baseline needs to call a change of `change` in a mean
/// better or worse about 80% of the time. `None` unless `change` is above 0 and at most 1.
///
/// It assumes the scores could be anything, and that how the baseline did on a case says nothing
/// about how the new version will. Both are usually too gloomy, so this is on the high side: 401
/// cases for a change of 0.1, and 106 for 0.2. After a first comparison,
/// [`ScorerComparison::cases_to_detect`](crate::ScorerComparison::cases_to_detect) works it out
/// from how the scores really moved, and usually needs fewer.
///
/// ```
/// assert_eq!(evaluate::cases_to_detect(0.2), Some(106));
/// ```
pub fn cases_to_detect(change: f64) -> Option<usize> {
    // Each version's scores spread out no more than 0.25, and unrelated spreads add up.
    to_detect(0.5, change)
}

/// The cases needed for `margin`, when the case means vary this much and the interval adds
/// `added` scores of its own.
pub(crate) fn for_margin(variance: f64, margin: f64, added: usize) -> Option<usize> {
    if !in_range(margin) {
        return None;
    }
    let cases = count((CONFIDENCE / margin).powi(2) * variance);
    Some(cases.saturating_sub(added).max(1))
}

/// The cases needed to find `change`, when the change from case to case varies this much.
pub(crate) fn to_detect(variance: f64, change: f64) -> Option<usize> {
    if !in_range(change) {
        return None;
    }
    // Where the change is real, the test sees it on top of the usual spread.
    let cases = count(((CONFIDENCE + POWER) / change).powi(2) * (variance + change.powi(2)));
    Some(cases)
}

/// Whether a margin or change is above 0 and at most 1. NaN isn't.
fn in_range(size: f64) -> bool {
    size > 0.0 && size <= 1.0
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is positive, and a float cast saturates instead of wrapping"
)]
fn count(cases: f64) -> usize {
    cases.ceil() as usize
}
