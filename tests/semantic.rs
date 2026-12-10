//! Scoring by the meaning of text, through embeddings.

mod common;

use std::cell::Cell;

use common::block_on;
use evaluate::{Case, Error, Eval, Outcome, Semantic, cosine};

/// A pretend model: each known text has a fixed embedding.
fn embedding(text: &str) -> Result<Vec<f32>, Error> {
    match text {
        "On Tuesday." | "Tuesday it is." => Ok(vec![3.0, 4.0]),
        "It moved to Tuesday." => Ok(vec![4.0, 3.0]),
        "No idea." => Ok(vec![4.0, -3.0]),
        "Opposite." => Ok(vec![-3.0, -4.0]),
        "Zero." => Ok(vec![0.0, 0.0]),
        "Long." => Ok(vec![1.0, 2.0, 3.0]),
        _ => Err(Error::scorer("the model is down")),
    }
}

fn score(output: &str, expected: &str) -> Result<evaluate::Score, Error> {
    let embed = async |text: &str| embedding(text);
    block_on(Semantic::new(embed, 0.9).compare(output, expected))
}

#[test]
fn the_value_is_the_cosine_similarity() {
    // (3, 4) and (4, 3): 24 / 25.
    let close = score("It moved to Tuesday.", "On Tuesday.").unwrap();
    assert!((close.value() - 0.96).abs() < 1e-12);
    assert!(close.passed());
    assert_eq!(close.reason(), None);
    assert_eq!(score("Tuesday it is.", "On Tuesday.").unwrap().value(), 1.0);
}

#[test]
fn below_the_threshold_fails_and_below_zero_counts_as_zero() {
    // (4, -3) and (3, 4) are at right angles.
    let unrelated = score("No idea.", "On Tuesday.").unwrap();
    assert!(!unrelated.passed());
    assert!(unrelated.value().abs() < 1e-12);
    assert_eq!(
        unrelated.reason(),
        Some("cosine similarity 0.000, below 0.9")
    );
    let opposite = score("Opposite.", "On Tuesday.").unwrap();
    assert_eq!(opposite.value(), 0.0);
    assert_eq!(
        opposite.reason(),
        Some("cosine similarity -1.000, below 0.9")
    );
}

#[test]
fn embeddings_that_cannot_be_compared_are_errors() {
    for (output, cause) in [
        ("Long.", "embeddings of 3 and 2 numbers can't be compared"),
        ("Zero.", "an embedding is all zeros"),
        ("Unknown.", "the model is down"),
    ] {
        let error = score(output, "On Tuesday.").unwrap_err();
        let cause_text = std::error::Error::source(&error).map(ToString::to_string);
        assert_eq!(cause_text.as_deref(), Some(cause), "{output}");
    }
    assert!(cosine(&[f32::NAN], &[1.0]).is_err());
    assert!(cosine(&[], &[]).is_err());
}

#[test]
fn each_text_is_embedded_once_across_cases_and_trials() {
    let calls = Cell::new(0);
    let embed = async |text: &str| {
        calls.set(calls.get() + 1);
        embedding(text)
    };
    // Two cases share an expected text, and every trial gives the same output.
    let cases = [
        Case::new("a", "It moved to Tuesday.").with_expected("On Tuesday."),
        Case::new("b", "Tuesday it is.").with_expected("On Tuesday."),
    ];
    let subject = async |input: &&str| Ok(String::from(*input));
    let report = block_on(
        Eval::new(cases, subject)
            .scorer(Semantic::new(&embed, 0.9))
            .trials(3)
            .run(),
    )
    .unwrap();
    assert_eq!(report.scorers()[0].n(), 6);
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
    // Three texts in all.
    assert_eq!(calls.get(), 3);
}

#[test]
fn the_cache_counts_what_it_holds_and_skips_failures() {
    let embed = async |text: &str| embedding(text);
    let semantic = Semantic::new(embed, 0.9);
    block_on(semantic.compare("It moved to Tuesday.", "On Tuesday.")).unwrap();
    block_on(semantic.compare("On Tuesday.", "On Tuesday.")).unwrap();
    assert_eq!(semantic.cached(), 2);
    assert!(block_on(semantic.compare("Unknown.", "On Tuesday.")).is_err());
    assert_eq!(semantic.cached(), 2);
}

#[test]
fn a_case_without_an_expected_text_fails() {
    let embed = async |text: &str| embedding(text);
    let cases = [Case::<&str, &str>::new("a", "On Tuesday.")];
    let subject = async |input: &&str| Ok(String::from(*input));
    let report = block_on(
        Eval::new(cases, subject)
            .scorer(Semantic::new(embed, 0.9))
            .run(),
    )
    .unwrap();
    let Outcome::Scored(score) = &report.runs()[0].outcomes()[0] else {
        panic!("{report}");
    };
    assert_eq!(score.reason(), Some("the case has no expected value"));
}
