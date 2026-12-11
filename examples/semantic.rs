//! Score meaning rather than wording, with embeddings from a model you supply.
//! Run with `cargo run --example semantic`.

use std::cell::Cell;

use evaluate::{Case, Error, Eval, Semantic};

/// Stands in for an embedding model: counts of a few words, so sentences that share them point
/// the same way. A real one returns hundreds of numbers from a provider.
fn embedding(text: &str) -> Vec<f32> {
    let text = text.to_lowercase();
    ["tuesday", "meeting", "moved", "cancelled", "friday"]
        .iter()
        .map(|word| if text.contains(word) { 1.0 } else { 0.1 })
        .collect()
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: eval
    let calls = Cell::new(0);
    let embed = async |text: &str| {
        calls.set(calls.get() + 1);
        Ok(embedding(text))
    };

    let cases = [
        Case::new("moved", "When is the meeting?").with_expected("The meeting moved to Tuesday."),
        Case::new("again", "And when is it now?").with_expected("The meeting moved to Tuesday."),
        Case::new("friday", "Anything on Friday?").with_expected("Friday's meeting is cancelled."),
    ];
    let assistant = async |question: &&str| {
        Ok(match *question {
            "Anything on Friday?" => "Yes, the Friday meeting is on.",
            _ => "It was moved: the meeting is on Tuesday now.",
        })
    };

    let report = Eval::new(cases, assistant)
        .scorer(Semantic::new(&embed, 0.9))
        .trials(3)
        .run()
        .await?;
    println!("{report:#}");
    println!("{} calls to the embedding model", calls.get());
    // ANCHOR_END: eval

    let semantic = &report.scorers()[0];
    assert!((semantic.mean().unwrap() - 0.952).abs() < 5e-4);
    let (low, high) = semantic.interval().unwrap();
    assert!((low - 0.602).abs() < 5e-4 && (high - 1.0).abs() < 5e-4);
    assert_eq!(semantic.n(), 9);
    assert!((semantic.pass_rate().unwrap() - 6.0 / 9.0).abs() < 1e-12);
    // Every trial of `friday` fails, at 0.856, though they share most of their words.
    assert_eq!(semantic.failures().len(), 3);
    for failure in semantic.failures() {
        assert_eq!(failure.case_id(), "friday");
        assert_eq!(failure.reason(), Some("cosine similarity 0.856, below 0.9"));
    }
    // Nine runs, four calls: two distinct outputs and two distinct expected texts.
    assert_eq!(calls.get(), 4);
    Ok(())
}
