//! How well one scorer agrees with another.

mod common;

use common::{block_on, wait};
use evaluate::{Agreement, Case, Error, Eval, when};

/// Compares a judge with the truth. Each item is a case: what the truth and the judge say.
fn agreement(verdicts: &[(bool, bool)]) -> Agreement {
    let case = |(i, verdicts): (usize, &(bool, bool))| Case::<_>::new(i.to_string(), *verdicts);
    let subject = async |verdicts: &(bool, bool)| {
        wait(1).await;
        Ok(*verdicts)
    };
    let eval = Eval::new(verdicts.iter().enumerate().map(case), subject)
        .check("judge", |run| run.output.1)
        .check("human", |run| run.output.0);
    block_on(eval.run())
        .unwrap()
        .agreement("human", "judge")
        .unwrap()
}

fn close(value: Option<f64>, expected: f64) -> bool {
    value.is_some_and(|value| (value - expected).abs() < 1e-9)
}

/// 20 both pass, 15 both fail, 10 false passes and 5 false fails.
fn mixed() -> Agreement {
    let verdicts = [
        vec![(true, true); 20],
        vec![(false, false); 15],
        vec![(false, true); 10],
        vec![(true, false); 5],
    ];
    agreement(&verdicts.concat())
}

#[test]
fn each_measure_matches_its_definition() {
    let mixed = mixed();
    assert_eq!(
        (mixed.n(), mixed.both_pass(), mixed.both_fail()),
        (50, 20, 15)
    );
    assert_eq!((mixed.false_passes(), mixed.false_fails()), (10, 5));
    assert!(close(mixed.accuracy(), 0.7));
    assert!(close(mixed.precision(), 20.0 / 30.0));
    assert!(close(mixed.recall(), 0.8));
    assert!(close(mixed.specificity(), 0.6));
    assert!(close(mixed.f1(), 40.0 / 55.0));
    // Luck is 0.5 * 0.6 + 0.5 * 0.4 = 0.5.
    assert!(close(mixed.kappa(), 0.4));
}

#[test]
fn a_judge_that_passes_everything_gets_no_credit_for_it() {
    let lenient = agreement(&[vec![(true, true); 19], vec![(false, true)]].concat());
    assert!(close(lenient.accuracy(), 0.95));
    assert!(close(lenient.specificity(), 0.0));
    assert!(close(lenient.kappa(), 0.0));
}

#[test]
fn what_cannot_be_worked_out_is_none() {
    let all_good = agreement(&[(true, true); 3]);
    assert_eq!(all_good.accuracy(), Some(1.0));
    assert_eq!((all_good.specificity(), all_good.kappa()), (None, None));

    let all_bad = agreement(&[(false, false); 3]);
    assert_eq!(
        (all_bad.precision(), all_bad.recall(), all_bad.f1()),
        (None, None, None)
    );

    let empty = agreement(&[]);
    assert_eq!(
        (empty.n(), empty.accuracy(), empty.kappa()),
        (0, None, None)
    );
    assert_eq!(empty.to_string(), "judge against human: nothing to compare");
}

#[test]
fn only_runs_that_both_scored_count_and_each_trial_does() {
    let subject = async |input: &&'static str| match *input {
        "down" => Err(Error::subject("timed out")),
        input => Ok(input),
    };
    let cases = ["wrong", "down", "unlabelled"].map(|id| Case::new(id, id).with_expected("right"));
    let eval = Eval::new(cases, subject)
        .check("judge", |_| true)
        .scorer(when(
            |case: &Case<&str, &str>| case.id != "unlabelled",
            evaluate::named("human", evaluate::ExactMatch),
        ))
        .trials(2);
    let report = block_on(eval.run()).unwrap();
    let agreement = report.agreement("human", "judge").unwrap();
    assert_eq!((agreement.n(), agreement.false_passes()), (2, 2));
    assert_eq!(agreement.false_pass_cases(), ["wrong"]);
    assert_eq!(report.agreement("human", "jugde"), None);
}

#[test]
fn the_summary_lists_where_they_disagree() {
    let verdicts = [
        (true, true),
        (false, false),
        (false, true),
        (true, false),
        (true, true),
    ];
    assert_eq!(
        agreement(&verdicts).to_string(),
        "\
judge against human: agreed on 3/5 (60.0%), kappa 0.167
  passed 2/3 good and failed 1/2 bad
  wrongly passed: 2
  wrongly failed: 3"
    );
}
