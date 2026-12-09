//! Numbers of your own, results by tag and confidence intervals.

mod common;

use common::{block_on, wait};
use evaluate::{Case, Error, Eval, Report};

/// Fails on negative inputs and returns the others.
async fn echo(input: &f64) -> Result<f64, Error> {
    wait(1).await;
    if *input < 0.0 {
        return Err(Error::subject("timed out"));
    }
    Ok(*input)
}

fn cases(inputs: &[f64]) -> Vec<Case<f64>> {
    let case = |(i, input): (usize, &f64)| Case::new(format!("case-{i}"), *input);
    inputs.iter().enumerate().map(case).collect()
}

fn measured(inputs: &[f64]) -> Report<f64> {
    let eval = Eval::new(cases(inputs), echo).metric("cost", |run| *run.output);
    block_on(eval.run()).unwrap()
}

#[test]
fn a_metric_adds_up_the_runs_that_have_a_value() {
    let eval = Eval::new(cases(&[1.0, 2.5, -1.0, 4.0]), echo)
        .metric("cost", |run| *run.output)
        .check("cheap", |run| *run.output < 3.0)
        .metric("over_two", |run| {
            Some(*run.output).filter(|cost| *cost > 2.0)
        })
        .trials(2);
    let report = block_on(eval.run()).unwrap();
    let [cost, over_two] = report.metrics() else {
        panic!("not two metrics");
    };
    assert_eq!((cost.name(), cost.n(), cost.total()), ("cost", 6, 15.0));
    assert_eq!(
        (cost.mean(), cost.min(), cost.max()),
        (Some(2.5), Some(1.0), Some(4.0))
    );
    assert_eq!((over_two.n(), over_two.total()), (4, 13.0));
    assert_eq!(report.runs()[0].metrics(), [Some(1.0), None]);
    assert_eq!(report.runs()[4].metrics(), [None, None]);
    assert_eq!(report.scorers().len(), 1);
}

#[test]
fn nan_and_infinity_are_not_values() {
    let report = measured(&[f64::NAN, f64::INFINITY]);
    let cost = &report.metrics()[0];
    assert_eq!((cost.n(), cost.total()), (0, 0.0));
    assert_eq!((cost.mean(), cost.min(), cost.max()), (None, None, None));
    assert_eq!(cost.to_string(), "cost: nothing measured");
}

#[test]
fn small_and_large_metrics_print_readably() {
    for (inputs, printed) in [
        (
            &[0.000_123_46, 0.000_2][..],
            "cost: total 0.0003235, mean 0.0001617, from 0.0001235 to 0.0002 (2 runs)",
        ),
        (
            &[0.1, 0.2],
            "cost: total 0.3, mean 0.15, from 0.1 to 0.2 (2 runs)",
        ),
        (
            &[1_234_567.0, 150.0, 12.346],
            "cost: total 1234729, mean 411576, from 12.35 to 1234567 (3 runs)",
        ),
        (&[0.0], "cost: total 0, mean 0, from 0 to 0 (1 run)"),
    ] {
        assert_eq!(measured(inputs).metrics()[0].to_string(), printed);
    }
}

#[test]
fn two_metrics_cannot_share_a_name() {
    let subject = async |_: &f64| -> Result<f64, Error> { panic!("the subject was called") };
    let eval = Eval::new(cases(&[1.0]), subject)
        .metric("cost", |run| *run.output)
        .metric("cost", |run| *run.output);
    let result = block_on(eval.run());
    assert!(matches!(result, Err(Error::DuplicateMetricName(name)) if name == "cost"));
}

#[test]
fn a_report_can_be_split_by_tag() {
    let cases = [
        Case::<f64>::new("a", 1.0).with_tag("easy"),
        Case::new("b", 0.0).with_tag("hard").with_tag("maths"),
        Case::new("c", 1.0).with_tag("hard"),
        Case::new("d", 0.0),
    ];
    let eval = Eval::new(cases, echo)
        .check("one", |run| *run.output > 0.5)
        .metric("cost", |run| *run.output);
    let report = block_on(eval.run()).unwrap();
    assert_eq!(report.tags(), ["easy", "hard", "maths"]);

    let hard = report.tagged("hard");
    let ids: Vec<_> = hard.runs().iter().map(evaluate::Run::case_id).collect();
    assert_eq!(ids, ["b", "c"]);
    assert_eq!(hard.scorers()[0].mean(), Some(0.5));
    assert_eq!(hard.metrics()[0].n(), 2);
    assert_eq!(hard.compare(&hard).scorers()[0].cases(), 2);
    assert_eq!(report.tagged("unknown").runs(), []);

    assert_eq!(
        report.to_string(),
        "\
one: mean 0.500 (95% CI 0.154-0.846), passed 2/4 (50.0%)
  failing: b, d
  by tag: easy 1.000, hard 0.500, maths 0.000
cost: total 2, mean 0.5, from 0 to 1 (4 runs)"
    );
}

/// The interval for a check that the first `passing` of `n` cases pass.
fn interval(passing: f64, n: u32, trials: usize) -> (f64, f64) {
    let inputs: Vec<_> = (0..n).map(f64::from).collect();
    let eval = Eval::new(cases(&inputs), echo)
        .check("passes", move |run| *run.output < passing)
        .trials(trials);
    let report = block_on(eval.run()).unwrap();
    report.scorers()[0].interval().unwrap()
}

fn close(interval: (f64, f64), expected: (f64, f64)) -> bool {
    (interval.0 - expected.0).abs() < 5e-4 && (interval.1 - expected.1).abs() < 5e-4
}

#[test]
fn the_interval_narrows_with_cases_and_not_with_repeats_of_the_same_answer() {
    // Plus four by hand: 52/104 +- 1.96 * sqrt(0.25 / 104).
    assert!(close(interval(50.0, 100, 1), (0.404, 0.596)));
    assert!(close(interval(50.0, 100, 5), (0.404, 0.596)));
    assert!(close(interval(5.0, 10, 1), (0.238, 0.762)));
}

#[test]
fn a_few_passes_do_not_prove_perfection() {
    // 7/9 +- 1.96 * sqrt(14/81 / 9), cut off at 1.
    assert!(close(interval(5.0, 5, 1), (0.506, 1.0)));
    assert!(close(interval(0.0, 5, 1), (0.0, 0.494)));
}

#[test]
fn without_scores_there_is_no_interval() {
    let eval = Eval::new(cases(&[-1.0]), echo).check("any", |_| true);
    assert_eq!(block_on(eval.run()).unwrap().scorers()[0].interval(), None);
}
