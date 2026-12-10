//! A model as judge: a rubric, a jury of judges, and a side-by-side comparison.
//! Run with `cargo run --example judge`.

use std::cell::RefCell;

use evaluate::{Case, Error, Eval, Jury, Pairwise, Rubric};

/// The line of a prompt that starts with `label`, such as "Answer: ".
fn line<'a>(prompt: &'a str, label: &str) -> &'a str {
    prompt
        .lines()
        .find_map(|line| line.strip_prefix(label))
        .unwrap_or_default()
}

// ANCHOR: ask
/// Stands in for calling one of several judge models. "lenient" passes everything.
#[expect(clippy::unused_async, reason = "a real judge awaits its model")]
async fn ask(model: &str, prompt: &str) -> Result<String, Error> {
    let answer = line(prompt, "Answer: ");
    Ok(if model != "lenient" && answer.contains("next time") {
        format!("{model}: the reply blames the customer.\nFAIL")
    } else {
        format!("{model}: the reply is fine.\nPASS")
    })
}
// ANCHOR_END: ask

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: rubric
    let cases = [
        Case::<&str>::new("late", "Where is my order? It's a week late."),
        Case::new("refund", "I want my money back."),
        Case::new("thanks", "Thanks for the quick help!"),
    ];
    let support_bot = async |message: &&str| {
        Ok(match *message {
            "I want my money back." => "Refunds take 5 days. Read the policy next time.",
            "Thanks for the quick help!" => "You're welcome, glad it's sorted!",
            _ => "Sorry about the wait! It ships today and arrives on Friday.",
        })
    };

    // Stands in for a call to a judge model. It keeps the prompts to show one below.
    let prompts = RefCell::new(Vec::new());
    let judge = async |prompt: &str| {
        prompts.borrow_mut().push(prompt.to_owned());
        let answer = line(prompt, "Answer: ");
        Ok(if answer.contains("next time") {
            String::from("The reply blames the customer.\nFAIL")
        } else {
            String::from("The reply is friendly and helpful.\nPASS")
        })
    };

    let report = Eval::new(cases, support_bot)
        .scorer(Rubric::new(
            "polite",
            "The reply is polite to the customer.",
            &judge,
        ))
        .run()
        .await?;
    println!("{report:#}");
    // ANCHOR_END: rubric
    println!();
    println!("{}", prompts.borrow()[0]);
    println!();

    // ANCHOR: jury
    let jury = Jury::new(
        ["strict-a", "strict-b", "lenient"]
            .map(|model| async move |prompt: &str| ask(model, prompt).await),
    );
    let cases = [Case::<&str>::new("refund", "I want my money back.")];
    let report = Eval::new(cases, support_bot)
        .scorer(Rubric::new(
            "polite",
            "The reply is polite to the customer.",
            jury,
        ))
        .run()
        .await?;
    println!("{report:#}");
    // ANCHOR_END: jury
    println!();

    // ANCHOR: pairwise
    // The current version's answers are the expected values; the new version is the subject.
    let cases = [
        Case::new("refund", "I want my money back.")
            .with_expected("Refunds take 5 days. Read the policy next time."),
        Case::new("late", "Where is my order? It's a week late.").with_expected("It ships today."),
    ];
    let new_bot = async |message: &&str| {
        Ok(match *message {
            "I want my money back." => "Of course. Your refund arrives within 5 days.",
            _ => "Sorry for the wait. It ships today and arrives on Friday.",
        })
    };
    // A judge that prefers whichever answer it sees first, unless one blames the customer.
    let judge = async |prompt: &str| {
        let (a, b) = (line(prompt, "Answer A: "), line(prompt, "Answer B: "));
        Ok(String::from(if a.contains("next time") {
            "B doesn't blame the customer.\nB"
        } else if b.contains("next time") {
            "A doesn't blame the customer.\nA"
        } else {
            "A reads slightly better.\nA"
        }))
    };

    let report = Eval::new(cases, new_bot)
        .scorer(Pairwise::new(
            "better",
            "The reply helps the customer more.",
            judge,
        ))
        .run()
        .await?;
    println!("{report:#}");
    // ANCHOR_END: pairwise
    // ANCHOR: reasons
    for run in report.runs() {
        let score = run.outcomes()[0].score().expect("the judge answered");
        let reason = score.reason().unwrap_or_default().replace('\n', "\n  ");
        println!("{} scored {}:\n  {reason}", run.case_id(), score.value());
    }
    // ANCHOR_END: reasons
    Ok(())
}
