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
    /// Every case applies by default. [`when`](crate::when) sets this for a scorer that already
    /// exists.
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
///
/// Text has to match exactly, in case, punctuation and spacing. To overlook those, compare after
/// [`normalize`](crate::normalize) in a check.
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

/// Passes when the output is a number within a tolerance of the expected one. A case without an
/// expected value fails, and so does NaN.
///
/// The output and the expected value can be any number type that converts to `f64` without loss,
/// such as `f32`, `i32` or `u32`.
///
/// ```
/// use evaluate::{Case, Context, Scorer, Within};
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
/// let case = Case::new("pi", "What is pi to two decimals?").with_expected(3.14);
/// let score = block_on(Within::absolute(0.01).score(Context::new(&case, &3.141_59)))?;
/// assert!(score.passed());
/// # Ok::<(), evaluate::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Within {
    absolute: f64,
    relative: f64,
}

impl Within {
    /// Passes outputs at most `tolerance` away from the expected value.
    pub fn absolute(tolerance: f64) -> Self {
        Self {
            absolute: tolerance,
            relative: 0.0,
        }
    }

    /// Passes outputs at most this share of the expected value away from it: with 0.05, 95 and 105
    /// pass for 100.
    pub fn relative(share: f64) -> Self {
        Self {
            absolute: 0.0,
            relative: share,
        }
    }

    /// Also passes outputs within `share` of the expected value, for a scorer made with
    /// [`absolute`](Self::absolute). An output passes if either tolerance allows it.
    #[must_use]
    pub fn or_relative(mut self, share: f64) -> Self {
        self.relative = share;
        self
    }
}

impl<I, O, E> Scorer<I, O, E> for Within
where
    O: Copy + Into<f64>,
    E: Copy + Into<f64>,
{
    fn name(&self) -> &'static str {
        "within"
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        let Context { case, output, .. } = context;
        let Some(expected) = case.expected else {
            return ready(Ok(Score::fail(NO_EXPECTED)));
        };
        let (output, expected): (f64, f64) = ((*output).into(), expected.into());
        let tolerance = self.absolute.max(self.relative * expected.abs());
        let off = (output - expected).abs();
        ready(Ok(if off <= tolerance {
            Score::pass()
        } else {
            Score::fail(format!("{output} is {} away from {expected}", rounded(off)))
        }))
    }
}

/// `value` to six significant digits, without the trailing zeros: 0.02 rather than the
/// 0.020000000000000018 that subtracting 2.72 from 2.7 gives.
fn rounded(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return value.to_string();
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the logarithm of a finite f64 is within a few hundred"
    )]
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = usize::try_from((5 - magnitude).clamp(0, 17)).expect("clamped to 0..=17");
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}
