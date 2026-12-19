use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::scorers::Names;
use crate::{Error, MetricReport, Score};
use crate::{sample_size, stats};

/// The results of an [`Eval`](crate::Eval): every [`Run`], one [`ScorerReport`] per scorer and one
/// [`MetricReport`] per metric.
///
/// `O` is the subject's output. Print it with `{}` for a summary, or with `{:#}` to list
/// every failed run with its reason and every error.
#[derive(Debug, Clone, PartialEq)]
pub struct Report<O> {
    metadata: BTreeMap<String, String>,
    names: Arc<Names>,
    scorers: Vec<ScorerReport>,
    metrics: Vec<MetricReport>,
    runs: Vec<Run<O>>,
}

impl<O> Report<O> {
    pub(crate) fn new(names: Names, metadata: BTreeMap<String, String>) -> Result<Self, Error> {
        names.check()?;
        Ok(Self::empty(Arc::new(names), metadata))
    }

    fn empty(names: Arc<Names>, metadata: BTreeMap<String, String>) -> Self {
        let scorers = names.scorers.iter().cloned();
        let metrics = names.metrics.iter().cloned();
        Self {
            metadata,
            scorers: scorers.map(ScorerReport::new).collect(),
            metrics: metrics.map(MetricReport::new).collect(),
            names,
            runs: Vec::new(),
        }
    }

    pub(crate) fn names(&self) -> &Arc<Names> {
        &self.names
    }

    /// Adds a run. A case's runs have to be added one after the other.
    pub(crate) fn record(&mut self, run: Run<O>) {
        for (scorer, outcome) in self.scorers.iter_mut().zip(&run.outcomes) {
            scorer.record(&run, outcome);
        }
        for (metric, value) in self.metrics.iter_mut().zip(&run.metrics) {
            if let Some(value) = value {
                metric.record(*value);
            }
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

    /// What each metric adds up to, in the order the metrics were added.
    pub fn metrics(&self) -> &[MetricReport] {
        &self.metrics
    }

    /// Every tag of the cases that ran, each listed once, in the order of the eval's cases.
    pub fn tags(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        let tags = self.runs.iter().flat_map(Run::tags).map(String::as_str);
        tags.filter(|tag| seen.insert(*tag)).collect()
    }

    /// The report of just the cases with this tag. With a tag that no case has, it is empty.
    ///
    /// To compare one tag's cases with a baseline, take them from both reports:
    ///
    /// ```
    /// use evaluate::{Comparison, Report};
    ///
    /// fn hard_cases(report: &Report<String>, baseline: &Report<String>) -> Comparison {
    ///     report.tagged("hard").compare(&baseline.tagged("hard"))
    /// }
    /// ```
    pub fn tagged(&self, tag: &str) -> Report<&O> {
        let mut report = Report::empty(Arc::clone(&self.names), self.metadata.clone());
        for run in &self.runs {
            if run.tags.iter().any(|t| t == tag) {
                report.record(run.by_ref());
            }
        }
        report
    }

    /// The runs, for [`Eval::resume`](crate::Eval::resume).
    pub fn into_runs(self) -> Vec<Run<O>> {
        self.runs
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
            f.write_str("no scorers")?;
        }
        let tags = self.tags().into_iter();
        let by_tag: Vec<_> = tags.map(|tag| (tag, self.tagged(tag).scorers)).collect();
        for (i, scorer) in self.scorers.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            scorer.fmt(f)?;
            let means: Vec<_> = by_tag
                .iter()
                .filter_map(|(tag, scorers)| Some((tag, scorers[i].mean()?)))
                .map(|(tag, mean)| format!("{tag} {mean:.3}"))
                .collect();
            if !means.is_empty() {
                write!(f, "\n  by tag: {}", means.join(", "))?;
            }
        }
        for metric in &self.metrics {
            write!(f, "\n{metric}")?;
        }
        Ok(())
    }
}

/// One trial of one case: what the subject returned, how long it took and how it scored.
#[derive(Debug, Clone, PartialEq)]
pub struct Run<O> {
    /// What the outcomes and metrics belong to, so that a run makes sense without its report.
    pub(crate) names: Arc<Names>,
    pub(crate) case_id: String,
    pub(crate) tags: Vec<String>,
    pub(crate) group: Option<String>,
    pub(crate) version: Option<String>,
    pub(crate) trial: usize,
    pub(crate) duration: Duration,
    pub(crate) output: Result<O, String>,
    pub(crate) outcomes: Vec<Outcome>,
    pub(crate) metrics: Vec<Option<f64>>,
}

impl<O> Run<O> {
    /// The id of the case that was run.
    pub fn case_id(&self) -> &str {
        &self.case_id
    }

    /// The case's tags.
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// The case's [group](crate::Case::group), if it has one.
    pub fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }

    /// The case's [version](crate::Case::version) when it ran, if it has one.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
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

    /// Each metric's value, in the order of [`Report::metrics`]. All are `None` if the subject
    /// failed.
    pub fn metrics(&self) -> &[Option<f64>] {
        &self.metrics
    }

    fn by_ref(&self) -> Run<&O> {
        Run {
            names: Arc::clone(&self.names),
            case_id: self.case_id.clone(),
            tags: self.tags.clone(),
            group: self.group.clone(),
            version: self.version.clone(),
            trial: self.trial,
            duration: self.duration,
            output: self.output.as_ref().map_err(String::clone),
            outcomes: self.outcomes.clone(),
            metrics: self.metrics.clone(),
        }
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
    group: Option<String>,
    n: usize,
    passed: usize,
    total: f64,
}

impl CaseTotal {
    /// The share of the ways to pick `k` of the runs where all of them are among `wanted` runs, or
    /// `None` if there are fewer than `k` runs.
    fn all_among(&self, wanted: usize, k: usize) -> Option<f64> {
        let pick = |i| as_f64(wanted.saturating_sub(i)) / as_f64(self.n - i);
        (k <= self.n).then(|| (0..k).map(pick).product())
    }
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
                case.passed += usize::from(score.passed());
                case.total += score.value();
            }
            _ => self.cases.push(CaseTotal {
                id: run.case_id.clone(),
                group: run.group.clone(),
                n: 1,
                passed: usize::from(score.passed()),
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

    /// How many cases have at least one scored run. The mean and the interval rest on these.
    pub fn cases(&self) -> usize {
        self.cases.len()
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
        (!self.cases.is_empty()).then(|| self.case_means().sum::<f64>() / as_f64(self.cases.len()))
    }

    fn case_means(&self) -> impl Iterator<Item = f64> {
        self.cases.iter().map(|case| case.total / as_f64(case.n))
    }

    /// A 95% confidence interval for the [`mean`](Self::mean), as its low and high end, or `None`
    /// if nothing was scored. It says where the mean would be with many more cases like these.
    ///
    /// It gets narrower with more cases. More trials help less, because they say nothing about
    /// other cases. To tell whether a change made a difference, use [`Report::compare`]: two
    /// reports on the same cases can differ for real even if their intervals overlap.
    ///
    /// When every case's mean is 0 or 1, this is the "plus four" interval: two perfect scores and
    /// two zeros are added, so a few cases that all pass don't leave no doubt at all. Otherwise it
    /// is a Student's t interval on the case means, with one more case's worth of the widest spread
    /// a mean like this allows mixed in, so cases that happen to agree don't make it too narrow.
    ///
    /// When some cases share a [group](crate::Case::group), it counts each group as one unit
    /// instead, whatever the scores: a t interval with a degree of freedom per group, on the
    /// cluster-robust variance, with the same case's worth of spread mixed in. Ten groups of five
    /// cases can then give a far wider interval than fifty unrelated cases would.
    pub fn interval(&self) -> Option<(f64, f64)> {
        let spread = self.spread()?;
        let margin = spread.multiplier * (spread.variance / as_f64(spread.values)).sqrt();
        Some((
            (spread.mean - margin).max(0.0),
            (spread.mean + margin).min(1.0),
        ))
    }

    /// The standard error of the [`mean`](Self::mean): the spread of the case means divided by the
    /// square root of their number, or `None` with fewer than two cases.
    ///
    /// This is the plain figure other tools report beside a mean, with nothing added. The
    /// [`interval`](Self::interval) is not the mean give or take twice this, because it guards
    /// against few cases and against cases that all agree.
    ///
    /// When some cases share a [group](crate::Case::group), it is the cluster-robust standard
    /// error instead, with the C/(C-1) correction for C groups, and `None` with fewer than two
    /// groups.
    pub fn standard_error(&self) -> Option<f64> {
        let means: Vec<_> = self.case_means().collect();
        let grouping = self.grouping();
        if grouping.shared() {
            return (grouping.groups() >= 2).then(|| grouping.variance_of_mean(&means, 0.0).sqrt());
        }
        (means.len() >= 2).then(|| (stats::sample_variance(&means) / as_f64(means.len())).sqrt())
    }

    /// How many [groups](crate::Case::group) the scored cases are in, counting each case without
    /// one as a group of its own.
    pub fn groups(&self) -> usize {
        self.grouping().groups()
    }

    /// How many times larger the groups make the variance of the mean than it would be if every
    /// case were unrelated: 1 when groups don't matter, and up to the size of a group when its
    /// cases always agree. `None` unless some cases share a group, there are at least two groups
    /// and the case means vary.
    ///
    /// Divide the number of cases by it for how many unrelated cases the eval is worth.
    pub fn design_effect(&self) -> Option<f64> {
        let grouping = self.grouping();
        let means: Vec<_> = self.case_means().collect();
        let unrelated = stats::sample_variance(&means) / as_f64(means.len());
        (grouping.shared() && grouping.groups() >= 2 && unrelated > 0.0)
            .then(|| grouping.variance_of_mean(&means, 0.0) / unrelated)
    }

    fn grouping(&self) -> stats::Grouping {
        stats::Grouping::new(self.cases.iter().map(|case| case.group.as_deref()))
    }

    /// What the interval is worked out from, or `None` if nothing was scored.
    fn spread(&self) -> Option<Spread> {
        let mut means: Vec<_> = self.case_means().collect();
        if means.is_empty() {
            return None;
        }
        let grouping = self.grouping();
        if grouping.shared() {
            let mean = stats::mean(&means);
            let cases = means.len();
            let of_mean = grouping.variance_of_mean(&means, mean * (1.0 - mean));
            // Spread over the cases, so that the sample size for a margin keeps the groups' sizes.
            return Some(Spread {
                mean,
                variance: of_mean * as_f64(cases),
                values: cases,
                multiplier: stats::t_975(grouping.groups() - 1),
                added: 0,
            });
        }
        #[expect(
            clippy::float_cmp,
            reason = "a case mean of exactly 0 or 1 is what is asked"
        )]
        let pass_or_fail = means.iter().all(|&mean| mean == 0.0 || mean == 1.0);
        if pass_or_fail {
            means.extend([0.0, 0.0, 1.0, 1.0]);
            let mean = stats::mean(&means);
            let squares: f64 = means.iter().map(|value| (value - mean).powi(2)).sum();
            return Some(Spread {
                mean,
                variance: squares / as_f64(means.len()),
                values: means.len(),
                multiplier: stats::Z_975,
                added: 4,
            });
        }
        let cases = means.len();
        let mean = stats::mean(&means);
        // No values from 0 to 1 with this mean spread out more than this.
        let widest = mean * (1.0 - mean);
        let spread = stats::sample_variance(&means) * as_f64(cases - 1);
        Some(Spread {
            mean,
            variance: (spread + widest) / as_f64(cases),
            values: cases,
            multiplier: stats::t_975(cases - 1),
            added: 0,
        })
    }

    /// How many cases like these, with as many trials, the [`interval`](Self::interval) needs to
    /// reach no further than `margin` either side of the mean. `None` if nothing was scored, or
    /// unless `margin` is above 0 and at most 1.
    ///
    /// It goes by how much the case means vary here, so a first run of 20 or 30 cases makes it
    /// worth trusting. With [groups](crate::Case::group), it is for more groups of the same size.
    /// Before any run, [`cases_for_margin`](crate::cases_for_margin) gives a number
    /// that holds whatever the scores.
    ///
    /// ```
    /// use evaluate::Report;
    ///
    /// fn more_cases(report: &Report<String>) -> Option<usize> {
    ///     let needed = report.scorers()[0].cases_for_margin(0.05)?;
    ///     Some(needed.saturating_sub(report.scorers()[0].cases()))
    /// }
    /// ```
    pub fn cases_for_margin(&self, margin: f64) -> Option<usize> {
        let spread = self.spread()?;
        sample_size::for_margin(spread.variance, margin, spread.added)
    }

    /// The share of scored runs that passed, from 0 to 1, or `None` if nothing was scored.
    ///
    /// Every run counts the same here, so when some cases lost trials to errors this can differ
    /// from the [`mean`](Self::mean) even if each score is 0 or 1.
    pub fn pass_rate(&self) -> Option<f64> {
        let n = self.n();
        (n > 0).then(|| as_f64(self.passed) / as_f64(n))
    }

    /// How likely `k` trials of a case are to all pass, from 0 to 1, as a mean over the cases. Also
    /// known as pass^k. It shows whether you can rely on the subject: one that passes 90% of the
    /// time gets through 8 trials in a row only 43% of the time.
    ///
    /// It is worked out from every way to pick `k` of a case's scored runs, so `k` can be lower
    /// than the number of trials. Cases with fewer than `k` scored runs are left out, and it is
    /// `None` if that leaves no cases.
    pub fn all_pass(&self, k: usize) -> Option<f64> {
        self.mean_over_cases(|case| case.all_among(case.passed, k))
    }

    /// How likely at least one of `k` trials of a case is to pass, from 0 to 1, as a mean over the
    /// cases. Also known as pass@k. It is for subjects that get several tries, where something
    /// picks the good one.
    ///
    /// It is worked out like [`all_pass`](Self::all_pass), and leaves out the same cases.
    pub fn any_pass(&self, k: usize) -> Option<f64> {
        self.mean_over_cases(|case| Some(1.0 - case.all_among(case.n - case.passed, k)?))
    }

    fn mean_over_cases(&self, value: impl Fn(&CaseTotal) -> Option<f64>) -> Option<f64> {
        let values: Vec<_> = self.cases.iter().filter_map(value).collect();
        (!values.is_empty()).then(|| values.iter().sum::<f64>() / as_f64(values.len()))
    }

    /// The ids of the cases that passed some trials and failed others, in the order of the eval's
    /// cases. They are in [`failing_cases`](Self::failing_cases) too.
    pub fn flaky_cases(&self) -> Vec<&str> {
        let flaky = |case: &&CaseTotal| 0 < case.passed && case.passed < case.n;
        let cases = self.cases.iter().filter(flaky);
        cases.map(|case| case.id.as_str()).collect()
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
    /// The flaky cases, and how likely all or any trials are to pass. That is for as many trials as
    /// every case has, so that no case is left out.
    fn fmt_flaky(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let flaky = self.flaky_cases();
        if flaky.is_empty() {
            return Ok(());
        }
        write!(f, "\n  flaky: {}", flaky.join(", "))?;
        let k = self.cases.iter().map(|case| case.n).min().unwrap_or(0);
        match (self.all_pass(k), self.any_pass(k)) {
            (Some(all), Some(any)) if k > 1 => write!(
                f,
                "\n  over {k} trials: all pass {:.1}%, at least one passes {:.1}%",
                all * 100.0,
                any * 100.0
            ),
            _ => Ok(()),
        }
    }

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
        match (self.mean(), self.interval(), self.pass_rate()) {
            (Some(mean), Some((low, high)), Some(pass_rate)) => write!(
                f,
                "mean {mean:.3} (95% CI {low:.3}-{high:.3}), passed {}/{} ({:.1}%)",
                self.passed,
                self.n(),
                pass_rate * 100.0
            )?,
            _ if self.errors.is_empty() && self.skipped == 0 => f.write_str("nothing ran")?,
            _ => f.write_str("nothing scored")?,
        }
        if self.grouping().shared() {
            let groups = self.groups();
            let noun = if groups == 1 { "group" } else { "groups" };
            write!(f, ", {} cases in {groups} {noun}", self.cases())?;
            if let Some(effect) = self.design_effect() {
                write!(f, " (design effect {effect:.2})")?;
            }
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
            self.fmt_details(f)?;
            return self.fmt_flaky(f);
        }
        if !self.failures.is_empty() {
            write!(f, "\n  failing: {}", self.failing_cases().join(", "))?;
        }
        if !self.errors.is_empty() {
            write!(f, "\n  errors: {}", self.errored_cases().join(", "))?;
        }
        self.fmt_flaky(f)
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

/// The case means an interval is worked out from, and how.
struct Spread {
    mean: f64,
    variance: f64,
    /// How many values the variance is over, added ones included.
    values: usize,
    /// How many standard errors either side of the mean the interval reaches.
    multiplier: f64,
    /// How many scores the interval adds of its own.
    added: usize,
}

/// Each id once. Runs are recorded case by case, so an id's repeats are neighbours.
pub(crate) fn distinct<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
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
