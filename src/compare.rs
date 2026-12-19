use std::collections::{BTreeSet, HashMap};
use std::fmt;

use crate::metric::short;
use crate::report::as_f64;
use crate::{Outcome, Report, Score, ScorerReport};
use crate::{sample_size, stats};

/// How many times the permutation test reshuffles the scores.
const SHUFFLES: usize = 10_000;

/// Below this p-value, a change is taken to be real.
const SIGNIFICANT: f64 = 0.05;

/// Differences this small come from rounding, for values up to 1.
const ROUNDING: f64 = 1e-9;

impl<O> Report<O> {
    /// Compares this report with an earlier one, case by case, for each scorer and metric.
    ///
    /// Scorers and metrics are matched by name and cases by id. Only cases that both reports have a
    /// score for are compared, and errors are left out. So an outage can hide a change: a check in
    /// CI should look at the errors and the uncompared cases too, as a [`Gate`](crate::Gate) does.
    ///
    /// ```
    /// use evaluate::{Gate, Report};
    ///
    /// /// Whether everything was scored and compared, and nothing got worse.
    /// fn passes(report: &Report<String>, baseline: &Report<String>) -> bool {
    ///     Gate::new().check(&report.compare(baseline)).is_ok()
    /// }
    /// ```
    pub fn compare<B>(&self, baseline: &Report<B>) -> Comparison {
        let (old, new) = (baseline.names(), self.names());
        let scorers = matched(&old.scorers, &new.scorers)
            .map(|(name, before, after)| {
                let report = after.map(|index| &self.scorers()[index]);
                let errors = report.map_or(0, |scorer| scorer.errors().len());
                ScorerComparison {
                    name: name.clone(),
                    paired: Paired::new(
                        &scores_by_case(baseline, before),
                        &scores_by_case(self, after),
                        ROUNDING,
                    ),
                    newly_failing: newly_failing(baseline, before, self, after),
                    errors,
                    runs: errors + report.map_or(0, ScorerReport::n),
                }
            })
            .collect();
        let metrics = matched(&old.metrics, &new.metrics)
            .map(|(name, before, after)| {
                MetricComparison::new(
                    name,
                    &values_by_case(baseline, before),
                    &values_by_case(self, after),
                )
            })
            .collect();
        let keys: BTreeSet<_> = baseline
            .metadata()
            .keys()
            .chain(self.metadata().keys())
            .collect();
        let metadata = keys
            .into_iter()
            .map(|key| MetadataChange {
                key: key.clone(),
                before: baseline.metadata().get(key).cloned(),
                after: self.metadata().get(key).cloned(),
            })
            .filter(|change| change.before != change.after)
            .collect();
        Comparison {
            metadata,
            scorers,
            metrics,
        }
    }
}

/// Every name with its index in both lists: the new ones in order, then any that are gone.
fn matched<'a>(
    old: &'a [String],
    new: &'a [String],
) -> impl Iterator<Item = (&'a String, Option<usize>, Option<usize>)> {
    let index = |names: &[String], name| names.iter().position(|n| n == name);
    let gone = old.iter().filter(|name| !new.contains(name));
    new.iter()
        .chain(gone)
        .map(move |name| (name, index(old, name), index(new, name)))
}

/// How a [`Report`] differs from an earlier one, made by [`Report::compare`].
///
/// Its [`Display`](fmt::Display) output is a summary to print.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    metadata: Vec<MetadataChange>,
    scorers: Vec<ScorerComparison>,
    metrics: Vec<MetricComparison>,
}

impl Comparison {
    /// What differs between the two reports' [metadata](Report::metadata), in order of the keys.
    pub fn metadata_changes(&self) -> &[MetadataChange] {
        &self.metadata
    }

    /// Each scorer's comparison: the report's scorers in order, then any that only the baseline
    /// has.
    pub fn scorers(&self) -> &[ScorerComparison] {
        &self.scorers
    }

    /// Each metric's comparison, in the same order.
    pub fn metrics(&self) -> &[MetricComparison] {
        &self.metrics
    }
}

impl fmt::Display for Comparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for MetadataChange { key, before, after } in &self.metadata {
            let [before, after] =
                [before, after].map(|value| value.as_deref().unwrap_or("not set"));
            writeln!(f, "metadata {key}: {before} -> {after}")?;
        }
        if self.scorers.is_empty() {
            f.write_str("no scorers")?;
        }

        // New or removed cases are uncompared everywhere: list them once, at the end.
        let lists = self
            .scorers
            .iter()
            .map(|scorer| &scorer.paired)
            .chain(self.metrics.iter().map(|metric| &metric.paired))
            .filter(|paired| paired.change.is_some())
            .map(|paired| &paired.uncompared);
        let shared = most_common(lists.clone().filter(|list| !list.is_empty()))
            .filter(|(_, count)| *count > 1);
        let listed = |uncompared: &Vec<String>| shared.is_none_or(|(list, _)| list != uncompared);

        for (i, scorer) in self.scorers.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            scorer.write(f, listed(&scorer.paired.uncompared))?;
        }
        for metric in &self.metrics {
            f.write_str("\n")?;
            metric.write(f, listed(&metric.paired.uncompared))?;
        }
        if let Some((cases, count)) = shared {
            let all = lists.count();
            let which = if count == all {
                String::from("every comparison")
            } else {
                format!("{count} of {all} comparisons")
            };
            write!(f, "\nnot compared, in {which}: {}", cases.join(", "))?;
        }
        Ok(())
    }
}

/// The list that comes up most often, with how often, or the first of those that tie.
fn most_common<'a>(
    lists: impl Iterator<Item = &'a Vec<String>>,
) -> Option<(&'a Vec<String>, usize)> {
    let mut counts: Vec<(&Vec<String>, usize)> = Vec::new();
    for list in lists {
        match counts.iter_mut().find(|(seen, _)| *seen == list) {
            Some((_, count)) => *count += 1,
            None => counts.push((list, 1)),
        }
    }
    counts.into_iter().rev().max_by_key(|(_, count)| *count)
}

/// A [metadata](Report::metadata) key whose value differs between two reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataChange {
    key: String,
    before: Option<String>,
    after: Option<String>,
}

impl MetadataChange {
    /// The key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The baseline's value, if it has one.
    pub fn before(&self) -> Option<&str> {
        self.before.as_deref()
    }

    /// The report's value, if it has one.
    pub fn after(&self) -> Option<&str> {
        self.after.as_deref()
    }
}

/// What a scorer's change amounts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The mean went up, by more than chance explains.
    Better,
    /// The mean went down, by more than chance explains.
    Worse,
    /// Chance could explain the change, if there is one. That doesn't show that nothing changed:
    /// with few cases and trials, even a large drop is unclear.
    Unclear,
}

/// One scorer's change from the baseline.
///
/// The means here leave out the cases that weren't compared. Apart from that, they are
/// [`ScorerReport::mean`](crate::ScorerReport::mean).
#[derive(Debug, Clone, PartialEq)]
pub struct ScorerComparison {
    name: String,
    paired: Paired,
    /// The compared cases that passed every scored run in the baseline and failed one now.
    newly_failing: Vec<String>,
    /// The report's runs of the scorer that ended in an error, over all its cases.
    errors: usize,
    /// The report's runs of the scorer that were scored or ended in an error.
    runs: usize,
}

/// The values of a scorer or a metric before and after, case by case.
#[derive(Debug, Clone, PartialEq)]
struct Paired {
    cases: usize,
    baseline_n: usize,
    n: usize,
    change: Option<Change>,
    /// Each compared case's mean after, less its mean before.
    differences: Vec<f64>,
    /// The compared cases' groups.
    grouping: stats::Grouping,
    lower: Vec<String>,
    higher: Vec<String>,
    uncompared: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
    before: f64,
    after: f64,
    p_value: f64,
}

impl Change {
    fn trend(self) -> Trend {
        if self.p_value >= SIGNIFICANT {
            Trend::Unclear
        } else if self.after > self.before {
            Trend::Higher
        } else {
            Trend::Lower
        }
    }

    fn verdict(self) -> Verdict {
        match self.trend() {
            Trend::Higher => Verdict::Better,
            Trend::Lower => Verdict::Worse,
            Trend::Unclear => Verdict::Unclear,
        }
    }
}

impl Paired {
    /// Differences up to `rounding` count as none.
    fn new(before: &ByCase<'_>, after: &ByCase<'_>, rounding: f64) -> Self {
        let mut comparison = Self {
            cases: 0,
            baseline_n: 0,
            n: 0,
            change: None,
            differences: Vec::new(),
            grouping: stats::Grouping::default(),
            lower: Vec::new(),
            higher: Vec::new(),
            uncompared: Vec::new(),
        };
        let mut pairs = Vec::new();
        let mut groups = Vec::new();
        for (id, scores) in &after.cases {
            let group = after.group(id).or_else(|| before.group(id));
            let (before, after) = (before.get(id), scores);
            if before.is_empty() || after.is_empty() {
                comparison.uncompared.push((*id).to_owned());
                continue;
            }
            let difference = mean(after) - mean(before);
            if difference < -rounding {
                comparison.lower.push((*id).to_owned());
            } else if difference > rounding {
                comparison.higher.push((*id).to_owned());
            }
            comparison.differences.push(difference);
            groups.push(group);
            comparison.cases += 1;
            comparison.baseline_n += before.len();
            comparison.n += after.len();
            pairs.push((before, after.as_slice()));
        }
        let gone = before.cases.iter().filter(|(id, _)| !after.has(id));
        comparison
            .uncompared
            .extend(gone.map(|(id, _)| (*id).to_owned()));

        comparison.grouping = stats::Grouping::new(groups);

        if !pairs.is_empty() {
            let count = as_f64(pairs.len());
            let p_value = if comparison.grouping.shared() {
                sign_flip(&comparison.grouping.sums(&comparison.differences), rounding)
            } else {
                p_value(&pairs, rounding)
            };
            comparison.change = Some(Change {
                before: pairs.iter().map(|(before, _)| mean(before)).sum::<f64>() / count,
                after: pairs.iter().map(|(_, after)| mean(after)).sum::<f64>() / count,
                p_value,
            });
        }
        comparison
    }
}

impl Paired {
    /// How many cases were compared, and in how many groups if any share one.
    fn cases_text(&self) -> String {
        if self.grouping.shared() {
            let groups = self.grouping.groups();
            let noun = if groups == 1 { "group" } else { "groups" };
            format!("{} in {groups} {noun}", self.cases)
        } else {
            self.cases.to_string()
        }
    }

    /// How many times larger the groups make the variance of the mean change, or 1 without
    /// groups or variation.
    fn design_effect(&self) -> f64 {
        let differences = &self.differences;
        let unrelated = stats::sample_variance(differences) / as_f64(differences.len().max(1));
        if !self.grouping.shared() || unrelated <= 0.0 {
            return 1.0;
        }
        (self.grouping.variance_of_mean(differences, 0.0) / unrelated).max(1.0)
    }
}

impl ScorerComparison {
    /// The scorer's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many cases were compared.
    pub fn cases(&self) -> usize {
        self.paired.cases
    }

    /// How many [groups](crate::Case::group) the compared cases are in, counting each case
    /// without one as a group of its own.
    pub fn groups(&self) -> usize {
        self.paired.grouping.groups()
    }

    /// How many scored runs of the compared cases the baseline has.
    pub fn baseline_n(&self) -> usize {
        self.paired.baseline_n
    }

    /// How many scored runs of the compared cases the report has. If this is below
    /// [`baseline_n`](Self::baseline_n) with the same number of trials, some ended in errors.
    pub fn n(&self) -> usize {
        self.paired.n
    }

    /// The baseline's mean score over the compared cases, or `None` if there are none.
    pub fn baseline_mean(&self) -> Option<f64> {
        self.paired.change.map(|change| change.before)
    }

    /// The report's mean score over the compared cases, or `None` if there are none.
    pub fn mean(&self) -> Option<f64> {
        self.paired.change.map(|change| change.after)
    }

    /// How often chance alone would move the mean at least this far, up or down, from 0 to 1.
    /// `None` if no case was compared.
    ///
    /// This is a permutation test. If nothing changed, a case's old and new scores are
    /// interchangeable, so it shuffles them within each case 10,000 times and counts. The same two
    /// reports always give the same value. When every compared case has one score of 0 or 1 in
    /// each report, the shuffles can only swap a case's two scores, so it is worked out exactly
    /// instead, as the sign test.
    ///
    /// When some cases share a [group](crate::Case::group), the group is what moves together: the
    /// test flips the sign of each group's total change instead, every way when there are up to 16
    /// groups that changed and 10,000 times at random otherwise.
    ///
    /// It can only be small with enough runs. If every score goes from 1 to 0, it takes 6 cases
    /// with one trial, or 1 case with 4 trials, to get below 0.05.
    pub fn p_value(&self) -> Option<f64> {
        self.paired.change.map(|change| change.p_value)
    }

    /// How far the mean moved: the report's mean less the baseline's, from -1 to 1, or `None` if no
    /// case was compared. It is also the mean of each compared case's own change.
    pub fn difference(&self) -> Option<f64> {
        self.paired
            .change
            .map(|change| change.after - change.before)
    }

    /// A 95% confidence interval for the [`difference`](Self::difference), as its low and high
    /// end, or `None` if no case was compared. It says how large the change would be over many
    /// more cases like these, so it shows whether a change is big enough to matter.
    ///
    /// It is a paired Student's t interval on each case's change, with one more case's worth of the
    /// widest spread the difference allows mixed in, so that a few cases that all moved alike don't
    /// leave no doubt. It never goes outside -1 to 1. When some cases share a
    /// [group](crate::Case::group), it counts each group as one unit, as
    /// [`ScorerReport::interval`](crate::ScorerReport::interval) does.
    ///
    /// The [`verdict`](Self::verdict) is about these cases and this interval about others, so the
    /// two can disagree: when a few cases drop hard and the rest don't move, the verdict can be
    /// sure while the interval still reaches 0.
    pub fn difference_interval(&self) -> Option<(f64, f64)> {
        let differences = &self.paired.differences;
        if differences.is_empty() {
            return None;
        }
        let cases = differences.len();
        let mean = stats::mean(differences);
        // No differences from -1 to 1 with this mean spread out more than this.
        let widest = 1.0 - mean.powi(2);
        let grouping = &self.paired.grouping;
        let margin = if grouping.shared() {
            let of_mean = grouping.variance_of_mean(differences, widest);
            stats::t_975(grouping.groups() - 1) * of_mean.sqrt()
        } else {
            let spread = stats::sample_variance(differences) * as_f64(cases - 1);
            let variance = (spread + widest) / as_f64(cases);
            stats::t_975(cases - 1) * (variance / as_f64(cases)).sqrt()
        };
        Some(((mean - margin).max(-1.0), (mean + margin).min(1.0)))
    }

    /// Whether the scorer's mean really changed: [`Verdict::Unclear`] unless the
    /// [`p_value`](Self::p_value) is below 0.05. `None` if no case was compared.
    ///
    /// When nothing has changed, up to 1 in 20 verdicts will still say it has. With many scorers,
    /// expect a false alarm now and then.
    pub fn verdict(&self) -> Option<Verdict> {
        self.paired.change.map(Change::verdict)
    }

    /// How many cases like these, with as many trials, a comparison needs to call a change of
    /// `change` in the mean better or worse about 80% of the time. `None` if no case was compared,
    /// or unless `change` is above 0 and at most 1.
    ///
    /// It goes by how much the scores moved from case to case here, with a case that went from 0
    /// to 1 and one that went from 1 to 0 added, so that a first comparison where nothing moved
    /// doesn't promise too much. A first comparison of 20 or 30 cases makes it worth trusting. With
    /// [groups](crate::Case::group), it is for cases in groups like these, and so is larger.
    /// Before any comparison, [`cases_to_detect`](crate::cases_to_detect) gives a number that
    /// holds whatever the scores.
    ///
    /// ```
    /// use evaluate::Report;
    ///
    /// fn cases_to_find_a_small_change(report: &Report<String>, baseline: &Report<String>) {
    ///     for scorer in report.compare(baseline).scorers() {
    ///         if let Some(cases) = scorer.cases_to_detect(0.05) {
    ///             println!("{}: {cases} cases", scorer.name());
    ///         }
    ///     }
    /// }
    /// ```
    pub fn cases_to_detect(&self, change: f64) -> Option<usize> {
        let differences = &self.paired.differences;
        if differences.is_empty() {
            return None;
        }
        let values = || differences.iter().copied().chain([-1.0, 1.0]);
        let n = as_f64(differences.len() + 2);
        let mean = values().sum::<f64>() / n;
        let variance = values().map(|value| (value - mean).powi(2)).sum::<f64>() / n;
        sample_size::to_detect(variance * self.paired.design_effect(), change)
    }

    /// How many of the report's runs ended in an error for this scorer, over all its cases,
    /// compared or not. Errors are left out of everything else here.
    pub fn errors(&self) -> usize {
        self.errors
    }

    /// How many of the report's runs the scorer applied to: the scored ones and the
    /// [errors](Self::errors).
    pub fn runs(&self) -> usize {
        self.runs
    }

    /// The ids of the cases that passed in every scored run of the baseline and fail in at least
    /// one of the report's, in the report's order. They are usually among the
    /// [worse cases](Self::worse_cases), and are what a regression usually looks like. Each may
    /// still be chance, above all with a judge.
    pub fn newly_failing(&self) -> &[String] {
        &self.newly_failing
    }

    /// The ids of the cases whose mean score went down, by any amount. Each may be chance.
    pub fn worse_cases(&self) -> &[String] {
        &self.paired.lower
    }

    /// The ids of the cases whose mean score went up, by any amount. Each may be chance.
    pub fn better_cases(&self) -> &[String] {
        &self.paired.higher
    }

    /// The ids of the cases that the scorer applies to in at least one report, but that don't have
    /// a score in both: the case is new or gone, the scorer is, it skips the case in one of them,
    /// or every trial ended in an error.
    pub fn uncompared_cases(&self) -> &[String] {
        &self.paired.uncompared
    }
}

impl fmt::Display for ScorerComparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, true)
    }
}

impl ScorerComparison {
    /// The summary, with the uncompared cases or without them.
    fn write(&self, f: &mut fmt::Formatter<'_>, uncompared: bool) -> fmt::Result {
        let Some(change) = self.paired.change else {
            return write!(f, "{}: nothing to compare", self.name);
        };
        let Change {
            before,
            after,
            p_value,
        } = change;
        let verdict = match change.verdict() {
            Verdict::Better => "better",
            Verdict::Worse => "worse",
            Verdict::Unclear => "could be chance",
        };
        let (low, high) = self.difference_interval().unwrap_or_default();
        write!(
            f,
            "{}: mean {before:.3} -> {after:.3} ({:+.3}, 95% CI {low:+.3} to {high:+.3}), \
             {verdict} (p = {p_value:.4}, cases: {}, runs: {} -> {})",
            self.name,
            after - before,
            self.paired.cases_text(),
            self.paired.baseline_n,
            self.paired.n
        )?;
        let none = Vec::new();
        // Newly failing cases are worse too, and only listed once.
        let worse: Vec<_> = self
            .paired
            .lower
            .iter()
            .filter(|id| !self.newly_failing.contains(id))
            .cloned()
            .collect();
        let also = if self.newly_failing.is_empty() {
            "worse"
        } else {
            "also worse"
        };
        for (label, ids) in [
            ("newly failing", &self.newly_failing),
            (also, &worse),
            ("better", &self.paired.higher),
            (
                "not compared",
                if uncompared {
                    &self.paired.uncompared
                } else {
                    &none
                },
            ),
        ] {
            if !ids.is_empty() {
                write!(f, "\n  {label}: {}", ids.join(", "))?;
            }
        }
        Ok(())
    }
}

/// Which way a metric went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    /// The mean went up, by more than chance explains.
    Higher,
    /// The mean went down, by more than chance explains.
    Lower,
    /// Chance could explain the change, if there is one.
    Unclear,
}

/// One metric's change from the baseline. Whether higher is better depends on the metric, so there
/// is a [`Trend`] here and no [`Verdict`].
///
/// The means are the mean of each compared case's own mean. [`MetricReport::mean`] weighs every run
/// the same and has all the cases, so it can differ.
///
/// [`MetricReport::mean`]: crate::MetricReport::mean
#[derive(Debug, Clone, PartialEq)]
pub struct MetricComparison {
    name: String,
    paired: Paired,
}

impl MetricComparison {
    fn new(name: &str, before: &ByCase<'_>, after: &ByCase<'_>) -> Self {
        // A metric can be in fractions of a cent or in millions of tokens.
        let values = before.cases.iter().chain(&after.cases);
        let largest = values
            .flat_map(|(_, values)| values)
            .fold(0.0_f64, |largest, value| largest.max(value.abs()));
        Self {
            name: name.to_owned(),
            paired: Paired::new(before, after, ROUNDING * largest),
        }
    }

    /// The metric's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many cases were compared: the ones with a value in both reports.
    pub fn cases(&self) -> usize {
        self.paired.cases
    }

    /// How many [groups](crate::Case::group) the compared cases are in, counting each case
    /// without one as a group of its own.
    pub fn groups(&self) -> usize {
        self.paired.grouping.groups()
    }

    /// How many runs of the compared cases have a value in the baseline.
    pub fn baseline_n(&self) -> usize {
        self.paired.baseline_n
    }

    /// How many runs of the compared cases have a value in the report.
    pub fn n(&self) -> usize {
        self.paired.n
    }

    /// The baseline's mean over the compared cases, or `None` if there are none.
    pub fn baseline_mean(&self) -> Option<f64> {
        self.paired.change.map(|change| change.before)
    }

    /// The report's mean over the compared cases, or `None` if there are none.
    pub fn mean(&self) -> Option<f64> {
        self.paired.change.map(|change| change.after)
    }

    /// How often chance alone would move the mean at least this far, worked out like
    /// [`ScorerComparison::p_value`].
    pub fn p_value(&self) -> Option<f64> {
        self.paired.change.map(|change| change.p_value)
    }

    /// Whether the mean really changed, and which way: [`Trend::Unclear`] unless the
    /// [`p_value`](Self::p_value) is below 0.05. `None` if no case was compared.
    ///
    /// With enough runs, a change can be real and still too small to matter. Look at the means too.
    pub fn trend(&self) -> Option<Trend> {
        self.paired.change.map(Change::trend)
    }

    /// The ids of the cases that have a value in only one of the reports.
    pub fn uncompared_cases(&self) -> &[String] {
        &self.paired.uncompared
    }
}

impl fmt::Display for MetricComparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, true)
    }
}

impl MetricComparison {
    /// The summary, with the uncompared cases or without them.
    fn write(&self, f: &mut fmt::Formatter<'_>, uncompared: bool) -> fmt::Result {
        let Some(change) = self.paired.change else {
            return write!(f, "{}: nothing to compare", self.name);
        };
        let Change {
            before,
            after,
            p_value,
        } = change;
        let trend = match change.trend() {
            Trend::Higher => "higher",
            Trend::Lower => "lower",
            Trend::Unclear => "could be chance",
        };
        write!(
            f,
            "{}: mean {} -> {}",
            self.name,
            short(before),
            short(after)
        )?;
        if before > 0.0 {
            write!(f, " ({:+.1}%)", (after / before - 1.0) * 100.0)?;
        }
        write!(
            f,
            ", {trend} (p = {p_value:.4}, cases: {}, runs: {} -> {})",
            self.paired.cases_text(),
            self.paired.baseline_n,
            self.paired.n
        )?;
        if uncompared && !self.paired.uncompared.is_empty() {
            write!(f, "\n  not compared: {}", self.paired.uncompared.join(", "))?;
        }
        Ok(())
    }
}

/// A scorer's scores or a metric's values for each case, in the report's order.
#[derive(Default)]
struct ByCase<'a> {
    cases: Vec<(&'a str, Vec<f64>)>,
    index: HashMap<&'a str, usize>,
    groups: HashMap<&'a str, &'a str>,
}

impl<'a> ByCase<'a> {
    /// Adds the case if it isn't there yet, and its value if there is one.
    fn add(&mut self, id: &'a str, group: Option<&'a str>, value: Option<f64>) {
        if let Some(group) = group {
            self.groups.insert(id, group);
        }
        let index = *self.index.entry(id).or_insert_with(|| {
            self.cases.push((id, Vec::new()));
            self.cases.len() - 1
        });
        self.cases[index].1.extend(value);
    }

    fn group(&self, id: &str) -> Option<&'a str> {
        self.groups.get(id).copied()
    }

    fn has(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    fn get(&self, id: &str) -> &[f64] {
        self.index.get(id).map_or(&[], |&i| &self.cases[i].1)
    }
}

/// The scores of the scorer at index `scorer`, for each case it applies to. A case with nothing but
/// errors is there too, without any. `None` is a scorer the report doesn't have.
fn scores_by_case<O>(report: &Report<O>, scorer: Option<usize>) -> ByCase<'_> {
    let mut by_case = ByCase::default();
    if let Some(scorer) = scorer {
        for run in report.runs() {
            let outcome = &run.outcomes()[scorer];
            if *outcome != Outcome::Skipped {
                by_case.add(
                    run.case_id(),
                    run.group(),
                    outcome.score().map(Score::value),
                );
            }
        }
    }
    by_case
}

/// The cases that passed every scored run of the scorer in `baseline` and failed at least one in
/// `report`, in the report's order.
fn newly_failing<A, B>(
    baseline: &Report<A>,
    before: Option<usize>,
    report: &Report<B>,
    after: Option<usize>,
) -> Vec<String> {
    let (Some(before), Some(after)) = (before, after) else {
        return Vec::new();
    };
    let (_, passed_before) = passing(baseline, before);
    let (order, passed_after) = passing(report, after);
    order
        .into_iter()
        .filter(|id| passed_before.get(id) == Some(&true) && passed_after.get(id) == Some(&false))
        .map(str::to_owned)
        .collect()
}

/// For each case with a score from the scorer at index `scorer`, whether every scored run passed,
/// and the cases in the report's order.
fn passing<O>(report: &Report<O>, scorer: usize) -> (Vec<&str>, HashMap<&str, bool>) {
    let mut order = Vec::new();
    let mut passed = HashMap::new();
    for run in report.runs() {
        let Some(score) = run.outcomes()[scorer].score() else {
            continue;
        };
        passed
            .entry(run.case_id())
            .and_modify(|all: &mut bool| *all &= score.passed())
            .or_insert_with(|| {
                order.push(run.case_id());
                score.passed()
            });
    }
    (order, passed)
}

/// The values of the metric at index `metric`, for each case that has any.
fn values_by_case<O>(report: &Report<O>, metric: Option<usize>) -> ByCase<'_> {
    let mut by_case = ByCase::default();
    if let Some(metric) = metric {
        for run in report.runs() {
            if let Some(value) = run.metrics()[metric] {
                by_case.add(run.case_id(), run.group(), Some(value));
            }
        }
    }
    by_case
}

/// A two-sided permutation test on the mean change per case, shuffling within each case. Each pair
/// is a case's scores before and after.
fn p_value(pairs: &[(&[f64], &[f64])], rounding: f64) -> f64 {
    if let Some(p) = sign_test(pairs) {
        return p;
    }
    let observed: f64 = pairs
        .iter()
        .map(|(before, after)| mean(after) - mean(before))
        .sum();
    let at_least = observed.abs() - rounding;

    let mut pools: Vec<Pool> = pairs
        .iter()
        .map(|(before, after)| Pool::new(before, after))
        // Shuffling equal scores changes nothing.
        .filter(|pool| {
            pool.scores
                .iter()
                .any(|score| (score - pool.scores[0]).abs() > rounding)
        })
        .collect();
    let mut random = Random(0);
    let mut as_large = 0;
    for _ in 0..SHUFFLES {
        let change: f64 = pools.iter_mut().map(|pool| pool.shuffle(&mut random)).sum();
        if change.abs() >= at_least {
            as_large += 1;
        }
    }
    // The real arrangement counts as one of the shuffles, so this is never 0.
    as_f64(as_large + 1) / as_f64(SHUFFLES + 1)
}

/// A two-sided test that flips the sign of each group's total change: every way when few groups
/// changed, and at random otherwise.
fn sign_flip(sums: &[f64], rounding: f64) -> f64 {
    /// Up to this many groups that changed, every way of flipping them is counted.
    const EXACT: usize = 16;
    let at_least = sums.iter().sum::<f64>().abs() - rounding;
    // Flipping a group that didn't change changes nothing.
    let moved: Vec<_> = sums
        .iter()
        .copied()
        .filter(|sum| sum.abs() > rounding)
        .collect();
    let flipped = |signs: &mut dyn FnMut() -> bool| -> f64 {
        moved
            .iter()
            .map(|sum| if signs() { -sum } else { *sum })
            .sum()
    };
    if moved.len() <= EXACT {
        let ways = 1_u32 << moved.len();
        let as_large = (0..ways)
            .filter(|&way| {
                let mut bit = 0;
                let total = flipped(&mut || {
                    bit += 1;
                    way >> (bit - 1) & 1 == 1
                });
                total.abs() >= at_least
            })
            .count();
        return as_f64(as_large) / f64::from(ways);
    }
    let mut random = Random(0);
    let as_large = (0..SHUFFLES)
        .filter(|_| flipped(&mut || random.next() & 1 == 1).abs() >= at_least)
        .count();
    // The real signs count as one of the draws, so this is never 0.
    as_f64(as_large + 1) / as_f64(SHUFFLES + 1)
}

/// The exact two-sided sign test, when every case has one score of 0 or 1 on each side. Shuffling
/// can then only swap a case's two scores, so the permutation test is this, without the noise.
/// `None` for any other scores.
fn sign_test(pairs: &[(&[f64], &[f64])]) -> Option<f64> {
    #[expect(
        clippy::float_cmp,
        reason = "a score of exactly 0 or 1 is what is asked"
    )]
    let pass_or_fail = |scores: &[f64]| scores.len() == 1 && (scores[0] == 0.0 || scores[0] == 1.0);
    if !pairs
        .iter()
        .all(|(before, after)| pass_or_fail(before) && pass_or_fail(after))
    {
        return None;
    }
    let up = pairs
        .iter()
        .filter(|(before, after)| after[0] > before[0])
        .count();
    let down = pairs
        .iter()
        .filter(|(before, after)| after[0] < before[0])
        .count();
    let moved = up + down;
    // Twice the chance of at most this few moves the rarer way, in fair coin tosses. In logs, so
    // that thousands of cases don't underflow.
    let mut log_term = -as_f64(moved) * std::f64::consts::LN_2;
    let mut tail = log_term.exp();
    for j in 1..=up.min(down) {
        log_term += (as_f64(moved - j + 1) / as_f64(j)).ln();
        tail += log_term.exp();
    }
    Some((2.0 * tail).min(1.0))
}

/// A case's scores from both reports. Debug builds run evals too, so `shuffle` does little work:
/// it deals out one side and gets the other side's sum from the total.
struct Pool {
    scores: Vec<f64>,
    total: f64,
    before: usize,
    before_count: f64,
    after_count: f64,
}

impl Pool {
    fn new(before: &[f64], after: &[f64]) -> Self {
        let scores = [before, after].concat();
        Self {
            total: scores.iter().sum(),
            scores,
            before: before.len(),
            before_count: as_f64(before.len()),
            after_count: as_f64(after.len()),
        }
    }

    /// Deals the scores out again at random and returns the change in their mean.
    fn shuffle(&mut self, random: &mut Random) -> f64 {
        let mut sum = 0.0;
        for i in 0..self.before {
            let j = i + random.below(self.scores.len() - i);
            self.scores.swap(i, j);
            sum += self.scores[i];
        }
        (self.total - sum) / self.after_count - sum / self.before_count
    }
}

/// `SplitMix64`. A fixed seed makes the same comparison give the same answer every time.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from 0 up to but not including `limit`, which is far too small for the remainder
    /// to favour any of them noticeably.
    fn below(&mut self, limit: usize) -> usize {
        let remainder = self.next() % u64::try_from(limit).expect("usize fits in u64");
        usize::try_from(remainder).expect("it is below a usize")
    }
}

fn mean(scores: &[f64]) -> f64 {
    scores.iter().sum::<f64>() / as_f64(scores.len())
}
