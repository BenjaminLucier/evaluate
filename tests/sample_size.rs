//! How many cases an eval needs.

mod common;

use common::block_on;
use evaluate::{Case, Context, Eval, Report, cases_for_margin, cases_to_detect};

/// A report with one trial per case, which passes where `passes` is true.
fn report(passes: &[bool]) -> Report<bool> {
    let cases = passes
        .iter()
        .enumerate()
        .map(|(i, &pass)| Case::<_, ()>::new(i.to_string(), pass));
    let subject = async |pass: &bool| Ok(*pass);
    let eval =
        Eval::new(cases, subject).check("passed", |run: Context<'_, bool, bool, ()>| *run.output);
    block_on(eval.run()).unwrap()
}

#[test]
fn before_any_run_the_margin_takes_the_worst_case() {
    assert_eq!(cases_for_margin(0.05), Some(381));
    assert_eq!(cases_for_margin(0.1), Some(93));
    assert_eq!(cases_for_margin(1.0), Some(1));
}

#[test]
fn before_any_comparison_a_change_takes_the_worst_case() {
    assert_eq!(cases_to_detect(0.1), Some(401));
    assert_eq!(cases_to_detect(0.2), Some(106));
    assert_eq!(cases_to_detect(1.0), Some(12));
}

#[test]
fn a_margin_or_change_has_to_be_above_0_and_at_most_1() {
    for size in [0.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
        assert_eq!(cases_for_margin(size), None, "{size}");
        assert_eq!(cases_to_detect(size), None, "{size}");
    }
}

#[test]
fn a_first_run_where_every_case_passed_needs_fewer_cases() {
    let report = report(&[true; 10]);
    let scorer = &report.scorers()[0];
    assert_eq!(scorer.cases(), 10);
    assert_eq!(scorer.cases_for_margin(0.05), Some(185));
    assert_eq!(scorer.cases_for_margin(0.1), Some(44));
}

#[test]
fn as_many_cases_as_it_asks_for_make_the_interval_that_narrow() {
    let pilot: Vec<_> = (0..10).map(|i| i % 2 == 0).collect();
    let needed = report(&pilot).scorers()[0].cases_for_margin(0.1).unwrap();
    assert_eq!(needed, 93);

    let full: Vec<_> = (0..needed).map(|i| i % 2 == 0).collect();
    let (low, high) = report(&full).scorers()[0].interval().unwrap();
    assert!(high - low <= 0.2, "{low}-{high}");
}

#[test]
fn a_report_with_nothing_scored_cannot_say() {
    let report = report(&[]);
    let scorer = &report.scorers()[0];
    assert_eq!(scorer.cases(), 0);
    assert_eq!(scorer.cases_for_margin(0.1), None);
}

#[test]
fn a_first_comparison_where_nothing_moved_still_asks_for_some_cases() {
    let same = report(&[true; 20]);
    let comparison = same.compare(&same);
    assert_eq!(comparison.scorers()[0].cases_to_detect(0.1), Some(80));
}

#[test]
fn a_first_comparison_where_everything_dropped_goes_by_that() {
    let comparison = report(&[false; 10]).compare(&report(&[true; 10]));
    let scorer = &comparison.scorers()[0];
    assert_eq!(scorer.cases_to_detect(0.1), Some(248));
    assert_eq!(scorer.cases_to_detect(0.5), Some(18));
    assert_eq!(scorer.cases_to_detect(0.0), None);
}

#[test]
fn a_comparison_with_no_compared_cases_cannot_say() {
    let comparison = report(&[true; 3]).compare(&report(&[]));
    assert_eq!(comparison.scorers()[0].cases_to_detect(0.1), None);
}
