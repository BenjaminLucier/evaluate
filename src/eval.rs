use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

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
        let mut report = self.empty_report(self.metadata.clone())?;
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

    /// Scores the outputs in `report` again with this eval's scorers, without calling the subject.
    ///
    /// Use it after changing a rubric or adding a scorer, or when the judge was down. Every scorer
    /// runs again, on at most [`concurrency`](Self::concurrency) runs at once, and the old scores
    /// are dropped. Runs whose subject failed stay errors.
    ///
    /// The runs keep their trials and durations, and the report keeps its metadata, since that says
    /// what made the outputs. This eval's own trials and metadata aren't used. To note what changed
    /// in the scoring, call [`Report::set_metadata`] on the result.
    ///
    /// ```
    /// # use evaluate::{Case, Error, Eval, Report};
    /// # async fn example(saved: Report<String>) -> Result<(), Error> {
    /// # let cases = [Case::<&str>::new("poem", "Write a poem about the sea.")];
    /// # let subject = async |_: &&str| Ok(String::from("Waves, waves, waves."));
    /// // `saved` is from an earlier run, for example from `Report::read_json`.
    /// let mut report = Eval::new(cases, subject)
    ///     .check("short", |run| run.output.len() < 200)
    ///     .rescore(saved)
    ///     .await?;
    /// report.set_metadata("scoring", "v2");
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::CaseMismatch`] if the eval and the report don't have the same case ids, and the
    /// errors of [`run`](Self::run). Nothing is scored. A case whose input changed under the same
    /// id isn't noticed.
    pub async fn rescore(self, report: Report<S::Output>) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let (metadata, runs) = report.into_parts();
        let mut report = self.empty_report(metadata)?;

        let cases: HashMap<_, _> = self.cases.iter().map(|case| (&*case.id, case)).collect();
        let mut missing: HashSet<_> = cases.keys().copied().collect();
        let mut pairs = Vec::with_capacity(runs.len());
        for run in runs {
            let Some(&case) = cases.get(&*run.case_id) else {
                return Err(Error::CaseMismatch(run.case_id));
            };
            missing.remove(&*case.id);
            pairs.push((case, run));
        }
        if let Some(case) = self.cases.iter().find(|case| missing.contains(&*case.id)) {
            return Err(Error::CaseMismatch(case.id.clone()));
        }

        let runs = pairs
            .into_iter()
            .map(|(case, run)| self.score(case, run.trial, run.duration, run.output));
        for run in run_all(runs, self.concurrency, |_| {}).await {
            report.record(run);
        }
        Ok(report)
    }

    /// Checks the case ids and the scorers' names, and returns a report without runs.
    fn empty_report(&self, metadata: BTreeMap<String, String>) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut ids = HashSet::new();
        if let Some(case) = self.cases.iter().find(|case| !ids.insert(&case.id)) {
            return Err(Error::DuplicateCaseId(case.id.clone()));
        }
        let mut names = Vec::new();
        self.scorers.names(&mut names);
        Report::new(names, metadata)
    }

    async fn run_once(&self, case: &Case<I, E>, trial: usize) -> Run<S::Output>
    where
        K: Scorers<I, S::Output, E>,
    {
        let start = Instant::now();
        let output = self.subject.run(&case.input).await;
        let duration = start.elapsed();
        let output = output.map_err(|error| error.describe());
        self.score(case, trial, duration, output).await
    }

    /// Has every scorer judge what the subject returned.
    async fn score(
        &self,
        case: &Case<I, E>,
        trial: usize,
        duration: Duration,
        output: Result<S::Output, String>,
    ) -> Run<S::Output>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut outcomes = Vec::new();
        match &output {
            Ok(output) => {
                let mut context = Context::new(case, output);
                context.duration = duration;
                context.trial = trial;
                self.scorers.score(context, &mut outcomes).await;
            }
            Err(error) => self.scorers.fail(case, error, &mut outcomes),
        }
        Run {
            case_id: case.id.clone(),
            trial,
            duration,
            output,
            outcomes,
        }
    }
}
