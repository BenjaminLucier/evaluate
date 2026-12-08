use std::future::ready;

use crate::{Case, Error, Score};

const NO_EXPECTED: &str = "the case has no expected value";

/// Judges outputs of type `O` for cases of type [`Case<I, E>`](Case).
///
/// ```
/// use evaluate::{Case, Error, Score, Scorer};
///
/// /// Passes outputs of at most this many bytes.
/// struct MaxLen(usize);
///
/// impl<I, E> Scorer<I, String, E> for MaxLen {
///     fn name(&self) -> &str {
///         "max_len"
///     }
///
///     async fn score(&self, _case: &Case<I, E>, output: &String) -> Result<Score, Error> {
///         Ok(if output.len() <= self.0 {
///             Score::pass()
///         } else {
///             Score::fail(format!("{} bytes, over the limit of {}", output.len(), self.0))
///         })
///     }
/// }
/// ```
pub trait Scorer<I, O, E> {
    /// Names the scorer in the report. No two scorers of an eval can share one.
    fn name(&self) -> &str;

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
    async fn score(&self, case: &Case<I, E>, output: &O) -> Result<Score, Error>;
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

    fn score(&self, case: &Case<I, E>, output: &O) -> impl Future<Output = Result<Score, Error>> {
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

    fn score(&self, case: &Case<I, E>, output: &O) -> impl Future<Output = Result<Score, Error>> {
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
