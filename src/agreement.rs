use std::fmt;

use crate::report::{as_f64, distinct};
use crate::stats;
use crate::{Outcome, Report, Score};

impl<O> Report<O> {
    /// How well one scorer agrees with another, the `truth`, on the same runs. `None` if the report
    /// doesn't have both scorers.
    ///
    /// Use it to test a judge. Take a saved report with one trial, label its answers yourself, and
    /// score it again with the judge and a check that passes on your label:
    ///
    /// ```
    /// use evaluate::{Agreement, Case, Error, Eval, Judge, Report, Rubric};
    ///
    /// async fn test_judge(
    ///     saved: Report<String>,
    ///     judge: impl Judge,
    /// ) -> Result<Option<Agreement>, Error> {
    ///     // The saved report's cases, and whether you find each answer polite.
    ///     let cases = [
    ///         Case::new("late", "Where is my order?").with_expected(true),
    ///         Case::new("refund", "I want my money back.").with_expected(false),
    ///     ];
    ///     let not_called = async |_: &&str| Err(Error::subject("rescoring doesn't call this"));
    ///
    ///     let report = Eval::new(cases, not_called)
    ///         .check("human", |run| run.case.expected == Some(true))
    ///         .scorer(Rubric::new("polite", "The answer is polite.", judge).without_expected())
    ///         .rescore(saved)
    ///         .await?;
    ///     Ok(report.agreement("human", "polite"))
    /// }
    /// ```
    ///
    /// It works for any yes-or-no question, such as whether an email is spam: one check passes when
    /// the answer is yes, and another when the subject says it is.
    ///
    /// Only runs that both scored count, and every trial counts as a run.
    pub fn agreement(&self, truth: &str, scorer: &str) -> Option<Agreement> {
        let index = |name| self.scorers().iter().position(|s| s.name() == name);
        let (truth_index, scorer_index) = (index(truth)?, index(scorer)?);
        let mut agreement = Agreement {
            truth: truth.to_owned(),
            scorer: scorer.to_owned(),
            both_pass: 0,
            both_fail: 0,
            false_passes: Vec::new(),
            false_fails: Vec::new(),
        };
        for run in self.runs() {
            let passed = |i: usize| Outcome::score(&run.outcomes()[i]).map(Score::passed);
            match (passed(truth_index), passed(scorer_index)) {
                (Some(true), Some(true)) => agreement.both_pass += 1,
                (Some(false), Some(false)) => agreement.both_fail += 1,
                (Some(false), Some(true)) => agreement.false_passes.push(run.case_id().to_owned()),
                (Some(true), Some(false)) => agreement.false_fails.push(run.case_id().to_owned()),
                (None, _) | (_, None) => {}
            }
        }
        Some(agreement)
    }
}

/// How well a scorer agrees with another one that is taken to be right, made by
/// [`Report::agreement`].
///
/// [`accuracy`](Self::accuracy) alone can mislead: if 95% of the answers are good, a judge that
/// passes everything is right 95% of the time. Look at [`specificity`](Self::specificity) and
/// [`kappa`](Self::kappa) too, which are both 0 for that judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreement {
    truth: String,
    scorer: String,
    both_pass: usize,
    both_fail: usize,
    /// The case of each run.
    false_passes: Vec<String>,
    false_fails: Vec<String>,
}

impl Agreement {
    /// How many runs both scorers scored.
    pub fn n(&self) -> usize {
        self.both_pass + self.both_fail + self.false_passes() + self.false_fails()
    }

    /// How many runs both passed (true positives).
    pub fn both_pass(&self) -> usize {
        self.both_pass
    }

    /// How many runs both failed (true negatives).
    pub fn both_fail(&self) -> usize {
        self.both_fail
    }

    /// How many runs the scorer passed and the truth failed (false positives).
    pub fn false_passes(&self) -> usize {
        self.false_passes.len()
    }

    /// How many runs the scorer failed and the truth passed (false negatives).
    pub fn false_fails(&self) -> usize {
        self.false_fails.len()
    }

    /// The ids of the cases with a [false pass](Self::false_passes), each listed once.
    pub fn false_pass_cases(&self) -> Vec<&str> {
        distinct(self.false_passes.iter().map(String::as_str))
    }

    /// The ids of the cases with a [false fail](Self::false_fails), each listed once.
    pub fn false_fail_cases(&self) -> Vec<&str> {
        distinct(self.false_fails.iter().map(String::as_str))
    }

    /// The share of runs where the two agree, or `None` without runs.
    pub fn accuracy(&self) -> Option<f64> {
        share(self.both_pass + self.both_fail, self.n())
    }

    /// The share of the scorer's passes that are right, or `None` if it passed nothing.
    pub fn precision(&self) -> Option<f64> {
        share(self.both_pass, self.both_pass + self.false_passes())
    }

    /// The share of good runs that the scorer passed, or `None` if there are no good runs.
    pub fn recall(&self) -> Option<f64> {
        share(self.both_pass, self.both_pass + self.false_fails())
    }

    /// The share of bad runs that the scorer failed, or `None` if there are no bad runs. For a
    /// judge, this is how many of the bad answers it catches.
    pub fn specificity(&self) -> Option<f64> {
        share(self.both_fail, self.both_fail + self.false_passes())
    }

    /// The F1 score: the harmonic mean of [`precision`](Self::precision) and
    /// [`recall`](Self::recall). `None` if neither scorer passed anything.
    pub fn f1(&self) -> Option<f64> {
        let wrong = self.false_passes() + self.false_fails();
        share(2 * self.both_pass, 2 * self.both_pass + wrong)
    }

    /// Cohen's kappa: how much better they agree than two scorers with the same pass rates would by
    /// luck. 1 is full agreement, 0 is no better than luck, and below 0 is worse.
    ///
    /// `None` without runs, or if both gave every run the same verdict, since luck explains that
    /// too.
    pub fn kappa(&self) -> Option<f64> {
        let accuracy = self.accuracy()?;
        let truth_passes = share(self.both_pass + self.false_fails(), self.n())?;
        let scorer_passes = share(self.both_pass + self.false_passes(), self.n())?;
        let luck = truth_passes * scorer_passes + (1.0 - truth_passes) * (1.0 - scorer_passes);
        (luck < 1.0).then_some((accuracy - luck) / (1.0 - luck))
    }

    /// A 95% confidence interval for the [`recall`](Self::recall), also known as sensitivity, as
    /// its low and high end: the Wilson score interval. `None` if there are no good runs.
    ///
    /// With 20 good runs, a recall of 0.9 could well be 0.7, so label enough runs of each kind.
    pub fn recall_interval(&self) -> Option<(f64, f64)> {
        stats::wilson(self.both_pass, self.both_pass + self.false_fails())
    }

    /// A 95% confidence interval for the [`specificity`](Self::specificity), as its low and high
    /// end: the Wilson score interval. `None` if there are no bad runs.
    pub fn specificity_interval(&self) -> Option<(f64, f64)> {
        stats::wilson(self.both_fail, self.both_fail + self.false_passes())
    }

    /// Youden's J: [`recall`](Self::recall) plus [`specificity`](Self::specificity), less 1. It is
    /// 1 for a scorer that is always right, and 0 for one whose verdict says nothing about the
    /// truth, however often it passes. `None` without good runs and bad runs.
    ///
    /// Below 0.2, the scorer tells good from bad too poorly for
    /// [`corrected_pass_rate`](Self::corrected_pass_rate) to work.
    pub fn youden(&self) -> Option<f64> {
        Some(self.recall()? + self.specificity()? - 1.0)
    }

    /// Scott's pi: like [`kappa`](Self::kappa), but luck is worked out from the two scorers' pass
    /// rates pooled. When nearly every answer is good, kappa can be high for a scorer that still
    /// misses most bad answers, and pi is the more cautious of the two.
    ///
    /// `None` without runs, or if both gave every run the same verdict.
    pub fn scott_pi(&self) -> Option<f64> {
        let accuracy = self.accuracy()?;
        let truth_passes = share(self.both_pass + self.false_fails(), self.n())?;
        let scorer_passes = share(self.both_pass + self.false_passes(), self.n())?;
        let pooled = f64::midpoint(truth_passes, scorer_passes);
        let luck = pooled.powi(2) + (1.0 - pooled).powi(2);
        (luck < 1.0).then_some((accuracy - luck) / (1.0 - luck))
    }

    /// The share of answers that are really good, from a scorer that passed `passed` of `n` other
    /// runs, allowing for the mistakes it makes here. A judge that passes bad answers makes a pass
    /// rate look better than it is, and this takes that back out.
    ///
    /// It is the Rogan–Gladen estimate: the pass rate plus the specificity less 1, over Youden's J,
    /// kept within 0 and 1. The runs labelled here have to be like the other runs, such as a random
    /// sample of them.
    ///
    /// `None` without `n`, without good and bad runs here, or when [`youden`](Self::youden) is
    /// below 0.2.
    ///
    /// ```
    /// use evaluate::Report;
    ///
    /// /// The share of polite answers in a new report, which only the judge scored.
    /// fn polite(labelled: &Report<String>, new: &Report<String>) -> Option<f64> {
    ///     let agreement = labelled.agreement("human", "polite")?;
    ///     let judge = new.scorers().iter().find(|scorer| scorer.name() == "polite")?;
    ///     let passed = judge.n() - judge.failures().len();
    ///     agreement.corrected_pass_rate(passed, judge.n())
    /// }
    /// ```
    pub fn corrected_pass_rate(&self, passed: usize, n: usize) -> Option<f64> {
        let j = self.correctable(n)?;
        let pass_rate = as_f64(passed) / as_f64(n);
        Some(((pass_rate + self.specificity()? - 1.0) / j).clamp(0.0, 1.0))
    }

    /// A 95% confidence interval for the [`corrected_pass_rate`](Self::corrected_pass_rate), as its
    /// low and high end, under the same conditions.
    ///
    /// It carries the doubt from both sides: the other runs' pass rate, and the recall and
    /// specificity measured here. That is the variance of Lee et al. (2025), with one pass and one
    /// fail added to each count so that a count of none or all still leaves doubt. With few
    /// labelled runs, the labels are most of the width.
    pub fn corrected_pass_rate_interval(&self, passed: usize, n: usize) -> Option<(f64, f64)> {
        self.correctable(n)?;
        let adjusted = |part: usize, whole: usize| {
            let whole = as_f64(whole + 2);
            ((as_f64(part) + 1.0) / whole, whole)
        };
        let (pass_rate, n) = adjusted(passed, n);
        let (recall, good) = adjusted(self.both_pass, self.both_pass + self.false_fails());
        let (specificity, bad) = adjusted(self.both_fail, self.both_fail + self.false_passes());
        let j = recall + specificity - 1.0;
        let rate = ((pass_rate + specificity - 1.0) / j).clamp(0.0, 1.0);
        let variance = (pass_rate * (1.0 - pass_rate) / n
            + (1.0 - rate).powi(2) * specificity * (1.0 - specificity) / bad
            + rate.powi(2) * recall * (1.0 - recall) / good)
            / j.powi(2);
        let margin = stats::Z_975 * variance.sqrt();
        Some(((rate - margin).max(0.0), (rate + margin).min(1.0)))
    }

    /// Youden's J, if a pass rate over `n` runs can be corrected with it.
    fn correctable(&self, n: usize) -> Option<f64> {
        let j = self.youden()?;
        (n > 0 && j >= MIN_YOUDEN).then_some(j)
    }
}

/// Below this Youden's J, correcting a pass rate divides by too little to be worth it.
const MIN_YOUDEN: f64 = 0.2;

impl fmt::Display for Agreement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} against {}: ", self.scorer, self.truth)?;
        let Some(accuracy) = self.accuracy() else {
            return f.write_str("nothing to compare");
        };
        let agreed = self.both_pass + self.both_fail;
        write!(
            f,
            "agreed on {agreed}/{} ({:.1}%)",
            self.n(),
            accuracy * 100.0
        )?;
        if let Some(kappa) = self.kappa() {
            write!(f, ", kappa {kappa:.3}")?;
        }
        if let Some(pi) = self.scott_pi() {
            write!(f, ", Scott's pi {pi:.3}")?;
        }
        let good = self.both_pass + self.false_fails();
        let bad = self.both_fail + self.false_passes();
        let percent = |interval: Option<(f64, f64)>| match interval {
            Some((low, high)) => format!(" (95% CI {:.0}-{:.0}%)", low * 100.0, high * 100.0),
            None => String::new(),
        };
        write!(
            f,
            "\n  passed {}/{good} good{} and failed {}/{bad} bad{}",
            self.both_pass,
            percent(self.recall_interval()),
            self.both_fail,
            percent(self.specificity_interval()),
        )?;
        if let Some(j) = self.youden() {
            write!(f, "\n  Youden's J {j:.3}")?;
            if j < MIN_YOUDEN {
                f.write_str(": too low to correct a pass rate with")?;
            }
        }
        for (label, ids) in [
            ("wrongly passed", self.false_pass_cases()),
            ("wrongly failed", self.false_fail_cases()),
        ] {
            if !ids.is_empty() {
                write!(f, "\n  {label}: {}", ids.join(", "))?;
            }
        }
        Ok(())
    }
}

fn share(part: usize, whole: usize) -> Option<f64> {
    (whole > 0).then(|| as_f64(part) / as_f64(whole))
}
