use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use crate::report::{as_f64, distinct};
use crate::{Case, Report};

impl<O> Report<O> {
    /// How well the subject sorts inputs into classes, such as a router choosing a team or a
    /// classifier choosing a sentiment, with any number of classes.
    ///
    /// The right class of each case is its expected value in `cases`, and `label` reads the class
    /// the subject chose from its output. Every trial counts. Runs whose subject failed, and runs
    /// of cases that aren't in `cases` or have no expected value, are left out.
    ///
    /// For two classes, a pass and a fail, [`agreement`](Self::agreement) says more.
    ///
    /// ```
    /// use evaluate::{Case, Error, Eval, ExactMatch};
    ///
    /// # fn block_on<F: Future>(future: F) -> F::Output {
    /// #     let mut future = std::pin::pin!(future);
    /// #     let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    /// #     loop {
    /// #         if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
    /// #             return output;
    /// #         }
    /// #     }
    /// # }
    /// # block_on(async {
    /// let cases = [
    ///     Case::new("invoice", "My invoice is wrong.").with_expected("billing"),
    ///     Case::new("crash", "The app crashes on start.").with_expected("support"),
    ///     Case::new("refund", "I want a refund.").with_expected("billing"),
    /// ];
    /// // Stands in for a model that routes messages.
    /// let router = async |message: &&str| {
    ///     Ok(if message.contains("invoice") { "billing" } else { "support" })
    /// };
    ///
    /// let report = Eval::new(cases.clone(), router).scorer(ExactMatch).run().await?;
    /// let classes = report.classes(&cases, |team| *team);
    ///
    /// assert_eq!(classes.recall(&"billing"), Some(0.5));
    /// assert_eq!(classes.precision(&"support"), Some(0.5));
    /// assert_eq!(classes.count(&"billing", &"support"), 1);
    /// # Ok::<(), Error>(())
    /// # })
    /// # .unwrap();
    /// ```
    pub fn classes<I, L>(&self, cases: &[Case<I, L>], label: impl Fn(&O) -> L) -> Classes<L>
    where
        L: Ord + Clone,
    {
        let truth: HashMap<&str, &L> = cases
            .iter()
            .filter_map(|case| Some((case.id.as_str(), case.expected.as_ref()?)))
            .collect();
        let mut classes = Classes {
            counts: BTreeMap::new(),
            wrong: Vec::new(),
        };
        for run in self.runs() {
            let (Some(truth), Ok(output)) = (truth.get(run.case_id()), run.output()) else {
                continue;
            };
            let predicted = label(output);
            if predicted != **truth {
                classes.wrong.push(run.case_id().to_owned());
            }
            *classes
                .counts
                .entry(((*truth).clone(), predicted))
                .or_insert(0) += 1;
        }
        classes
    }
}

/// How well a subject sorts inputs into classes, made by [`Report::classes`]: a confusion matrix,
/// and the measures that come from it.
///
/// Print it with `{}` for every class's precision, recall and F1, the matrix and the cases it got
/// wrong. That needs labels that implement [`Display`](fmt::Display).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classes<L> {
    /// How many runs of each right class got each predicted class.
    counts: BTreeMap<(L, L), usize>,
    /// The case of each run that got the wrong class.
    wrong: Vec<String>,
}

impl<L: Ord> Classes<L> {
    /// Every class that was right or predicted for some run, in order.
    pub fn labels(&self) -> Vec<&L> {
        let labels: BTreeSet<_> = self.counts.keys().flat_map(|(a, b)| [a, b]).collect();
        labels.into_iter().collect()
    }

    /// How many runs there are.
    pub fn n(&self) -> usize {
        self.counts.values().sum()
    }

    /// How many runs whose right class is `truth` got `predicted`.
    pub fn count(&self, truth: &L, predicted: &L) -> usize {
        let count = self
            .counts
            .iter()
            .find(|((a, b), _)| a == truth && b == predicted);
        count.map_or(0, |(_, count)| *count)
    }

    fn sum(&self, keep: impl Fn(&L, &L) -> bool) -> usize {
        let counts = self.counts.iter().filter(|((a, b), _)| keep(a, b));
        counts.map(|(_, count)| count).sum()
    }

    /// How many runs have `label` as their right class.
    pub fn support(&self, label: &L) -> usize {
        self.sum(|truth, _| truth == label)
    }

    /// The share of runs that got the right class, or `None` without runs.
    pub fn accuracy(&self) -> Option<f64> {
        share(self.sum(|truth, predicted| truth == predicted), self.n())
    }

    /// The share of the runs given `label` whose right class it is, or `None` if no run was given
    /// it.
    pub fn precision(&self, label: &L) -> Option<f64> {
        let right = self.count(label, label);
        share(right, self.sum(|_, predicted| predicted == label))
    }

    /// The share of the runs whose right class is `label` that were given it, or `None` if no run
    /// has it as its right class.
    pub fn recall(&self, label: &L) -> Option<f64> {
        share(self.count(label, label), self.support(label))
    }

    /// The harmonic mean of `label`'s [`precision`](Self::precision) and
    /// [`recall`](Self::recall), or `None` if no run has it as its right class or was given it.
    pub fn f1(&self, label: &L) -> Option<f64> {
        let right = self.count(label, label);
        let given = self.sum(|_, predicted| predicted == label);
        share(2 * right, given + self.support(label))
    }

    /// The mean [`f1`](Self::f1) over the classes that are some run's right class, so every class
    /// weighs the same however many runs have it. `None` without runs.
    ///
    /// A class that was predicted but is never right, such as a typo in a model's answer, isn't
    /// counted itself. The runs that got it lower the recall of their right class.
    pub fn macro_f1(&self) -> Option<f64> {
        let labels: BTreeSet<_> = self.counts.keys().map(|(truth, _)| truth).collect();
        let f1s: Vec<_> = labels.iter().filter_map(|label| self.f1(label)).collect();
        (!f1s.is_empty()).then(|| f1s.iter().sum::<f64>() / as_f64(f1s.len()))
    }

    /// Cohen's kappa: how much better the subject does than one that predicted each class as often
    /// as it did, at random. 1 is perfect, 0 is no better than luck, and below 0 is worse.
    ///
    /// `None` without runs, or if luck alone would get every run right.
    pub fn kappa(&self) -> Option<f64> {
        let accuracy = self.accuracy()?;
        let n = as_f64(self.n());
        let luck: f64 = self
            .labels()
            .into_iter()
            .map(|label| {
                let given = self.sum(|_, predicted| predicted == label);
                as_f64(self.support(label)) / n * as_f64(given) / n
            })
            .sum();
        (luck < 1.0).then_some((accuracy - luck) / (1.0 - luck))
    }

    /// The ids of the cases with a run that got the wrong class, each listed once, in the order of
    /// the report's runs.
    pub fn wrong_cases(&self) -> Vec<&str> {
        distinct(self.wrong.iter().map(String::as_str))
    }
}

impl<L: Ord + fmt::Display> fmt::Display for Classes<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(accuracy) = self.accuracy() else {
            return f.write_str("no runs to classify");
        };
        let right = self.sum(|truth, predicted| truth == predicted);
        write!(f, "right {right}/{} ({:.1}%)", self.n(), accuracy * 100.0)?;
        if let Some(macro_f1) = self.macro_f1() {
            write!(f, ", macro F1 {macro_f1:.3}")?;
        }
        if let Some(kappa) = self.kappa() {
            write!(f, ", kappa {kappa:.3}")?;
        }

        let labels = self.labels();
        let names: Vec<String> = labels.iter().map(ToString::to_string).collect();
        let measure =
            |value: Option<f64>| value.map_or_else(|| String::from("-"), |v| format!("{v:.3}"));
        for (label, name) in labels.iter().zip(&names) {
            write!(
                f,
                "\n  {name}: precision {}, recall {}, f1 {}, {} right",
                measure(self.precision(label)),
                measure(self.recall(label)),
                measure(self.f1(label)),
                self.support(label)
            )?;
        }

        // The matrix, with the right class down the side and the predicted one along the top.
        let width = names
            .iter()
            .map(String::len)
            .fold("right".len(), usize::max);
        let counts: Vec<Vec<String>> = labels
            .iter()
            .map(|truth| {
                let row = labels.iter().map(|predicted| self.count(truth, predicted));
                row.map(|count| count.to_string()).collect()
            })
            .collect();
        let columns: Vec<usize> = (0..labels.len())
            .map(|i| {
                counts
                    .iter()
                    .map(|row| row[i].len())
                    .max()
                    .unwrap_or(0)
                    .max(names[i].len())
            })
            .collect();
        write!(f, "\n  {:width$}  predicted:", "right")?;
        write!(f, "\n  {:width$}", "")?;
        for (name, column) in names.iter().zip(&columns) {
            write!(f, "  {name:>column$}")?;
        }
        for (name, row) in names.iter().zip(&counts) {
            write!(f, "\n  {name:width$}")?;
            for (count, column) in row.iter().zip(&columns) {
                write!(f, "  {count:>column$}")?;
            }
        }

        let wrong = self.wrong_cases();
        if !wrong.is_empty() {
            write!(f, "\n  wrong: {}", wrong.join(", "))?;
        }
        Ok(())
    }
}

fn share(part: usize, whole: usize) -> Option<f64> {
    (whole > 0).then(|| as_f64(part) / as_f64(whole))
}
