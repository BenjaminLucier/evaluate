//! How well a subject sorts inputs into more than two classes.

mod common;

use common::block_on;
use evaluate::{Case, Classes, Error, Eval, Report};

/// Answers with its input, and fails on "".
async fn subject(answer: &&'static str) -> Result<&'static str, Error> {
    if answer.is_empty() {
        Err(Error::subject("timed out"))
    } else {
        Ok(*answer)
    }
}

/// Cases with their right class, and a report where the subject answered `predicted` for each,
/// or failed where it is `None`. The subject's input is its answer, with "" for a failure.
fn classes(rows: &[(&'static str, &'static str, Option<&'static str>)]) -> Classes<&'static str> {
    let cases: Vec<_> = rows
        .iter()
        .map(|(id, truth, predicted)| Case::new(*id, predicted.unwrap_or("")).with_expected(*truth))
        .collect();
    let report: Report<&str> = block_on(Eval::new(cases.clone(), subject).run()).unwrap();
    report.classes(&cases, |label| *label)
}

/// Three classes: cat is right 2 of 3 times, dog 1 of 2, and bird 1 of 1.
fn pets() -> Classes<&'static str> {
    classes(&[
        ("c1", "cat", Some("cat")),
        ("c2", "cat", Some("cat")),
        ("c3", "cat", Some("dog")),
        ("d1", "dog", Some("dog")),
        ("d2", "dog", Some("bird")),
        ("b1", "bird", Some("bird")),
    ])
}

#[test]
fn the_matrix_counts_each_pair_of_right_and_predicted_class() {
    let pets = pets();
    assert_eq!(pets.labels(), [&"bird", &"cat", &"dog"]);
    assert_eq!(pets.n(), 6);
    assert_eq!(pets.count(&"cat", &"dog"), 1);
    assert_eq!(pets.count(&"dog", &"cat"), 0);
    assert_eq!(pets.support(&"cat"), 3);
}

#[test]
fn each_class_has_its_own_precision_recall_and_f1() {
    let pets = pets();
    assert_eq!(pets.accuracy(), Some(4.0 / 6.0));
    assert_eq!(pets.precision(&"dog"), Some(0.5));
    assert_eq!(pets.recall(&"cat"), Some(2.0 / 3.0));
    assert_eq!(pets.f1(&"bird"), Some(2.0 / 3.0));
    assert_eq!(pets.precision(&"fish"), None);
}

#[test]
fn macro_f1_weighs_every_class_the_same() {
    // cat 0.8, dog 0.5 and bird 2/3.
    let macro_f1 = pets().macro_f1().unwrap();
    assert!((macro_f1 - (0.8 + 0.5 + 2.0 / 3.0) / 3.0).abs() < 1e-12);
}

#[test]
fn a_predicted_class_that_is_never_right_lowers_recall_but_is_not_averaged() {
    let classes = classes(&[("a", "cat", Some("cat")), ("b", "cat", Some("kat"))]);
    assert_eq!(classes.labels(), [&"cat", &"kat"]);
    assert_eq!(classes.recall(&"cat"), Some(0.5));
    // Only cat counts: precision 1 and recall 0.5.
    assert_eq!(classes.macro_f1(), Some(2.0 / 3.0));
}

#[test]
fn kappa_corrects_for_luck() {
    // Always "cat" on a set that is mostly cats: right 2 of 3, but no better than luck.
    let lazy = classes(&[
        ("a", "cat", Some("cat")),
        ("b", "cat", Some("cat")),
        ("c", "dog", Some("cat")),
    ]);
    assert_eq!(lazy.kappa(), Some(0.0));
    let all_right = classes(&[("a", "cat", Some("cat")), ("b", "dog", Some("dog"))]);
    assert_eq!(all_right.kappa(), Some(1.0));
}

#[test]
fn failed_runs_and_cases_without_a_class_are_left_out() {
    let cases = [
        Case::new("a", "cat").with_expected("cat"),
        Case::new("b", "").with_expected("dog"),
        Case::new("c", "cat"),
    ];
    let report = block_on(Eval::new(cases.clone(), subject).run()).unwrap();
    let classes = report.classes(&cases, |label| *label);
    assert_eq!(classes.n(), 1);
    assert_eq!(classes.accuracy(), Some(1.0));
}

#[test]
fn every_trial_counts_and_wrong_cases_are_listed_once() {
    let cases = [Case::new("a", ()).with_expected("cat")];
    let subject = async |(): &()| Ok("dog");
    let report = block_on(Eval::new(cases.clone(), subject).trials(3).run()).unwrap();
    let classes = report.classes(&cases, |label| *label);
    assert_eq!(classes.count(&"cat", &"dog"), 3);
    assert_eq!(classes.wrong_cases(), ["a"]);
}

#[test]
fn nothing_to_classify_has_no_measures() {
    let classes = classes(&[]);
    assert_eq!(classes.accuracy(), None);
    assert_eq!(classes.macro_f1(), None);
    assert_eq!(classes.kappa(), None);
    assert_eq!(classes.to_string(), "no runs to classify");
}

#[test]
fn printing_shows_the_measures_the_matrix_and_the_wrong_cases() {
    assert_eq!(
        pets().to_string(),
        "\
right 4/6 (66.7%), macro F1 0.656, kappa 0.500
  bird: precision 0.500, recall 1.000, f1 0.667, 1 right
  cat: precision 1.000, recall 0.667, f1 0.800, 3 right
  dog: precision 0.500, recall 0.500, f1 0.500, 2 right
  right  predicted:
         bird  cat  dog
  bird      1    0    0
  cat       0    2    1
  dog       1    0    1
  wrong: c3, d2"
    );
}
