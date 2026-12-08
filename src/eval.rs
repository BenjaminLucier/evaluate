use std::error::Error as _;

use crate::scorers::Scorers;
use crate::{Case, Error, Report, Score, Scorer, ScorerReport, Subject};

/// An evaluation: the cases, the subject to run on them, and the scorers that judge its outputs.
///
/// See the [crate docs](crate) for a full example.
#[derive(Debug, Clone)]
#[must_use = "an eval does nothing until it is run"]
pub struct Eval<I, E, S, K = ()> {
    cases: Vec<Case<I, E>>,
    subject: S,
    scorers: K,
    trials: usize,
}

impl<I, E, S: Subject<I>> Eval<I, E, S> {
    /// An eval that runs `subject` once on each case, with no scorers yet.
    pub fn new(cases: impl IntoIterator<Item = Case<I, E>>, subject: S) -> Self {
        Self {
            cases: cases.into_iter().collect(),
            subject,
            scorers: (),
            trials: 1,
        }
    }
}

impl<I, E, S: Subject<I>, K> Eval<I, E, S, K> {
    /// Adds a scorer. The report lists scorers in the order they were added.
    pub fn scorer<T>(self, scorer: T) -> Eval<I, E, S, (K, T)>
    where
        T: Scorer<I, S::Output, E>,
    {
        Eval {
            cases: self.cases,
            subject: self.subject,
            scorers: (self.scorers, scorer),
            trials: self.trials,
        }
    }

    /// Runs the subject `trials` times on each case instead of once, since models rarely answer
    /// the same way twice. With 0, nothing runs and the report is empty.
    pub fn trials(mut self, trials: usize) -> Self {
        self.trials = trials;
        self
    }

    /// Runs every trial of every case, one at a time and in order, and reports the scores.
    ///
    /// A run whose subject returns an error scores 0 and fails for every scorer, and the eval
    /// carries on.
    pub async fn run(self) -> Report
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut names = Vec::new();
        self.scorers.names(&mut names);
        let mut reports: Vec<_> = names.into_iter().map(ScorerReport::new).collect();

        for case in &self.cases {
            for _ in 0..self.trials {
                let mut scores = Vec::with_capacity(reports.len());
                match self.subject.run(&case.input).await {
                    Ok(output) => self.scorers.score(case, &output, &mut scores).await,
                    Err(error) => scores.resize(reports.len(), Score::fail(describe(&error))),
                }
                for (report, score) in reports.iter_mut().zip(scores) {
                    report.record(&case.id, &score);
                }
            }
        }
        Report::new(reports)
    }
}

/// The error and everything that caused it, on one line.
fn describe(error: &Error) -> String {
    let mut description = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        description.push_str(": ");
        description.push_str(&cause.to_string());
        source = cause.source();
    }
    description
}
