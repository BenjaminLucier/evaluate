//! Scoring text by how alike it is to the expected text.

mod common;

use common::block_on;
use evaluate::{Case, Context, Score, Scorer, Similarity};

#[test]
fn same_words_ignores_case_punctuation_and_spacing() {
    let score = Similarity::same_words().compare("  Paris,   FRANCE! ", "paris france");
    assert_eq!(score, Score::pass());
}

#[test]
fn same_words_fails_the_same_words_in_another_order() {
    let score = Similarity::same_words().compare("France, Paris", "Paris, France");
    assert_eq!(score.value(), 0.0);
    assert!(!score.passed());
    assert_eq!(score.reason(), Some("the same words in another order"));
}

#[test]
fn same_words_names_the_words_that_differ() {
    let score = Similarity::same_words().compare("It is Paris", "it is Lyon");
    assert_eq!(
        score.reason(),
        Some("missing \"lyon\"; not expected \"paris\"")
    );
}

#[test]
fn token_f1_is_the_f1_of_the_shared_words() {
    // Precision 2/3 and recall 2/4.
    let score = Similarity::token_f1().compare("The cat sat.", "the cat ran away");
    assert!((score.value() - 4.0 / 7.0).abs() < 1e-12);
    assert!(!score.passed());
    assert_eq!(
        score.reason(),
        Some("missing \"ran\", \"away\"; not expected \"sat\"")
    );
}

#[test]
fn token_f1_counts_a_repeated_word_only_as_often_as_it_is_expected() {
    // Precision 1/2 and recall 1.
    let score = Similarity::token_f1().compare("yes yes", "yes");
    assert!((score.value() - 2.0 / 3.0).abs() < 1e-12);
}

#[test]
fn rouge_l_counts_only_the_words_shared_in_order() {
    // The longest run in order is "a b d" or "a c d": 3 of 4 words on each side.
    let score = Similarity::rouge_l().compare("a b c d", "a c b d");
    assert_eq!(score.value(), 0.75);
    assert_eq!(
        score.reason(),
        Some("3 words in order shared, of 4 in the output and 4 expected")
    );
    assert_eq!(
        Similarity::token_f1().compare("a b c d", "a c b d").value(),
        1.0
    );
}

#[test]
fn levenshtein_is_one_minus_the_edits_over_the_longer_length() {
    // k→s, e→i and an added g: 3 edits over 7 characters.
    let score = Similarity::levenshtein().compare("kitten", "sitting");
    assert!((score.value() - 4.0 / 7.0).abs() < 1e-12);
    assert_eq!(score.reason(), Some("3 edits from the expected text"));
}

#[test]
fn levenshtein_counts_characters_as_written() {
    let score = Similarity::levenshtein().compare("Paris", "paris");
    assert_eq!(score.value(), 0.8);
    assert_eq!(score.reason(), Some("1 edit from the expected text"));
    assert_eq!(
        Similarity::levenshtein().compare("café", "cafe").value(),
        0.75
    );
}

#[test]
fn texts_without_words_follow_the_usual_conventions() {
    assert_eq!(Similarity::token_f1().compare("", ""), Score::pass());
    assert_eq!(Similarity::rouge_l().compare("?!", ""), Score::pass());
    assert_eq!(Similarity::levenshtein().compare("", ""), Score::pass());
    assert_eq!(Similarity::token_f1().compare("", "a").value(), 0.0);
    assert_eq!(Similarity::rouge_l().compare("a", "").value(), 0.0);
    assert_eq!(Similarity::levenshtein().compare("", "ab").value(), 0.0);
}

#[test]
fn a_lower_threshold_passes_close_texts_and_keeps_the_reason() {
    let score = Similarity::levenshtein()
        .passing_at(0.8)
        .compare("Paris", "paris");
    assert!(score.passed());
    assert_eq!(score.reason(), Some("1 edit from the expected text"));
    assert!(
        !Similarity::levenshtein()
            .passing_at(0.81)
            .compare("Paris", "paris")
            .passed()
    );
}

#[test]
fn the_scorer_names_its_measure_and_fails_a_case_without_an_expected_value() {
    let scorers = [
        Similarity::same_words(),
        Similarity::token_f1(),
        Similarity::rouge_l(),
        Similarity::levenshtein(),
    ];
    let names: Vec<&str> = scorers
        .iter()
        .map(Scorer::<&str, String, &str>::name)
        .collect();
    assert_eq!(names, ["same_words", "token_f1", "rouge_l", "levenshtein"]);

    let output = String::from("Paris");
    let with = Case::new("france", "Capital of France?").with_expected("paris");
    let score = block_on(Similarity::same_words().score(Context::new(&with, &output))).unwrap();
    assert!(score.passed());

    let without: Case<&str, &str> = Case::new("france", "Capital of France?");
    let score = block_on(Similarity::same_words().score(Context::new(&without, &output))).unwrap();
    assert_eq!(score.reason(), Some("the case has no expected value"));
}
