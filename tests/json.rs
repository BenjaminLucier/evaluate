//! Cases from JSONL, and reports saved as JSON.

mod common;

use std::collections::BTreeMap;
use std::error::Error as _;
use std::future::ready;
use std::io::{self, BufWriter, Write};

use common::block_on;
use evaluate::{Case, Contains, Error, Eval, ExactMatch, Report, Score, Scorer};

/// The cause of an [`Error::Json`], as text.
fn cause<T>(result: Result<T, Error>) -> String {
    match result {
        Err(error @ Error::Json(_)) => error.source().unwrap().to_string(),
        Err(error) => panic!("not a JSON error: {error}"),
        Ok(_) => panic!("not an error"),
    }
}

/// Scores a third, or fails to score an output of "unscorable".
struct Third;

impl<I, E> Scorer<I, String, E> for Third {
    fn name(&self) -> &'static str {
        "third"
    }

    fn score(&self, _: &Case<I, E>, output: &String) -> impl Future<Output = Result<Score, Error>> {
        ready(if output == "unscorable" {
            Err(Error::scorer("no verdict"))
        } else {
            Score::new(1.0 / 3.0, false)
        })
    }
}

/// A report with passes, fails with and without a reason, a scorer's error and a subject's error.
fn report() -> Report<String> {
    let subject = async |input: &&str| match *input {
        "down" => Err(Error::subject("timed out")),
        input => Ok(String::from(input)),
    };
    let cases = ["Paris", "It's \"Paris\",\nnon?", "unscorable", "down"]
        .map(|input| Case::new(input, input).with_expected("Paris"));
    let eval = Eval::new(cases, subject)
        .scorer(ExactMatch)
        .scorer(Contains)
        .scorer(Third)
        .trials(2);
    block_on(eval.run()).unwrap()
}

#[test]
fn cases_are_read_in_order_and_blank_lines_are_skipped() {
    let jsonl = r#"
{"id": "a", "input": "one", "expected": "1", "tags": ["x", "y"]}

{"id": "b", "input": "two"}
{"id": "c", "input": "three", "expected": null}"#;
    let cases = Case::<String, String>::read_jsonl(jsonl.as_bytes()).unwrap();
    let text = String::from;
    assert_eq!(
        cases,
        [
            Case::new("a", text("one"))
                .with_expected(text("1"))
                .with_tag("x")
                .with_tag("y"),
            Case::new("b", text("two")),
            Case::new("c", text("three")),
        ]
    );
}

#[test]
fn an_input_can_be_any_type_and_expected_can_be_left_out_of_the_type() {
    let jsonl = r#"{"id": "a", "input": {"role": "user"}}"#;
    let cases = Case::<BTreeMap<String, String>>::read_jsonl(jsonl.as_bytes()).unwrap();
    assert_eq!(cases[0].input["role"], "user");
}

#[test]
fn an_empty_dataset_has_no_cases() {
    assert_eq!(Case::<String>::read_jsonl(&b"\n"[..]).unwrap(), []);
}

#[test]
fn a_bad_case_is_an_error_that_names_its_line() {
    let good = r#"{"id": "a", "input": "one"}"#;
    for (bad, problem) in [
        (r#"{"id": "b"}"#, "missing field `input`"),
        (r#"{"id": "b", "input": 2}"#, "invalid type"),
        (
            r#"{"id": "b", "input": "", "expcted": ""}"#,
            "unknown field",
        ),
        ("oops", "expected value"),
    ] {
        let jsonl = format!("{good}\n\n{bad}\n{good}\n");
        let cause = cause(Case::<String, String>::read_jsonl(jsonl.as_bytes()));
        assert!(cause.contains(problem), "{cause}");
        assert!(cause.contains("line 3"), "{cause}");
    }
}

#[test]
fn a_saved_report_reads_back_the_same() {
    let report = report();
    let mut json = Vec::new();
    report.write_json(&mut json).unwrap();
    assert_eq!(Report::read_json(&json[..]).unwrap(), report);
}

#[test]
fn a_report_that_does_not_add_up_is_refused() {
    let saved = |scores: &str| {
        format!(
            r#"{{"scorers": ["good"], "runs": [{{
                "case_id": "a", "trial": 1, "duration": {{"secs": 1, "nanos": 0}},
                "result": {{"ok": {{"output": "hi", "scores": [{scores}]}}}}
            }}]}}"#
        )
    };
    let read = |scores: &str| Report::<String>::read_json(saved(scores).as_bytes());

    let report = read(r#"{"ok": {"value": 1.0, "passed": true}}"#).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));

    assert_eq!(
        cause(read("")),
        "trial 1 of case \"a\" has 0 scores for 1 scorers"
    );
    let too_high = read(r#"{"ok": {"value": 7.0, "passed": true}}"#);
    assert!(matches!(too_high, Err(Error::ScoreOutOfRange(_))));
    let twice = Report::<String>::read_json(&br#"{"scorers": ["good", "good"], "runs": []}"#[..]);
    assert!(matches!(twice, Err(Error::DuplicateScorerName(_))));
}

#[test]
fn a_failed_write_is_an_error_even_when_the_writer_is_buffered() {
    struct Full;

    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    // Big enough to hold the whole report, so only the flush can fail.
    let writer = BufWriter::with_capacity(1 << 20, Full);
    assert_eq!(cause(report().write_json(writer)), "disk full");
}
