//! Read cases from JSONL, save a report, score it again, and resume an interrupted eval.
//! Run with `cargo run --example saving --features json`.

use std::cell::Cell;

use evaluate::{Case, Contains, Error, Eval, Report, Run};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: dataset
    let dataset = r#"
{"id": "france", "input": "What is the capital of France?", "expected": "Paris", "tags": ["europe"]}
{"id": "japan", "input": "What is the capital of Japan?", "expected": "Tokyo", "tags": ["asia"]}
{"id": "peru", "input": "What is the capital of Peru?", "expected": "Lima"}
"#;
    let cases: Vec<Case<String, String>> = Case::read_jsonl(dataset.as_bytes())?;
    // ANCHOR_END: dataset
    let ids: Vec<_> = cases.iter().map(|case| case.id.as_str()).collect();
    assert_eq!(ids, ["france", "japan", "peru"]);
    assert_eq!(cases[0].tags, ["europe"]);
    assert_eq!(cases[1].expected.as_deref(), Some("Tokyo"));
    assert_eq!(cases[2].tags, [] as [String; 0]);
    // A misspelt field is an error that names the line; blank lines are skipped.
    let misspelt = "\n{\"id\": \"a\", \"input\": \"q\"}\n{\"id\": \"b\", \"input\": \"q\", \"expectd\": \"x\"}";
    let error = Case::<String, String>::read_jsonl(misspelt.as_bytes()).unwrap_err();
    let cause = std::error::Error::source(&error)
        .expect("a cause")
        .to_string();
    assert!(
        cause.contains("expectd") && cause.contains("line 3"),
        "{cause}"
    );

    let calls = Cell::new(0);
    let model = async |question: &String| {
        calls.set(calls.get() + 1);
        let city = question
            .trim_start_matches("What is the capital of ")
            .trim_end_matches('?');
        match city {
            "France" => Ok(String::from("Paris.")),
            "Japan" => Ok(String::from("It's Tokyo.")),
            _ => Err(Error::subject("the model timed out")),
        }
    };

    // ANCHOR: save
    let report = Eval::new(cases.clone(), model)
        .scorer(Contains)
        .run()
        .await?;
    let mut saved = Vec::new();
    report.write_json(&mut saved)?;
    // ANCHOR_END: save
    println!("{} bytes saved, {} calls so far", saved.len(), calls.get());
    // Read back as the same report.
    assert_eq!(Report::<String>::read_json(saved.as_slice())?, report);
    assert_eq!(calls.get(), 3);

    // ANCHOR: rescore
    // A new check on the saved answers. The model isn't called again.
    let saved = Report::<String>::read_json(saved.as_slice())?;
    let rescored = Eval::new(cases.clone(), model)
        .scorer(Contains)
        .check("ends_with_full_stop", |run| run.output.ends_with('.'))
        .rescore(saved)
        .await?;
    println!("{rescored}");
    println!("{} calls so far", calls.get());
    // ANCHOR_END: rescore
    // Both scorers pass the two answers, peru stays an error, and the model wasn't called again.
    assert_eq!(calls.get(), 3);
    let names: Vec<_> = rescored
        .scorers()
        .iter()
        .map(evaluate::ScorerReport::name)
        .collect();
    assert_eq!(names, ["contains", "ends_with_full_stop"]);
    for scorer in rescored.scorers() {
        assert_eq!((scorer.n(), scorer.pass_rate()), (2, Some(1.0)));
        let (low, high) = scorer.interval().unwrap();
        assert!((low - 0.289).abs() < 5e-4 && (high - 1.0).abs() < 5e-4);
        assert_eq!(scorer.errored_cases(), ["peru"]);
    }
    assert_eq!(rescored.tags(), ["europe", "asia"]);

    // ANCHOR: resume
    // Log each run as it finishes. Here the log is in memory; in practice it's a file.
    let mut log = Vec::new();
    Eval::new(cases.clone(), model)
        .scorer(Contains)
        .run_with(|run| run.write_jsonl(&mut log).expect("the log can be written"))
        .await?;

    // Later, or after a crash: only the run that failed is run again.
    let earlier = Run::read_jsonl(log.as_slice())?;
    let before = calls.get();
    let report = Eval::new(cases, model)
        .scorer(Contains)
        .resume(earlier, |_| {})
        .await?;
    println!("{report}");
    println!("{} call to finish it", calls.get() - before);
    // ANCHOR_END: resume
    // Only peru ran again, and it timed out again.
    assert_eq!(calls.get() - before, 1);
    let contains = &report.scorers()[0];
    assert_eq!((contains.n(), contains.pass_rate()), (2, Some(1.0)));
    assert_eq!(contains.errored_cases(), ["peru"]);
    Ok(())
}
