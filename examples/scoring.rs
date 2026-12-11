//! The built-in scorers, checks, and the functions that adapt and combine scorers.
//! Run with `cargo run --example scoring`.

use evaluate::{
    Case, Contains, Error, Eval, Report, Score, Similarity, Within, all_of, normalize, when,
};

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
    check_checks(&report);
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
    check_adapters(&report);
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
    let within = &report.scorers()[0];
    assert_eq!((within.name(), within.mean()), ("within", Some(0.5)));
    let [failure] = within.failures() else {
        panic!("one failure")
    };
    assert_eq!(failure.case_id(), "body");
    assert_eq!(failure.reason(), Some("36.6 is 0.4 away from 37"));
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

    check_text();
    Ok(())
}

/// Two checks: one passes both, the other fails the greeting with its reason.
fn check_checks(report: &Report<String>) {
    let [not_empty, three_lines] = report.scorers() else {
        panic!("two checks")
    };
    assert_eq!((not_empty.n(), not_empty.pass_rate()), (2, Some(1.0)));
    let (low, high) = not_empty.interval().unwrap();
    assert!((low - 0.289).abs() < 5e-4 && (high - 1.0).abs() < 5e-4);
    assert_eq!(three_lines.mean(), Some(0.5));
    let (low, high) = three_lines.interval().unwrap();
    assert!((low - 0.1).abs() < 5e-4 && (high - 0.9).abs() < 5e-4);
    let [failure] = three_lines.failures() else {
        panic!("one failure")
    };
    assert_eq!(failure.case_id(), "greeting");
    assert_eq!(failure.reason(), Some("expected 3 lines, got 1"));
    assert_eq!(report.tagged("creative").scorers()[1].mean(), Some(1.0));
}

/// The haiku has nothing to match, so both scorers skip it; `when` keeps the scorer's name.
fn check_adapters(report: &Report<String>) {
    let names: Vec<_> = report
        .scorers()
        .iter()
        .map(evaluate::ScorerReport::name)
        .collect();
    assert_eq!(names, ["contains", "close_match"]);
    for scorer in report.scorers() {
        assert_eq!((scorer.n(), scorer.skipped()), (2, 1));
        assert_eq!(scorer.mean(), Some(0.5));
        assert_eq!(scorer.failing_cases(), ["thanks"]);
    }
    let reasons: Vec<_> = report
        .scorers()
        .iter()
        .map(|s| s.failures()[0].reason())
        .collect();
    assert_eq!(
        reasons,
        [
            Some("the output does not contain \"Merci beaucoup\""),
            Some(
                "contains: the output does not contain \"Merci beaucoup\"\n\
                token_f1: missing \"beaucoup\""
            ),
        ]
    );
}

/// How the measures see the two pairs: equal, SQuAD equal, token F1, ROUGE-L, Levenshtein.
fn check_text() {
    let seen = [
        ("Paris.", "paris", 1.0, 1.0, 0.67),
        ("The Eiffel Tower", "Eiffel Tower", 0.8, 0.8, 0.75),
    ];
    for (output, expected, f1, rouge, edits) in seen {
        assert_ne!(output, expected);
        assert_eq!(normalize::squad(output), normalize::squad(expected));
        let value = |measure: Similarity| measure.compare(output, expected).value();
        assert!((value(Similarity::token_f1()) - f1).abs() < 0.005);
        assert!((value(Similarity::rouge_l()) - rouge).abs() < 0.005);
        assert!((value(Similarity::levenshtein()) - edits).abs() < 0.005);
    }
}
