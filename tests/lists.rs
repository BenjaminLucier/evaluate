//! Scoring lists against expected lists: shared items, tool calls, and numbers within a tolerance.

mod common;

use common::block_on;
use evaluate::{Case, Context, Eval, Overlap, Score, Scorer, ToolCalls, Within, on};

fn overlap(scorer: Overlap, output: &[&str], expected: &[&str]) -> Score {
    scorer.compare(output, expected)
}

#[test]
fn recall_is_the_share_of_expected_items_found() {
    let score = overlap(Overlap::recall(), &["a", "b", "x"], &["a", "b", "c", "d"]);
    assert_eq!(score.value(), 0.5);
    assert!(!score.passed());
    assert_eq!(
        score.reason(),
        Some("missing \"c\", \"d\"; not expected \"x\"")
    );
}

#[test]
fn precision_is_the_share_of_output_items_expected() {
    let score = overlap(
        Overlap::precision(),
        &["a", "b", "x", "y"],
        &["a", "b", "c"],
    );
    assert_eq!(score.value(), 0.5);
}

#[test]
fn f1_is_the_harmonic_mean_of_the_two() {
    // Precision 2/4 and recall 2/3.
    let score = overlap(Overlap::f1(), &["a", "b", "x", "y"], &["a", "b", "c"]);
    assert!((score.value() - 4.0 / 7.0).abs() < 1e-12);
}

#[test]
fn a_repeated_item_counts_only_as_often_as_it_is_expected() {
    let score = overlap(Overlap::precision(), &["a", "a"], &["a"]);
    assert_eq!(score.value(), 0.5);
    assert_eq!(score.reason(), Some("not expected \"a\""));
}

#[test]
fn order_does_not_matter_and_a_full_match_passes_without_a_reason() {
    assert_eq!(
        overlap(Overlap::f1(), &["b", "a"], &["a", "b"]),
        Score::pass()
    );
}

#[test]
fn empty_lists_follow_the_usual_conventions() {
    assert_eq!(overlap(Overlap::f1(), &[], &[]).value(), 1.0);
    assert_eq!(overlap(Overlap::recall(), &["a"], &[]).value(), 1.0);
    assert_eq!(overlap(Overlap::precision(), &[], &["a"]).value(), 0.0);
    assert_eq!(overlap(Overlap::f1(), &[], &["a"]).value(), 0.0);
}

#[test]
fn a_lower_threshold_passes_partial_overlap() {
    let score = overlap(Overlap::recall().passing_at(0.5), &["a"], &["a", "b"]);
    assert!(score.passed());
}

#[test]
fn overlap_scores_owned_items_against_borrowed_ones_and_fails_without_expected() {
    let output = vec![String::from("a")];
    let case = Case::new("c", ()).with_expected(vec!["a"]);
    let score = block_on(Overlap::f1().score(Context::new(&case, &output))).unwrap();
    assert!(score.passed());

    let case: Case<(), Vec<&str>> = Case::new("c", ());
    let score = block_on(Overlap::f1().score(Context::new(&case, &output))).unwrap();
    assert_eq!(score, Score::fail("the case has no expected value"));
}

#[test]
fn the_names_say_what_is_measured() {
    let names = [Overlap::precision(), Overlap::recall(), Overlap::f1()]
        .map(|scorer| Scorer::<(), Vec<u8>, Vec<u8>>::name(&scorer).to_owned());
    assert_eq!(names, ["precision", "recall", "f1"]);
    assert_eq!(
        Scorer::<(), Vec<u8>, Vec<u8>>::name(&ToolCalls::exact()),
        "tool_calls"
    );
}

fn calls(matching: ToolCalls, calls: &[&str], expected: &[&str]) -> Score {
    matching.compare(calls, expected)
}

#[test]
fn exact_tool_calls_need_the_same_calls_in_the_same_order() {
    assert!(calls(ToolCalls::exact(), &["a", "b"], &["a", "b"]).passed());
    assert_eq!(
        calls(ToolCalls::exact(), &["b", "a"], &["a", "b"]),
        Score::fail("the calls were [\"b\", \"a\"], out of order")
    );
    assert_eq!(
        calls(ToolCalls::exact(), &["a", "b", "c"], &["a", "b"]),
        Score::fail("not expected \"c\"")
    );
}

#[test]
fn tool_calls_in_any_order_need_the_same_calls() {
    assert!(calls(ToolCalls::any_order(), &["b", "a"], &["a", "b"]).passed());
    assert_eq!(
        calls(ToolCalls::any_order(), &["a", "a"], &["a", "b"]),
        Score::fail("missing \"b\"; not expected \"a\"")
    );
}

#[test]
fn tool_calls_in_order_allow_other_calls_in_between() {
    assert!(calls(ToolCalls::in_order(), &["x", "a", "y", "b"], &["a", "b"]).passed());
    assert_eq!(
        calls(ToolCalls::in_order(), &["b", "a"], &["a", "b"]),
        Score::fail("the calls were [\"b\", \"a\"], out of order")
    );
    assert_eq!(
        calls(ToolCalls::in_order(), &["a"], &["a", "b"]),
        Score::fail("missing \"b\"")
    );
}

#[test]
fn tool_calls_that_include_the_expected_ones_pass_with_others_in_any_order() {
    assert!(calls(ToolCalls::includes(), &["b", "x", "a"], &["a", "b"]).passed());
    assert!(!calls(ToolCalls::includes(), &["a", "x"], &["a", "b"]).passed());
}

#[test]
fn no_calls_expected_and_none_made_passes() {
    assert!(calls(ToolCalls::exact(), &[], &[]).passed());
    assert!(!calls(ToolCalls::exact(), &["a"], &[]).passed());
    assert!(calls(ToolCalls::includes(), &["a"], &[]).passed());
}

#[test]
fn tool_calls_can_compare_arguments_too() {
    #[derive(Debug, PartialEq)]
    struct Call {
        tool: &'static str,
        city: &'static str,
    }
    let made = [Call {
        tool: "forecast",
        city: "Bergen",
    }];
    let expected = [Call {
        tool: "forecast",
        city: "Oslo",
    }];
    let score = ToolCalls::exact().compare(&made, &expected);
    assert!(!score.passed());
    assert!(score.reason().unwrap().contains("Oslo"));
}

#[test]
fn tool_calls_judge_the_part_of_the_output_that_on_picks() {
    struct Reply {
        tools: Vec<String>,
    }
    let cases = [
        Case::new("good", "q").with_expected(vec!["search"]),
        Case::new("bad", "q").with_expected(vec!["fetch"]),
    ];
    let agent = async |_: &&str| {
        Ok(Reply {
            tools: vec![String::from("search")],
        })
    };
    let eval = Eval::new(cases, agent).scorer(on(|r: &Reply| &r.tools, ToolCalls::exact()));
    let report = block_on(eval.run()).unwrap();
    assert_eq!(report.scorers()[0].failing_cases(), ["bad"]);
}

fn within(scorer: Within, output: f64, expected: f64) -> Score {
    let case = Case::new("n", ()).with_expected(expected);
    block_on(scorer.score(Context::new(&case, &output))).unwrap()
}

#[test]
fn within_an_absolute_tolerance_passes_close_numbers() {
    assert!(within(Within::absolute(0.5), 10.5, 10.0).passed());
    assert_eq!(
        within(Within::absolute(0.5), 11.0, 10.0),
        Score::fail("11 is 1 away from 10")
    );
}

#[test]
fn within_rounds_the_distance_in_its_reason() {
    assert_eq!(
        within(Within::absolute(0.01), 2.7, 2.72),
        Score::fail("2.7 is 0.02 away from 2.72")
    );
    assert_eq!(
        within(Within::absolute(1e-9), 1.000_000_5, 1.0),
        Score::fail("1.0000005 is 0.0000005 away from 1")
    );
}

#[test]
fn within_a_relative_tolerance_scales_with_the_expected_value() {
    assert!(within(Within::relative(0.05), 105.0, 100.0).passed());
    assert!(!within(Within::relative(0.05), 106.0, 100.0).passed());
    assert!(!within(Within::relative(0.05), 0.001, 0.0).passed());
}

#[test]
fn within_either_tolerance_passes() {
    let scorer = Within::absolute(0.01).or_relative(0.1);
    assert!(within(scorer, 0.005, 0.0).passed());
    assert!(within(scorer, 109.0, 100.0).passed());
}

#[test]
fn within_fails_nan_and_a_missing_expected_value_and_takes_integers() {
    assert!(!within(Within::absolute(1.0), f64::NAN, 1.0).passed());

    let case: Case<(), i32> = Case::new("n", ());
    let score = block_on(Within::absolute(1.0).score(Context::new(&case, &3_i32))).unwrap();
    assert_eq!(score, Score::fail("the case has no expected value"));

    let case = Case::new("n", ()).with_expected(4_u32);
    let score = block_on(Within::absolute(1.0).score(Context::new(&case, &3_i32))).unwrap();
    assert!(score.passed());
}
