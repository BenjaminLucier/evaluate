use std::fmt;

use crate::report::as_f64;
use crate::{Comparison, Verdict};

/// What a [`Comparison`] has to show for a check in CI to pass. Turning the result into an exit
/// code is up to the caller.
///
/// By default every scorer has to compare every case, have no errors and not get
/// [worse](Verdict::Worse). Each can be relaxed.
///
/// ```
/// use evaluate::{Gate, Report};
///
/// fn check(report: &Report<String>, baseline: &Report<String>) -> Result<(), evaluate::Breaches> {
///     let comparison = report.compare(baseline);
///     println!("{comparison}");
///     // Up to 2% of runs can time out, and a drop of up to 0.03 is fine.
///     Gate::new().errors(0.02).margin(0.03).check(&comparison)
/// }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    errors: f64,
    margin: Option<f64>,
    uncompared: bool,
    same: Vec<String>,
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

impl Gate {
    /// A gate that lets nothing through: no errors, no uncompared cases, nothing worse.
    pub fn new() -> Self {
        Self {
            errors: 0.0,
            margin: None,
            uncompared: false,
            same: Vec::new(),
        }
    }

    /// Lets up to this share of each scorer's [runs](crate::ScorerComparison::runs) in the report
    /// end in errors, from 0 to 1.
    #[must_use]
    pub fn errors(mut self, share: f64) -> Self {
        self.errors = share;
        self
    }

    /// Lets the mean drop by up to `margin`, if the evidence says so: instead of failing on a
    /// verdict of worse, the gate fails unless the low end of the
    /// [difference's interval](crate::ScorerComparison::difference_interval) is at least
    /// `-margin`.
    ///
    /// That is stricter as well as looser. A small drop that is surely real passes. But so few
    /// cases that the interval reaches past the margin fail, even when nothing changed: the
    /// comparison can't show that the drop is small. Also known as a non-inferiority test.
    #[must_use]
    pub fn margin(mut self, margin: f64) -> Self {
        self.margin = Some(margin);
        self
    }

    /// Lets cases go uncompared, for when cases were added or removed on purpose. A scorer that
    /// compared no case at all still fails.
    #[must_use]
    pub fn allow_uncompared(mut self) -> Self {
        self.uncompared = true;
        self
    }

    /// Fails when the [metadata](crate::Report::metadata) under `key` differs from the
    /// baseline's, or only one of them has it. Use it for what has to match for the comparison to
    /// mean anything, such as the judge's model: a stricter judge looks like worse outputs.
    ///
    /// ```
    /// use evaluate::{Breaches, Gate, Report};
    ///
    /// fn check(report: &Report<String>, baseline: &Report<String>) -> Result<(), Breaches> {
    ///     Gate::new().same("judge").check(&report.compare(baseline))
    /// }
    /// ```
    #[must_use]
    pub fn same(mut self, key: impl Into<String>) -> Self {
        self.same.push(key.into());
        self
    }

    /// Checks the metadata the gate needs to be the [same](Self::same), then each scorer of the
    /// comparison. Metrics aren't checked, since higher can be better or
    /// worse.
    ///
    /// # Errors
    ///
    /// [`Breaches`] listing every way the comparison fell short: the metadata that differs, in
    /// the order the gate was given its keys, then the scorers', in the order of the
    /// comparison's scorers.
    pub fn check(&self, comparison: &Comparison) -> Result<(), Breaches> {
        let mut breaches = Vec::new();
        for key in &self.same {
            if let Some(change) = comparison
                .metadata_changes()
                .iter()
                .find(|change| change.key() == key)
            {
                breaches.push(Breach::Metadata {
                    key: key.clone(),
                    before: change.before().map(str::to_owned),
                    after: change.after().map(str::to_owned),
                });
            }
        }
        for scorer in comparison.scorers() {
            let name = || scorer.name().to_owned();
            if scorer.cases() == 0 {
                breaches.push(Breach::NothingCompared { scorer: name() });
                continue;
            }
            match (self.margin, scorer.difference_interval()) {
                (Some(margin), Some((low, _))) if low < -margin => {
                    breaches.push(Breach::PastMargin {
                        scorer: name(),
                        low,
                        margin,
                    });
                }
                (None, _) if scorer.verdict() == Some(Verdict::Worse) => {
                    breaches.push(Breach::Worse {
                        scorer: name(),
                        p_value: scorer.p_value().unwrap_or(1.0),
                    });
                }
                _ => {}
            }
            if !self.uncompared && !scorer.uncompared_cases().is_empty() {
                breaches.push(Breach::Uncompared {
                    scorer: name(),
                    cases: scorer.uncompared_cases().to_vec(),
                });
            }
            let runs = scorer.runs();
            let over_budget = runs > 0 && as_f64(scorer.errors()) > self.errors * as_f64(runs);
            if over_budget {
                breaches.push(Breach::Errors {
                    scorer: name(),
                    errors: scorer.errors(),
                    runs,
                    budget: self.errors,
                });
            }
        }
        if breaches.is_empty() {
            Ok(())
        } else {
            Err(Breaches(breaches))
        }
    }
}

/// One way a comparison fell short of a [`Gate`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Breach {
    /// Metadata that the gate needs to be the [same](Gate::same) differs from the baseline's.
    Metadata {
        /// The key.
        key: String,
        /// The baseline's value, if it has one.
        before: Option<String>,
        /// The report's value, if it has one.
        after: Option<String>,
    },
    /// The mean went down, by more than chance explains.
    Worse {
        /// The scorer's name.
        scorer: String,
        /// The comparison's [p-value](crate::ScorerComparison::p_value).
        p_value: f64,
    },
    /// The difference's interval reaches below the margin.
    PastMargin {
        /// The scorer's name.
        scorer: String,
        /// The low end of the difference's interval.
        low: f64,
        /// The margin, as given.
        margin: f64,
    },
    /// Some cases weren't compared.
    Uncompared {
        /// The scorer's name.
        scorer: String,
        /// The ids of the cases.
        cases: Vec<String>,
    },
    /// No case was compared: the scorer is new or gone, or every run ended in an error.
    NothingCompared {
        /// The scorer's name.
        scorer: String,
    },
    /// More of the report's runs ended in errors than the gate allows.
    Errors {
        /// The scorer's name.
        scorer: String,
        /// How many runs ended in errors.
        errors: usize,
        /// How many runs the scorer applied to.
        runs: usize,
        /// The share of runs allowed to.
        budget: f64,
    },
}

impl fmt::Display for Breach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metadata { key, before, after } => {
                let [before, after] =
                    [before, after].map(|value| value.as_deref().unwrap_or("not set"));
                write!(
                    f,
                    "metadata {key} differs from the baseline: {before} -> {after}, so the \
                     scores can't be compared"
                )
            }
            Self::Worse { scorer, p_value } => write!(f, "{scorer}: worse (p = {p_value:.4})"),
            Self::PastMargin {
                scorer,
                low,
                margin,
            } => write!(
                f,
                "{scorer}: could have dropped by {:.3}, more than the margin of {margin:.3}",
                -low
            ),
            Self::Uncompared { scorer, cases } => {
                write!(f, "{scorer}: not compared: {}", cases.join(", "))
            }
            Self::NothingCompared { scorer } => write!(f, "{scorer}: nothing to compare"),
            Self::Errors {
                scorer,
                errors,
                runs,
                budget,
            } => write!(
                f,
                "{scorer}: {errors} of {runs} runs ended in errors, more than {:.1}%",
                budget * 100.0
            ),
        }
    }
}

/// Every way a comparison fell short of a [`Gate`], one per line when printed.
#[derive(Debug, Clone, PartialEq)]
pub struct Breaches(Vec<Breach>);

impl Breaches {
    /// The breaches: the metadata's, then the scorers' in the order of the comparison's scorers.
    pub fn breaches(&self) -> &[Breach] {
        &self.0
    }
}

impl fmt::Display for Breaches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, breach) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{breach}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Breaches {}
