//! Combining scorers into one.

mod common;

use std::future::ready;

use common::block_on;
use evaluate::{Case, Contains, Context, Error, ExactMatch, Score, Scorer, all_of, at_least, when};

/// Gives the same score whatever the output; 0.5 and up passes.
struct Fixed(&'static str, f64);

impl<I, O, E> Scorer<I, O, E> for Fixed {
    fn name(&self) -> &str {
        self.0
    }

    fn score(&self, _: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(Score::new(self.1, self.1 >= 0.5))
    }
}

/// Always fails to reach a verdict.
struct Broken;

impl<I, O, E> Scorer<I, O, E> for Broken {
    fn name(&self) -> &'static str {
        "broken"
    }

    fn score(&self, _: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(Err(Error::scorer("timed out")))
    }
}

fn paris() -> Case<&'static str, &'static str> {
    Case::new("france", "What is the capital of France?").with_expected("Paris")
}

fn score<T: Scorer<&'static str, &'static str, &'static str>>(
    scorer: &T,
    output: &'static str,
) -> Result<Score, Error> {
    let case = paris();
    block_on(scorer.score(Context::new(&case, &output)))
}

type Str = &'static str;

fn name<T: Scorer<Str, Str, Str>>(scorer: &T) -> &str {
    scorer.name()
}

fn applies<T: Scorer<Str, Str, Str>>(scorer: &T, case: &Case<Str, Str>) -> bool {
    scorer.applies_to(case)
}

#[test]
fn all_of_passes_only_when_every_part_passes() {
    let both = all_of("both", (ExactMatch, Contains));
    assert_eq!(name(&both), "both");
    assert_eq!(score(&both, "Paris").unwrap(), Score::pass());
    let partly = score(&both, "It is Paris.").unwrap();
    assert!(!partly.passed());
    assert_eq!(partly.value(), 0.0);
    assert_eq!(
        partly.reason(),
        Some("exact_match: the output is not the expected value")
    );
}

#[test]
fn the_reason_names_every_part_that_failed() {
    let reason = score(&all_of("both", (ExactMatch, Contains)), "Lyon").unwrap();
    assert_eq!(
        reason.reason(),
        Some(
            "exact_match: the output is not the expected value\n\
             contains: the output does not contain \"Paris\""
        )
    );
}

#[test]
fn at_least_passes_with_enough_parts_and_still_names_the_others() {
    let either = score(
        &at_least(1, "either", (ExactMatch, Contains)),
        "It is Paris.",
    )
    .unwrap();
    assert!(either.passed());
    assert_eq!(either.value(), 1.0);
    assert_eq!(
        either.reason(),
        Some("1 of 2 passed, 1 needed\nexact_match: the output is not the expected value")
    );
}

#[test]
fn graded_parts_give_the_kth_highest_score() {
    let parts = || (Fixed("a", 0.9), Fixed("b", 0.3), Fixed("c", 0.6));
    let two = score(&at_least(2, "two", parts()), "").unwrap();
    assert!(two.passed());
    assert_eq!(two.value(), 0.6);
    let all = score(&all_of("all", parts()), "").unwrap();
    assert!(!all.passed());
    assert_eq!(all.value(), 0.3);
    assert_eq!(all.reason(), Some("b: failed"));
    let three = score(&at_least(3, "three", parts()), "").unwrap();
    assert_eq!(three.value(), 0.3);
}

#[test]
fn an_error_in_a_part_is_an_error_that_names_it() {
    let error = score(&all_of("both", (Contains, Broken)), "Paris").unwrap_err();
    let mut text = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        text = format!("{text}: {cause}");
        source = cause.source();
    }
    assert_eq!(text, "the scorer failed: broken: timed out");
}

#[test]
fn parts_that_do_not_apply_are_left_out() {
    let tagged = |case: &Case<&str, &str>| case.tags.iter().any(|tag| tag == "strict");
    let combined = all_of("both", (when(tagged, ExactMatch), Contains));
    assert!(applies(&combined, &paris()));
    assert!(score(&combined, "It is Paris.").unwrap().passed());

    let none = all_of("none", (when(tagged, ExactMatch),));
    assert!(!applies(&none, &paris()));
    assert!(applies(&none, &paris().with_tag("strict")));
}

#[test]
fn at_least_fails_when_too_few_parts_apply() {
    let tagged = |case: &Case<&str, &str>| case.tags.iter().any(|tag| tag == "strict");
    let two = at_least(2, "two", (when(tagged, ExactMatch), Contains));
    let score = score(&two, "Paris").unwrap();
    assert!(!score.passed());
    assert_eq!(score.value(), 0.0);
    assert_eq!(score.reason(), Some("1 of 1 passed, 2 needed"));
}

#[test]
fn a_vec_of_scorers_of_one_type_combines_too() {
    let judges = vec![Fixed("a", 1.0), Fixed("b", 0.0), Fixed("c", 1.0)];
    let majority = score(&at_least(2, "majority", judges), "").unwrap();
    assert!(majority.passed());
    assert_eq!(
        majority.reason(),
        Some("2 of 3 passed, 2 needed\nb: failed")
    );
}
