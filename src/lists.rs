use std::fmt::{Debug, Write as _};
use std::future::ready;
use std::ops::Deref;

use crate::report::as_f64;
use crate::{Context, Error, Score, Scorer};

const NO_EXPECTED: &str = "the case has no expected value";

/// Pairs up equal items of two lists, each item at most once.
struct Matched<'a, A, B> {
    /// The output's items that have no equal among the expected ones.
    extra: Vec<&'a A>,
    /// The expected items that have no equal among the output's.
    missing: Vec<&'a B>,
}

impl<'a, A: PartialEq<B>, B> Matched<'a, A, B> {
    fn new(output: &'a [A], expected: &'a [B]) -> Self {
        let mut used = vec![false; expected.len()];
        let mut extra = Vec::new();
        for item in output {
            let found = (0..expected.len()).find(|&i| !used[i] && *item == expected[i]);
            match found {
                Some(i) => used[i] = true,
                None => extra.push(item),
            }
        }
        let missing = expected.iter().zip(&used).filter(|(_, used)| !**used);
        Self {
            extra,
            missing: missing.map(|(item, _)| item).collect(),
        }
    }
}

/// Lists items in their debug form, after a label: `missing "search", "fetch"`.
fn list<T: Debug>(reason: &mut String, label: &str, items: &[&T]) {
    if items.is_empty() {
        return;
    }
    if !reason.is_empty() {
        reason.push_str("; ");
    }
    reason.push_str(label);
    for (i, item) in items.iter().enumerate() {
        let separator = if i == 0 { " " } else { ", " };
        write!(reason, "{separator}{item:?}").expect("writing to a String");
    }
}

/// What [`Overlap`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Precision,
    Recall,
    F1,
}

/// Scores a list against the expected list by how many items they share, such as the facts an
/// answer should mention or the labels it should give.
///
/// Items are matched one to one, so a repeated item only counts as often as it is expected. Order
/// doesn't matter. The value is the measure, and a score passes when it reaches the
/// [threshold](Self::passing_at), 1 unless set. A case without an expected value fails.
///
/// The output and the expected value are anything that derefs to a slice, such as a `Vec`, and
/// their items only need to compare equal. [`on`](crate::on) picks the list out of a larger output.
///
/// ```
/// use evaluate::{Case, Overlap};
///
/// let case = Case::new("fruit", "Name three red fruits.")
///     .with_expected(vec!["apple", "cherry", "strawberry"]);
/// let output = vec![String::from("apple"), String::from("tomato"), String::from("cherry")];
///
/// let score = Overlap::recall().compare(&output, case.expected.as_ref().unwrap());
/// assert_eq!(score.value(), 2.0 / 3.0);
/// assert_eq!(score.reason(), Some("missing \"strawberry\"; not expected \"tomato\""));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Overlap {
    measure: Measure,
    threshold: f64,
}

impl Overlap {
    /// The share of the output's items that are expected, called `precision` in the report. An
    /// empty output gets 1 if nothing is expected, and 0 otherwise.
    pub fn precision() -> Self {
        Self::new(Measure::Precision)
    }

    /// The share of the expected items that are in the output, called `recall` in the report.
    /// Nothing expected gets 1.
    pub fn recall() -> Self {
        Self::new(Measure::Recall)
    }

    /// The harmonic mean of precision and recall, called `f1` in the report. Two empty lists get
    /// 1.
    pub fn f1() -> Self {
        Self::new(Measure::F1)
    }

    fn new(measure: Measure) -> Self {
        Self {
            measure,
            threshold: 1.0,
        }
    }

    /// Passes scores of at least `threshold` instead of only perfect ones.
    #[must_use]
    pub fn passing_at(mut self, threshold: f64) -> Self {
        self.threshold = threshold;
        self
    }

    /// Scores `output` against `expected`, as the scorer does. Use it in a
    /// [`check`](crate::Eval::check) when the expected list is part of a larger expected value.
    pub fn compare<A: PartialEq<B> + Debug, B: Debug>(
        &self,
        output: &[A],
        expected: &[B],
    ) -> Score {
        let matched = Matched::new(output, expected);
        let shared = expected.len() - matched.missing.len();
        let share = |part: usize, whole: usize| {
            if whole == 0 {
                1.0
            } else {
                as_f64(part) / as_f64(whole)
            }
        };
        let precision = if output.is_empty() && !expected.is_empty() {
            0.0
        } else {
            share(shared, output.len())
        };
        let recall = share(shared, expected.len());
        let value = match self.measure {
            Measure::Precision => precision,
            Measure::Recall => recall,
            Measure::F1 if precision + recall == 0.0 => 0.0,
            Measure::F1 => 2.0 * precision * recall / (precision + recall),
        };
        let mut reason = String::new();
        list(&mut reason, "missing", &matched.missing);
        list(&mut reason, "not expected", &matched.extra);
        let score = Score::measured(value, value >= self.threshold);
        if reason.is_empty() {
            score
        } else {
            score.with_reason(reason)
        }
    }
}

impl<I, O, E, A, B> Scorer<I, O, E> for Overlap
where
    O: Deref<Target = [A]>,
    E: Deref<Target = [B]>,
    A: PartialEq<B> + Debug,
    B: Debug,
{
    fn name(&self) -> &'static str {
        match self.measure {
            Measure::Precision => "precision",
            Measure::Recall => "recall",
            Measure::F1 => "f1",
        }
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        let Context { case, output, .. } = context;
        ready(Ok(match &case.expected {
            None => Score::fail(NO_EXPECTED),
            Some(expected) => self.compare(output, expected),
        }))
    }
}

/// How [`ToolCalls`] matches the calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Matching {
    Exact,
    AnyOrder,
    InOrder,
    Includes,
}

/// Checks the tools an agent called against the calls the case expects. Called `tool_calls` in
/// the report.
///
/// A call is whatever you make it: the tool's name, or a struct with its name and arguments. Calls
/// only need to compare equal, so leave out what shouldn't count, or write `PartialEq` by hand to
/// compare some arguments loosely. Use [`on`](crate::on) to pick the calls out of the agent's
/// output, or [`compare`](Self::compare) in a [`check`](crate::Eval::check) when the expected
/// calls are part of a larger expected value.
///
/// Each score is a pass or a fail, and the reason names the calls that were missing, not expected
/// or out of order. A case without an expected value fails.
///
/// ```
/// use evaluate::{Case, Eval, ToolCalls, on};
///
/// struct Reply {
///     text: String,
///     tools: Vec<String>,
/// }
///
/// let cases = [Case::new("weather", "Do I need an umbrella in Oslo?")
///     .with_expected(vec!["locate", "forecast"])];
/// // Stands in for an agent.
/// let agent = async |_: &&str| {
///     Ok(Reply {
///         text: String::from("Yes, it will rain."),
///         tools: vec![String::from("locate"), String::from("forecast")],
///     })
/// };
///
/// let in_order = on(|reply: &Reply| &reply.tools, ToolCalls::in_order());
/// let eval = Eval::new(cases, agent).scorer(in_order);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolCalls {
    matching: Matching,
}

impl ToolCalls {
    /// Passes when the agent made exactly the expected calls, in the same order.
    pub fn exact() -> Self {
        Self {
            matching: Matching::Exact,
        }
    }

    /// Passes when the agent made exactly the expected calls, in any order.
    pub fn any_order() -> Self {
        Self {
            matching: Matching::AnyOrder,
        }
    }

    /// Passes when the agent made the expected calls in the expected order. Other calls can come
    /// before, after or in between.
    pub fn in_order() -> Self {
        Self {
            matching: Matching::InOrder,
        }
    }

    /// Passes when the agent made every expected call, in any order. Other calls are allowed.
    pub fn includes() -> Self {
        Self {
            matching: Matching::Includes,
        }
    }

    /// Checks `calls` against `expected`, as the scorer does.
    pub fn compare<A: PartialEq<B> + Debug, B: Debug>(&self, calls: &[A], expected: &[B]) -> Score {
        let matched = Matched::new(calls, expected);
        let mut reason = String::new();
        list(&mut reason, "missing", &matched.missing);
        if matches!(self.matching, Matching::Exact | Matching::AnyOrder) {
            list(&mut reason, "not expected", &matched.extra);
        }
        if reason.is_empty() {
            let out_of_order = match self.matching {
                Matching::Exact => calls
                    .iter()
                    .zip(expected)
                    .any(|(call, expected)| call != expected),
                Matching::InOrder => !in_order(calls, expected),
                Matching::AnyOrder | Matching::Includes => false,
            };
            if out_of_order {
                reason = format!("the calls were {calls:?}, out of order");
            }
        }
        if reason.is_empty() {
            Score::pass()
        } else {
            Score::fail(reason)
        }
    }
}

/// Whether `expected` is `calls` with some calls left out.
fn in_order<A: PartialEq<B>, B>(calls: &[A], expected: &[B]) -> bool {
    let mut calls = calls.iter();
    expected
        .iter()
        .all(|expected| calls.any(|call| call == expected))
}

impl<I, O, E, A, B> Scorer<I, O, E> for ToolCalls
where
    O: Deref<Target = [A]>,
    E: Deref<Target = [B]>,
    A: PartialEq<B> + Debug,
    B: Debug,
{
    fn name(&self) -> &'static str {
        "tool_calls"
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        let Context { case, output, .. } = context;
        ready(Ok(match &case.expected {
            None => Score::fail(NO_EXPECTED),
            Some(expected) => self.compare(output, expected),
        }))
    }
}
