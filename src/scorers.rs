use std::collections::HashSet;

use crate::{Case, Context, Error, Outcome, Score, Scorer};

/// What an eval's scorers and metrics are called, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    pub(crate) scorers: Vec<String>,
    pub(crate) metrics: Vec<String>,
}

impl Names {
    /// Refuses a name that two scorers or two metrics share.
    pub(crate) fn check(&self) -> Result<(), Error> {
        if let Some(name) = repeated(&self.scorers) {
            return Err(Error::DuplicateScorerName(name.clone()));
        }
        if let Some(name) = repeated(&self.metrics) {
            return Err(Error::DuplicateMetricName(name.clone()));
        }
        Ok(())
    }
}

fn repeated(names: &[String]) -> Option<&String> {
    let mut seen = HashSet::new();
    names.iter().find(|name| !seen.insert(*name))
}

/// The scorers of an [`Eval`](crate::Eval), as nested pairs: `(((), A), B)`. A metric wraps the
/// ones before it in a [`Measured`](crate::Measured).
///
/// `Scorer` has an async method, so it can't be a trait object without boxing every future, and a
/// boxed future has to say up front whether it is `Send`. Pairs keep each scorer's own type.
#[expect(
    async_fn_in_trait,
    reason = "only this crate implements it; the impls are Send when the scorers are"
)]
pub trait Scorers<I, O, E> {
    /// Adds the name of each scorer and metric to `names`, in the order they were added.
    fn names(&self, names: &mut Names);

    /// Adds each scorer's outcome to `outcomes`, in the same order. A scorer whose name is in
    /// `known` doesn't run: its score is taken from there.
    async fn score(
        &self,
        context: Context<'_, I, O, E>,
        known: &[(&str, &Score)],
        outcomes: &mut Vec<Outcome>,
    );

    /// The same for a run whose subject failed with `error`, so there is nothing to score.
    fn fail(&self, case: &Case<I, E>, error: &str, outcomes: &mut Vec<Outcome>);

    /// Adds each metric's value to `metrics`, in the same order. There is no context when the
    /// subject failed, and then there are no values.
    fn measure(&self, context: Option<Context<'_, I, O, E>>, metrics: &mut Vec<Option<f64>>);
}

impl<I, O, E> Scorers<I, O, E> for () {
    fn names(&self, _names: &mut Names) {}

    async fn score(
        &self,
        _context: Context<'_, I, O, E>,
        _known: &[(&str, &Score)],
        _outcomes: &mut Vec<Outcome>,
    ) {
    }

    fn fail(&self, _case: &Case<I, E>, _error: &str, _outcomes: &mut Vec<Outcome>) {}

    fn measure(&self, _context: Option<Context<'_, I, O, E>>, _metrics: &mut Vec<Option<f64>>) {}
}

impl<I, O, E, Rest, Last> Scorers<I, O, E> for (Rest, Last)
where
    Rest: Scorers<I, O, E>,
    Last: Scorer<I, O, E>,
{
    fn names(&self, names: &mut Names) {
        self.0.names(names);
        names.scorers.push(self.1.name().to_owned());
    }

    async fn score(
        &self,
        context: Context<'_, I, O, E>,
        known: &[(&str, &Score)],
        outcomes: &mut Vec<Outcome>,
    ) {
        self.0.score(context, known, outcomes).await;
        let name = self.1.name();
        outcomes.push(if !self.1.applies_to(context.case) {
            Outcome::Skipped
        } else if let Some((_, score)) = known.iter().find(|(known, _)| *known == name) {
            Outcome::Scored((*score).clone())
        } else {
            match self.1.score(context).await {
                Ok(score) => Outcome::Scored(score),
                Err(error) => Outcome::Errored(error.describe()),
            }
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

    fn measure(&self, context: Option<Context<'_, I, O, E>>, metrics: &mut Vec<Option<f64>>) {
        self.0.measure(context, metrics);
    }
}
