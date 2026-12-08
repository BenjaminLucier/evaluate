use std::fmt;

use crate::Score;

/// The results of an [`Eval`](crate::Eval), one [`ScorerReport`] per scorer.
///
/// Its [`Display`](fmt::Display) output is a summary to print.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    scorers: Vec<ScorerReport>,
}

impl Report {
    pub(crate) fn new(scorers: Vec<ScorerReport>) -> Self {
        Self { scorers }
    }

    /// Each scorer's results, in the order the scorers were added.
    pub fn scorers(&self) -> &[ScorerReport] {
        &self.scorers
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scorers.is_empty() {
            return f.write_str("no scorers");
        }
        for (i, scorer) in self.scorers.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{scorer}")?;
        }
        Ok(())
    }
}

/// One scorer's results over every trial of every case.
#[derive(Debug, Clone, PartialEq)]
pub struct ScorerReport {
    name: String,
    n: usize,
    passed: usize,
    total: f64,
    failures: Vec<Failure>,
}

impl ScorerReport {
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            n: 0,
            passed: 0,
            total: 0.0,
            failures: Vec::new(),
        }
    }

    pub(crate) fn record(&mut self, case_id: &str, score: &Score) {
        self.n += 1;
        self.total += score.value();
        if score.passed() {
            self.passed += 1;
        } else {
            self.failures.push(Failure {
                case_id: case_id.to_owned(),
                reason: score.reason().map(str::to_owned),
            });
        }
    }

    /// The scorer's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many runs were scored: cases times trials. Runs whose subject failed count.
    pub fn n(&self) -> usize {
        self.n
    }

    /// The mean score, from 0 to 1, or `None` if nothing ran.
    pub fn mean(&self) -> Option<f64> {
        self.per_run(self.total)
    }

    /// The share of runs that passed, from 0 to 1, or `None` if nothing ran.
    pub fn pass_rate(&self) -> Option<f64> {
        self.per_run(as_f64(self.passed))
    }

    /// Every run that failed, in the order they ran.
    pub fn failures(&self) -> &[Failure] {
        &self.failures
    }

    /// The ids of the cases that failed at least one trial, each listed once, in the order they
    /// ran.
    pub fn failing_cases(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.failures.iter().map(|f| f.case_id.as_str()).collect();
        // A case's trials run back to back, so its failures are neighbours.
        ids.dedup();
        ids
    }

    fn per_run(&self, total: f64) -> Option<f64> {
        (self.n > 0).then(|| total / as_f64(self.n))
    }
}

impl fmt::Display for ScorerReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Some(mean), Some(pass_rate)) = (self.mean(), self.pass_rate()) else {
            return write!(f, "{}: nothing ran", self.name);
        };
        write!(
            f,
            "{}: mean {mean:.3}, passed {}/{} ({:.1}%)",
            self.name,
            self.passed,
            self.n,
            pass_rate * 100.0
        )?;
        if !self.failures.is_empty() {
            write!(f, "\n  failing: {}", self.failing_cases().join(", "))?;
        }
        Ok(())
    }
}

/// A run that didn't pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    case_id: String,
    reason: Option<String>,
}

impl Failure {
    /// The id of the case that was run.
    pub fn case_id(&self) -> &str {
        &self.case_id
    }

    /// Why it failed: the scorer's reason, if it gave one, or the subject's error.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of runs is far below 2^52, where f64 stops being exact"
)]
fn as_f64(count: usize) -> f64 {
    count as f64
}
