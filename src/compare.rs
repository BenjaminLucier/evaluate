use std::collections::{BTreeSet, HashMap};
use std::fmt;

use crate::report::as_f64;
use crate::{Outcome, Report, ScorerReport};

/// How many times the permutation test reshuffles the scores.
const SHUFFLES: usize = 10_000;

/// Below this p-value, a change is taken to be real.
const SIGNIFICANT: f64 = 0.05;

/// Differences this small come from rounding.
const ROUNDING: f64 = 1e-9;

impl<O> Report<O> {
    /// Compares this report with an earlier one, scorer by scorer and case by case.
    ///
    /// Scorers are matched by name and cases by id. Only cases that both reports have a score for
    /// are compared, and errors are left out. So an outage can hide a change: a check in CI should
    /// look at the errors and the uncompared cases too.
    ///
    /// ```
    /// use evaluate::{Report, Verdict};
    ///
    /// /// Whether everything was scored and compared, and nothing got worse.
    /// fn passes(report: &Report<String>, baseline: &Report<String>) -> bool {
    ///     let comparison = report.compare(baseline);
    ///     report.scorers().iter().all(|scorer| scorer.errors().is_empty())
    ///         && comparison.scorers().iter().all(|scorer| {
    ///             scorer.uncompared_cases().is_empty() && scorer.verdict() != Some(Verdict::Worse)
    ///         })
    /// }
    /// ```
    pub fn compare<B>(&self, baseline: &Report<B>) -> Comparison {
        let names = self.scorers().iter().map(ScorerReport::name);
        let gone = baseline
            .scorers()
            .iter()
            .map(ScorerReport::name)
            .filter(|name| index_of(self, name).is_none());
        let scorers = names
            .chain(gone)
            .map(|name| {
                ScorerComparison::new(
                    name,
                    &scores_by_case(baseline, index_of(baseline, name)),
                    &scores_by_case(self, index_of(self, name)),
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
        Comparison { metadata, scorers }
    }
}

fn index_of<O>(report: &Report<O>, scorer: &str) -> Option<usize> {
    report.scorers().iter().position(|s| s.name() == scorer)
}

/// How a [`Report`] differs from an earlier one, made by [`Report::compare`].
///
/// Its [`Display`](fmt::Display) output is a summary to print.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    metadata: Vec<MetadataChange>,
    scorers: Vec<ScorerComparison>,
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
}

impl fmt::Display for Comparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for MetadataChange { key, before, after } in &self.metadata {
            let [before, after] =
                [before, after].map(|value| value.as_deref().unwrap_or("not set"));
            writeln!(f, "metadata {key}: {before} -> {after}")?;
        }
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
/// [`ScorerReport::mean`].
#[derive(Debug, Clone, PartialEq)]
pub struct ScorerComparison {
    name: String,
    cases: usize,
    baseline_n: usize,
    n: usize,
    change: Option<Change>,
    worse: Vec<String>,
    better: Vec<String>,
    uncompared: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
    before: f64,
    after: f64,
    p_value: f64,
}

impl Change {
    fn verdict(self) -> Verdict {
        if self.p_value >= SIGNIFICANT {
            Verdict::Unclear
        } else if self.after > self.before {
            Verdict::Better
        } else {
            Verdict::Worse
        }
    }
}

impl ScorerComparison {
    fn new(name: &str, before: &ByCase<'_>, after: &ByCase<'_>) -> Self {
        let mut comparison = Self {
            name: name.to_owned(),
            cases: 0,
            baseline_n: 0,
            n: 0,
            change: None,
            worse: Vec::new(),
            better: Vec::new(),
            uncompared: Vec::new(),
        };
        let mut pairs = Vec::new();
        for (id, after) in &after.cases {
            let before = before.get(id);
            if before.is_empty() || after.is_empty() {
                comparison.uncompared.push((*id).to_owned());
                continue;
            }
            let difference = mean(after) - mean(before);
            if difference < -ROUNDING {
                comparison.worse.push((*id).to_owned());
            } else if difference > ROUNDING {
                comparison.better.push((*id).to_owned());
            }
            comparison.cases += 1;
            comparison.baseline_n += before.len();
            comparison.n += after.len();
            pairs.push((before, after.as_slice()));
        }
        let gone = before.cases.iter().filter(|(id, _)| !after.has(id));
        comparison
            .uncompared
            .extend(gone.map(|(id, _)| (*id).to_owned()));

        if !pairs.is_empty() {
            let count = as_f64(pairs.len());
            comparison.change = Some(Change {
                before: pairs.iter().map(|(before, _)| mean(before)).sum::<f64>() / count,
                after: pairs.iter().map(|(_, after)| mean(after)).sum::<f64>() / count,
                p_value: p_value(&pairs),
            });
        }
        comparison
    }

    /// The scorer's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many cases were compared.
    pub fn cases(&self) -> usize {
        self.cases
    }

    /// How many scored runs of the compared cases the baseline has.
    pub fn baseline_n(&self) -> usize {
        self.baseline_n
    }

    /// How many scored runs of the compared cases the report has. If this is below
    /// [`baseline_n`](Self::baseline_n) with the same number of trials, some ended in errors.
    pub fn n(&self) -> usize {
        self.n
    }

    /// The baseline's mean score over the compared cases, or `None` if there are none.
    pub fn baseline_mean(&self) -> Option<f64> {
        self.change.map(|change| change.before)
    }

    /// The report's mean score over the compared cases, or `None` if there are none.
    pub fn mean(&self) -> Option<f64> {
        self.change.map(|change| change.after)
    }

    /// How often chance alone would move the mean at least this far, up or down, from 0 to 1.
    /// `None` if no case was compared.
    ///
    /// This is a permutation test. If nothing changed, a case's old and new scores are
    /// interchangeable, so it shuffles them within each case 10,000 times and counts. The same two
    /// reports always give the same value.
    ///
    /// It can only be small with enough runs. If every score goes from 1 to 0, it takes 6 cases
    /// with one trial, or 1 case with 4 trials, to get below 0.05.
    pub fn p_value(&self) -> Option<f64> {
        self.change.map(|change| change.p_value)
    }

    /// Whether the scorer's mean really changed: [`Verdict::Unclear`] unless the
    /// [`p_value`](Self::p_value) is below 0.05. `None` if no case was compared.
    ///
    /// When nothing has changed, up to 1 in 20 verdicts will still say it has. With many scorers,
    /// expect a false alarm now and then.
    pub fn verdict(&self) -> Option<Verdict> {
        self.change.map(Change::verdict)
    }

    /// The ids of the cases whose mean score went down, by any amount. Each may be chance.
    pub fn worse_cases(&self) -> &[String] {
        &self.worse
    }

    /// The ids of the cases whose mean score went up, by any amount. Each may be chance.
    pub fn better_cases(&self) -> &[String] {
        &self.better
    }

    /// The ids of the cases that the scorer applies to in at least one report, but that don't have
    /// a score in both: the case is new or gone, the scorer is, it skips the case in one of them,
    /// or every trial ended in an error.
    pub fn uncompared_cases(&self) -> &[String] {
        &self.uncompared
    }
}

impl fmt::Display for ScorerComparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(change) = self.change else {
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
        write!(
            f,
            "{}: mean {before:.3} -> {after:.3}, {verdict} \
             (p = {p_value:.4}, cases: {}, runs: {} -> {})",
            self.name, self.cases, self.baseline_n, self.n
        )?;
        for (label, ids) in [
            ("worse", &self.worse),
            ("better", &self.better),
            ("not compared", &self.uncompared),
        ] {
            if !ids.is_empty() {
                write!(f, "\n  {label}: {}", ids.join(", "))?;
            }
        }
        Ok(())
    }
}

/// One scorer's scores for each case it applies to, in the report's order. A case with nothing but
/// errors is there too, without any.
struct ByCase<'a> {
    cases: Vec<(&'a str, Vec<f64>)>,
    index: HashMap<&'a str, usize>,
}

impl ByCase<'_> {
    fn has(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    fn get(&self, id: &str) -> &[f64] {
        self.index.get(id).map_or(&[], |&i| &self.cases[i].1)
    }
}

/// The scores of the scorer at index `scorer`. `None` is a scorer the report doesn't have.
fn scores_by_case<O>(report: &Report<O>, scorer: Option<usize>) -> ByCase<'_> {
    let mut by_case = ByCase {
        cases: Vec::new(),
        index: HashMap::new(),
    };
    let Some(scorer) = scorer else {
        return by_case;
    };
    for run in report.runs() {
        let outcome = &run.outcomes()[scorer];
        if *outcome == Outcome::Skipped {
            continue;
        }
        let index = *by_case.index.entry(run.case_id()).or_insert_with(|| {
            by_case.cases.push((run.case_id(), Vec::new()));
            by_case.cases.len() - 1
        });
        if let Some(score) = outcome.score() {
            by_case.cases[index].1.push(score.value());
        }
    }
    by_case
}

/// A two-sided permutation test on the mean change per case, shuffling within each case. Each pair
/// is a case's scores before and after.
fn p_value(pairs: &[(&[f64], &[f64])]) -> f64 {
    let observed: f64 = pairs
        .iter()
        .map(|(before, after)| mean(after) - mean(before))
        .sum();
    let at_least = observed.abs() - ROUNDING;

    let mut pools: Vec<Pool> = pairs
        .iter()
        .map(|(before, after)| Pool::new(before, after))
        // Shuffling equal scores changes nothing.
        .filter(|pool| {
            pool.scores
                .iter()
                .any(|score| (score - pool.scores[0]).abs() > ROUNDING)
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
