//! Compare a new version with a baseline, and decide whether CI should pass.
//! Run with `cargo run --example compare`.

use evaluate::{Case, Error, Eval, Gate, Report};

/// Forty questions, numbered.
fn cases() -> Vec<Case<u32, bool>> {
    (1..=40).map(|i| Case::new(format!("q{i:02}"), i)).collect()
}

/// One answer: whether it was right, and how many tokens it took.
struct Answer {
    right: bool,
    tokens: u32,
}

/// Stands in for a version of a prompt: which questions it gets right, and how many tokens it uses.
async fn version(prompt: &str) -> Result<Report<Answer>, Error> {
    let answer = async |question: &u32| {
        let right = match prompt {
            "v1" => question % 5 != 0,
            _ => question % 5 != 0 && question % 6 != 1,
        };
        let tokens = if prompt == "v1" {
            200 + question
        } else {
            150 + question
        };
        Ok(Answer { right, tokens })
    };
    Eval::new(cases(), answer)
        .check("correct", |run| run.output.right)
        .metric("tokens", |run| f64::from(run.output.tokens))
        .metadata("prompt", prompt)
        .run()
        .await
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: compare
    let baseline = version("v1").await?;
    let report = version("v2").await?;

    let comparison = report.compare(&baseline);
    println!("{comparison}");
    // ANCHOR_END: compare
    println!();
    // ANCHOR: gate
    match Gate::new().check(&comparison) {
        Ok(()) => println!("the gate passes"),
        Err(breaches) => println!("the gate fails:\n{breaches}"),
    }
    // ANCHOR_END: gate
    println!();
    // ANCHOR: plan
    let correct = &comparison.scorers()[0];
    println!(
        "cases to detect a drop of 0.05: {:?}",
        correct.cases_to_detect(0.05)
    );
    println!("before any run: {:?}", evaluate::cases_to_detect(0.05));
    // ANCHOR_END: plan
    Ok(())
}
