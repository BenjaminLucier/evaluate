//! Scoring a ranking against the results it should find.

mod common;

use common::block_on;
use evaluate::{Case, Context, Eval, Outcome, Retrieval, Score, Scorer};

fn value(measure: &Retrieval, ranking: &[&str], relevant: &[&str]) -> f64 {
    measure.compare(ranking, relevant).value()
}

#[test]
fn hit_at_k_is_1_when_a_relevant_result_is_in_the_first_k() {
    assert_eq!(value(&Retrieval::hit_at(2), &["x", "a"], &["a"]), 1.0);
    assert_eq!(value(&Retrieval::hit_at(1), &["x", "a"], &["a"]), 0.0);
}

#[test]
fn recall_at_k_is_the_share_of_relevant_results_in_the_first_k() {
    assert_eq!(
        value(
            &Retrieval::recall_at(3),
            &["a", "x", "b", "c"],
            &["a", "b", "c", "d"]
        ),
        0.5
    );
}

#[test]
fn reciprocal_rank_is_one_over_the_rank_of_the_first_relevant_result() {
    assert_eq!(
        value(
            &Retrieval::reciprocal_rank(),
            &["x", "y", "a", "b"],
            &["b", "a"]
        ),
        1.0 / 3.0
    );
    assert_eq!(value(&Retrieval::reciprocal_rank(), &["x"], &["a"]), 0.0);
}

#[test]
fn ndcg_compares_the_ranking_with_the_best_possible_one() {
    assert_eq!(
        value(&Retrieval::ndcg_at(3), &["a", "b", "x"], &["a", "b"]),
        1.0
    );
    // Found at ranks 2 and 3: (1/log2 3 + 1/log2 4) / (1 + 1/log2 3).
    let ndcg = value(&Retrieval::ndcg_at(3), &["x", "a", "b"], &["a", "b"]);
    assert!((ndcg - 0.693_426_4).abs() < 1e-6, "{ndcg}");
}

#[test]
fn ndcg_counts_relevant_results_beyond_k_as_out_of_reach() {
    // Only one of the two can be in the first 1, so finding it first is the best possible.
    assert_eq!(value(&Retrieval::ndcg_at(1), &["a"], &["a", "b"]), 1.0);
    assert_eq!(value(&Retrieval::ndcg_at(0), &["a"], &["a"]), 0.0);
}

#[test]
fn a_repeated_result_counts_where_it_first_appears() {
    assert_eq!(
        value(&Retrieval::recall_at(3), &["a", "a", "a"], &["a", "b"]),
        0.5
    );
}

#[test]
fn only_a_perfect_score_passes_unless_the_threshold_is_lower() {
    let score = Retrieval::recall_at(2).compare(&["a", "x"], &["a", "b"]);
    assert_eq!(
        score,
        Score::new(0.5, false)
            .unwrap()
            .with_reason("1 relevant result not found")
    );
    assert!(
        Retrieval::recall_at(2)
            .passing_at(0.5)
            .compare(&["a", "x"], &["a", "b"])
            .passed()
    );
}

#[test]
fn the_names_carry_k() {
    let names = [
        Retrieval::hit_at(1),
        Retrieval::recall_at(5),
        Retrieval::reciprocal_rank(),
        Retrieval::ndcg_at(10),
    ]
    .map(|scorer| Scorer::<(), Vec<u8>, Vec<u8>>::name(&scorer).to_owned());
    assert_eq!(names, ["hit@1", "recall@5", "mrr", "ndcg@10"]);
}

#[test]
fn cases_that_expect_nothing_are_skipped_and_cases_without_expected_fail() {
    let cases = [
        Case::new("found", "q").with_expected(vec!["a"]),
        Case::new("nothing to find", "q").with_expected(vec![]),
        Case::new("unlabelled", "q"),
    ];
    let search = async |_: &&str| Ok(vec!["a", "b"]);
    let report = block_on(Eval::new(cases, search).scorer(Retrieval::hit_at(1)).run()).unwrap();

    assert_eq!(report.runs()[1].outcomes(), &[Outcome::Skipped]);
    let scorer = &report.scorers()[0];
    assert_eq!(scorer.failing_cases(), ["unlabelled"]);
    assert_eq!(
        scorer.failures()[0].reason(),
        Some("the case has no expected value")
    );
}

#[test]
fn the_scorer_reads_owned_results_against_borrowed_ids() {
    let case = Case::new("c", ()).with_expected(vec!["a"]);
    let ranking = vec![String::from("a")];
    let score = block_on(Retrieval::reciprocal_rank().score(Context::new(&case, &ranking)));
    assert!(score.unwrap().passed());
}
