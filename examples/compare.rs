//! Compare a new version with a baseline, and decide whether CI should pass.
//! Run with `cargo run --example compare`.

use evaluate::{Breach, Case, Error, Eval, Gate, Report, Trend, Verdict};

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

    let close = |value: Option<f64>, expected: f64, within: f64| {
        assert!(
            (value.unwrap() - expected).abs() < within,
            "{value:?} is not {expected}"
        );
    };
    // What changed between the runs: the prompt.
    let [change] = comparison.metadata_changes() else {
        panic!("one metadata change")
    };
    assert_eq!(
        (change.key(), change.before(), change.after()),
        ("prompt", Some("v1"), Some("v2"))
    );

    // `correct`: 0.800 -> 0.650, a drop of 2.5 to 27.5 points, worse, at 1 in 32.
    close(correct.baseline_mean(), 0.8, 1e-12);
    close(correct.mean(), 0.65, 1e-12);
    close(correct.difference(), -0.15, 1e-12);
    let (low, high) = correct.difference_interval().unwrap();
    close(Some(low), -0.275, 5e-4);
    close(Some(high), -0.025, 5e-4);
    assert!(high < 0.0);
    assert_eq!(correct.verdict(), Some(Verdict::Worse));
    close(correct.p_value(), 1.0 / 32.0, 5e-5);
    assert_eq!(
        (correct.cases(), correct.baseline_n(), correct.n()),
        (40, 40, 40)
    );
    assert_eq!(
        correct.worse_cases(),
        ["q01", "q07", "q13", "q19", "q31", "q37"]
    );
    assert_eq!(correct.better_cases(), [] as [String; 0]);
    // Each went from pass to fail.
    assert_eq!(correct.newly_failing(), correct.worse_cases());

    // `tokens`: 22.7% fewer, and surely not chance.
    let tokens = &comparison.metrics()[0];
    close(tokens.baseline_mean(), 220.5, 0.05);
    close(tokens.mean(), 170.5, 0.05);
    close(
        tokens
            .mean()
            .zip(tokens.baseline_mean())
            .map(|(a, b)| a / b - 1.0),
        -0.227,
        5e-4,
    );
    assert_eq!(tokens.trend(), Some(Trend::Lower));
    assert!(tokens.p_value().unwrap() < 0.00015);

    // The gate fails on the one verdict of worse.
    let breaches = Gate::new().check(&comparison).unwrap_err();
    assert!(matches!(
        breaches.breaches(),
        [Breach::Worse { scorer, .. }] if scorer == "correct"
    ));
    assert_eq!(breaches.to_string(), "correct: worse (p = 0.0313)");
    // It would pass only with a margin above 0.275.
    assert!(Gate::new().margin(0.27).check(&comparison).is_err());
    assert!(Gate::new().margin(0.28).check(&comparison).is_ok());

    // About a third of the worst-case number.
    assert_eq!(correct.cases_to_detect(0.05), Some(542));
    assert_eq!(evaluate::cases_to_detect(0.05), Some(1578));
    Ok(())
}
