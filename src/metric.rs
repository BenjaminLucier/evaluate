use std::fmt;

use crate::report::as_f64;
use crate::scorers::{Names, Scorers};
use crate::{Case, Context, Outcome, Score};

/// An eval's scorers with a metric added, made by [`Eval::metric`](crate::Eval::metric).
#[derive(Debug, Clone)]
pub struct Measured<K, F> {
    pub(crate) scorers: K,
    pub(crate) name: String,
    pub(crate) metric: F,
}

impl<I, O, E, K, F, R> Scorers<I, O, E> for Measured<K, F>
where
    K: Scorers<I, O, E>,
    F: Fn(Context<'_, I, O, E>) -> R,
    R: Into<Option<f64>>,
{
    fn names(&self, names: &mut Names) {
        self.scorers.names(names);
        names.metrics.push(self.name.clone());
    }

    async fn score(
        &self,
        context: Context<'_, I, O, E>,
        known: &[(&str, &Score)],
        outcomes: &mut Vec<Outcome>,
    ) {
        self.scorers.score(context, known, outcomes).await;
    }

    fn fail(&self, case: &Case<I, E>, error: &str, outcomes: &mut Vec<Outcome>) {
        self.scorers.fail(case, error, outcomes);
    }

    fn measure(&self, context: Option<Context<'_, I, O, E>>, metrics: &mut Vec<Option<f64>>) {
        self.scorers.measure(context, metrics);
        let value = context.and_then(|context| (self.metric)(context).into());
        metrics.push(value.filter(|value| value.is_finite()));
    }
}

/// One metric over every trial of every case, such as what the runs cost.
///
/// Runs without a value are left out, such as the ones whose subject failed.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricReport {
    name: String,
    n: usize,
    total: f64,
    min: f64,
    max: f64,
}

impl MetricReport {
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            n: 0,
            total: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    pub(crate) fn record(&mut self, value: f64) {
        self.n += 1;
        self.total += value;
        self.min = self.min.min(value);
        self.max = self.max.max(value);
    }

    /// The metric's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many runs have a value.
    pub fn n(&self) -> usize {
        self.n
    }

    /// The sum over all runs, or 0 if none has a value.
    pub fn total(&self) -> f64 {
        self.total
    }

    /// The mean per run, or `None` if none has a value.
    pub fn mean(&self) -> Option<f64> {
        (self.n > 0).then(|| self.total / as_f64(self.n))
    }

    /// The lowest value, or `None` if there is none.
    pub fn min(&self) -> Option<f64> {
        (self.n > 0).then_some(self.min)
    }

    /// The highest value, or `None` if there is none.
    pub fn max(&self) -> Option<f64> {
        (self.n > 0).then_some(self.max)
    }
}

impl fmt::Display for MetricReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(mean) = self.mean() else {
            return write!(f, "{}: nothing measured", self.name);
        };
        let [total, mean, min, max] = [self.total, mean, self.min, self.max].map(short);
        let runs = if self.n == 1 { "run" } else { "runs" };
        write!(
            f,
            "{}: total {total}, mean {mean}, from {min} to {max} ({} {runs})",
            self.name, self.n
        )
    }
}

/// The number with four significant digits, or without decimals from 1000 up. Metrics can be
/// fractions of a cent or millions of tokens.
pub(crate) fn short(value: f64) -> String {
    let size = value.abs();
    if size >= 1000.0 || size == 0.0 {
        return format!("{value:.0}");
    }
    let mut decimals = 3;
    let mut limit = 1.0;
    while size * limit < 1.0 && decimals < 300 {
        limit *= 10.0;
        decimals += 1;
    }
    if size >= 100.0 {
        decimals = 1;
    } else if size >= 10.0 {
        decimals = 2;
    }
    let text = format!("{value:.decimals$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
