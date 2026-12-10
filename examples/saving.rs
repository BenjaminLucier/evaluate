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
    Ok(())
}
