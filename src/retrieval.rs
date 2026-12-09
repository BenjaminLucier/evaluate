use std::fmt::Debug;
use std::future::ready;
use std::ops::Deref;

use crate::report::as_f64;
use crate::{Case, Context, Error, Score, Scorer};

/// What [`Retrieval`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Hit,
    Recall,
    ReciprocalRank,
    Ndcg,
}

/// Scores a ranked list of results, such as the documents a search returned, against the results
/// the case expects to find.
///
/// The output is the ranking, best first, and the expected value lists the relevant results in any
/// order. Both are anything that derefs to a slice, and their items only need to compare equal:
/// ids are usual. A result that appears twice counts only where it first appears.
///
/// The value is the measure, and a score passes when it reaches the
/// [threshold](Self::passing_at), 1 unless set. A case without an expected value fails, and a case
/// that expects nothing is skipped, since there is nothing to find.
///
/// ```
/// use evaluate::Retrieval;
///
/// let relevant = ["refunds", "returns"];
/// let ranking = ["shipping", "refunds", "contact"];
///
/// assert_eq!(Retrieval::hit_at(3).compare(&ranking, &relevant).value(), 1.0);
/// assert_eq!(Retrieval::recall_at(3).compare(&ranking, &relevant).value(), 0.5);
/// assert_eq!(Retrieval::reciprocal_rank().compare(&ranking, &relevant).value(), 0.5);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Retrieval {
    measure: Measure,
    /// How many results count, or every one.
    k: Option<usize>,
    threshold: f64,
    name: String,
}

impl Retrieval {
    fn new(measure: Measure, k: Option<usize>, name: String) -> Self {
        Self {
            measure,
            k,
            threshold: 1.0,
            name,
        }
    }

    /// 1 if any of the first `k` results is relevant, and 0 otherwise. Called `hit@k` in the
    /// report, with the number for k. The mean is the hit rate.
    pub fn hit_at(k: usize) -> Self {
        Self::new(Measure::Hit, Some(k), format!("hit@{k}"))
    }

    /// The share of the relevant results among the first `k`. Called `recall@k` in the report.
    pub fn recall_at(k: usize) -> Self {
        Self::new(Measure::Recall, Some(k), format!("recall@{k}"))
    }

    /// 1 over the rank of the first relevant result, or 0 if there is none: 1 when it comes first
    /// and 0.5 when it comes second. Called `mrr` in the report, since the mean is the mean
    /// reciprocal rank.
    pub fn reciprocal_rank() -> Self {
        Self::new(Measure::ReciprocalRank, None, String::from("mrr"))
    }

    /// How close the first `k` results come to the best possible order, with every relevant result
    /// worth the same: normalised discounted cumulative gain. Called `ndcg@k` in the report.
    pub fn ndcg_at(k: usize) -> Self {
        Self::new(Measure::Ndcg, Some(k), format!("ndcg@{k}"))
    }

    /// Passes scores of at least `threshold` instead of only perfect ones.
    #[must_use]
    pub fn passing_at(mut self, threshold: f64) -> Self {
        self.threshold = threshold;
        self
    }

    /// Scores `ranking` against `relevant`, as the scorer does. Use it in a
    /// [`check`](crate::Eval::check) when the relevant results are part of a larger expected
    /// value. With nothing relevant, every measure is 1.
    pub fn compare<A: PartialEq<B>, B>(&self, ranking: &[A], relevant: &[B]) -> Score {
        if relevant.is_empty() {
            return Score::pass();
        }
        // The rank of each relevant result found, from 1, in ranking order.
        let mut ranks = Vec::new();
        let mut found = vec![false; relevant.len()];
        let cutoff = self.k.unwrap_or(ranking.len()).min(ranking.len());
        for (rank, result) in ranking[..cutoff].iter().enumerate() {
            let first = (0..relevant.len()).find(|&i| !found[i] && *result == relevant[i]);
            if let Some(i) = first {
                found[i] = true;
                ranks.push(rank + 1);
            }
        }
        let gain = |rank: usize| 1.0 / as_f64(rank + 1).log2();
        let value = match self.measure {
            Measure::Hit => f64::from(u8::from(!ranks.is_empty())),
            Measure::Recall => as_f64(ranks.len()) / as_f64(relevant.len()),
            Measure::ReciprocalRank => ranks.first().map_or(0.0, |&rank| 1.0 / as_f64(rank)),
            Measure::Ndcg => {
                // The best order puts every relevant result first.
                let best = (1..=relevant.len().min(self.k.unwrap_or(usize::MAX))).map(gain);
                let best: f64 = best.sum();
                let gained: f64 = ranks.iter().map(|&rank| gain(rank)).sum();
                // With k at 0 nothing counts, not even the best order.
                if best > 0.0 { gained / best } else { 0.0 }
            }
        };
        let score = Score::measured(value, value >= self.threshold);
        let missed = relevant.len() - ranks.len();
        match missed {
            0 => score,
            1 => score.with_reason("1 relevant result not found"),
            _ => score.with_reason(format!("{missed} relevant results not found")),
        }
    }
}

impl<I, O, E, A, B> Scorer<I, O, E> for Retrieval
where
    O: Deref<Target = [A]>,
    E: Deref<Target = [B]>,
    A: PartialEq<B> + Debug,
    B: Debug,
{
    fn name(&self) -> &str {
        &self.name
    }

    /// Skips cases that expect nothing to be found.
    fn applies_to(&self, case: &Case<I, E>) -> bool {
        case.expected
            .as_ref()
            .is_none_or(|expected| !expected.is_empty())
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        let Context { case, output, .. } = context;
        ready(Ok(match &case.expected {
            None => Score::fail("the case has no expected value"),
            Some(relevant) => self.compare(output, relevant),
        }))
    }
}
