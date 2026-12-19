//! Checking a comparison for CI.

mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::ready;

use common::block_on;
use evaluate::{Breach, Case, Comparison, Context, Error, Eval, Gate, Report, Score, Scorer};

/// Uses the output as the score, under any name.
struct Graded(&'static str);

impl<I, E> Scorer<I, f64, E> for Graded {
    fn name(&self) -> &str {
        self.0
    }

    fn score(&self, run: Context<'_, I, f64, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(Score::new(*run.output, *run.output >= 0.5))
    }
}

/// A report with these scores for each case, one per trial. A case with fewer scores than another
/// has errors for the rest.
fn report(scorer: &'static str, cases: &[(String, Vec<f64>)]) -> Report<f64> {
    let trials = cases.iter().map(|(_, scores)| scores.len()).max();
    let cases = cases
        .iter()
        .map(|(id, scores)| Case::<_>::new(id, RefCell::new(scores.iter().copied().collect())));
    let subject = async |scores: &RefCell<VecDeque<f64>>| {
        let score = scores.borrow_mut().pop_front();
        score.ok_or_else(|| Error::subject("timed out"))
    };
    let eval = Eval::new(cases, subject).scorer(Graded(scorer));
    block_on(eval.trials(trials.unwrap_or(1).max(1)).run()).unwrap()
}

/// `cases` cases that score 1, of which the first `dropped` score 0 after.
fn drop(cases: usize, dropped: usize) -> Comparison {
    let before: Vec<_> = (0..cases).map(|i| (i.to_string(), vec![1.0])).collect();
    let after: Vec<_> = (0..cases)
        .map(|i| (i.to_string(), vec![if i < dropped { 0.0 } else { 1.0 }]))
        .collect();
    report("graded", &after).compare(&report("graded", &before))
}

fn cases(scores: &[(&str, &[f64])]) -> Vec<(String, Vec<f64>)> {
    scores
        .iter()
        .map(|(id, scores)| ((*id).to_owned(), scores.to_vec()))
        .collect()
}

#[test]
fn the_same_scores_pass() {
    assert_eq!(Gate::new().check(&drop(10, 0)), Ok(()));
}

#[test]
fn a_real_drop_fails() {
    // Six of six cases drop: the sign test gives 2 / 64.
    let breaches = Gate::new().check(&drop(6, 6)).unwrap_err();
    let [Breach::Worse { scorer, p_value }] = breaches.breaches() else {
        panic!("{breaches}");
    };
    assert_eq!(scorer, "graded");
    assert!((p_value - 2.0 / 64.0).abs() < 1e-12);
    assert_eq!(breaches.to_string(), "graded: worse (p = 0.0313)");
}

#[test]
fn errors_fail_unless_within_the_budget() {
    // One of four runs times out, and its case is still compared on the other trial.
    let before = report("graded", &cases(&[("a", &[1.0, 1.0]), ("b", &[1.0, 1.0])]));
    let after = report("graded", &cases(&[("a", &[1.0]), ("b", &[1.0, 1.0])]));
    let comparison = after.compare(&before);
    let breaches = Gate::new().check(&comparison).unwrap_err();
    assert_eq!(
        breaches.to_string(),
        "graded: 1 of 4 runs ended in errors, more than 0.0%"
    );
    assert_eq!(Gate::new().errors(0.25).check(&comparison), Ok(()));
    assert!(Gate::new().errors(0.2).check(&comparison).is_err());
}

#[test]
fn uncompared_cases_fail_unless_allowed() {
    let before = report("graded", &cases(&[("a", &[1.0])]));
    let after = report("graded", &cases(&[("a", &[1.0]), ("new", &[1.0])]));
    let comparison = after.compare(&before);
    assert_eq!(
        Gate::new().check(&comparison).unwrap_err().breaches(),
        [Breach::Uncompared {
            scorer: "graded".into(),
            cases: vec!["new".into()]
        }]
    );
    assert_eq!(Gate::new().allow_uncompared().check(&comparison), Ok(()));
}

#[test]
fn a_scorer_with_nothing_to_compare_fails_even_when_uncompared_cases_are_allowed() {
    let before = report("old", &cases(&[("a", &[1.0])]));
    let after = report("new", &cases(&[("a", &[1.0])]));
    let breaches = Gate::new()
        .allow_uncompared()
        .check(&after.compare(&before))
        .unwrap_err();
    assert_eq!(
        breaches.to_string(),
        "new: nothing to compare\nold: nothing to compare"
    );
}

#[test]
fn a_margin_fails_a_comparison_too_small_to_rule_out_a_large_drop() {
    // Two of ten cases drop: unclear, but the difference's interval reaches down to -0.562.
    let comparison = drop(10, 2);
    assert_eq!(Gate::new().check(&comparison), Ok(()));
    let breaches = Gate::new().margin(0.1).check(&comparison).unwrap_err();
    assert_eq!(
        breaches.to_string(),
        "graded: could have dropped by 0.562, more than the margin of 0.100"
    );
    assert_eq!(Gate::new().margin(0.6).check(&comparison), Ok(()));
}

#[test]
fn a_margin_passes_a_real_drop_that_is_surely_small() {
    // 20 of 200 cases drop: surely worse, but the interval's low end is -0.143.
    let comparison = drop(200, 20);
    assert!(Gate::new().check(&comparison).is_err());
    assert_eq!(Gate::new().margin(0.15).check(&comparison), Ok(()));
    assert!(Gate::new().margin(0.14).check(&comparison).is_err());
}

#[test]
fn metadata_that_must_be_the_same_fails_the_gate_when_it_differs() {
    let judged_by = |model: Option<&str>| {
        let eval = Eval::new([Case::<_>::new("a", 1.0)], async |n: &f64| Ok(*n))
            .scorer(Graded("graded"))
            .metadata("prompt", "v1");
        let eval = match model {
            Some(model) => eval.metadata("judge", model),
            None => eval,
        };
        block_on(eval.run()).unwrap()
    };
    let gate = Gate::new().allow_uncompared().same("judge");
    let sonnet = judged_by(Some("sonnet"));
    assert_eq!(
        gate.check(&judged_by(Some("sonnet")).compare(&sonnet)),
        Ok(())
    );

    let breaches = gate
        .check(&judged_by(Some("haiku")).compare(&sonnet))
        .unwrap_err();
    assert_eq!(
        breaches.breaches(),
        [Breach::Metadata {
            key: String::from("judge"),
            before: Some(String::from("sonnet")),
            after: Some(String::from("haiku")),
        }]
    );
    assert_eq!(
        breaches.to_string(),
        "metadata judge differs from the baseline: sonnet -> haiku, so the scores can't be compared"
    );
    let unset = gate.check(&judged_by(None).compare(&sonnet)).unwrap_err();
    assert!(matches!(
        &unset.breaches()[0],
        Breach::Metadata { after: None, .. }
    ));
}
