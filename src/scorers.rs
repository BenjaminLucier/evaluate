use crate::{Case, Error, Score, Scorer};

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

    /// Adds each scorer's verdict or error to `scores`, in the same order.
    async fn score(&self, case: &Case<I, E>, output: &O, scores: &mut Vec<Result<Score, Error>>);
}

impl<I, O, E> Scorers<I, O, E> for () {
    fn names(&self, _names: &mut Vec<String>) {}

    async fn score(
        &self,
        _case: &Case<I, E>,
        _output: &O,
        _scores: &mut Vec<Result<Score, Error>>,
    ) {
    }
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

    async fn score(&self, case: &Case<I, E>, output: &O, scores: &mut Vec<Result<Score, Error>>) {
        self.0.score(case, output, scores).await;
        scores.push(self.1.score(case, output).await);
    }
}
