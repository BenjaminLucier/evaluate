//! What passes and fails each built-in scorer, and which scores are valid.

mod common;

use common::block_on;
use evaluate::{Case, Contains, Context, Error, ExactMatch, Score, Scorer};

#[test]
fn exact_match_passes_an_equal_output() {
    let case = Case::new("sum", ()).with_expected(42);
    assert_eq!(
        block_on(ExactMatch.score(Context::new(&case, &42))).unwrap(),
        Score::pass()
    );
}

#[test]
fn exact_match_compares_different_types() {
    let case = Case::new("france", ()).with_expected("Paris");
    let output = String::from("Paris");
    assert!(
        block_on(ExactMatch.score(Context::new(&case, &output)))
            .unwrap()
            .passed()
    );
}

#[test]
fn exact_match_fails_an_output_that_only_contains_the_expected_value() {
    let case = Case::new("france", ()).with_expected("Paris");
    let score = block_on(ExactMatch.score(Context::new(&case, &"Paris."))).unwrap();
    assert_eq!(score, Score::fail("the output is not the expected value"));
}

#[test]
fn exact_match_fails_a_case_with_no_expected_value() {
    let case: Case<(), &str> = Case::new("france", ());
    let score = block_on(ExactMatch.score(Context::new(&case, &"Paris"))).unwrap();
    assert_eq!(score, Score::fail("the case has no expected value"));
}

#[test]
fn contains_passes_an_output_with_the_expected_text_inside() {
    let case = Case::new("france", ()).with_expected("Paris");
    let output = String::from("It is Paris.");
    assert_eq!(
        block_on(Contains.score(Context::new(&case, &output))).unwrap(),
        Score::pass()
    );
}

#[test]
fn contains_matches_case() {
    let case = Case::new("france", ()).with_expected("Paris");
    let score = block_on(Contains.score(Context::new(&case, &"PARIS"))).unwrap();
    assert_eq!(score, Score::fail("the output does not contain \"Paris\""));
}

#[test]
fn contains_fails_a_case_with_no_expected_value() {
    let case: Case<(), &str> = Case::new("france", ());
    let score = block_on(Contains.score(Context::new(&case, &"Paris"))).unwrap();
    assert_eq!(score, Score::fail("the case has no expected value"));
}

#[test]
fn a_score_can_be_anything_from_0_to_1() {
    for value in [0.0, 0.5, 1.0] {
        assert!(Score::new(value, true).is_ok(), "{value}");
    }
}

#[test]
fn a_score_outside_0_to_1_is_refused() {
    for value in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
        let score = Score::new(value, true);
        assert!(matches!(score, Err(Error::ScoreOutOfRange(_))), "{value}");
    }
}
