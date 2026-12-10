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
    Ok(())
}
