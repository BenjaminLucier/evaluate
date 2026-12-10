//! The built-in scorers, checks, and the functions that adapt and combine scorers.
//! Run with `cargo run --example scoring`.

use evaluate::{Case, Contains, Error, Eval, Score, Similarity, Within, all_of, normalize, when};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: checks
    let cases = [
        Case::new("greeting", "Say hello in French.").with_expected("Bonjour"),
        Case::new("haiku", "Write a haiku about rain.").with_tag("creative"),
    ];
    let model = async |prompt: &&str| {
        Ok(if prompt.contains("French") {
            String::from("Bonjour !")
        } else {
            String::from("Soft rain on the roof\nthe gutter hums to itself\nthe cat does not care")
        })
    };

    let report = Eval::new(cases, model)
        // A check that returns true or false.
        .check("not_empty", |run| !run.output.trim().is_empty())
        // A check that returns a whole score, with a reason when it fails.
        .check("three_lines", |run| {
            let lines = run.output.lines().count();
            if lines == 3 {
                Score::pass()
            } else {
                Score::fail(format!("expected 3 lines, got {lines}"))
            }
        })
        .run()
        .await?;
    println!("{report:#}");
    // ANCHOR_END: checks
    println!();

    // ANCHOR: adapters
    let cases = [
        Case::new("hello", "Say hello in French.").with_expected("Bonjour"),
        Case::new("thanks", "Say thank you very much in French.").with_expected("Merci beaucoup"),
        Case::new("haiku", "Write a haiku about rain.").with_tag("creative"),
    ];
    let model = async |prompt: &&str| {
        Ok(String::from(match *prompt {
            "Say hello in French." => "Bonjour !",
            "Say thank you very much in French." => "Merci !",
            _ => "Rain. Rain. Rain.",
        }))
    };
    // Creative cases have no answer to match.
    let has_answer = |case: &Case<&str, &str>| case.expected.is_some();

    let report = Eval::new(cases, model)
        .scorer(when(has_answer, Contains))
        .scorer(when(
            has_answer,
            all_of(
                "close_match",
                (Contains, Similarity::token_f1().passing_at(0.9)),
            ),
        ))
        .run()
        .await?;
    println!("{report:#}");
    // ANCHOR_END: adapters
    println!();

    // ANCHOR: numbers
    let cases = [
        Case::new("boiling", "At what temperature in °C does water boil?").with_expected(100.0),
        Case::new("body", "What is a normal body temperature in °C?").with_expected(37.0),
    ];
    let model = async |question: &&str| {
        Ok(if question.contains("boil") {
            99.97
        } else {
            36.6
        })
    };

    let report = Eval::new(cases, model)
        .scorer(Within::absolute(0.1))
        .run()
        .await?;
    println!("{report:#}");
    // ANCHOR_END: numbers
    println!();

    // ANCHOR: text
    for (output, expected) in [("Paris.", "paris"), ("The Eiffel Tower", "Eiffel Tower")] {
        let strict = output == expected;
        let squad = normalize::squad(output) == normalize::squad(expected);
        let f1 = Similarity::token_f1().compare(output, expected).value();
        let rouge = Similarity::rouge_l().compare(output, expected).value();
        let edits = Similarity::levenshtein().compare(output, expected).value();
        println!(
            "{output:?} vs {expected:?}: equal {strict}, SQuAD equal {squad}, token F1 {f1:.2}, \
             ROUGE-L {rouge:.2}, Levenshtein {edits:.2}"
        );
    }
    // ANCHOR_END: text
    Ok(())
}
