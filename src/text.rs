use std::future::ready;

use crate::report::as_f64;
use crate::{Context, Error, Overlap, Score, Scorer};

const NO_EXPECTED: &str = "the case has no expected value";

/// What [`Similarity`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    SameWords,
    TokenF1,
    RougeL,
    Levenshtein,
}

/// Scores text against the expected text by how alike they are, for answers that can be right
/// without being word for word the same.
///
/// Except for [`levenshtein`](Self::levenshtein), the measures compare words: the text is
/// lowercased and split into runs of letters and digits, so case, punctuation and spacing don't
/// count. "Don't" is the two words "don" and "t".
///
/// The value is the measure, and a score passes when it reaches the
/// [threshold](Self::passing_at), 1 unless set. A case without an expected value fails.
///
/// ```
/// use evaluate::{Case, Similarity};
///
/// let case = Case::new("capital", "What is the capital of France?")
///     .with_expected("The capital is Paris.");
///
/// let score = Similarity::token_f1()
///     .passing_at(0.7)
///     .compare("the capital of France is Paris", case.expected.unwrap());
/// assert!((score.value() - 0.8).abs() < 1e-12);
/// assert!(score.passed());
/// assert_eq!(score.reason(), Some("not expected \"of\", \"france\""));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Similarity {
    measure: Measure,
    threshold: f64,
}

impl Similarity {
    /// 1 when the two texts have the same words in the same order, and 0 otherwise. Called
    /// `same_words` in the report.
    pub fn same_words() -> Self {
        Self::new(Measure::SameWords)
    }

    /// The F1 of the words the two texts share, in any order, each word matched at most once.
    /// Called `token_f1` in the report. Two texts without words get 1.
    pub fn token_f1() -> Self {
        Self::new(Measure::TokenF1)
    }

    /// The F1 of the longest run of words the two texts share in the same order, with other words
    /// allowed in between. Known as ROUGE-L and called `rouge_l` in the report. Two texts without
    /// words get 1.
    pub fn rouge_l() -> Self {
        Self::new(Measure::RougeL)
    }

    /// 1 minus the share of characters to insert, delete or replace to turn the output into the
    /// expected text, out of the longer one's length. Characters count as written, case and
    /// spacing included. Called `levenshtein` in the report. Two empty texts get 1.
    ///
    /// Its time and memory grow with the product of the two lengths, so it suits short answers.
    pub fn levenshtein() -> Self {
        Self::new(Measure::Levenshtein)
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
    /// [`check`](crate::Eval::check) when the expected text is part of a larger expected value.
    pub fn compare(&self, output: impl AsRef<str>, expected: impl AsRef<str>) -> Score {
        let (output, expected) = (output.as_ref(), expected.as_ref());
        let (value, reason) = match self.measure {
            Measure::SameWords => same_words(output, expected),
            Measure::TokenF1 => {
                let score = Overlap::f1().compare(&words(output), &words(expected));
                (score.value(), score.reason().map(str::to_owned))
            }
            Measure::RougeL => rouge_l(output, expected),
            Measure::Levenshtein => levenshtein(output, expected),
        };
        let score = Score::measured(value, value >= self.threshold);
        match reason {
            Some(reason) => score.with_reason(reason),
            None => score,
        }
    }
}

/// The text's words: lowercased runs of letters and digits.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn same_words(output: &str, expected: &str) -> (f64, Option<String>) {
    let (output, expected) = (words(output), words(expected));
    if output == expected {
        return (1.0, None);
    }
    let reason = Overlap::f1()
        .compare(&output, &expected)
        .reason()
        .map_or_else(
            || String::from("the same words in another order"),
            str::to_owned,
        );
    (0.0, Some(reason))
}

/// The length of the longest common subsequence of two lists.
fn longest_common<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut previous = vec![0; b.len() + 1];
    let mut current = vec![0; b.len() + 1];
    for item in a {
        for (j, other) in b.iter().enumerate() {
            current[j + 1] = if item == other {
                previous[j] + 1
            } else {
                previous[j + 1].max(current[j])
            };
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

fn rouge_l(output: &str, expected: &str) -> (f64, Option<String>) {
    let (output, expected) = (words(output), words(expected));
    if output == expected {
        return (1.0, None);
    }
    let shared = longest_common(&output, &expected);
    let value = if shared == 0 {
        0.0
    } else {
        2.0 * as_f64(shared) / as_f64(output.len() + expected.len())
    };
    let reason = format!(
        "{shared} words in order shared, of {} in the output and {} expected",
        output.len(),
        expected.len()
    );
    (value, Some(reason))
}

fn levenshtein(output: &str, expected: &str) -> (f64, Option<String>) {
    if output == expected {
        return (1.0, None);
    }
    let (a, b): (Vec<char>, Vec<char>) = (output.chars().collect(), expected.chars().collect());
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, x) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let replace = previous[j] + usize::from(x != y);
            current[j + 1] = replace.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    let edits = previous[b.len()];
    let value = 1.0 - as_f64(edits) / as_f64(a.len().max(b.len()));
    let plural = if edits == 1 { "" } else { "s" };
    (
        value,
        Some(format!("{edits} edit{plural} from the expected text")),
    )
}

impl<I, O, E> Scorer<I, O, E> for Similarity
where
    O: AsRef<str>,
    E: AsRef<str>,
{
    fn name(&self) -> &'static str {
        match self.measure {
            Measure::SameWords => "same_words",
            Measure::TokenF1 => "token_f1",
            Measure::RougeL => "rouge_l",
            Measure::Levenshtein => "levenshtein",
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
