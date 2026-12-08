use std::collections::HashSet;
use std::fmt;
use std::time::Duration;

use crate::{Error, Score};

/// The results of an [`Eval`](crate::Eval): every [`Run`], and one [`ScorerReport`] per scorer.
///
/// `O` is the subject's output. The [`Display`](fmt::Display) output is a summary to print.
#[derive(Debug, Clone, PartialEq)]
pub struct Report<O> {
    scorers: Vec<ScorerReport>,
    runs: Vec<Run<O>>,
}

impl<O> Report<O> {
    pub(crate) fn new(scorers: Vec<String>) -> Result<Self, Error> {
        let mut names = HashSet::new();
        if let Some(name) = scorers.iter().find(|name| !names.insert(*name)) {
            return Err(Error::DuplicateScorerName(name.clone()));
        }
        Ok(Self {
            scorers: scorers.into_iter().map(ScorerReport::new).collect(),
            runs: Vec::new(),
        })
    }

    pub(crate) fn record(&mut self, run: Run<O>) {
        match &run.result {
            Ok((_, scores)) => {
                for (scorer, score) in self.scorers.iter_mut().zip(scores) {
                    match score {
                        Ok(score) => scorer.record(&run, score),
                        Err(error) => scorer.record_error(&run, error),
                    }
                }
            }
            Err(error) => {
                for scorer in &mut self.scorers {
                    scorer.record_error(&run, error);
                }
            }
        }
        self.runs.push(run);
    }

    /// Each scorer's results, in the order the scorers were added.
    pub fn scorers(&self) -> &[ScorerReport] {
        &self.scorers
    }

    /// Every trial of every case: all the trials of the first case, then the next case, even if
    /// they finished in another order.
    pub fn runs(&self) -> &[Run<O>] {
        &self.runs
    }
}

impl<O> fmt::Display for Report<O> {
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

/// One trial of one case: what the subject returned, how long it took and how it scored.
#[derive(Debug, Clone, PartialEq)]
pub struct Run<O> {
    case_id: String,
    trial: usize,
    duration: Duration,
    /// The output and each scorer's verdict on it, or the subject's error.
    result: Result<(O, Vec<Result<Score, String>>), String>,
}

impl<O> Run<O> {
    pub(crate) fn new(
        case_id: String,
        trial: usize,
        duration: Duration,
        result: Result<(O, Vec<Result<Score, String>>), String>,
    ) -> Self {
        Self {
            case_id,
            trial,
            duration,
            result,
        }
    }

    /// The id of the case that was run.
    pub fn case_id(&self) -> &str {
        &self.case_id
    }

    /// Which trial of the case this was, counting from 1.
    pub fn trial(&self) -> usize {
        self.trial
    }

    /// How long the subject took, without scoring. With
    /// [`concurrency`](crate::Eval::concurrency), that can include time spent waiting for other
    /// runs to let it continue.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// What the subject returned.
    ///
    /// # Errors
    ///
    /// The subject's error and its causes, as text, if it returned one.
    pub fn output(&self) -> Result<&O, &str> {
        match &self.result {
            Ok((output, _)) => Ok(output),
            Err(error) => Err(error),
        }
    }

    /// Each scorer's verdict, or its error as text, in the order of [`Report::scorers`]. Empty if
    /// the subject returned an error, since there was nothing to score.
    pub fn scores(&self) -> &[Result<Score, String>] {
        match &self.result {
            Ok((_, scores)) => scores,
            Err(_) => &[],
        }
    }
}

/// One scorer's results over every trial of every case.
///
/// Runs that ended in an error have no score, so they are left out of the mean and the pass rate.
/// Before trusting either number, check [`errors`](Self::errors): one pass and nine timeouts is a
/// pass rate of 1.
#[derive(Debug, Clone, PartialEq)]
pub struct ScorerReport {
    name: String,
    n: usize,
    passed: usize,
    total: f64,
    failures: Vec<Failure>,
    errors: Vec<ErroredRun>,
}

impl ScorerReport {
    fn new(name: String) -> Self {
        Self {
            name,
            n: 0,
            passed: 0,
            total: 0.0,
            failures: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn record<O>(&mut self, run: &Run<O>, score: &Score) {
        self.n += 1;
        self.total += score.value();
        if score.passed() {
            self.passed += 1;
        } else {
            self.failures.push(Failure {
                case_id: run.case_id.clone(),
                trial: run.trial,
                reason: score.reason().map(str::to_owned),
            });
        }
    }

    fn record_error<O>(&mut self, run: &Run<O>, error: &str) {
        self.errors.push(ErroredRun {
            case_id: run.case_id.clone(),
            trial: run.trial,
            error: error.to_owned(),
        });
    }

    /// The scorer's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many runs were scored. Add the number of [`errors`](Self::errors) for how many ran.
    pub fn n(&self) -> usize {
        self.n
    }

    /// The mean score, from 0 to 1, or `None` if nothing was scored.
    pub fn mean(&self) -> Option<f64> {
        self.per_run(self.total)
    }

    /// The share of scored runs that passed, from 0 to 1, or `None` if nothing was scored.
    pub fn pass_rate(&self) -> Option<f64> {
        self.per_run(as_f64(self.passed))
    }

    /// Every scored run that failed, in the order of [`Report::runs`].
    pub fn failures(&self) -> &[Failure] {
        &self.failures
    }

    /// Every run with no score because the subject or this scorer returned an error, in the order
    /// of [`Report::runs`].
    pub fn errors(&self) -> &[ErroredRun] {
        &self.errors
    }

    /// The ids of the cases that failed at least one trial, each listed once, in the order of the
    /// eval's cases.
    pub fn failing_cases(&self) -> Vec<&str> {
        distinct(self.failures.iter().map(Failure::case_id))
    }

    /// The ids of the cases with an error in at least one trial, each listed once, in the order
    /// of the eval's cases. A case can be here and in [`failing_cases`](Self::failing_cases).
    pub fn errored_cases(&self) -> Vec<&str> {
        distinct(self.errors.iter().map(ErroredRun::case_id))
    }

    fn per_run(&self, total: f64) -> Option<f64> {
        (self.n > 0).then(|| total / as_f64(self.n))
    }
}

impl fmt::Display for ScorerReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.name)?;
        match (self.mean(), self.pass_rate()) {
            (Some(mean), Some(pass_rate)) => write!(
                f,
                "mean {mean:.3}, passed {}/{} ({:.1}%)",
                self.passed,
                self.n,
                pass_rate * 100.0
            )?,
            _ if self.errors.is_empty() => f.write_str("nothing ran")?,
            _ => f.write_str("nothing scored")?,
        }
        match self.errors.len() {
            0 => {}
            1 => f.write_str(", 1 error")?,
            count => write!(f, ", {count} errors")?,
        }
        if !self.failures.is_empty() {
            write!(f, "\n  failing: {}", self.failing_cases().join(", "))?;
        }
        if !self.errors.is_empty() {
            write!(f, "\n  errors: {}", self.errored_cases().join(", "))?;
        }
        Ok(())
    }
}

/// A run that was scored and didn't pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    case_id: String,
    trial: usize,
    reason: Option<String>,
}

impl Failure {
    /// The id of the case that was run.
    pub fn case_id(&self) -> &str {
        &self.case_id
    }

    /// Which trial of the case failed, counting from 1.
    pub fn trial(&self) -> usize {
        self.trial
    }

    /// Why it failed, if the scorer said.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// A run with no score, because the subject or the scorer returned an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErroredRun {
    case_id: String,
    trial: usize,
    error: String,
}

impl ErroredRun {
    /// The id of the case that was run.
    pub fn case_id(&self) -> &str {
        &self.case_id
    }

    /// Which trial of the case had the error, counting from 1.
    pub fn trial(&self) -> usize {
        self.trial
    }

    /// The error and its causes, as text.
    pub fn error(&self) -> &str {
        &self.error
    }
}

/// Each id once. Runs are recorded case by case, so an id's repeats are neighbours.
fn distinct<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut ids: Vec<_> = ids.collect();
    ids.dedup();
    ids
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of runs is far below 2^52, where f64 stops being exact"
)]
pub(crate) fn as_f64(count: usize) -> f64 {
    count as f64
}
