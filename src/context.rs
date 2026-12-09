use std::time::Duration;

use crate::Case;

/// What a [`Scorer`](crate::Scorer) gets to judge: one run's output, and where it came from.
///
/// An [`Eval`](crate::Eval) makes these itself. Make one with [`new`](Self::new) to call a scorer
/// directly, in a test or on live traffic:
///
/// ```
/// use evaluate::{Case, Contains, Context, Error, Scorer};
///
/// async fn mentions_paris(reply: &str) -> Result<bool, Error> {
///     let case = Case::new("live", ()).with_expected("Paris");
///     let score = Contains.score(Context::new(&case, &reply)).await?;
///     Ok(score.passed())
/// }
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub struct Context<'a, I, O, E> {
    /// The case that was run.
    pub case: &'a Case<I, E>,
    /// What the subject returned.
    pub output: &'a O,
    /// How long the subject took. With [`concurrency`](crate::Eval::concurrency), that can include
    /// time spent waiting for other runs to let it continue.
    pub duration: Duration,
    /// Which trial of the case this was, counting from 1.
    pub trial: usize,
}

impl<'a, I, O, E> Context<'a, I, O, E> {
    /// The first trial of `case`, with a duration of zero. Set the fields to change either.
    pub fn new(case: &'a Case<I, E>, output: &'a O) -> Self {
        Self {
            case,
            output,
            duration: Duration::ZERO,
            trial: 1,
        }
    }
}

// Derived, these would need `I`, `O` and `E` to be `Copy` too.
impl<I, O, E> Clone for Context<'_, I, O, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I, O, E> Copy for Context<'_, I, O, E> {}
