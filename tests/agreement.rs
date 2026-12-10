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
judge against human: agreed on 3/5 (60.0%), kappa 0.167, Scott's pi 0.167
  passed 2/3 good (95% CI 21-94%) and failed 1/2 bad (95% CI 9-91%)
  Youden's J 0.167: too low to correct a pass rate with
  wrongly passed: 2
  wrongly failed: 3"
    );
}

fn near(value: Option<(f64, f64)>, expected: (f64, f64)) -> bool {
    value.is_some_and(|(low, high)| {
        (low - expected.0).abs() < 5e-4 && (high - expected.1).abs() < 5e-4
    })
}

#[test]
fn recall_and_specificity_come_with_wilson_intervals() {
    // 20 of 25 and 15 of 25, worked out from the Wilson score formula.
    let mixed = mixed();
    assert!(near(mixed.recall_interval(), (0.609, 0.911)));
    assert!(near(mixed.specificity_interval(), (0.407, 0.766)));
    assert_eq!(agreement(&[(true, true)]).specificity_interval(), None);
}

#[test]
fn youden_and_scott_pi_match_their_definitions() {
    let mixed = mixed();
    // 0.8 + 0.6 - 1.
    assert!(close(mixed.youden(), 0.4));
    // Pass rates of 0.5 and 0.6 pool to 0.55, so luck is 0.505: (0.7 - 0.505) / 0.495.
    assert!(close(mixed.scott_pi(), 0.195 / 0.495));
}

#[test]
fn skewed_labels_make_scott_pi_more_cautious_than_kappa() {
    // 90 good answers, all passed; of 10 bad ones the judge catches 2.
    let verdicts = [
        vec![(true, true); 90],
        vec![(false, false); 2],
        vec![(false, true); 8],
    ];
    let skewed = agreement(&verdicts.concat());
    assert!(skewed.scott_pi().unwrap() < skewed.kappa().unwrap());
}

#[test]
fn the_corrected_pass_rate_takes_the_judges_mistakes_out() {
    // A judge that passes 60 of 100 new runs, with a recall of 0.8 and a specificity of 0.6:
    // (0.6 + 0.6 - 1) / 0.4 = 0.5 of the answers are really good.
    let mixed = mixed();
    assert!(close(mixed.corrected_pass_rate(60, 100), 0.5));
    // With a pass and a fail added to each count: 61/102, 21/27 and 16/27, and Lee et al.'s
    // variance around 0.515.
    assert!(near(
        mixed.corrected_pass_rate_interval(60, 100),
        (0.099, 0.930)
    ));
    // Passing fewer than the judge's false passes explain is none good.
    assert!(close(mixed.corrected_pass_rate(30, 100), 0.0));
    assert_eq!(mixed.corrected_pass_rate(1, 0), None);
}

#[test]
fn a_judge_that_cannot_tell_good_from_bad_corrects_nothing() {
    // Passes everything: a recall of 1 and a specificity of 0 make Youden's J 0.
    let lenient = agreement(&[vec![(true, true); 19], vec![(false, true)]].concat());
    assert!(close(lenient.youden(), 0.0));
    assert_eq!(lenient.corrected_pass_rate(95, 100), None);
    assert_eq!(lenient.corrected_pass_rate_interval(95, 100), None);
    // Without bad runs, the specificity is unknown.
    let all_good = agreement(&[(true, true), (true, false)]);
    assert_eq!(all_good.corrected_pass_rate(1, 2), None);
}
