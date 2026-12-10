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
    Ok(())
}
