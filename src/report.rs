use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::time::Duration;

use crate::{Error, Score};

/// The results of an [`Eval`](crate::Eval): every [`Run`], and one [`ScorerReport`] per scorer.
///
/// `O` is the subject's output. Print it with `{}` for a summary, or with `{:#}` to list
/// every failed run with its reason and every error.
#[derive(Debug, Clone, PartialEq)]
pub struct Report<O> {
    metadata: BTreeMap<String, String>,
    scorers: Vec<ScorerReport>,
    runs: Vec<Run<O>>,
}

impl<O> Report<O> {
    pub(crate) fn new(
        scorers: Vec<String>,
        metadata: BTreeMap<String, String>,
    ) -> Result<Self, Error> {
        let mut names = HashSet::new();
        if let Some(name) = scorers.iter().find(|name| !names.insert(*name)) {
            return Err(Error::DuplicateScorerName(name.clone()));
        }
        Ok(Self {
            metadata,
            scorers: scorers.into_iter().map(ScorerReport::new).collect(),
            runs: Vec::new(),
        })
    }

    /// Adds a run. A case's runs have to be added one after the other.
    pub(crate) fn record(&mut self, run: Run<O>) {
        for (scorer, outcome) in self.scorers.iter_mut().zip(&run.outcomes) {
            scorer.record(&run, outcome);
        }
        self.runs.push(run);
    }

    /// What [`Eval::metadata`](crate::Eval::metadata) noted about the eval.
    pub fn metadata(&self) -> &BTreeMap<String, String> {
        &self.metadata
    }

    /// Notes something more about the eval, or replaces what was noted under `key`.
    pub fn set_metadata(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.metadata.insert(key.into(), value.into());
    }

    pub(crate) fn into_parts(self) -> (BTreeMap<String, String>, Vec<Run<O>>) {
        (self.metadata, self.runs)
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
            scorer.fmt(f)?;
        }
        Ok(())
    }
}

/// One trial of one case: what the subject returned, how long it took and how it scored.
#[derive(Debug, Clone, PartialEq)]
pub struct Run<O> {
    pub(crate) case_id: String,
    pub(crate) trial: usize,
    pub(crate) duration: Duration,
    pub(crate) output: Result<O, String>,
    pub(crate) outcomes: Vec<Outcome>,
}

impl<O> Run<O> {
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
        self.output.as_ref().map_err(String::as_str)
    }

    /// What each scorer made of the run, in the order of [`Report::scorers`].
    pub fn outcomes(&self) -> &[Outcome] {
        &self.outcomes
    }
}

/// What one scorer made of one run.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The scorer's verdict.
    Scored(Score),
    /// There is no verdict, because the subject or the scorer returned this error. It is kept as
    /// text, with its causes.
    Errored(String),
    /// The scorer doesn't [apply](crate::Scorer::applies_to) to the case.
    Skipped,
}

impl Outcome {
    /// The verdict, if there is one.
    pub fn score(&self) -> Option<&Score> {
        match self {
            Self::Scored(score) => Some(score),
            Self::Errored(_) | Self::Skipped => None,
        }
    }
}

/// One scorer's results over every trial of every case.
///
/// Runs that ended in an error have no score, so they are left out of the mean and the pass rate.
/// Before trusting either number, check [`errors`](Self::errors): one pass and nine timeouts is a
/// pass rate of 1. Skipped runs are left out too.
#[derive(Debug, Clone, PartialEq)]
pub struct ScorerReport {
    name: String,
    /// The cases with a score, in order.
    cases: Vec<CaseTotal>,
    passed: usize,
    skipped: usize,
    failures: Vec<Failure>,
    errors: Vec<ErroredRun>,
}

#[derive(Debug, Clone, PartialEq)]
struct CaseTotal {
    id: String,
    n: usize,
    total: f64,
}

impl ScorerReport {
    fn new(name: String) -> Self {
        Self {
            name,
            cases: Vec::new(),
            passed: 0,
            skipped: 0,
            failures: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn record<O>(&mut self, run: &Run<O>, outcome: &Outcome) {
        match outcome {
            Outcome::Scored(score) => self.record_score(run, score),
            Outcome::Errored(error) => self.errors.push(ErroredRun {
                case_id: run.case_id.clone(),
                trial: run.trial,
                error: error.clone(),
            }),
            Outcome::Skipped => self.skipped += 1,
        }
    }

    fn record_score<O>(&mut self, run: &Run<O>, score: &Score) {
        match self.cases.last_mut() {
            Some(case) if case.id == run.case_id => {
                case.n += 1;
                case.total += score.value();
            }
            _ => self.cases.push(CaseTotal {
                id: run.case_id.clone(),
                n: 1,
                total: score.value(),
            }),
        }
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

    /// The scorer's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many runs were scored. The rest are [`errors`](Self::errors) or
    /// [`skipped`](Self::skipped).
    pub fn n(&self) -> usize {
        self.cases.iter().map(|case| case.n).sum()
    }

    /// How many runs were skipped, because the scorer doesn't
    /// [apply](crate::Scorer::applies_to) to their case.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// The mean score, from 0 to 1, or `None` if nothing was scored.
    ///
    /// This is the mean of each case's own mean, so a case that lost some trials to errors counts
    /// as much as any other.
    pub fn mean(&self) -> Option<f64> {
        let means = self.cases.iter().map(|case| case.total / as_f64(case.n));
        (!self.cases.is_empty()).then(|| means.sum::<f64>() / as_f64(self.cases.len()))
    }

    /// The share of scored runs that passed, from 0 to 1, or `None` if nothing was scored.
    ///
    /// Every run counts the same here, so when some cases lost trials to errors this can differ
    /// from the [`mean`](Self::mean) even if each score is 0 or 1.
    pub fn pass_rate(&self) -> Option<f64> {
        let n = self.n();
        (n > 0).then(|| as_f64(self.passed) / as_f64(n))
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
}

impl ScorerReport {
    fn fmt_details(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.failures.is_empty() {
            f.write_str("\n  failing:")?;
            for failure in &self.failures {
                fmt_run(f, &failure.case_id, failure.trial, failure.reason())?;
            }
        }
        if !self.errors.is_empty() {
            f.write_str("\n  errors:")?;
            for run in &self.errors {
                fmt_run(f, &run.case_id, run.trial, Some(&run.error))?;
            }
        }
        Ok(())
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
                self.n(),
                pass_rate * 100.0
            )?,
            _ if self.errors.is_empty() && self.skipped == 0 => f.write_str("nothing ran")?,
            _ => f.write_str("nothing scored")?,
        }
        match self.errors.len() {
            0 => {}
            1 => f.write_str(", 1 error")?,
            count => write!(f, ", {count} errors")?,
        }
        if self.skipped > 0 {
            write!(f, ", {} skipped", self.skipped)?;
        }
        if f.alternate() {
            return self.fmt_details(f);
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

/// One line for a run, with why it is listed. A reason's other lines are indented under it.
fn fmt_run(
    f: &mut fmt::Formatter<'_>,
    case_id: &str,
    trial: usize,
    reason: Option<&str>,
) -> fmt::Result {
    write!(f, "\n    {case_id}, trial {trial}")?;
    match reason {
        Some(reason) => write!(f, ": {}", reason.replace('\n', "\n      ")),
        None => Ok(()),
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
