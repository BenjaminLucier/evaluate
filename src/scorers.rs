use crate::{Case, Context, Outcome, Scorer};

/// The scorers of an [`Eval`](crate::Eval), as nested pairs: `(((), A), B)`.
///
/// `Scorer` has an async method, so it can't be a trait object without boxing every future, and a
/// boxed future has to say up front whether it is `Send`. Pairs keep each scorer's own type.
#[expect(
    async_fn_in_trait,
    reason = "only the two impls below exist; they are Send when the scorers are"
)]
pub trait Scorers<I, O, E> {
    /// Adds each scorer's name to `names`, in the order they were added.
    fn names(&self, names: &mut Vec<String>);

    /// Adds each scorer's outcome to `outcomes`, in the same order.
    async fn score(&self, context: Context<'_, I, O, E>, outcomes: &mut Vec<Outcome>);

    /// The same for a run whose subject failed with `error`, so there is nothing to score.
    fn fail(&self, case: &Case<I, E>, error: &str, outcomes: &mut Vec<Outcome>);
}

impl<I, O, E> Scorers<I, O, E> for () {
    fn names(&self, _names: &mut Vec<String>) {}

    async fn score(&self, _context: Context<'_, I, O, E>, _outcomes: &mut Vec<Outcome>) {}

    fn fail(&self, _case: &Case<I, E>, _error: &str, _outcomes: &mut Vec<Outcome>) {}
}

impl<I, O, E, Rest, Last> Scorers<I, O, E> for (Rest, Last)
where
    Rest: Scorers<I, O, E>,
    Last: Scorer<I, O, E>,
{
    fn names(&self, names: &mut Vec<String>) {
        self.0.names(names);
        names.push(self.1.name().to_owned());
    }

    async fn score(&self, context: Context<'_, I, O, E>, outcomes: &mut Vec<Outcome>) {
        self.0.score(context, outcomes).await;
        outcomes.push(if self.1.applies_to(context.case) {
            match self.1.score(context).await {
                Ok(score) => Outcome::Scored(score),
                Err(error) => Outcome::Errored(error.describe()),
            }
        } else {
            Outcome::Skipped
        });
    }

    fn fail(&self, case: &Case<I, E>, error: &str, outcomes: &mut Vec<Outcome>) {
        self.0.fail(case, error, outcomes);
        outcomes.push(if self.1.applies_to(case) {
            Outcome::Errored(error.to_owned())
        } else {
            Outcome::Skipped
        });
    }
}
