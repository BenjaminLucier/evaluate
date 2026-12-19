use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::concurrent::run_all;
use crate::scorers::{Names, Scorers};
use crate::{Case, Check, Context, Error, Measured, Report, Run, Score, Scorer, Subject};

/// Runs by case id and trial.
type Earlier<O> = HashMap<String, HashMap<usize, Run<O>>>;

/// How a run's output was made.
struct Made {
    trial: usize,
    duration: Duration,
    /// The case's version at the time.
    version: Option<String>,
}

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
        self.map_scorers(|scorers| (scorers, scorer))
    }

    fn map_scorers<T>(self, map: impl FnOnce(K) -> T) -> Eval<I, E, S, T> {
        Eval {
            cases: self.cases,
            subject: self.subject,
            scorers: map(self.scorers),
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

    /// Adds a number to keep for each run, such as its cost or how many tokens it used. The report
    /// has the total, the mean, the lowest and the highest.
    ///
    /// Nothing passes or fails on a metric; use a [`check`](Self::check) for a limit. The closure
    /// returns an `f64`, or an `Option<f64>` if some runs have no value. NaN and infinity count as
    /// no value, and so does a run whose subject failed.
    ///
    /// ```
    /// use evaluate::{Case, Eval};
    ///
    /// struct Reply {
    ///     text: String,
    ///     tokens: u32,
    /// }
    ///
    /// let cases = [Case::<&str>::new("poem", "Write a poem about the sea.")];
    /// let subject = async |_: &&str| Ok(Reply { text: "Waves.".into(), tokens: 12 });
    ///
    /// let eval = Eval::new(cases, subject)
    ///     .check("short", |run| run.output.text.len() < 500)
    ///     .metric("tokens", |run| f64::from(run.output.tokens))
    ///     .metric("seconds", |run| run.duration.as_secs_f64());
    /// ```
    pub fn metric<F, R>(self, name: impl Into<String>, metric: F) -> Eval<I, E, S, Measured<K, F>>
    where
        F: Fn(Context<'_, I, S::Output, E>) -> R,
        R: Into<Option<f64>>,
    {
        self.map_scorers(|scorers| Measured {
            scorers,
            name: name.into(),
            metric,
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
    /// [`Error::DuplicateCaseId`], [`Error::DuplicateScorerName`] or [`Error::DuplicateMetricName`]
    /// if two cases share an id, or two scorers or two metrics a name. Nothing is run.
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
        self.run_from(HashMap::new(), finished).await
    }

    /// Like [`run_with`](Self::run_with), but only does what `earlier` runs haven't done yet. Use
    /// it to continue an eval that was interrupted, retry the runs that ended in errors, or add
    /// cases, trials or scorers.
    ///
    /// A run that has an output isn't run again, and a scorer that has scored it doesn't score it
    /// again, unless the case's [version](Case::version) differs from the run's. Scorers are
    /// matched by name. `finished` sees only the runs where something was done.
    ///
    /// The earlier runs come from a log, as below, or from [`Report::into_runs`]. If there are
    /// several of the same trial, the last one counts. Those of other cases or trials are left out.
    ///
    /// Nothing else notices if the subject, an input or a rubric has changed since. Give cases a
    /// version to redo the ones that changed, start over after changing the subject, and use
    /// [`rescore`](Self::rescore) after changing a scorer.
    ///
    #[cfg_attr(feature = "json", doc = "```")]
    #[cfg_attr(not(feature = "json"), doc = "```ignore")]
    /// # use evaluate::{Case, Eval, Run};
    /// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
    /// # let cases = [Case::<&str>::new("poem", "Write a poem about the sea.")];
    /// # let subject = async |_: &&str| Ok(String::from("Waves, waves, waves."));
    /// // Starts the eval, or continues it if the log already has runs.
    /// let log = std::fs::File::options().read(true).append(true).create(true).open("eval.jsonl")?;
    /// let earlier = Run::read_jsonl(&log)?;
    ///
    /// let report = Eval::new(cases, subject)
    ///     .check("short", |run| run.output.len() < 500)
    ///     .resume(earlier, |run| run.write_jsonl(&log).expect("the log can be written"))
    ///     .await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The same as [`run`](Self::run).
    pub async fn resume(
        self,
        earlier: impl IntoIterator<Item = Run<S::Output>>,
        finished: impl FnMut(&Run<S::Output>),
    ) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut by_case = Earlier::new();
        for run in earlier {
            let trials = by_case.entry(run.case_id.clone()).or_default();
            trials.insert(run.trial, run);
        }
        self.run_from(by_case, finished).await
    }

    async fn run_from(
        self,
        mut earlier: Earlier<S::Output>,
        mut finished: impl FnMut(&Run<S::Output>),
    ) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut report = self.empty_report(self.metadata.clone())?;
        let names = Arc::clone(report.names());
        let runs = self
            .cases
            .iter()
            .flat_map(|case| (1..=self.trials).map(move |trial| (case, trial)))
            .map(|(case, trial)| {
                let trials = earlier.get_mut(&case.id);
                let run = trials.and_then(|trials| trials.remove(&trial));
                self.run_once(&names, case, trial, run)
            });
        let finished = |(run, is_new): &(Run<S::Output>, bool)| {
            if *is_new {
                finished(run);
            }
        };
        for (run, _) in run_all(runs, self.concurrency, finished).await {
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
    /// id isn't noticed, and each run keeps the [version](Case::version) it was made from.
    pub async fn rescore(self, report: Report<S::Output>) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let (metadata, runs) = report.into_parts();
        let mut report = self.empty_report(metadata)?;
        let names = Arc::clone(report.names());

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

        let runs = pairs.into_iter().map(|(case, run)| {
            let made = Made {
                trial: run.trial,
                duration: run.duration,
                version: run.version,
            };
            self.score(&names, case, made, run.output, &[])
        });
        for run in run_all(runs, self.concurrency, |_| {}).await {
            report.record(run);
        }
        Ok(report)
    }

    /// Checks the case ids and the names of the scorers and metrics, and returns a report without
    /// runs.
    fn empty_report(&self, metadata: BTreeMap<String, String>) -> Result<Report<S::Output>, Error>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut ids = HashSet::new();
        if let Some(case) = self.cases.iter().find(|case| !ids.insert(&case.id)) {
            return Err(Error::DuplicateCaseId(case.id.clone()));
        }
        let mut names = Names::default();
        self.scorers.names(&mut names);
        Report::new(names, metadata)
    }

    /// Runs the subject and the scorers, except for what `earlier` already has. Also returns
    /// whether that led to anything new.
    async fn run_once(
        &self,
        names: &Arc<Names>,
        case: &Case<I, E>,
        trial: usize,
        earlier: Option<Run<S::Output>>,
    ) -> (Run<S::Output>, bool)
    where
        K: Scorers<I, S::Output, E>,
    {
        let earlier = earlier.filter(|run| run.version == case.version);
        if let Some(Run {
            names: old_names,
            duration,
            output: Ok(output),
            outcomes,
            metrics,
            ..
        }) = earlier
        {
            let old_scorers = old_names.scorers.iter().map(String::as_str);
            let known: Vec<_> = old_scorers
                .zip(&outcomes)
                .filter_map(|(name, outcome)| Some((name, outcome.score()?)))
                .collect();
            let made = Made {
                trial,
                duration,
                version: case.version.clone(),
            };
            let run = self.score(names, case, made, Ok(output), &known).await;
            let is_new =
                run.names != old_names || run.outcomes != outcomes || run.metrics != metrics;
            return (run, is_new);
        }

        let start = Instant::now();
        let output = self.subject.run(&case.input).await;
        let duration = start.elapsed();
        let output = output.map_err(|error| error.describe());
        let made = Made {
            trial,
            duration,
            version: case.version.clone(),
        };
        let run = self.score(names, case, made, output, &[]).await;
        (run, true)
    }

    /// Has every scorer judge what the subject returned, except for the scores in `known`.
    async fn score(
        &self,
        names: &Arc<Names>,
        case: &Case<I, E>,
        made: Made,
        output: Result<S::Output, String>,
        known: &[(&str, &Score)],
    ) -> Run<S::Output>
    where
        K: Scorers<I, S::Output, E>,
    {
        let mut outcomes = Vec::new();
        let mut metrics = Vec::new();
        match &output {
            Ok(output) => {
                let mut context = Context::new(case, output);
                context.duration = made.duration;
                context.trial = made.trial;
                self.scorers.score(context, known, &mut outcomes).await;
                self.scorers.measure(Some(context), &mut metrics);
            }
            Err(error) => {
                self.scorers.fail(case, error, &mut outcomes);
                self.scorers.measure(None, &mut metrics);
            }
        }
        Run {
            names: Arc::clone(names),
            case_id: case.id.clone(),
            tags: case.tags.clone(),
            group: case.group.clone(),
            version: made.version,
            trial: made.trial,
            duration: made.duration,
            output,
            outcomes,
            metrics,
        }
    }
}
