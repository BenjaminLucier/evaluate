//! Cases from JSONL, and reports saved as JSON.

mod common;

use std::collections::BTreeMap;
use std::error::Error as _;
use std::future::ready;
use std::io::{self, BufWriter, Write};

use common::block_on;
use evaluate::{
    Case, Contains, Context, Error, Eval, ExactMatch, Report, Run, Score, Scorer, when,
};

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

    fn score(&self, run: Context<'_, I, String, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(if run.output == "unscorable" {
            Err(Error::scorer("no verdict"))
        } else {
            Score::new(1.0 / 3.0, false)
        })
    }
}

/// A report with metadata, tags, groups, metrics, passes, fails with and without a reason, a
/// scorer's error, a subject's error and skipped runs.
fn report() -> Report<String> {
    let subject = async |input: &&str| match *input {
        "down" => Err(Error::subject("timed out")),
        input => Ok(String::from(input)),
    };
    let cases = ["Paris", "It's \"Paris\",\nnon?", "unscorable", "down"]
        .map(|input| Case::new(input, input).with_expected("Paris").with_tag("x"))
        .map(|case| match case.input {
            "unscorable" | "down" => case,
            _ => case.with_group("paris").with_version("v2"),
        });
    let eval = Eval::new(cases, subject)
        .scorer(ExactMatch)
        .scorer(when(|case: &Case<&str, &str>| case.id != "down", Contains))
        .scorer(Third)
        .metric("third", |run| (run.output == "Paris").then_some(1.0 / 3.0))
        .metadata("model", "small")
        .trials(2);
    block_on(eval.run()).unwrap()
}

#[test]
fn cases_are_read_in_order_and_blank_lines_are_skipped() {
    let jsonl = r#"
{"id": "a", "input": "one", "expected": "1", "tags": ["x", "y"], "group": "g", "version": "3"}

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
                .with_tag("y")
                .with_group("g")
                .with_version("3"),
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

/// A saved report with one scorer, and a run with these outcomes for each case id.
fn saved(case_ids: &[&str], outcomes: &str) -> String {
    let runs: Vec<_> = case_ids
        .iter()
        .map(|id| {
            format!(
                r#"{{"case_id": "{id}", "trial": 1, "duration": {{"secs": 1, "nanos": 0}},
                    "output": {{"ok": "hi"}}, "outcomes": [{outcomes}]}}"#
            )
        })
        .collect();
    format!(
        r#"{{"version": 1, "metadata": {{}}, "scorers": ["good"], "runs": [{}]}}"#,
        runs.join(",")
    )
}

fn read(json: &str) -> Result<Report<String>, Error> {
    Report::read_json(json.as_bytes())
}

#[test]
fn a_report_that_does_not_add_up_is_refused() {
    let pass = r#"{"scored": {"value": 1.0, "passed": true}}"#;
    let report = read(&saved(&["a", "a", "b"], pass)).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));

    assert_eq!(
        cause(read(&saved(&["a"], ""))),
        "trial 1 of case \"a\" has 0 outcomes for 1 scorers"
    );
    let measured = saved(&["a"], pass).replace(r#""runs""#, r#""metrics": ["cost"], "runs""#);
    assert_eq!(
        cause(read(&measured)),
        "trial 1 of case \"a\" has 0 values for 1 metrics"
    );
    assert_eq!(
        cause(read(&saved(&["a", "b", "a"], pass))),
        "the runs of case \"a\" are not together"
    );
    let too_high = read(&saved(
        &["a"],
        r#"{"scored": {"value": 7.0, "passed": true}}"#,
    ));
    assert!(matches!(too_high, Err(Error::ScoreOutOfRange(_))));
    let twice = r#"{"version": 1, "metadata": {}, "scorers": ["good", "good"], "runs": []}"#;
    assert!(matches!(read(twice), Err(Error::DuplicateScorerName(_))));
}

#[test]
fn a_report_in_another_format_is_refused_by_its_version() {
    assert_eq!(
        cause(read(r#"{"version": 2, "something": "else"}"#)),
        "the report has version 2, and this release of evaluate reads version 1"
    );
    // As 0.0.6 wrote them.
    assert_eq!(
        cause(read(r#"{"scorers": [], "runs": []}"#)),
        "the report has no version, and this release of evaluate reads version 1"
    );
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

/// A log of the report's runs.
fn log() -> Vec<u8> {
    let mut log = Vec::new();
    for run in report().runs() {
        run.write_jsonl(&mut log).unwrap();
    }
    log
}

#[test]
fn logged_runs_read_back_and_make_the_same_report() {
    let runs = Run::<String>::read_jsonl(&log()[..]).unwrap();
    let report = report();
    let without_duration = |runs: &[Run<String>]| -> Vec<_> {
        let parts = |run: &Run<String>| {
            let output = run.output().cloned().map_err(str::to_owned);
            let outcomes = run.outcomes().to_vec();
            (
                run.case_id().to_owned(),
                run.trial(),
                run.tags().to_vec(),
                run.group().map(str::to_owned),
                run.version().map(str::to_owned),
                output,
                outcomes,
            )
        };
        runs.iter().map(parts).collect()
    };
    assert_eq!(without_duration(&runs), without_duration(report.runs()));
    assert_eq!(runs[0].metrics(), [Some(1.0 / 3.0)]);
    assert_eq!(runs[0].version(), Some("v2"));
    assert_eq!(Run::<String>::read_jsonl(&b""[..]).unwrap(), []);
}

#[test]
fn a_log_cut_short_anywhere_loses_only_its_last_run() {
    let log = log();
    let last = log.iter().rposition(|byte| *byte == b'\n').unwrap();
    for end in last..log.len() {
        let mut cut = log[..end].to_vec();
        assert_eq!(
            Run::<String>::read_jsonl(&cut[..]).unwrap().len(),
            7,
            "{end}"
        );
        // The next eval adds to the same file.
        report().runs()[0].write_jsonl(&mut cut).unwrap();
        assert_eq!(
            Run::<String>::read_jsonl(&cut[..]).unwrap().len(),
            8,
            "{end}"
        );
    }
}

#[test]
fn a_bad_line_in_a_log_is_an_error_that_names_it() {
    let read = |line: &str| cause(Run::<String>::read_jsonl(line.as_bytes()));
    assert!(read("\n\noops").starts_with("line 3: expected value"));
    assert_eq!(
        read("\n{\"version\": 2}"),
        "line 2: the run has version 2, and this release of evaluate reads version 1"
    );
    assert!(cause(Run::<u32>::read_jsonl(&log()[..])).starts_with("line 2: invalid type"));
}

#[derive(Debug, serde::Deserialize)]
#[expect(dead_code, reason = "only read to check that it parses")]
struct Order {
    item: String,
    quantity: u32,
}

fn valid_json<T: serde::de::DeserializeOwned>(
    scorer: evaluate::ValidJson<T>,
    output: &str,
) -> Score {
    let case = Case::<()>::new("c", ());
    block_on(scorer.score(Context::new(&case, &output))).unwrap()
}

#[test]
fn valid_json_passes_any_json_value() {
    assert!(valid_json(evaluate::ValidJson::any(), "[1, \"two\", null]").passed());
    assert!(!valid_json(evaluate::ValidJson::any(), "{\"a\": 1,}").passed());
}

#[test]
fn valid_json_of_a_type_needs_the_fields_that_type_has() {
    let order = evaluate::ValidJson::<Order>::new();
    assert!(valid_json(order, r#"{"item": "pen", "quantity": 3}"#).passed());
    assert_eq!(
        valid_json(order, r#"{"item": "pen"}"#),
        Score::fail("missing field `quantity` at line 1 column 15")
    );
}
