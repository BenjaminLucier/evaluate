//! How runs add up in the report.

mod common;

use std::cell::{Cell, RefCell};
use std::future::ready;

use common::{block_on, wait};
use evaluate::{
    Case, Contains, Context, Error, Eval, ExactMatch, Failure, Outcome, Report, Score, Scorer,
    Subject, when,
};

/// Uses the output as the score; 0.5 and up passes. An output outside 0 to 1 is an error.
struct Graded;

impl<I, E> Scorer<I, f64, E> for Graded {
    fn name(&self) -> &'static str {
        "graded"
    }

    fn score(&self, context: Context<'_, I, f64, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(Score::new(*context.output, *context.output >= 0.5))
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

fn graded(values: &[f64]) -> Report<f64> {
    let cases = values
        .iter()
        .enumerate()
        .map(|(i, value)| Case::<f64>::new(format!("case-{i}"), *value));
    block_on(Eval::new(cases, Echo).scorer(Graded).run()).unwrap()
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
    )
    .unwrap();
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
    let report = block_on(Eval::new(cases, subject).scorer(Graded).trials(4).run()).unwrap();
    let graded = &report.scorers()[0];
    assert_eq!(graded.n(), 4);
    assert_eq!(graded.mean(), Some(0.25));
    let failed: Vec<_> = graded.failures().iter().map(Failure::trial).collect();
    assert_eq!(failed, [1, 3, 4]);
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
    block_on(Eval::new(cases, subject).scorer(Graded).trials(2).run()).unwrap();
    assert_eq!(*seen.borrow(), ["a", "a", "b", "b"]);
}

#[test]
fn every_run_keeps_its_output_and_scores_whether_it_passed_or_not() {
    let report = graded(&[1.0, 0.25]);
    let [passed, failed] = report.runs() else {
        panic!("expected two runs: {report:?}");
    };
    assert_eq!(passed.case_id(), "case-0");
    assert_eq!(passed.trial(), 1);
    assert_eq!(passed.output(), Ok(&1.0));
    assert_eq!(
        passed.outcomes(),
        [Outcome::Scored(Score::new(1.0, true).unwrap())]
    );
    assert_eq!(failed.case_id(), "case-1");
    assert_eq!(failed.output(), Ok(&0.25));
    assert_eq!(
        failed.outcomes(),
        [Outcome::Scored(Score::new(0.25, false).unwrap())]
    );
}

#[test]
fn a_subject_error_is_an_error_for_every_scorer_and_the_eval_carries_on() {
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
    )
    .unwrap();
    assert_eq!(report.scorers().len(), 2);
    for scorer in report.scorers() {
        assert_eq!(scorer.n(), 1);
        assert_eq!(scorer.mean(), Some(1.0));
        assert_eq!(scorer.pass_rate(), Some(1.0));
        assert_eq!(scorer.failures(), []);
        assert_eq!(scorer.errored_cases(), ["first"]);
        assert_eq!(
            scorer.errors()[0].error(),
            "the subject failed: connection refused"
        );
    }
    let first = &report.runs()[0];
    assert_eq!(
        first.output(),
        Err("the subject failed: connection refused")
    );
    let errored = Outcome::Errored(String::from("the subject failed: connection refused"));
    assert_eq!(first.outcomes(), [errored.clone(), errored]);
}

#[test]
fn a_scorer_error_leaves_the_other_scorers_alone() {
    /// Never reaches a verdict.
    struct Broken;

    impl<I, O, E> Scorer<I, O, E> for Broken {
        fn name(&self) -> &'static str {
            "broken"
        }

        fn score(&self, _: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
            ready(Err(Error::scorer("the judge timed out")))
        }
    }

    let cases = [Case::<f64>::new("a", 1.0)];
    let report = block_on(Eval::new(cases, Echo).scorer(Broken).scorer(Graded).run()).unwrap();
    let [broken, graded] = report.scorers() else {
        panic!("expected two scorers: {report}");
    };
    assert_eq!(broken.pass_rate(), None);
    assert_eq!(
        broken.errors()[0].error(),
        "the scorer failed: the judge timed out"
    );
    assert_eq!(graded.pass_rate(), Some(1.0));
    assert_eq!(graded.errors(), []);
    assert_eq!(report.runs()[0].output(), Ok(&1.0));
}

#[test]
fn a_case_that_lost_trials_to_errors_weighs_as_much_as_any_other() {
    let failing_runs = Cell::new(0);
    let subject = async |input: &&'static str| {
        if *input == "easy" {
            return Ok(1.0);
        }
        failing_runs.set(failing_runs.get() + 1);
        if failing_runs.get() == 1 {
            Ok(0.0)
        } else {
            Err(Error::subject("timed out"))
        }
    };
    let cases = ["easy", "hard"].map(|id| Case::<&str>::new(id, id));
    let report = block_on(Eval::new(cases, subject).scorer(Graded).trials(3).run()).unwrap();
    let graded = &report.scorers()[0];
    assert_eq!(graded.n(), 4);
    assert_eq!(graded.mean(), Some(0.5));
    assert_eq!(graded.pass_rate(), Some(0.75));
}

#[test]
fn a_case_the_scorer_does_not_apply_to_is_skipped_even_when_the_subject_fails() {
    let subject = async |input: &&'static str| match *input {
        "down" => Err(Error::subject("timed out")),
        input => Ok(input),
    };
    let cases = [
        Case::new("france", "Paris").with_expected("Paris"),
        Case::new("poem", "The sea").with_tag("creative"),
        Case::new("ode", "down").with_tag("creative"),
    ];
    let factual = when(|case| case.tags.is_empty(), Contains);
    let eval = Eval::new(cases, subject).scorer(factual).scorer(ExactMatch);
    let report = block_on(eval.run()).unwrap();
    let [contains, exact] = report.scorers() else {
        panic!("expected two scorers: {report}");
    };
    assert_eq!(contains.n(), 1);
    assert_eq!(contains.skipped(), 2);
    assert_eq!(contains.pass_rate(), Some(1.0));
    assert_eq!(contains.errors(), []);
    assert_eq!(exact.skipped(), 0);
    assert_eq!(exact.failing_cases(), ["poem"]);
    assert_eq!(exact.errored_cases(), ["ode"]);
    assert_eq!(report.runs()[1].outcomes()[0], Outcome::Skipped);
    assert_eq!(
        contains.to_string(),
        "contains: mean 1.000 (95% CI 0.171-1.000), passed 1/1 (100.0%), 2 skipped"
    );
}

#[test]
fn a_scorer_that_skips_everything_does_not_look_like_an_empty_eval() {
    let cases = [Case::<f64>::new("a", 1.0)];
    let never = when(|_| false, Graded);
    let report = block_on(Eval::new(cases, Echo).scorer(never).run()).unwrap();
    assert_eq!(report.to_string(), "graded: nothing scored, 1 skipped");
}

#[test]
fn a_scorer_sees_the_trial_and_how_long_the_subject_took() {
    /// Passes the second trial, if the subject took any time.
    struct SecondTrial;

    impl<I, O, E> Scorer<I, O, E> for SecondTrial {
        fn name(&self) -> &'static str {
            "second_trial"
        }

        fn score(&self, run: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
            ready(Ok(if run.trial == 2 && !run.duration.is_zero() {
                Score::pass()
            } else {
                Score::fail("another trial")
            }))
        }
    }

    let subject = async |(): &()| {
        let start = std::time::Instant::now();
        while start.elapsed().is_zero() {}
        Ok(())
    };
    let eval = Eval::new([Case::<()>::new("a", ())], subject).scorer(SecondTrial);
    let report = block_on(eval.trials(3).run()).unwrap();
    let failed: Vec<_> = report.scorers()[0]
        .failures()
        .iter()
        .map(Failure::trial)
        .collect();
    assert_eq!(failed, [1, 3]);
}

#[test]
fn metadata_is_kept_and_setting_a_key_again_replaces_it() {
    let eval = Eval::new([Case::<f64>::new("a", 1.0)], Echo)
        .metadata("model", "small")
        .metadata("prompt", "v1")
        .scorer(Graded)
        .metadata("model", "large");
    let report = block_on(eval.run()).unwrap();
    let metadata: Vec<_> = report.metadata().iter().collect();
    assert_eq!(
        metadata,
        [
            (&String::from("model"), &String::from("large")),
            (&String::from("prompt"), &String::from("v1")),
        ]
    );
}

#[test]
fn a_duplicate_case_id_is_refused_before_anything_runs() {
    let runs = Cell::new(0);
    let subject = async |(): &()| {
        runs.set(runs.get() + 1);
        Ok(1.0)
    };
    let cases = ["a", "b", "a"].map(|id| Case::<()>::new(id, ()));
    let result = block_on(Eval::new(cases, subject).scorer(Graded).run());
    assert!(matches!(result, Err(Error::DuplicateCaseId(id)) if id == "a"));
    assert_eq!(runs.get(), 0);
}

#[test]
fn a_duplicate_scorer_name_is_refused_before_anything_runs() {
    let runs = Cell::new(0);
    let subject = async |(): &()| {
        runs.set(runs.get() + 1);
        Ok(1.0)
    };
    let eval = Eval::new([Case::<()>::new("a", ())], subject);
    let result = block_on(eval.scorer(Graded).scorer(Graded).run());
    assert!(matches!(result, Err(Error::DuplicateScorerName(name)) if name == "graded"));
    assert_eq!(runs.get(), 0);
}

#[test]
fn nothing_ran_means_no_mean_and_no_pass_rate() {
    let no_cases = graded(&[]);
    let no_trials = block_on(
        Eval::new([Case::<f64>::new("a", 1.0)], Echo)
            .scorer(Graded)
            .trials(0)
            .run(),
    )
    .unwrap();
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
        "graded: mean 0.417 (95% CI 0.000-1.000), passed 1/3 (33.3%)\n  failing: case-1, case-2"
    );
    assert_eq!(
        graded(&[1.0]).to_string(),
        "graded: mean 1.000 (95% CI 0.171-1.000), passed 1/1 (100.0%)"
    );
}

#[test]
fn the_summary_counts_errors_apart_from_failures() {
    // 7 is out of range, so it is an error.
    assert_eq!(
        graded(&[1.0, 0.0, 7.0]).to_string(),
        "\
graded: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%), 1 error
  failing: case-1
  errors: case-2"
    );
    assert_eq!(
        graded(&[7.0, 7.0]).to_string(),
        "graded: nothing scored, 2 errors\n  errors: case-0, case-1"
    );
}

#[test]
fn the_detailed_summary_lists_each_run_with_its_reason() {
    let subject = async |input: &&'static str| match *input {
        "down" => Err(Error::subject("timed out")),
        input => Ok(input),
    };
    let cases = ["fine", "wrong", "down"].map(|input| Case::<&str>::new(input, input));
    let eval = Eval::new(cases, subject)
        .check("right", |run| match *run.output {
            "wrong" => Score::fail("It is wrong.\nVery wrong."),
            _ => Score::pass(),
        })
        .check("never", |_| false);
    let report = block_on(eval.run()).unwrap();
    assert_eq!(
        format!("{report:#}"),
        "\
right: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%), 1 error
  failing:
    wrong, trial 1: It is wrong.
      Very wrong.
  errors:
    down, trial 1: the subject failed: timed out
never: mean 0.000 (95% CI 0.000-0.711), passed 0/2 (0.0%), 1 error
  failing:
    fine, trial 1
    wrong, trial 1
  errors:
    down, trial 1: the subject failed: timed out"
    );
}

#[test]
fn an_eval_can_be_spawned_on_a_multithreaded_runtime() {
    fn assert_send<T: Send + 'static>(value: T) -> T {
        value
    }
    let cases = [Case::new("a", String::from("a")).with_expected("model: a")];
    let client = String::from("model");
    let subject = async move |input: &String| {
        wait(1).await;
        Ok(format!("{client}: {input}"))
    };
    let eval = Eval::new(cases, subject)
        .scorer(ExactMatch)
        .scorer(Contains)
        .concurrency(2);
    let report = block_on(assert_send(eval.run())).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}

/// A report of a check, with how many of each case's trials pass.
fn passing<const N: usize>(cases: [(&'static str, usize); N], trials: usize) -> Report<()> {
    let cases = cases.map(|(id, passing)| Case::<usize>::new(id, passing));
    let eval = Eval::new(cases, async |_: &usize| Ok(()))
        .check("passes", |run| run.trial <= run.case.input)
        .trials(trials);
    block_on(eval.run()).unwrap()
}

#[test]
fn all_pass_and_any_pass_average_over_every_choice_of_trials() {
    let close = |value: Option<f64>, expected: f64| (value.unwrap() - expected).abs() < 1e-9;
    let report = passing([("always", 4), ("half", 2), ("never", 0)], 4);
    let passes = &report.scorers()[0];
    // Of the 6 ways to pick two of "half"'s trials, 1 has only passes and 5 have at least one.
    assert!(close(passes.all_pass(2), (1.0 + 1.0 / 6.0) / 3.0));
    assert!(close(passes.any_pass(2), (1.0 + 5.0 / 6.0) / 3.0));
    assert!(close(passes.all_pass(1), 0.5));
    assert!(close(passes.any_pass(1), 0.5));
    assert!(close(passes.all_pass(4), 1.0 / 3.0));
    assert!(close(passes.any_pass(4), 2.0 / 3.0));
    assert_eq!((passes.all_pass(5), passes.any_pass(5)), (None, None));
    assert_eq!(passes.flaky_cases(), ["half"]);
}

#[test]
fn cases_that_lost_too_many_trials_are_left_out_of_all_pass() {
    let calls = Cell::new(0);
    let subject = async |id: &&'static str| {
        calls.set(calls.get() + 1);
        if *id == "down" && calls.get() > 1 {
            return Err(Error::subject("timed out"));
        }
        Ok(*id)
    };
    let cases = ["down", "up"].map(|id| Case::<&str>::new(id, id));
    let eval = Eval::new(cases, subject).check("down", |run| *run.output == "down");
    let report = block_on(eval.trials(2).run()).unwrap();
    let down = &report.scorers()[0];
    assert_eq!((down.all_pass(1), down.all_pass(2)), (Some(0.5), Some(0.0)));
}

#[test]
fn the_summary_says_how_reliable_flaky_cases_make_it() {
    let report = passing([("always", 2), ("half", 1)], 2);
    let reliability = "
  flaky: half
  over 2 trials: all pass 50.0%, at least one passes 100.0%";
    assert!(report.to_string().ends_with(reliability), "{report}");
    assert!(format!("{report:#}").ends_with(reliability), "{report:#}");
    assert!(!passing([("never", 0)], 2).to_string().contains("trials:"));
}

fn close(interval: (f64, f64), expected: (f64, f64)) -> bool {
    (interval.0 - expected.0).abs() < 5e-4 && (interval.1 - expected.1).abs() < 5e-4
}

#[test]
fn graded_scores_that_vary_little_get_a_narrow_interval() {
    let mut values = vec![0.8; 10];
    values.extend([0.9; 10]);
    let report = graded(&values);
    // t(19) = 2.093 times the square root of (19 * 0.0025 * 20/19 + 0.85 * 0.15) / 20 / 20.
    let interval = report.scorers()[0].interval().unwrap();
    assert!(close(interval, (0.806, 0.894)), "{interval:?}");
}

#[test]
fn graded_cases_that_all_agree_still_leave_doubt() {
    // t(4) = 2.776 times the square root of 0.8 * 0.2 / 5 / 5, cut off at 1.
    let interval = graded(&[0.8; 5]).scorers()[0].interval().unwrap();
    assert!(close(interval, (0.578, 1.0)), "{interval:?}");
}

#[test]
fn one_graded_case_says_almost_nothing_about_others() {
    let interval = graded(&[0.6]).scorers()[0].interval().unwrap();
    assert_eq!(interval, (0.0, 1.0));
}

#[test]
fn the_standard_error_is_the_plain_spread_of_the_case_means() {
    // The case means 1, 0.25 and 0 have a variance of 0.2708, over 3 cases.
    let error = graded(&[1.0, 0.25, 0.0]).scorers()[0]
        .standard_error()
        .unwrap();
    assert!((error - 0.3005).abs() < 5e-5, "{error}");
    assert_eq!(graded(&[0.6]).scorers()[0].standard_error(), None);
}

/// One case per value, each pair of values in a group of its own.
fn grouped_in_pairs(pairs: &[(f64, f64)]) -> Report<f64> {
    let cases = pairs.iter().enumerate().flat_map(|(i, (first, second))| {
        [(0, first), (1, second)].map(|(j, value)| {
            Case::<f64>::new(format!("case-{i}-{j}"), *value).with_group(format!("group-{i}"))
        })
    });
    block_on(Eval::new(cases, Echo).scorer(Graded).run()).unwrap()
}

const AGREEING_PAIRS: [(f64, f64); 6] = [
    (0.9, 0.8),
    (0.7, 0.6),
    (0.8, 0.9),
    (0.4, 0.5),
    (0.6, 0.6),
    (0.7, 0.8),
];

#[test]
fn cases_that_share_a_group_count_once_in_the_interval() {
    // Mean 0.692. Group totals of deviations 0.217, -0.083, 0.317, -0.483, -0.183, 0.217: their
    // squares sum to 0.4083, times 6/5 over 144 is 0.003403. Plus 0.692 * 0.308 / (6 * 12) is
    // 0.006364 in all, and t(5) = 2.571 times its square root is 0.2156.
    let report = grouped_in_pairs(&AGREEING_PAIRS);
    let graded = &report.scorers()[0];
    let interval = graded.interval().unwrap();
    assert!(close(interval, (0.476, 0.907)), "{interval:?}");
    assert_eq!(graded.groups(), 6);
    let (low, high) = interval;

    let values: Vec<_> = AGREEING_PAIRS.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let (unrelated_low, unrelated_high) = graded_interval(&values);
    assert!(high - low > 1.5 * (unrelated_high - unrelated_low));
}

fn graded_interval(values: &[f64]) -> (f64, f64) {
    graded(values).scorers()[0].interval().unwrap()
}

#[test]
fn groups_give_a_robust_standard_error_and_a_design_effect() {
    // The square root of 0.003403, and that over the plain variance of the mean, 0.001705.
    let report = grouped_in_pairs(&AGREEING_PAIRS);
    let graded = &report.scorers()[0];
    let error = graded.standard_error().unwrap();
    assert!((error - 0.0638).abs() < 5e-4, "{error}");
    let effect = graded.design_effect().unwrap();
    assert!((effect - 1.996).abs() < 5e-4, "{effect}");
    let summary = report.to_string();
    assert!(
        summary.starts_with(
            "graded: mean 0.692 (95% CI 0.476-0.907), passed 11/12 (91.7%), \
             12 cases in 6 groups (design effect 2.00)"
        ),
        "{summary}"
    );
}

#[test]
fn one_shared_group_is_counted_in_the_singular() {
    let report = grouped_in_pairs(&[(0.9, 0.7)]);
    let summary = report.to_string();
    let first = summary.lines().next().unwrap();
    assert!(first.ends_with(", 2 cases in 1 group"), "{summary}");
}

#[test]
fn a_group_of_one_case_changes_nothing() {
    let cases = [0.9, 0.2, 0.6]
        .iter()
        .enumerate()
        .map(|(i, value)| Case::<f64>::new(format!("case-{i}"), *value).with_group(i.to_string()));
    let report = block_on(Eval::new(cases, Echo).scorer(Graded).run()).unwrap();
    let alone = graded(&[0.9, 0.2, 0.6]);
    assert_eq!(
        report.scorers()[0].interval(),
        alone.scorers()[0].interval()
    );
    assert_eq!(report.scorers()[0].design_effect(), None);
    assert_eq!(report.to_string(), alone.to_string());
}

#[test]
fn a_single_group_leaves_the_mean_wide_open() {
    let cases = [0.9, 0.8, 0.85]
        .iter()
        .enumerate()
        .map(|(i, value)| Case::<f64>::new(format!("case-{i}"), *value).with_group("one"));
    let report = block_on(Eval::new(cases, Echo).scorer(Graded).run()).unwrap();
    let graded = &report.scorers()[0];
    assert_eq!(graded.interval(), Some((0.0, 1.0)));
    assert_eq!(graded.standard_error(), None);
    assert_eq!(graded.design_effect(), None);
}
