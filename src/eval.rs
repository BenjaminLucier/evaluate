use std::collections::{BTreeMap, HashSet};
use std::time::Instant;

use crate::concurrent::run_all;
use crate::scorers::Scorers;
use crate::{Case, Check, Context, Error, Report, Run, Score, Scorer, Subject};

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
    concurrency: usize,
    metadata: BTreeMap<String, String>,
}

impl<I, E, S: Subject<I>> Eval<I, E, S> {
    /// An eval that runs `subject` once on each case, with no scorers yet.
    pub fn new(cases: impl IntoIterator<Item = Case<I, E>>, subject: S) -> Self {
        Self {
            cases: cases.into_iter().collect(),
            subject,
            scorers: (),
            trials: 1,
            concurrency: 1,
            metadata: BTreeMap::new(),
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
            concurrency: self.concurrency,
            metadata: self.metadata,
        }
    }

    /// Adds a closure as a scorer called `name`. It returns whether the output passes, or a
    /// [`Score`] to give a reason or a value in between.
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use evaluate::{Case, Eval, Score};
    ///
    /// let cases = [Case::<&str>::new("poem", "Write a poem about the sea.")];
    /// let subject = async |_: &&str| Ok(String::from("Waves, waves, waves."));
    ///
    /// let eval = Eval::new(cases, subject)
    ///     .check("fast", |run| run.duration < Duration::from_secs(5))
    ///     .check("short", |run| match run.output.len() {
    ///         0..=500 => Score::pass(),
    ///         len => Score::fail(format!("{len} bytes")),
    ///     });
    /// ```
    ///
    /// A check that has to wait, can fail with an error or skips some cases is a [`Scorer`] of your
    /// own.
    pub fn check<F, R>(self, name: impl Into<String>, check: F) -> Eval<I, E, S, (K, Check<F>)>
    where
        F: Fn(Context<'_, I, S::Output, E>) -> R,
        R: Into<Score>,
    {
        self.scorer(Check {
            name: name.into(),
            check,
        })
    }

    /// Runs the subject `trials` times on each case instead of once, since models rarely answer
    /// the same way twice. With 0, nothing runs and the report is empty.
    pub fn trials(mut self, trials: usize) -> Self {
        self.trials = trials;
        self
    }

    /// Has up to `limit` runs going at once instead of one. 0 counts as 1.
    ///
    /// A run is one trial of one case, from calling the subject to the last scorer's verdict, and
    /// its scorers take turns. So if the subject and the scorers each make one model call at a
    /// time, `limit` is also the most calls in flight.
    ///
    /// All runs share the task that awaits [`run`](Self::run). Their waiting overlaps but their
    /// computing doesn't, so a subject that blocks or computes for long should move that work to
    /// another thread.
    pub fn concurrency(mut self, limit: usize) -> Self {
        self.concurrency = limit.max(1);
        self
    }

    /// Notes something about this eval in its report, such as the model, the prompt's version or
    /// the dataset's. [`Report::compare`] lists what differs from the baseline. Setting a key again
    /// replaces its value.
    pub fn metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    /// Runs every trial of every case and reports the results.
    ///
    /// Runs start in order: all the trials of the first case, then the next case. They go one at a
    /// time unless [`concurrency`](Self::concurrency) says otherwise, and the report keeps their
    /// order either way.
    ///
    /// When the subject or a scorer returns an error, the report counts it apart from the scores
    /// and the eval carries on.
    ///
    /// Runs are timed with [`Instant`], which panics on `wasm32-unknown-unknown`.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateCaseId`] if two cases share an id, and [`Error::DuplicateScorerName`] if
    /// two scorers share a name. Nothing is run.
    pub async fn run(self) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        self.run_with(|_| {}).await
    }

    /// Like [`run`](Self::run), and calls `finished` with each run as soon as it has been scored.
    /// Use it to show progress, or to log results in case the eval doesn't get to the end.
    ///
    /// With [`concurrency`](Self::concurrency), runs can finish in another order than the report's.
    ///
    /// ```
    /// # use evaluate::{Case, Error, Eval};
    /// # async fn example() -> Result<(), Error> {
    /// # let cases = [Case::<&str>::new("poem", "Write a poem about the sea.")];
    /// # let subject = async |_: &&str| Ok("Waves, waves, waves.");
    /// let mut done = 0;
    /// let report = Eval::new(cases, subject)
    ///     .check("short", |run| run.output.len() < 500)
    ///     .run_with(|run| {
    ///         done += 1;
    ///         eprintln!("{done} done: {} took {:?}", run.case_id(), run.duration());
    ///     })
    ///     .await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The same as [`run`](Self::run).
    pub async fn run_with(
        self,
        finished: impl FnMut(&Run<S::Output>),
    ) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut ids = HashSet::new();
        if let Some(case) = self.cases.iter().find(|case| !ids.insert(&case.id)) {
            return Err(Error::DuplicateCaseId(case.id.clone()));
        }

        let mut names = Vec::new();
        self.scorers.names(&mut names);
        let mut report = Report::new(names, self.metadata.clone())?;

        let runs = self
            .cases
            .iter()
            .flat_map(|case| (1..=self.trials).map(move |trial| (case, trial)))
            .map(|(case, trial)| self.run_once(case, trial));
        for run in run_all(runs, self.concurrency, finished).await {
            report.record(run);
        }
        Ok(report)
    }

    async fn run_once(&self, case: &Case<I, E>, trial: usize) -> Run<S::Output>
    where
        K: Scorers<I, S::Output, E>,
    {
        let start = Instant::now();
        let result = self.subject.run(&case.input).await;
        let duration = start.elapsed();

        let mut outcomes = Vec::new();
        let output = match result {
            Ok(output) => {
                let mut context = Context::new(case, &output);
                context.duration = duration;
                context.trial = trial;
                self.scorers.score(context, &mut outcomes).await;
                Ok(output)
            }
            Err(error) => {
                let error = error.describe();
                self.scorers.fail(case, &error, &mut outcomes);
                Err(error)
            }
        };
        Run {
            case_id: case.id.clone(),
            trial,
            duration,
            output,
            outcomes,
        }
    }
}
