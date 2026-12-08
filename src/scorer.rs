use std::future::ready;

use crate::{Case, Context, Error, Score};

const NO_EXPECTED: &str = "the case has no expected value";

/// Judges outputs of type `O` for cases of type [`Case<I, E>`](Case).
///
/// ```
/// use evaluate::{Context, Error, Score, Scorer};
///
/// /// Passes outputs of at most this many bytes.
/// struct MaxLen(usize);
///
/// impl<I, E> Scorer<I, String, E> for MaxLen {
///     fn name(&self) -> &str {
///         "max_len"
///     }
///
///     async fn score(&self, context: Context<'_, I, String, E>) -> Result<Score, Error> {
///         let len = context.output.len();
///         Ok(if len <= self.0 {
///             Score::pass()
///         } else {
///             Score::fail(format!("{len} bytes, over the limit of {}", self.0))
///         })
///     }
/// }
/// ```
pub trait Scorer<I, O, E> {
    /// Names the scorer in the report. No two scorers of an eval can share one.
    fn name(&self) -> &str;

    /// Whether the scorer has anything to say about `case`. If not, the case's runs are skipped:
    /// they are counted on their own and left out of this scorer's numbers.
    ///
    /// Every case applies by default. [`when`] sets this for a scorer that already exists.
    fn applies_to(&self, _case: &Case<I, E>) -> bool {
        true
    }

    /// Scores one output.
    ///
    /// # Errors
    ///
    /// [`Error::Scorer`] when the scorer can't reach a verdict, such as a judge that timed out. The
    /// run then counts as an error, not a fail, for this scorer only.
    #[expect(
        async_fn_in_trait,
        reason = "Subject's futures can't be required to be Send, so neither are these"
    )]
    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error>;
}

/// Passes when the output equals the expected value. A case without one fails.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExactMatch;

impl<I, O, E> Scorer<I, O, E> for ExactMatch
where
    O: PartialEq<E>,
{
    fn name(&self) -> &'static str {
        "exact_match"
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        let Context { case, output, .. } = context;
        ready(Ok(match &case.expected {
            None => Score::fail(NO_EXPECTED),
            Some(expected) if output == expected => Score::pass(),
            Some(_) => Score::fail("the output is not the expected value"),
        }))
    }
}

/// Passes when the output contains the expected text, matching case. A case without one fails.
#[derive(Debug, Clone, Copy, Default)]
pub struct Contains;

impl<I, O, E> Scorer<I, O, E> for Contains
where
    O: AsRef<str>,
    E: AsRef<str>,
{
    fn name(&self) -> &'static str {
        "contains"
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        let Context { case, output, .. } = context;
        ready(Ok(match &case.expected {
            None => Score::fail(NO_EXPECTED),
            Some(expected) if output.as_ref().contains(expected.as_ref()) => Score::pass(),
            Some(expected) => Score::fail(format!(
                "the output does not contain {:?}",
                expected.as_ref()
            )),
        }))
    }
}

/// Limits `scorer` to the cases that `applies` is true for. The rest are skipped.
///
/// ```
/// use evaluate::{Case, Contains, Eval, when};
///
/// let cases = [
///     Case::new("france", "What is the capital of France?").with_expected("Paris"),
///     Case::new("poem", "Write a poem about the sea.").with_tag("creative"),
/// ];
/// let subject = async |_: &&str| Ok("Paris");
///
/// let eval = Eval::new(cases, subject)
///     .scorer(when(|case| !case.tags.iter().any(|tag| tag == "creative"), Contains));
/// ```
pub fn when<I, E, F, T>(applies: F, scorer: T) -> When<F, T>
where
    F: Fn(&Case<I, E>) -> bool,
{
    When { applies, scorer }
}

/// A scorer limited to some cases, made by [`when`]. It keeps the scorer's name.
#[derive(Debug, Clone, Copy)]
pub struct When<F, T> {
    applies: F,
    scorer: T,
}

impl<I, O, E, F, T> Scorer<I, O, E> for When<F, T>
where
    F: Fn(&Case<I, E>) -> bool,
    T: Scorer<I, O, E>,
{
    fn name(&self) -> &str {
        self.scorer.name()
    }

    fn applies_to(&self, case: &Case<I, E>) -> bool {
        (self.applies)(case) && self.scorer.applies_to(case)
    }

    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        self.scorer.score(context).await
    }
}
