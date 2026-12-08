//! How runs add up in the report.

mod common;

use std::cell::{Cell, RefCell};
use std::future::ready;

use common::block_on;
use evaluate::{Case, Contains, Error, Eval, ExactMatch, Report, Score, Scorer, Subject};

/// Uses the output as the score; 0.5 and up passes.
struct Graded;

impl<I, E> Scorer<I, f64, E> for Graded {
    fn name(&self) -> &'static str {
        "graded"
    }

    fn score(&self, _case: &Case<I, E>, output: &f64) -> impl Future<Output = Score> {
        ready(Score::new(*output, *output >= 0.5).unwrap())
    }
}

/// Returns its input.
struct Echo;

impl<I: Clone> Subject<I> for Echo {
    type Output = I;

    fn run(&self, input: &I) -> impl Future<Output = Result<I, Error>> {
        ready(Ok(input.clone()))
    }
}

fn graded(values: &[f64]) -> Report {
    let cases = values
        .iter()
        .enumerate()
        .map(|(i, value)| Case::<f64>::new(format!("case-{i}"), *value));
    block_on(Eval::new(cases, Echo).scorer(Graded).run())
}

#[test]
fn the_mean_uses_values_and_the_pass_rate_uses_verdicts() {
    let report = graded(&[1.0, 0.5, 0.25, 0.25]);
    let graded = &report.scorers()[0];
    assert_eq!(graded.name(), "graded");
    assert_eq!(graded.n(), 4);
    assert_eq!(graded.mean(), Some(0.5));
    assert_eq!(graded.pass_rate(), Some(0.5));
    assert_eq!(graded.failing_cases(), ["case-2", "case-3"]);
}

#[test]
fn each_scorer_is_reported_on_its_own_in_the_order_added() {
    let cases = [
        Case::new("same", "Paris").with_expected("Paris"),
        Case::new("inside", "It is Paris.").with_expected("Paris"),
    ];
    let report = block_on(
        Eval::new(cases, Echo)
            .scorer(ExactMatch)
            .scorer(Contains)
            .run(),
    );
    let [exact, contains] = report.scorers() else {
        panic!("expected two scorers: {report}");
    };
    assert_eq!(exact.name(), "exact_match");
    assert_eq!(exact.failing_cases(), ["inside"]);
    assert_eq!(contains.name(), "contains");
    assert_eq!(contains.failures(), []);
}

#[test]
fn every_trial_counts_and_a_flaky_case_is_listed_once() {
    let runs = Cell::new(0);
    let subject = async |(): &()| {
        runs.set(runs.get() + 1);
        // Passes the second of four trials.
        Ok(if runs.get() == 2 { 1.0 } else { 0.0 })
    };
    let cases = [Case::<()>::new("flaky", ())];
    let report = block_on(Eval::new(cases, subject).scorer(Graded).trials(4).run());
    let graded = &report.scorers()[0];
    assert_eq!(graded.n(), 4);
    assert_eq!(graded.mean(), Some(0.25));
    assert_eq!(graded.failures().len(), 3);
    assert_eq!(graded.failing_cases(), ["flaky"]);
}

#[test]
fn trials_run_in_order_case_by_case() {
    let seen = RefCell::new(Vec::new());
    let subject = async |input: &&'static str| {
        seen.borrow_mut().push(*input);
        Ok(1.0)
    };
    let cases = [Case::<&str>::new("a", "a"), Case::new("b", "b")];
    block_on(Eval::new(cases, subject).scorer(Graded).trials(2).run());
    assert_eq!(*seen.borrow(), ["a", "a", "b", "b"]);
}

#[test]
fn a_failed_run_fails_every_scorer_and_the_eval_carries_on() {
    let subject = async |input: &&'static str| {
        if *input == "down" {
            let cause = std::io::Error::other("connection refused");
            return Err(Error::subject(cause));
        }
        Ok(*input)
    };
    let cases = [
        Case::new("first", "down").with_expected("down"),
        Case::new("second", "up").with_expected("up"),
    ];
    let report = block_on(
        Eval::new(cases, subject)
            .scorer(ExactMatch)
            .scorer(Contains)
            .run(),
    );
    assert_eq!(report.scorers().len(), 2);
    for scorer in report.scorers() {
        assert_eq!(scorer.n(), 2);
        assert_eq!(scorer.mean(), Some(0.5));
        assert_eq!(scorer.failing_cases(), ["first"]);
        assert_eq!(
            scorer.failures()[0].reason(),
            Some("the subject failed: connection refused")
        );
    }
}

#[test]
fn nothing_ran_means_no_mean_and_no_pass_rate() {
    let no_cases = graded(&[]);
    let no_trials = block_on(
        Eval::new([Case::<f64>::new("a", 1.0)], Echo)
            .scorer(Graded)
            .trials(0)
            .run(),
    );
    for report in [no_cases, no_trials] {
        let graded = &report.scorers()[0];
        assert_eq!(graded.n(), 0);
        assert_eq!(graded.mean(), None);
        assert_eq!(graded.pass_rate(), None);
        assert_eq!(report.to_string(), "graded: nothing ran");
    }
}

#[test]
fn the_summary_lists_failing_cases_only_when_there_are_some() {
    assert_eq!(
        graded(&[1.0, 0.25, 0.0]).to_string(),
        "graded: mean 0.417, passed 1/3 (33.3%)\n  failing: case-1, case-2"
    );
    assert_eq!(
        graded(&[1.0]).to_string(),
        "graded: mean 1.000, passed 1/1 (100.0%)"
    );
}

#[test]
fn an_eval_can_be_spawned_on_a_multithreaded_runtime() {
    fn assert_send<T: Send>(value: T) -> T {
        value
    }
    let cases = [Case::new("a", String::from("a")).with_expected("a")];
    let subject = async |input: &String| Ok(input.clone());
    let eval = Eval::new(cases, subject)
        .scorer(ExactMatch)
        .scorer(Contains);
    let report = block_on(assert_send(eval.run()));
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}
