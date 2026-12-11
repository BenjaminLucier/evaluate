//! A first eval: a few questions, a stand-in for a model, two scorers and a check.
//! Run with `cargo run --example first_eval`.

use evaluate::{Case, Contains, Error, Eval, ExactMatch};

// ANCHOR: subject
/// Stands in for a call to a model. A real subject would send `question` to a provider and return
/// its reply; an error means there is no reply to score.
async fn ask(question: &&str) -> Result<String, Error> {
    match *question {
        "What is the capital of France?" => Ok("Paris".into()),
        "What is the capital of Japan?" => Ok("The capital of Japan is Tokyo.".into()),
        "What is the capital of Australia?" => Ok("Sydney".into()),
        _ => Err(Error::subject("the model timed out")),
    }
}
// ANCHOR_END: subject

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: eval
    let cases = [
        Case::new("france", "What is the capital of France?").with_expected("Paris"),
        Case::new("japan", "What is the capital of Japan?").with_expected("Tokyo"),
        Case::new("australia", "What is the capital of Australia?").with_expected("Canberra"),
        Case::new("peru", "What is the capital of Peru?").with_expected("Lima"),
    ];

    let report = Eval::new(cases, ask)
        .scorer(ExactMatch)
        .scorer(Contains)
        .check("short", |run| run.output.len() <= 20)
        .run()
        .await?;

    println!("{report}");
    // ANCHOR_END: eval
    println!();
    // ANCHOR: detail
    println!("{report:#}");
    // ANCHOR_END: detail

    // What the page reads from the summary: one block per scorer, in the order they were added.
    let expected = [
        (
            "exact_match",
            0.333,
            (0.062, 0.795),
            1,
            &["japan", "australia"][..],
        ),
        ("contains", 0.667, (0.205, 0.938), 2, &["australia"][..]),
        ("short", 0.667, (0.205, 0.938), 2, &["japan"][..]),
    ];
    assert_eq!(report.scorers().len(), expected.len());
    for (scorer, (name, mean, (low, high), passed, failing)) in
        report.scorers().iter().zip(expected)
    {
        assert_eq!(scorer.name(), name);
        assert!((scorer.mean().unwrap() - mean).abs() < 5e-4);
        let (lo, hi) = scorer.interval().unwrap();
        assert!((lo - low).abs() < 5e-4 && (hi - high).abs() < 5e-4);
        // Three runs scored, not four: the timeout is counted on its own.
        assert_eq!(scorer.n(), 3);
        assert!((scorer.pass_rate().unwrap() - f64::from(passed) / 3.0).abs() < 1e-12);
        assert_eq!(scorer.failing_cases(), failing);
        assert_eq!(scorer.errored_cases(), ["peru"]);
        assert_eq!(
            scorer.errors()[0].error(),
            "the subject failed: the model timed out"
        );
    }

    // The reasons `{report:#}` shows. The check gives none.
    let reasons = |i: usize| -> Vec<Option<&str>> {
        report.scorers()[i]
            .failures()
            .iter()
            .map(|f| f.reason())
            .collect()
    };
    let not_expected = Some("the output is not the expected value");
    assert_eq!(reasons(0), [not_expected, not_expected]);
    assert_eq!(
        reasons(1),
        [Some("the output does not contain \"Canberra\"")]
    );
    assert_eq!(reasons(2), [None]);
    Ok(())
}
