//! Test a judge against your own labels, and correct a pass rate for its mistakes.
//! Run with `cargo run --example agreement`.

use evaluate::{Case, Error, Eval, Rubric};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: labels
    // Saved answers, each with your own label: is it polite?
    let labelled = [
        ("a01", "Happy to help with that!", true),
        ("a02", "Sure, here is the tracking link.", true),
        ("a03", "Read the manual.", false),
        ("a04", "Thanks for waiting, it ships today.", true),
        ("a05", "That's not our problem.", false),
        ("a06", "Of course, I've cancelled it.", true),
        ("a07", "Sorry, we're out of stock until May.", true),
        ("a08", "As I already said, no.", false),
        ("a09", "Good question! It's waterproof.", true),
        ("a10", "Fine. Refund issued. Anything else?", false),
        ("a11", "Glad it arrived safely!", true),
        ("a12", "You should have read the terms.", false),
    ];
    let cases = labelled
        .iter()
        .map(|&(id, answer, polite)| Case::new(id, answer).with_expected(polite));
    // The answers are saved, so the "subject" just hands them back.
    let saved = async |answer: &&'static str| Ok(*answer);
    // ANCHOR_END: labels

    // ANCHOR: judge
    // Stands in for a judge model that misses curt replies and is put off by "Sorry".
    let judge = async |prompt: &str| {
        let rude = ["manual", "not our problem", "already said", "should have"];
        let answer = prompt
            .lines()
            .find_map(|line| line.strip_prefix("Answer: "))
            .unwrap_or("");
        let polite = !rude.iter().any(|word| answer.contains(word)) && !answer.contains("Sorry");
        Ok(String::from(if polite {
            "Polite.\nPASS"
        } else {
            "Not polite.\nFAIL"
        }))
    };

    let report = Eval::new(cases, saved)
        .check("human", |run| run.case.expected == Some(true))
        .scorer(Rubric::new("polite", "The reply is polite.", judge).without_expected())
        .run()
        .await?;

    let agreement = report
        .agreement("human", "polite")
        .expect("both scorers ran");
    println!("{agreement}");
    // ANCHOR_END: judge
    println!();
    // ANCHOR: correct
    // Elsewhere, the judge passed 850 of 1,000 new answers that nobody labelled.
    let corrected = agreement.corrected_pass_rate(850, 1000);
    let interval = agreement.corrected_pass_rate_interval(850, 1000);
    println!("judged 0.850, corrected {corrected:.3?}, 95% CI {interval:.3?}");
    // ANCHOR_END: correct

    let close = |value: Option<f64>, expected: f64, within: f64| {
        assert!(
            (value.unwrap() - expected).abs() < within,
            "{value:?} is not {expected}"
        );
    };
    // Agreed on 10 of 12; passed 6 of 7 good and failed 4 of 5 bad.
    assert_eq!(agreement.n(), 12);
    assert_eq!((agreement.both_pass(), agreement.both_fail()), (6, 4));
    assert_eq!((agreement.false_passes(), agreement.false_fails()), (1, 1));
    close(agreement.accuracy(), 10.0 / 12.0, 1e-12);
    close(agreement.recall(), 6.0 / 7.0, 1e-12);
    close(agreement.specificity(), 4.0 / 5.0, 1e-12);
    for value in [agreement.kappa(), agreement.scott_pi(), agreement.youden()] {
        close(value, 0.657, 5e-4);
    }
    let (low, high) = agreement.recall_interval().unwrap();
    close(Some(low), 0.49, 0.005);
    close(Some(high), 0.97, 0.005);
    let (low, high) = agreement.specificity_interval().unwrap();
    close(Some(low), 0.38, 0.005);
    close(Some(high), 0.96, 0.005);
    // The judge missed a curt reply and failed a polite apology.
    assert_eq!(agreement.false_pass_cases(), ["a10"]);
    assert_eq!(agreement.false_fail_cases(), ["a07"]);

    // A judged 0.850 corrects to 0.989, with a very wide interval.
    close(corrected, 0.989, 5e-4);
    let (low, high) = interval.unwrap();
    close(Some(low), 0.446, 5e-4);
    close(Some(high), 1.0, 5e-4);
    Ok(())
}
