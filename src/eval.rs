use std::collections::HashSet;
use std::error::Error as _;
use std::time::Instant;

use crate::scorers::Scorers;
use crate::{Case, Error, Report, Run, Scorer, Subject};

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

    /// Runs every trial of every case, one at a time and in order, and reports the results.
    ///
    /// When the subject or a scorer returns an error, the report counts it apart from the scores
    /// and the eval carries on.
    ///
    /// Runs are timed with [`Instant`], which panics on `wasm32-unknown-unknown`.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateCaseId`] if two cases share an id. Nothing is run.
    pub async fn run(self) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut ids = HashSet::new();
        if let Some(case) = self.cases.iter().find(|case| !ids.insert(&case.id)) {
            return Err(Error::DuplicateCaseId(case.id.clone()));
        }

        let mut names = Vec::new();
        self.scorers.names(&mut names);
        let mut report = Report::new(names);

        for case in &self.cases {
            for trial in 1..=self.trials {
                let start = Instant::now();
                let result = self.subject.run(&case.input).await;
                let duration = start.elapsed();

                let result = match result {
                    Ok(output) => {
                        let mut scores = Vec::with_capacity(report.scorers().len());
                        self.scorers.score(case, &output, &mut scores).await;
                        let scores = scores
                            .into_iter()
                            .map(|score| score.map_err(|error| describe(&error)))
                            .collect();
                        Ok((output, scores))
                    }
                    Err(error) => Err(describe(&error)),
                };
                report.record(Run::new(case.id.clone(), trial, duration, result));
            }
        }
        Ok(report)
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
