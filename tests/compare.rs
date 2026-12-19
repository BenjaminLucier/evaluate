//! Comparing a report with a baseline.

mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::ready;

use common::block_on;
use evaluate::{
    Case, Context, Error, Eval, MetricComparison, Report, Score, Scorer, ScorerComparison, Trend,
    Verdict, when,
};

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
fn report(cases: &[(&str, &[f64])]) -> Report<f64> {
    report_by("graded", cases)
}

fn report_by(scorer: &'static str, cases: &[(&str, &[f64])]) -> Report<f64> {
    report_with(scorer, cases, |_| None)
}

/// A report whose cases are grouped by the first letter of their id.
fn grouped(cases: &[(&str, &[f64])]) -> Report<f64> {
    report_with("graded", cases, |id| id.get(..1))
}

fn report_with(
    scorer: &'static str,
    cases: &[(&str, &[f64])],
    group: impl Fn(&str) -> Option<&str>,
) -> Report<f64> {
    let trials = cases.iter().map(|(_, scores)| scores.len()).max();
    let cases = cases.iter().map(|(id, scores)| {
        let case = Case::<_>::new(*id, RefCell::new(scores.iter().copied().collect()));
        match group(id) {
            Some(group) => case.with_group(group),
            None => case,
        }
    });
    let subject = async |scores: &RefCell<VecDeque<f64>>| {
        let score = scores.borrow_mut().pop_front();
        score.ok_or_else(|| Error::subject("timed out"))
    };
    let eval = Eval::new(cases, subject).scorer(Graded(scorer));
    block_on(eval.trials(trials.unwrap_or(1).max(1)).run()).unwrap()
}

fn compare(before: &[(&str, &[f64])], after: &[(&str, &[f64])]) -> ScorerComparison {
    report(after).compare(&report(before)).scorers()[0].clone()
}

/// Compares `cases` cases that all go from 1 to 0 in each of `trials` trials.
fn collapse(cases: usize, trials: usize) -> ScorerComparison {
    let ids = &["a", "b", "c", "d", "e", "f"][..cases];
    let (ones, zeros) = (vec![1.0; trials], vec![0.0; trials]);
    let before: Vec<_> = ids.iter().map(|id| (*id, &ones[..])).collect();
    let after: Vec<_> = ids.iter().map(|id| (*id, &zeros[..])).collect();
    compare(&before, &after)
}

#[test]
fn the_p_value_matches_the_exact_test() {
    // Two of all the ways to deal the scores are as extreme: the real one and its mirror image.
    for (cases, trials, exact) in [
        (1, 1, 1.0),
        (5, 1, 2.0 / 32.0),
        (6, 1, 2.0 / 64.0),
        (1, 3, 2.0 / 20.0),
        (1, 4, 2.0 / 70.0),
        (2, 2, 2.0 / 36.0),
    ] {
        let p = collapse(cases, trials).p_value().unwrap();
        assert!(
            (p - exact).abs() < 0.01,
            "{cases} cases, {trials} trials: {p}, not {exact}"
        );
    }
}

#[test]
fn a_drop_is_worse_only_when_there_are_enough_runs_to_tell() {
    for (cases, trials, verdict) in [
        (5, 1, Verdict::Unclear),
        (6, 1, Verdict::Worse),
        (1, 3, Verdict::Unclear),
        (1, 4, Verdict::Worse),
    ] {
        assert_eq!(collapse(cases, trials).verdict(), Some(verdict));
    }
}

#[test]
fn a_rise_is_better() {
    let comparison = compare(&[("a", &[0.0; 5])], &[("a", &[1.0; 5])]);
    assert_eq!(comparison.verdict(), Some(Verdict::Better));
    assert_eq!(comparison.better_cases(), ["a"]);
    assert_eq!(comparison.worse_cases(), [""; 0]);
}

#[test]
fn the_same_scores_in_another_order_are_no_change() {
    let comparison = compare(&[("a", &[0.1, 0.2, 0.7])], &[("a", &[0.7, 0.2, 0.1])]);
    assert_eq!(comparison.p_value(), Some(1.0));
    assert_eq!(comparison.verdict(), Some(Verdict::Unclear));
    assert_eq!(comparison.better_cases(), [""; 0]);
    assert_eq!(comparison.worse_cases(), [""; 0]);
}

#[test]
fn easy_and_hard_cases_do_not_hide_a_change() {
    // Each case drops a little, far less than the cases differ from each other.
    let comparison = compare(
        &[
            ("a", &[0.95]),
            ("b", &[0.1]),
            ("c", &[0.9]),
            ("d", &[0.2]),
            ("e", &[0.8]),
            ("f", &[0.3]),
        ],
        &[
            ("a", &[0.9]),
            ("b", &[0.05]),
            ("c", &[0.85]),
            ("d", &[0.15]),
            ("e", &[0.75]),
            ("f", &[0.25]),
        ],
    );
    assert_eq!(comparison.verdict(), Some(Verdict::Worse));
}

#[test]
fn only_cases_that_both_reports_scored_are_compared() {
    let before: &[(&str, &[f64])] = &[("both", &[1.0]), ("gone", &[0.0]), ("down", &[0.0])];
    let after: &[(&str, &[f64])] = &[("new", &[0.0]), ("down", &[]), ("both", &[0.5])];
    let comparison = compare(before, after);
    assert_eq!(comparison.baseline_mean(), Some(1.0));
    assert_eq!(comparison.mean(), Some(0.5));
    assert_eq!(comparison.worse_cases(), ["both"]);
    assert_eq!(comparison.uncompared_cases(), ["new", "down", "gone"]);
}

#[test]
fn errors_are_left_out_and_every_case_weighs_the_same() {
    // "b" has one score and two errors in each report.
    let comparison = compare(
        &[("a", &[1.0, 1.0, 1.0]), ("b", &[1.0])],
        &[("a", &[1.0, 1.0, 1.0]), ("b", &[0.0])],
    );
    assert_eq!(comparison.cases(), 2);
    assert_eq!(comparison.baseline_mean(), Some(1.0));
    assert_eq!(comparison.mean(), Some(0.5));
    assert_eq!(comparison.uncompared_cases(), [""; 0]);
}

#[test]
fn a_case_that_lost_trials_to_errors_is_compared_on_fewer_runs() {
    let comparison = compare(
        &[("a", &[1.0; 5]), ("b", &[1.0; 5])],
        &[("a", &[1.0]), ("b", &[1.0; 5])],
    );
    assert_eq!(comparison.uncompared_cases(), [""; 0]);
    assert_eq!(comparison.cases(), 2);
    assert_eq!(comparison.baseline_n(), 10);
    assert_eq!(comparison.n(), 6);
}

#[test]
fn scorers_are_matched_by_name_whatever_their_order() {
    let run = |first, second| {
        let cases = [Case::<()>::new("a", ())];
        let subject = async |(): &()| Ok(1.0);
        let eval = Eval::new(cases, subject).scorer(Graded(first));
        block_on(eval.scorer(Graded(second)).run()).unwrap()
    };
    let comparison = run("x", "y").compare(&run("y", "x"));
    let compared: Vec<_> = comparison
        .scorers()
        .iter()
        .map(|scorer| (scorer.name(), scorer.cases()))
        .collect();
    assert_eq!(compared, [("x", 1), ("y", 1)]);
}

#[test]
fn a_scorer_that_only_one_report_has_is_listed_with_nothing_to_compare() {
    let before = report_by("old", &[("a", &[1.0])]);
    let after = report_by("new", &[("a", &[1.0])]);
    let comparison = after.compare(&before);
    let names: Vec<_> = comparison
        .scorers()
        .iter()
        .map(ScorerComparison::name)
        .collect();
    assert_eq!(names, ["new", "old"]);
    for scorer in comparison.scorers() {
        assert_eq!(scorer.verdict(), None);
        assert_eq!(scorer.mean(), None);
        assert_eq!(scorer.uncompared_cases(), ["a"]);
    }
    assert_eq!(
        comparison.to_string(),
        "new: nothing to compare\nold: nothing to compare"
    );
}

#[test]
fn the_summary_shows_the_means_the_verdict_and_the_cases() {
    let comparison = compare(
        &[("a", &[1.0]), ("b", &[0.0]), ("c", &[1.0]), ("d", &[1.0])],
        &[("a", &[0.0]), ("b", &[1.0]), ("c", &[1.0]), ("e", &[1.0])],
    );
    assert_eq!(
        comparison.to_string(),
        "graded: mean 0.667 -> 0.667 (+0.000, 95% CI -1.000 to +1.000), could be chance \
         (p = 1.0000, cases: 3, runs: 3 -> 3)\n  \
         newly failing: a\n  better: b\n  not compared: e, d"
    );
    let worse = collapse(1, 5).to_string();
    assert!(
        worse.starts_with("graded: mean 1.000 -> 0.000 (-1.000, 95% CI -1.000 to ")
            && worse.contains("), worse (p = 0.00"),
        "{worse}"
    );
}

#[test]
fn a_case_is_uncompared_only_if_the_scorer_applies_to_it_in_one_of_the_reports() {
    let run = |skipped: &'static [&'static str]| {
        let cases = ["a", "b", "c"].map(|id| Case::<()>::new(id, ()));
        let applies = move |case: &Case<()>| !skipped.contains(&case.id.as_str());
        let subject = async |(): &()| Ok(1.0);
        let eval = Eval::new(cases, subject).scorer(when(applies, Graded("graded")));
        block_on(eval.run()).unwrap()
    };
    let comparison = run(&["b"]).compare(&run(&["b", "c"]));
    let graded = &comparison.scorers()[0];
    assert_eq!(graded.cases(), 1);
    assert_eq!(graded.uncompared_cases(), ["c"]);
}

#[test]
fn metadata_that_differs_is_listed_first() {
    let run = |metadata: &[(&str, &str)]| {
        let subject = async |(): &()| Ok(1.0);
        let mut eval = Eval::new([Case::<()>::new("a", ())], subject);
        for (key, value) in metadata {
            eval = eval.metadata(*key, *value);
        }
        block_on(eval.run()).unwrap()
    };
    let before = run(&[("model", "small"), ("dataset", "v1"), ("judge", "x")]);
    let after = run(&[("model", "large"), ("dataset", "v1"), ("prompt", "v2")]);
    let comparison = after.compare(&before);
    let changes: Vec<_> = comparison
        .metadata_changes()
        .iter()
        .map(|change| (change.key(), change.before(), change.after()))
        .collect();
    assert_eq!(
        changes,
        [
            ("judge", Some("x"), None),
            ("model", Some("small"), Some("large")),
            ("prompt", None, Some("v2")),
        ]
    );
    assert_eq!(
        comparison.to_string(),
        "metadata judge: x -> not set\nmetadata model: small -> large\n\
         metadata prompt: not set -> v2\nno scorers"
    );
}

/// Compares a metric with one value per case in each report. A negative value is a failed run.
fn compare_metric(before: &[f64], after: &[f64]) -> MetricComparison {
    let report = |values: &[f64]| {
        let case = |(i, value): (usize, &f64)| Case::<f64>::new(i.to_string(), *value);
        let subject = async |value: &f64| {
            if *value < 0.0 {
                return Err(Error::subject("timed out"));
            }
            Ok(*value)
        };
        let eval = Eval::new(values.iter().enumerate().map(case), subject);
        block_on(eval.metric("cost", |run| *run.output).run()).unwrap()
    };
    report(after).compare(&report(before)).metrics()[0].clone()
}

#[test]
fn a_metric_goes_higher_or_lower_whatever_its_size() {
    for size in [1e-12, 1.0, 1e12] {
        let [low, high] = [[size; 8], [size * 1.5; 8]];
        let up = compare_metric(&low, &high);
        assert_eq!(up.trend(), Some(Trend::Higher), "{size}");
        assert!((up.mean().unwrap() / up.baseline_mean().unwrap() - 1.5).abs() < 1e-9);
        assert_eq!(compare_metric(&high, &low).trend(), Some(Trend::Lower));
        assert_eq!(compare_metric(&low, &low).p_value(), Some(1.0));
    }
    assert_eq!(compare_metric(&[0.0; 8], &[0.0; 8]).p_value(), Some(1.0));
}

#[test]
fn a_metric_is_compared_on_the_cases_with_a_value_in_both_reports() {
    let cost = compare_metric(&[1.0, 2.0, -1.0, -1.0], &[2.0, -1.0, 3.0, -1.0]);
    assert_eq!((cost.cases(), cost.baseline_n(), cost.n()), (1, 1, 1));
    assert_eq!(cost.uncompared_cases(), ["2", "1"]);
    assert_eq!(
        cost.to_string(),
        "cost: mean 1 -> 2 (+100.0%), could be chance (p = 1.0000, cases: 1, runs: 1 -> 1)
  not compared: 2, 1"
    );
}

#[test]
fn a_metric_that_only_one_report_has_is_listed() {
    let subject = async |(): &()| Ok(());
    let eval = || Eval::new([Case::<()>::new("a", ())], subject).check("ok", |_| true);
    let without = block_on(eval().run()).unwrap();
    let with = block_on(eval().metric("cost", |_| 1.0).run()).unwrap();
    for comparison in [with.compare(&without), without.compare(&with)] {
        assert_eq!(comparison.metrics()[0].trend(), None);
        assert!(
            comparison
                .to_string()
                .ends_with("\ncost: nothing to compare")
        );
    }
}

#[test]
fn the_difference_comes_with_an_interval_over_cases() {
    // Two of ten cases drop from 1 to 0. The changes have a mean of -0.2 and a variance of 0.178;
    // with one case's worth of 1 - 0.2^2 mixed in, t(9) = 2.262 times 0.16 either side.
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let before: Vec<_> = ids.iter().map(|id| (*id, &[1.0][..])).collect();
    let mut after = before.clone();
    after[0].1 = &[0.0];
    after[1].1 = &[0.0];
    let comparison = compare(&before, &after);
    assert!((comparison.difference().unwrap() + 0.2).abs() < 1e-12);
    let (low, high) = comparison.difference_interval().unwrap();
    assert!(
        (low + 0.562).abs() < 5e-4 && (high - 0.162).abs() < 5e-4,
        "{low} {high}"
    );
}

#[test]
fn a_few_cases_that_moved_alike_still_leave_doubt_about_others() {
    // Each change is -0.5: t(2) = 4.303 times the square root of 0.75 / 3 / 3, cut off at -1.
    let comparison = compare(
        &[("a", &[0.75]), ("b", &[0.75]), ("c", &[0.75])],
        &[("a", &[0.25]), ("b", &[0.25]), ("c", &[0.25])],
    );
    let (low, high) = comparison.difference_interval().unwrap();
    assert!(
        (low + 1.0).abs() < 1e-12 && (high - 0.742).abs() < 5e-4,
        "{low} {high}"
    );
}

#[test]
fn single_pass_or_fail_runs_get_the_exact_sign_test() {
    // 8 cases went up and 2 down: twice the chance of 2 or fewer heads in 10 tosses, 56/512.
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];
    let before: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            (
                *id,
                if i < 8 || i == 10 {
                    &[0.0][..]
                } else {
                    &[1.0][..]
                },
            )
        })
        .collect();
    let after: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, if i < 8 { &[1.0][..] } else { &[0.0][..] }))
        .collect();
    let p = compare(&before, &after).p_value().unwrap();
    assert!((p - 56.0 / 512.0).abs() < 1e-12, "{p}");
}

#[test]
fn thousands_of_cases_do_not_break_the_exact_test() {
    let ids: Vec<_> = (0..3000).map(|i| i.to_string()).collect();
    let before: Vec<_> = ids.iter().map(|id| (id.as_str(), &[1.0][..])).collect();
    let after: Vec<_> = ids.iter().map(|id| (id.as_str(), &[0.0][..])).collect();
    let comparison = compare(&before, &after);
    let p = comparison.p_value().unwrap();
    assert!((0.0..1e-100).contains(&p), "{p}");
    assert_eq!(comparison.verdict(), Some(Verdict::Worse));
}

#[test]
fn cases_that_share_a_group_count_once_in_the_test() {
    // Six cases drop from 1 to 0, two in each of three groups. Of the 8 ways to flip the groups'
    // changes, 2 move the mean as far; unrelated, it would take 2 of 64.
    let ids = ["a1", "a2", "b1", "b2", "c1", "c2"];
    let before: Vec<_> = ids.iter().map(|id| (*id, &[1.0][..])).collect();
    let after: Vec<_> = ids.iter().map(|id| (*id, &[0.0][..])).collect();
    let together = grouped(&after).compare(&grouped(&before)).scorers()[0].clone();
    assert!((together.p_value().unwrap() - 0.25).abs() < 1e-12);
    assert_eq!(together.verdict(), Some(Verdict::Unclear));
    assert_eq!(together.groups(), 3);
    let apart = compare(&before, &after);
    assert!((apart.p_value().unwrap() - 2.0 / 64.0).abs() < 1e-12);
    assert_eq!(apart.verdict(), Some(Verdict::Worse));
}

#[test]
fn the_difference_interval_counts_each_group_once() {
    // Changes -1, -1 | 0, 0 | 0, 0 | -0.5, 0, with a mean of -0.3125. The groups' deviations total
    // -1.375, 0.625, 0.625 and 0.125: their squares sum to 2.672, times 4/3 over 64 is 0.05566.
    // Plus (1 - 0.3125^2) / (4 * 8) is 0.08419, and t(3) = 3.182 times its square root is 0.923.
    let before: Vec<_> = ["a1", "a2", "b1", "b2", "c1", "c2", "d1", "d2"]
        .iter()
        .map(|id| (*id, &[1.0][..]))
        .collect();
    let mut after = before.clone();
    after[0].1 = &[0.0];
    after[1].1 = &[0.0];
    after[6].1 = &[0.5];
    let comparison = grouped(&after).compare(&grouped(&before));
    let scorer = &comparison.scorers()[0];
    let (low, high) = scorer.difference_interval().unwrap();
    assert!(
        (low + 1.0).abs() < 1e-12 && (high - 0.611).abs() < 5e-4,
        "{low} {high}"
    );
    // Flipping the two groups that changed: 2 of 4 ways move it as far.
    assert!((scorer.p_value().unwrap() - 0.5).abs() < 1e-12);
    assert!(
        comparison
            .to_string()
            .contains("(p = 0.5000, cases: 8 in 4 groups, runs: 8 -> 8)"),
        "{comparison}"
    );
}

#[test]
fn newly_failing_cases_passed_every_run_before_and_fail_one_now() {
    let comparison = compare(
        &[
            ("a", &[1.0, 1.0]),
            ("b", &[1.0, 0.0]),
            ("c", &[0.9, 0.8]),
            ("d", &[1.0]),
        ],
        &[
            ("a", &[1.0, 0.0]),
            ("b", &[0.0, 0.0]),
            ("c", &[0.6, 0.4]),
            ("d", &[0.9]),
        ],
    );
    // b was already failing, and d dropped without failing.
    assert_eq!(comparison.newly_failing(), ["a", "c"]);
    assert_eq!(comparison.worse_cases(), ["a", "b", "c", "d"]);
    let summary = comparison.to_string();
    assert!(
        summary.ends_with("\n  newly failing: a, c\n  also worse: b, d"),
        "{summary}"
    );
}

#[test]
fn cases_uncompared_everywhere_are_listed_once() {
    let numbers = |cases: &[(&str, f64)]| {
        let cases = cases.iter().map(|(id, n)| Case::<_>::new(*id, *n));
        let eval = Eval::new(cases, async |n: &f64| Ok(*n))
            .scorer(Graded("one"))
            .scorer(Graded("two"))
            .metric("value", |run| *run.output);
        block_on(eval.run()).unwrap()
    };
    let baseline = numbers(&[("a", 1.0), ("b", 1.0)]);
    let report = numbers(&[("a", 1.0), ("b", 1.0), ("new1", 1.0), ("new2", 0.0)]);
    let summary = report.compare(&baseline).to_string();
    assert_eq!(summary.matches("new1").count(), 1, "{summary}");
    assert!(
        summary.ends_with("\nnot compared, in every comparison: new1, new2"),
        "{summary}"
    );
    // On its own, each comparison still lists them.
    let one = report.compare(&baseline).scorers()[0].to_string();
    assert!(one.ends_with("\n  not compared: new1, new2"), "{one}");
}

#[test]
fn a_list_of_uncompared_cases_only_some_share_is_listed_where_it_differs() {
    let run = |cases: &[&str]| {
        let cases = cases.iter().map(|id| Case::<_>::new(*id, 1.0));
        let eval = Eval::new(cases, async |n: &f64| Ok(*n))
            .scorer(Graded("one"))
            .scorer(Graded("two"))
            .scorer(when(|case: &Case<f64>| case.id != "b", Graded("some")));
        block_on(eval.run()).unwrap()
    };
    let summary = run(&["a", "b", "c"]).compare(&run(&["a"])).to_string();
    assert!(summary.contains("\n  not compared: c\n"), "{summary}");
    assert!(
        summary.ends_with("\nnot compared, in 2 of 3 comparisons: b, c"),
        "{summary}"
    );
}
